//! Reads what a public repository on GitHub says about itself.
//!
//! It asks the same two addresses as `git` and a browser do, and not the API of GitHub: that one answers only
//! 60 questions an hour, for everybody who shares an address with this server.

use std::collections::BTreeMap;

use axum::http::StatusCode;
use os_core::checks::{fingerprint, fingerprint_of_skill};
use os_core::online::GITHUB;
use os_core::package::{Address, Moment, in_web_address, is_inside};
use os_core::skill::SKILL_FILE;
use os_core::{Package, PackedFile};
use sha2::{Digest, Sha256};

use crate::apps::MAX_ABOUT;
use crate::{Ask, Outside, Refusal};

/// What is at an address now.
pub struct Latest {
    pub moment: Moment,
    pub package: Package,
    /// Of the files at that moment, see [`fingerprint`].
    pub fingerprint: String,
}

/// Cloudflare lets a request ask for some more than this.
const MAX_FILES: usize = 40;

/// `None` when there is no such repository or no package in it. `files` are those of a skill.
pub async fn latest(
    outside: &Outside,
    address: &Address,
    files: &[String],
) -> Result<Option<Latest>, Refusal> {
    let repo = &address.repo;
    let Some(refs) = web(outside, Ask::new(format!("{GITHUB}{}", address.refs()))).await? else {
        return Ok(None);
    };
    let moment = moment(address, &refs)?;
    let folder = format!("https://raw.githubusercontent.com/{repo}/{}", moment.commit);
    let path = address.manifest();
    let Some(manifest) = web(outside, Ask::new(format!("{folder}/{path}"))).await? else {
        let skill = read_skill(outside, address, &folder, files).await?;
        return Ok(skill.map(|(package, fingerprint)| Latest { moment, package, fingerprint }));
    };
    let package = if address.is_file() {
        Package::of_file(&path, &manifest)
    } else {
        Package::read(&manifest)
    };
    let package = package.map_err(|error| Refusal::wrong(format!("{path} in {repo}: {error}")))?;
    let mut entry_hash = None;
    if !package.entry.is_empty() && !package.files.contains_key(&package.entry) {
        let entry = address.beside(&package.entry);
        let ask = Ask { only_hash: true, ..Ask::new(format!("{folder}/{entry}")) };
        entry_hash = web(outside, ask).await?;
        if entry_hash.is_none() {
            let problem = format!("{path} names `{entry}`, but this file is not in {repo}");
            return Err(Refusal::wrong(problem));
        }
    }
    let manifest_hash = hash(manifest.trim_start_matches('\u{feff}').as_bytes());
    let fingerprint = fingerprint(&manifest_hash, entry_hash.as_deref());
    // A list needs no news.
    let package = Package { news: String::new(), ..package.manifest() };
    Ok(Some(Latest { moment, package, fingerprint }))
}

/// The skill in a folder without a `salmos.json`, and its fingerprint. `place` is the web address of the repository at
/// its commit.
async fn read_skill(
    outside: &Outside,
    address: &Address,
    place: &str,
    files: &[String],
) -> Result<Option<(Package, String)>, Refusal> {
    if address.is_file() {
        return Ok(None);
    }
    let web_address = |path: &str| format!("{place}/{}", in_web_address(&address.beside(path)));
    let Some(text) = web(outside, Ask::new(web_address(SKILL_FILE))).await? else {
        return Ok(None);
    };
    if files.len() > MAX_FILES {
        let problem = format!("a skill in Agora can have {MAX_FILES} files at most");
        return Err(Refusal::wrong(problem));
    }
    let text = text.trim_start_matches('\u{feff}');
    let mut hashes = BTreeMap::from([(SKILL_FILE.to_string(), hash(text.as_bytes()))]);
    for path in files.iter().filter(|path| *path != SKILL_FILE) {
        let ask = Ask { only_hash: true, ..Ask::new(web_address(path)) };
        let found = if is_inside(path) { web(outside, ask).await? } else { None };
        let Some(found) = found else {
            let problem = format!("the file `{path}` of the skill is not in {}", address.repo);
            return Err(Refusal::wrong(problem));
        };
        hashes.insert(path.clone(), found);
    }
    let (fingerprint, version) = fingerprint_of_skill(&hashes, hash);
    let folder = address.path.rsplit('/').next().filter(|it| !it.is_empty());
    let folder = folder.or(address.repo.split('/').next_back()).unwrap_or_default();
    let only = [(SKILL_FILE.to_string(), PackedFile::Text(text.into()))].into();
    let package = Package::of_skill(folder, only);
    let mut package = package.map_err(|error| Refusal::wrong(error.reason()))?.manifest();
    if package.version.is_empty() {
        package.version = version;
    }
    // It is written for agents and can be long. A card has less room.
    if package.about.chars().count() > MAX_ABOUT {
        package.about = package.about.chars().take(MAX_ABOUT - 1).chain(['…']).collect();
    }
    Ok(Some((package, fingerprint)))
}

/// The SHA-256 in hex.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Only the owner of a repository gets here, so a commit needs no proof that it is theirs. SalmOS looks at that
/// again before anybody gets the app.
fn moment(address: &Address, refs: &str) -> Result<Moment, Refusal> {
    let Address { repo, version, .. } = address;
    if let Some(found) = address.find(refs) {
        return Ok(found);
    }
    if address.has_whole_commit() {
        return Ok(Moment { commit: version.to_lowercase(), is_fixed: true });
    }
    Err(Refusal::wrong(if version.is_empty() {
        format!("the repository {repo} is empty")
    } else {
        format!("{repo} has no branch or tag {version}")
    }))
}

pub async fn web(outside: &Outside, ask: Ask) -> Result<Option<String>, Refusal> {
    (outside.web)(ask).await.map_err(|error| {
        eprintln!("web: {error}");
        Refusal::new(StatusCode::BAD_GATEWAY, "GitHub doesn't answer now. Try it later")
    })
}
