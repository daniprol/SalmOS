//! Repositories on a GitHub of this computer.

use serde_json::json;

use super::super::website::{page, website};
use super::*;

const HEAD: &str = "/ana/trips.git/info/refs?service=git-upload-pack";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const TRIPS: &str = r#"{ "id": "trips", "name": "Trips", "version": "1.2", "may": ["fs_read"] }"#;

fn refs() -> String {
    format!("001e# service=git-upload-pack\n00000153{COMMIT} HEAD\0multi_ack\n003f{COMMIT} x\n")
}

/// Reads `ana/trips` from a GitHub on this computer that has only these files.
fn read_with(files: &[(&str, &[u8])]) -> Result<(Package, PackageSource), OsError> {
    let mut pages = vec![(HEAD.to_string(), page("200 OK", refs().as_bytes()))];
    for (path, content) in files {
        pages.push((format!("/ana/trips/{COMMIT}/{path}"), page("200 OK", content)));
    }
    let here = website(pages);
    read_from("ana/trips", &here)
}

fn read_from(address: &str, here: &str) -> Result<(Package, PackageSource), OsError> {
    let places = Places { git: here.into(), files: here.into(), api: here.into() };
    read(&Address::read(address).unwrap(), &places)
}

#[test]
fn a_repository_is_a_package_with_its_newest_commit() {
    let changes = "# Trips\n\n## 1.2\n\n- Sorts by date\n\n## 1.1\n\n- Old\n";
    let files: [(&str, &[u8]); 3] = [
        ("salmos.json", TRIPS.as_bytes()),
        ("app.lua", b"app = {}"),
        ("CHANGES.md", changes.as_bytes()),
    ];
    let (package, source) = read_with(&files).unwrap();
    assert_eq!(package.code(), Some("app = {}"));
    assert_eq!((package.version.as_str(), package.news.as_str()), ("1.2", "- Sorts by date"));
    let fingerprint = fingerprint(&hash(TRIPS.as_bytes()), Some(&hash(b"app = {}")));
    let expected = PackageSource::Repo {
        repo: "ana/trips".into(),
        commit: COMMIT.into(),
        is_fixed: false,
        fingerprint,
    };
    assert_eq!(source, expected);
    // What is new is not needed, and says nothing about which files these are.
    let (package, same) = read_with(&files[..2]).unwrap();
    assert_eq!((package.news.as_str(), same), ("", expected));
    let other = [files[0], ("app.lua", &b"app = { }"[..])];
    assert_ne!(read_with(&other).unwrap().1, source);
}

#[test]
fn a_program_that_is_no_text_is_kept_as_it_is() {
    let wasm = TRIPS.replace("\"may\"", "\"entry\": \"app.wasm\", \"may\"");
    let files: [(&str, &[u8]); 2] = [("salmos.json", wasm.as_bytes()), ("app.wasm", b"\0asm\xff")];
    let package = read_with(&files).unwrap().0;
    let expected = PackedFile::Bytes { base64: "AGFzbf8=".into() };
    assert_eq!((package.code(), &package.files["app.wasm"]), (None, &expected));
}

#[test]
fn a_problem_says_what_is_missing() {
    let problem = |files: &[(&str, &[u8])]| read_with(files).unwrap_err().to_string();
    assert!(problem(&[]).contains("has no file salmos.json"));
    assert!(problem(&[("salmos.json", TRIPS.as_bytes())]).contains("app.lua is missing"));
    let here = website(vec![(HEAD.into(), page("401 Unauthorized", b""))]);
    let error = read_from("ana/trips", &here).unwrap_err();
    assert!(error.to_string().contains("no public repository ana/trips"), "{error}");
    let here = website(vec![(HEAD.into(), page("200 OK", b"<html>"))]);
    let error = read_from("ana/trips", &here).unwrap_err();
    assert!(error.to_string().contains("says nothing"), "{error}");
}

const BETA: &str = "00000000000000000000000000000000000000be";
const TAGGED: &str = "00000000000000000000000000000000000000a9";
/// It is in the history of the main branch.
const OLD: &str = "01d0000000000000000000000000000000000000";
/// Somebody else's, in a copy of the repository.
const EVIL: &str = "ee11000000000000000000000000000000000000";

/// `ana/apps` with the apps Trips and Water, in every version that somebody can ask for.
fn many_apps() -> String {
    let refs = format!(
        "{}003f{BETA} refs/heads/try/beta\n003f{EVIL} refs/pull/1/head\n003f{TAGGED} refs/tags/trips-1.2\n",
        refs()
    );
    let mut pages = vec![(HEAD.replace("trips", "apps"), page("200 OK", refs.as_bytes()))];
    for commit in [COMMIT, BETA, TAGGED, OLD, EVIL] {
        for name in ["Trips", "Water"] {
            let id = name.to_lowercase();
            let manifest = json!({ "id": id, "name": name, "version": &commit[38..] });
            let file = |path: &str| format!("/ana/apps/{commit}/{path}");
            let whole = json!({
                "id": id, "name": name, "version": "1", "entry": "code.lua",
                "files": { "code.lua": "app = {}" },
            });
            pages.extend([
                (
                    file(&format!("{id}/salmos.json")),
                    page("200 OK", manifest.to_string().as_bytes()),
                ),
                (file(&format!("{id}/app.lua")), page("200 OK", name.as_bytes())),
                (file(&format!("{id}.salmos")), page("200 OK", whole.to_string().as_bytes())),
                (file(&format!("{id}.lua")), page("200 OK", name.as_bytes())),
            ]);
        }
    }
    for (version, status) in [(&OLD[..8], "behind"), (OLD, "behind"), (EVIL, "diverged")] {
        let commit = if version == EVIL { COMMIT } else { OLD };
        let answer = json!({ "status": status, "merge_base_commit": { "sha": commit } });
        let path = format!("/repos/ana/apps/compare/{COMMIT}...{version}?per_page=1");
        pages.push((path, page("200 OK", answer.to_string().as_bytes())));
    }
    website(pages)
}

#[test]
fn every_folder_is_a_package_of_its_own() {
    let here = many_apps();
    for (address, code) in [
        ("ana/apps/trips", "Trips"),
        ("ana/apps/water", "Water"),
        ("ana/apps/water.salmos", "app = {}"),
        ("ana/apps/water.lua", "Water"),
    ] {
        let (package, source) = read_from(address, &here).unwrap();
        assert_eq!((package.code(), source.address()), (Some(code), Some(address)));
    }
    let error = read_from("ana/apps/tea", &here).unwrap_err().to_string();
    assert!(error.contains("ana/apps has no file tea/salmos.json and no tea/SKILL.md"), "{error}");
    assert!(read_from("ana/apps", &here).is_err());
}

#[test]
fn a_branch_goes_on_and_a_tag_or_a_commit_stays() {
    let here = many_apps();
    for (version, commit, is_fixed) in [
        ("try/beta", BETA, false),
        ("trips-1.2", TAGGED, true),
        (TAGGED, TAGGED, true),
        (OLD, OLD, true),
        (&OLD[..8], OLD, true),
    ] {
        let (package, source) = read_from(&format!("ana/apps/trips@{version}"), &here).unwrap();
        let PackageSource::Repo { fingerprint, .. } = source.clone() else { panic!() };
        assert_eq!(package.version, commit[38..], "{version}");
        // The beginning of a commit could be another one some day.
        let version = if OLD.starts_with(version) { OLD } else { version };
        let repo = format!("ana/apps/trips@{version}");
        assert_eq!(source.address().is_none(), is_fixed);
        let commit = commit.into();
        assert_eq!(source, PackageSource::Repo { repo, commit, is_fixed, fingerprint });
    }
}

#[test]
fn a_commit_of_somebody_else_is_no_version() {
    let here = many_apps();
    for version in [EVIL, "ee11000", "nothing", "pull/1/head"] {
        let error = read_from(&format!("ana/apps/trips@{version}"), &here).unwrap_err();
        assert!(error.to_string().contains("no branch or tag"), "{version}: {error}");
    }
}
