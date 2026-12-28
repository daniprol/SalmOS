//! Reads what a public repository on GitHub says about itself.
//!
//! It asks the same two addresses as `git` and a browser do, and not the API of GitHub: that one answers only
//! 60 questions an hour, for everybody who shares an address with this server.

use axum::http::StatusCode;
use os_core::Package;
use os_core::checks::fingerprint;
use os_core::online::GITHUB;
use os_core::package::{Address, Moment};
use sha2::{Digest, Sha256};

use crate::{Ask, Outside, Refusal};

/// What is at an address now.
pub struct Latest {
    pub moment: Moment,
    pub package: Package,
    /// Of the files at that moment, see [`fingerprint`].
    pub fingerprint: String,
}

/// `None` when there is no such repository or no package in it.
pub async fn latest(outside: &Outside, address: &Address) -> Result<Option<Latest>, Refusal> {
    let repo = &address.repo;
    let Some(refs) = web(outside, Ask::new(format!("{GITHUB}{}", address.refs()))).await? else {
        return Ok(None);
    };
    let moment = moment(address, &refs)?;
    let folder = format!("https://raw.githubusercontent.com/{repo}/{}", moment.commit);
    let path = address.manifest();
    let Some(manifest) = web(outside, Ask::new(format!("{folder}/{path}"))).await? else {
        return Ok(None);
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
