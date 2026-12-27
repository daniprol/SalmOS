//! Reads what a public repository on GitHub says about itself.
//!
//! It asks the same two addresses as `git` and a browser do, and not the API of GitHub: that one answers only
//! 60 questions an hour, for everybody who shares an address with this server.

use axum::http::StatusCode;
use os_core::Package;
use os_core::online::GITHUB;
use os_core::package::{Address, Moment};

use crate::{Ask, Outside, Refusal};

/// The commit that the address leads to now, and what the package in it says. `None` when there is no such
/// repository or no package in it.
pub async fn latest(
    outside: &Outside,
    address: &Address,
) -> Result<Option<(Moment, Package)>, Refusal> {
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
    if !package.entry.is_empty() && !package.files.contains_key(&package.entry) {
        let entry = address.beside(&package.entry);
        if web(outside, Ask::new(format!("{folder}/{entry}"))).await?.is_none() {
            let problem = format!("{path} names `{entry}`, but this file is not in {repo}");
            return Err(Refusal::wrong(problem));
        }
    }
    // A list needs no news.
    Ok(Some((moment, Package { news: String::new(), ..package.manifest() })))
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
