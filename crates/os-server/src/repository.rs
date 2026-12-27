//! Reads what a public repository on GitHub says about itself.
//!
//! It asks the same two addresses as `git` and a browser do, and not the API of GitHub: that one answers only
//! 60 questions an hour, for everybody who shares an address with this server.

use axum::http::StatusCode;
use os_core::Package;
use os_core::package::MANIFEST;

use crate::{Ask, Outside, Refusal};

/// The newest commit and the manifest in it. `None` when there is no such repository or no manifest in it.
pub async fn latest(outside: &Outside, repo: &str) -> Result<Option<(String, Package)>, Refusal> {
    let refs = format!("https://github.com/{repo}.git/info/refs?service=git-upload-pack");
    let Some(refs) = web(outside, Ask::new(refs)).await? else { return Ok(None) };
    let Some(commit) = head(&refs) else {
        return Err(Refusal::wrong(format!("the repository {repo} is empty")));
    };
    let folder = format!("https://raw.githubusercontent.com/{repo}/{commit}");
    let Some(manifest) = web(outside, Ask::new(format!("{folder}/{MANIFEST}"))).await? else {
        return Ok(None);
    };
    let package = Package::read(&manifest)
        .map_err(|error| Refusal::wrong(format!("salmos.json in {repo}: {error}")))?;
    let is_beside = |it: &&String| !it.is_empty() && !package.files.contains_key(*it);
    if let Some(entry) = Some(&package.entry).filter(is_beside)
        && web(outside, Ask::new(format!("{folder}/{entry}"))).await?.is_none()
    {
        let problem = format!("salmos.json names `{entry}`, but this file is not in {repo}");
        return Err(Refusal::wrong(problem));
    }
    // A list needs no news.
    Ok(Some((commit.into(), Package { news: String::new(), ..package.manifest() })))
}

/// The commit of the main branch, from the list that `git` gets. It is in the first line that begins with a
/// commit: `015547bd1f0… HEAD`, where the first four letters are the length of the line.
fn head(refs: &str) -> Option<&str> {
    let before = refs.split_once(" HEAD\0")?.0;
    let commit = before.get(before.len().checked_sub(40)?..)?;
    commit.bytes().all(|it| it.is_ascii_hexdigit()).then_some(commit)
}

pub async fn web(outside: &Outside, ask: Ask) -> Result<Option<String>, Refusal> {
    (outside.web)(ask).await.map_err(|error| {
        eprintln!("web: {error}");
        Refusal::new(StatusCode::BAD_GATEWAY, "GitHub doesn't answer now. Try it later")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_commit_comes_from_the_list_of_git() {
        let commit = "47bd1f0a47bd1f0a47bd1f0a47bd1f0a47bd1f0a";
        let refs =
            format!("001e# service=git-upload-pack\n00000155{commit} HEAD\0multi_ack thin-pack\n");
        assert_eq!(head(&refs), Some(commit));
        for wrong in ["", "001e# service=git-upload-pack\n0000", "é HEAD\0", "short HEAD\0"] {
            assert_eq!(head(wrong), None, "{wrong}");
        }
    }
}
