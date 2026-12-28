//! The website: what SalmOS is, and Agora to look around in. It shows the same list as Agora in SalmOS.
//!
//! The pages are Askama templates in `templates/`, made here and ready to read without a script. `site/static/site.js`
//! only adds comfort: the film, results while somebody types, and copying. What an author wrote is always text,
//! because Askama escapes it.

use askama::Template;
use axum::Router;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;
use os_core::online::Search;
use os_core::package::Address;
use os_core::settings::OnlineSettings;
use os_core::{Listing, PackageKind};

use crate::apps::{by_owner, one, search};
use crate::{Outside, Refusal};
use look::{CATEGORIES, Card, Category, Limit, ago, category_of, limits};

#[cfg(not(target_family = "wasm"))]
mod files;
mod look;

/// So many of the most used apps have a number.
const TOP: usize = 8;
const NEW: usize = 6;
const MAX_WORDS: usize = 100;

/// Only this server gives scripts, styles and pictures, except for the picture that an app has in its repository.
const RULES: &str = "default-src 'self'; img-src 'self' https://raw.githubusercontent.com; media-src 'self' blob:; \
    style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

pub fn routes() -> Router<Outside> {
    let pages = Router::new()
        .route("/", get(front))
        .route("/agora", get(market))
        .route("/agora/{owner}", get(maker))
        .route("/agora/{owner}/{*app}", get(app))
        .route("/apps", get(moved))
        .route("/apps/{*app}", get(moved))
        .route("/makers/{owner}", get(moved));
    // On Cloudflare, these files never get as far as this program: see server/cloudflare/wrangler.toml.
    #[cfg(not(target_family = "wasm"))]
    let pages = pages.route("/static/{name}", get(files::file));
    pages
}

/// Before it was called Agora, the marketplace had other addresses. People may have kept them.
async fn moved(address: Uri) -> Redirect {
    let path = address.path_and_query().map_or("", |it| it.as_str());
    let rest = path.strip_prefix("/apps").or_else(|| path.strip_prefix("/makers"));
    Redirect::permanent(&format!("/agora{}", rest.unwrap_or_default()))
}

/// What every page says about itself, also to whoever shows a preview of a link to it.
struct About {
    title: String,
    line: String,
    /// The address of the page, without the server.
    path: String,
    server: &'static str,
}

impl About {
    fn new(title: impl Into<String>, line: impl Into<String>, path: impl Into<String>) -> Self {
        let server = OnlineSettings::SERVER;
        About { title: title.into(), line: line.into(), path: path.into(), server }
    }
}

#[derive(Template)]
#[template(path = "front.html")]
struct Front {
    about: About,
    categories: Vec<Category>,
    cards: Vec<Card>,
}

#[derive(Template)]
#[template(path = "market.html")]
struct Market {
    about: About,
    words: String,
    newest: bool,
    /// The page of one category, or a tag that is none.
    of: Option<Category>,
    /// Somebody looks for something, so there is only one list.
    only_found: bool,
    categories: Vec<Category>,
    best: Option<Card>,
    top: Vec<Card>,
    new: Vec<Card>,
    rest: Vec<Card>,
}

#[derive(Template)]
#[template(path = "app.html")]
struct App {
    about: About,
    app: Card,
    repo: String,
    version: String,
    changed: String,
    /// How long ago SalmOS checked this version.
    checked: Option<String>,
    /// The page of its code on GitHub.
    code: String,
    picture: Option<String>,
    /// Where its updates come from, when that is not the main branch.
    updates: Option<String>,
    /// The first SalmOS that can get it, when that is not 0.4.
    needs: Option<&'static str>,
    is_skill: bool,
    tags: Vec<Category>,
    limits: Vec<Limit>,
    more: Vec<Card>,
}

#[derive(Template)]
#[template(path = "maker.html")]
struct Maker {
    about: About,
    owner: String,
    cards: Vec<Card>,
}

#[derive(Template)]
#[template(path = "missing.html")]
struct Missing {
    about: About,
    line: String,
}

async fn front(State(outside): State<Outside>) -> Response {
    // The page has to come even when the list of apps doesn't.
    let apps = search(&outside, &Search { folders: true, skills: true, ..Search::default() })
        .await
        .unwrap_or_default();
    let line = "Say what you want done. Agents do it in the same windows that you use, and ask before it counts.";
    let about = About::new("SalmOS: a desktop that works for you", line, "/");
    page(&Front {
        about,
        categories: categories(&apps),
        cards: apps.iter().take(6).map(Card::new).collect(),
    })
}

async fn market(
    State(outside): State<Outside>,
    query: Result<Query<Search>, QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else { return missing("This address doesn't make sense.") };
    let words = query.words.chars().take(MAX_WORDS).collect();
    let query = Search { words, folders: true, skills: true, ..query };
    let apps = match search(&outside, &query).await {
        Ok(apps) => apps,
        Err(refusal) => return trouble(&refusal),
    };
    let of = category_of(&query);
    let only_found = !query.words.trim().is_empty() || query.newest;
    let mut cards: Vec<Card> = apps.iter().map(Card::new).collect();
    let mut new = Vec::new();
    if !only_found && of.is_none() && cards.len() > TOP {
        let mut by_time: Vec<&Listing> = apps.iter().collect();
        by_time.sort_by_key(|app| std::cmp::Reverse(app.at_ms));
        new = by_time.into_iter().take(NEW).map(Card::new).collect();
    }
    let best = (!only_found && !cards.is_empty()).then(|| cards.remove(0));
    let rest = if only_found { Vec::new() } else { cards.split_off(cards.len().min(TOP - 1)) };
    let title = match &of {
        Some(of) => format!("{} in Agora", of.name),
        None => "Agora: apps for SalmOS".into(),
    };
    let line =
        "Apps, skills, themes and workspaces that people made. Each one says what it may do.";
    let path = of.as_ref().map_or("/agora", |of| of.link.as_str()).to_string();
    page(&Market {
        about: About::new(title, line, path),
        words: query.words,
        newest: query.newest,
        only_found,
        categories: if of.is_some() { Vec::new() } else { categories(&apps) },
        of,
        best,
        top: cards,
        new,
        rest,
    })
}

async fn app(
    State(outside): State<Outside>,
    Path((owner, name)): Path<(String, String)>,
) -> Response {
    let Some(address) = Address::read(&format!("{owner}/{name}")) else {
        return missing("There is no such app.");
    };
    let found = match one(&outside, &address).await {
        Ok(Some(found)) => found,
        Ok(None) => return missing("This app isn't here, or its maker took it away."),
        Err(refusal) => return trouble(&refusal),
    };
    let others = by_owner(&outside, &owner).await.unwrap_or_default();
    let package = &found.package;
    // The one that its owner published can have a version.
    let address = Address::read(&found.repo).unwrap_or(address);
    let Address { repo, version, .. } = &address;
    let picture = format!(
        "https://raw.githubusercontent.com/{repo}/{}/{}",
        found.commit,
        address.beside("picture.png")
    );
    let app = Card::new(&found);
    let about =
        About::new(format!("{} for SalmOS", package.name), package.short_about(), app.link.clone());
    let of_kind = Search { kind: Some(package.kind), ..Search::default() };
    let tags = package.tags.iter().map(|tag| Category::of_tag(tag));
    page(&App {
        about,
        version: package.version.clone(),
        changed: ago(found.at_ms, outside.now()),
        checked: found.checked_ms.map(|at_ms| ago(at_ms, outside.now())),
        code: address.page(&found.commit),
        // Files in one folder would all have the same picture.
        picture: (!address.is_file()).then_some(picture),
        updates: match (found.is_fixed, version.as_str()) {
            (true, version) => Some(format!("None. It stays at {version}")),
            (false, "") => None,
            (false, branch) => Some(format!("From the branch {branch}")),
        },
        needs: match package.kind {
            PackageKind::Skill => Some("0.6"),
            _ => (address.to_string() != address.repo).then_some("0.5"),
        },
        is_skill: package.kind == PackageKind::Skill,
        tags: category_of(&of_kind).into_iter().chain(tags).collect(),
        limits: limits(&package.may),
        more: others.iter().filter(|it| it.repo != found.repo).take(6).map(Card::new).collect(),
        repo: found.repo.clone(),
        app,
    })
}

async fn maker(State(outside): State<Outside>, Path(owner): Path<String>) -> Response {
    let apps = match by_owner(&outside, &owner).await {
        Ok(apps) => apps,
        Err(refusal) => return trouble(&refusal),
    };
    let Some(first) = apps.first() else { return missing("Nobody with this name made an app.") };
    // As GitHub writes it, and not as the address does.
    let owner = first.repo.split('/').next().unwrap_or_default().to_string();
    let line = format!("What {owner} made for SalmOS.");
    page(&Maker {
        about: About::new(format!("{owner} in Agora"), line, format!("/agora/{owner}")),
        cards: apps.iter().map(Card::new).collect(),
        owner,
    })
}

/// The categories that have something in them.
fn categories(apps: &[Listing]) -> Vec<Category> {
    let mut all: Vec<Category> = CATEGORIES.iter().map(Category::new).collect();
    for category in &mut all {
        category.count = apps.iter().filter(|app| category.has(app)).count();
    }
    all.retain(|category| category.count > 0);
    all
}

pub(crate) fn missing(line: &str) -> Response {
    let about = About::new("Not here", line, "/");
    (StatusCode::NOT_FOUND, page(&Missing { about, line: line.into() })).into_response()
}

fn trouble(refusal: &Refusal) -> Response {
    let line = "The list of apps doesn't answer now. Try it again in a minute.";
    let about = About::new("Come back in a minute", line, "/");
    (refusal.status, page(&Missing { about, line: line.into() })).into_response()
}

fn page(template: &impl Template) -> Response {
    match template.render() {
        Ok(text) => ([(header::CONTENT_SECURITY_POLICY, RULES)], Html(text)).into_response(),
        Err(error) => {
            eprintln!("page: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
