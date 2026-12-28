//! Agora, the marketplace: a list of apps, each with the address of its `salmos.json`. The server reads that file
//! itself, and keeps what it says and nothing else.

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use os_core::online::{Got, Publish, Search, Signed};
use os_core::package::{Address, MANIFEST, Moment};
use os_core::skill::SKILL_FILE;
use os_core::{Listing, Package, PackageKind};
use serde_json::{Value, json};

use crate::github::account_of;
use crate::repository::{Latest, latest};
use crate::signed::content;
use crate::{Answer, Outside, Refusal, column, is_fresh, nothing, read};

/// An app with this tag is in a repository for its friends, and not in the list.
const UNLISTED: &str = "unlisted";
const MAX_NAME: usize = 60;
pub(crate) const MAX_ABOUT: usize = 200;
const MAX_TAGS: usize = 8;

pub async fn find(
    State(outside): State<Outside>,
    query: Result<Query<Search>, QueryRejection>,
) -> Answer<Vec<Listing>> {
    let Query(query) = query.map_err(|error| Refusal::wrong(error.body_text()))?;
    search(&outside, &query).await.map(Json)
}

/// At most 90 apps, the best first.
pub(crate) async fn search(outside: &Outside, search: &Search) -> Result<Vec<Listing>, Refusal> {
    let words: Vec<String> =
        search.words.to_lowercase().split_whitespace().map(into_word).collect();
    let tag = if search.tag.is_empty() { String::new() } else { tag_word(&search.tag) };
    let kind = search.kind.map(name_of).unwrap_or_default();
    let values = vec![
        json!(json!(words).to_string()),
        json!(kind),
        json!(tag),
        json!(i32::from(search.folders)),
        json!(i32::from(search.skills)),
    ];
    let rows = if search.newest {
        outside.sql(
            concat!(
                include_str!("listed.sql"),
                include_str!("find.sql"),
                " order by at_ms desc limit 90"
            ),
            values,
        )
    } else {
        outside.sql(
            concat!(
                include_str!("listed.sql"),
                include_str!("find.sql"),
                " order by used desc, at_ms desc limit 90"
            ),
            values,
        )
    };
    Ok(rows.await?.iter().filter_map(listing).collect())
}

pub(crate) async fn one(outside: &Outside, address: &Address) -> Result<Option<Listing>, Refusal> {
    let find = concat!(include_str!("listed.sql"), " and repo = ?1");
    let rows = outside.sql(find, vec![json!(address.id())]).await?;
    Ok(rows.first().and_then(listing))
}

/// Everything from one account on GitHub, the best first.
pub(crate) async fn by_owner(outside: &Outside, owner: &str) -> Result<Vec<Listing>, Refusal> {
    let find = concat!(
        include_str!("listed.sql"),
        " and instr(repo, ?1) = 1 order by used desc, at_ms desc limit 90"
    );
    let rows = outside.sql(find, vec![json!(format!("{}/", owner.to_lowercase()))]).await?;
    Ok(rows.iter().filter_map(listing).collect())
}

/// Reads the repository again, for a new version or for an app that its author took away. Only the owner of the
/// repository can ask for it, so an app is always from the account that is in its name.
pub async fn publish(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Listing> {
    let signed: Signed = read(body)?;
    let order: Publish = content(&signed)?;
    let address = check_publisher(&outside, &signed, &order).await?;
    let id = address.id();
    let known = outside.sql("select * from apps where repo = ?1", vec![json!(id)]).await?;
    let known = known.first();
    if known.is_some_and(|row| row["blocked"] == 1) {
        return Err(Refusal::new(StatusCode::FORBIDDEN, "this app was taken out of Agora"));
    }
    let Latest { moment, package, fingerprint } =
        latest_or_take_out(&outside, &address, &order.files).await?;
    check(&package)?;
    let before: Option<Listing> = known.and_then(listing);
    let at_ms = match &before {
        // In a repository with many apps, a new commit is often about another one.
        Some(before) if before.package.version == package.version => before.at_ms,
        _ => outside.now(),
    };
    let used = before.map_or(0, |before| before.used);
    let repo = address.to_string();
    let Moment { commit, is_fixed } = moment;
    let checked_ms = None;
    let listing = Listing { repo, package, commit, is_fixed, at_ms, used, fingerprint, checked_ms };
    store_listing(&outside, &id, &listing).await?;
    // These files may have been checked before they came to Agora.
    Ok(Json(one(&outside, &address).await?.unwrap_or(listing)))
}

/// The repository that somebody asks to publish, when they may: the message is new, and they are its owner on
/// GitHub.
async fn check_publisher(
    outside: &Outside,
    signed: &Signed,
    Publish { repo, at_ms, .. }: &Publish,
) -> Result<Address, Refusal> {
    if !is_fresh(*at_ms, outside.now()) {
        return Err(Refusal::wrong("the clock of this computer is wrong"));
    }
    let Some(address) = Address::read(repo) else {
        let problem =
            format!("“{repo}” is no repository. Write it as owner/name or owner/name/folder");
        return Err(Refusal::wrong(problem));
    };
    let Some(login) = account_of(outside, &signed.key).await? else {
        let problem = "sign in with GitHub before you publish";
        return Err(Refusal::new(StatusCode::PRECONDITION_REQUIRED, problem));
    };
    let owner = address.owner();
    if !owner.eq_ignore_ascii_case(&login) {
        let problem = format!("{} belongs to {owner}, and you are {login} on GitHub", address.repo);
        return Err(Refusal::new(StatusCode::FORBIDDEN, problem));
    }
    Ok(address)
}

/// The newest version of the app in its repository. When there is none, or it doesn't want to be in the list, it
/// is taken out of Agora, and the answer says why.
async fn latest_or_take_out(
    outside: &Outside,
    address: &Address,
    files: &[String],
) -> Result<Latest, Refusal> {
    match latest(outside, address, files).await? {
        Some(Latest { package, .. }) if package.tags.iter().any(|tag| tag == UNLISTED) => {
            take_out(outside, &address.id()).await?;
            Err(Refusal::new(StatusCode::GONE, "it has the tag `unlisted`, so it is not in Agora"))
        }
        Some(found) => Ok(found),
        None => {
            take_out(outside, &address.id()).await?;
            let problem = format!(
                "there is no public repository {} with a file {} or {}, so it is not in Agora",
                address.repo,
                address.manifest(),
                address.beside(SKILL_FILE)
            );
            Err(Refusal::new(StatusCode::NOT_FOUND, problem))
        }
    }
}

/// Keeps a listing, in the place of the one before.
async fn store_listing(outside: &Outside, id: &str, listing: &Listing) -> Result<(), Refusal> {
    let values = vec![
        json!(id),
        json!(json!(listing).to_string()),
        json!(search_words(listing)),
        json!(name_of(listing.package.kind)),
        json!(listing.at_ms),
    ];
    let keep = "insert into apps (repo, listing, words, kind, at_ms) values (?1, ?2, ?3, ?4, ?5) \
        on conflict (repo) do update set listing = ?2, words = ?3, kind = ?4, at_ms = ?5";
    outside.sql(keep, values).await?;
    Ok(())
}

/// Somebody got an app. Each person counts once.
pub async fn got(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Value> {
    let Got { repo, who } = read(body)?;
    if who.len() != 64 || !who.bytes().all(|it| it.is_ascii_hexdigit()) {
        return Err(Refusal::wrong("`who` is a SHA-256 in hex"));
    }
    let Some(address) = Address::read(&repo) else { return Ok(nothing()) };
    let id = json!(address.id());
    let count = "insert or ignore into uses (repo, who) select repo, ?2 from apps where repo = ?1 returning who";
    if !outside.sql(count, vec![id.clone(), json!(who)]).await?.is_empty() {
        outside.sql("update apps set used = used + 1 where repo = ?1", vec![id]).await?;
    }
    Ok(nothing())
}

async fn take_out(outside: &Outside, id: &str) -> Result<(), Refusal> {
    outside.sql("delete from apps where repo = ?1", vec![json!(id)]).await.map(|_| ())
}

/// What others read about an app has to fit on a card.
fn check(package: &Package) -> Result<(), Refusal> {
    let is_line = |text: &str, most: usize| {
        !text.trim().is_empty() && text.chars().count() <= most && !text.contains(char::is_control)
    };
    let tags = &package.tags;
    let problem = match package {
        it if it.kind == PackageKind::Settings => {
            "settings are only for the person that they belong to"
        }
        it if !is_line(&it.name, MAX_NAME) => "`name` has to be one line with at most 60 letters",
        it if !is_line(&it.about, MAX_ABOUT) => {
            "`about` has to be one line with at most 200 letters"
        }
        it if !is_line(&it.version, 20) => "`version` has to be something like 1.2",
        _ if tags.len() > MAX_TAGS || !tags.iter().all(|tag| is_line(tag, 20)) => {
            "at most 8 `tags`, with at most 20 letters each"
        }
        _ => return Ok(()),
    };
    let file = if package.kind == PackageKind::Skill { SKILL_FILE } else { MANIFEST };
    Err(Refusal::wrong(format!("{file}: {problem}")))
}

fn listing(row: &Value) -> Option<Listing> {
    let listing: Listing = column(row, "listing")?;
    let used = row["used"].as_u64().unwrap_or_default();
    Some(Listing { used, checked_ms: row["checked_ms"].as_u64(), ..listing })
}

/// Everything that a search can find, in one text. A tag stands between two `#`, so that it can be asked for
/// as a whole.
fn search_words(listing: &Listing) -> String {
    let Package { name, about, tags, .. } = &listing.package;
    let tags: String = tags.iter().map(|tag| tag_word(tag)).collect();
    format!("{} {} {} {tags}", into_word(name), into_word(about), listing.repo).to_lowercase()
}

fn tag_word(tag: &str) -> String {
    format!("#{}#", into_word(tag).trim().to_lowercase())
}

/// Without the letter that marks a tag.
fn into_word(text: &str) -> String {
    text.replace('#', " ")
}

pub(crate) fn name_of(kind: PackageKind) -> &'static str {
    match kind {
        PackageKind::App => "app",
        PackageKind::Theme => "theme",
        PackageKind::Space => "space",
        PackageKind::Settings => "settings",
        PackageKind::Skill => "skill",
    }
}
