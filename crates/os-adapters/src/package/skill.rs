//! A skill that somebody shares: a folder of a repository with all of its files, or an archive. See [`os_core::skill`].

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::thread;

use base64::{Engine, engine::general_purpose::STANDARD};
use os_core::checks::fingerprint;
use os_core::package::{Address, CHANGES, newest};
use os_core::skill::{MAX_BYTES, MAX_FILES, SKILL_FILE};
use os_core::{OsError, Package, PackedFile, tr, tr_with};
use serde::Deserialize;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::github::{Places, hash, packed};
use super::{ask, content};

/// How many files are read at the same time.
const AT_ONCE: usize = 8;
/// The mode of a link, which could lead anywhere.
const LINK: &str = "120000";
/// Without a version of its author, a skill has the beginning of its hash.
const SHORT_HASH: usize = 7;

/// What GitHub says about everything in a folder.
#[derive(Deserialize)]
struct Tree {
    tree: Vec<Entry>,
    truncated: bool,
}

#[derive(Deserialize)]
struct Entry {
    path: String,
    mode: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    size: u64,
}

/// Reads the folder of a skill as it was at a commit. Returns its [`fingerprint`] too.
pub(super) fn read(
    address: &Address,
    commit: &str,
    places: &Places,
) -> Result<(Package, String), OsError> {
    let paths = paths(address, commit, places)?;
    let read = |path: &String| {
        let whole = address.beside(path);
        let answer = ask(&format!("{}/{}/{commit}/{whole}", places.files, address.repo))?;
        Ok((path.clone(), content(answer, MAX_BYTES as u64)?))
    };
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for some in paths.chunks(AT_ONCE) {
        let read: Vec<Result<_, OsError>> = thread::scope(|scope| {
            let readers: Vec<_> = some.iter().map(|path| scope.spawn(|| read(path))).collect();
            let failed = |_| Err(OsError::Web(tr("a file could not be read").into()));
            readers.into_iter().map(|reader| reader.join().unwrap_or_else(failed)).collect()
        });
        files.extend(read.into_iter().collect::<Result<Vec<_>, _>>()?);
    }
    let fingerprint = fingerprint_of(&files);
    let folder = address.place().rsplit('/').next().unwrap_or_default().to_string();
    let news = files.get(CHANGES).map(|text| newest(&String::from_utf8_lossy(text)));
    let files = files.into_iter().map(|(path, bytes)| (path, packed(bytes))).collect();
    let mut package = Package::of_skill(&folder, files)?;
    package.news = news.unwrap_or_default();
    if package.version.is_empty() {
        package.version = hash(fingerprint.as_bytes())[..SHORT_HASH].into();
    }
    Ok((package, fingerprint))
}

/// Which files are in the folder. Only the API says that. What is hidden stays out.
fn paths(address: &Address, commit: &str, places: &Places) -> Result<Vec<String>, OsError> {
    let (api, Address { repo, path, .. }) = (&places.api, address);
    let folder = if path.is_empty() { String::new() } else { format!(":{path}") };
    let answer = ask(&format!("{api}/repos/{repo}/git/trees/{commit}{folder}?recursive=1"))?;
    if [403, 429].contains(&answer.status().as_u16()) {
        let problem = tr("GitHub answers only some questions each hour. Try it again later");
        return Err(OsError::Web(problem.into()));
    }
    let Tree { tree, truncated } = serde_json::from_slice(&content(answer, MAX_BYTES as u64)?)?;
    let is_hidden = |path: &str| path.split('/').any(|part| part.starts_with('.'));
    let files = tree.into_iter().filter(|it| it.kind == "blob" && it.mode != LINK);
    let files: Vec<Entry> = files.filter(|it| !is_hidden(&it.path)).collect();
    let bytes: u64 = files.iter().map(|it| it.size).sum();
    if truncated || files.len() > MAX_FILES || bytes > MAX_BYTES as u64 {
        return Err(too_large());
    }
    Ok(files.into_iter().map(|it| it.path).collect())
}

/// That of a skill: `SKILL.md`, and a list with the names and the hashes of all other files.
pub fn fingerprint_of(files: &BTreeMap<String, Vec<u8>>) -> String {
    let head = files.get(SKILL_FILE).map(|bytes| hash(bytes)).unwrap_or_default();
    let others = files.iter().filter(|(path, _)| *path != SKILL_FILE);
    let others: String = others.map(|(path, bytes)| format!("{} {path}\n", hash(bytes))).collect();
    fingerprint(&head, (!others.is_empty()).then(|| hash(others.as_bytes())).as_deref())
}

/// Reads a skill in an archive, which often has one folder with everything. `name` is the name of the file.
pub fn unpack(name: &str, bytes: &[u8]) -> Result<Package, OsError> {
    let broken = |_| OsError::Invalid(tr("that archive is broken").into());
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
    let (mut files, mut left) = (BTreeMap::new(), MAX_BYTES as u64);
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(broken)?;
        // The name is the word of a stranger, and an entry can say less about its size than is true.
        let Some(path) = file.enclosed_name().filter(|_| file.is_file()) else { continue };
        let path = path.to_string_lossy().replace('\\', "/");
        if path.split('/').any(|part| part.starts_with('.') || part == "__MACOSX") {
            continue;
        }
        let mut content = Vec::new();
        let read = file.take(left + 1).read_to_end(&mut content);
        read.map_err(|error| OsError::Invalid(error.to_string()))?;
        left = left.checked_sub(content.len() as u64).ok_or_else(too_large)?;
        files.insert(path, packed(content));
        if files.len() > MAX_FILES {
            return Err(too_large());
        }
    }
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let (folder, files) = without_folder(files);
    Package::of_skill(folder.as_deref().unwrap_or(stem), files)
}

/// Writes a skill to an archive with one folder, as other programs expect it. The same files always make the same one.
pub fn pack(package: &Package) -> Result<Vec<u8>, OsError> {
    let failed = |error: std::io::Error| OsError::File(error.to_string());
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, file) in &package.files {
        let bytes = match file {
            PackedFile::Text(text) => text.clone().into_bytes(),
            PackedFile::Bytes { base64 } => STANDARD.decode(base64).unwrap_or_default(),
        };
        let mode = if bytes.starts_with(b"#!") { 0o755 } else { 0o644 };
        let options = SimpleFileOptions::DEFAULT.unix_permissions(mode);
        let path = format!("{}/{path}", package.id);
        archive.start_file(path, options).map_err(|error| failed(error.into()))?;
        archive.write_all(&bytes).map_err(failed)?;
    }
    Ok(archive.finish().map_err(|error| failed(error.into()))?.into_inner())
}

/// The files beside the `SKILL.md` that is the highest up, and the name of their folder.
fn without_folder(
    files: BTreeMap<String, PackedFile>,
) -> (Option<String>, BTreeMap<String, PackedFile>) {
    let is_head = |path: &&String| path.rsplit('/').next() == Some(SKILL_FILE);
    let head = files.keys().filter(is_head).min_by_key(|path| path.matches('/').count());
    let folder = head.and_then(|path| path.strip_suffix(SKILL_FILE)).unwrap_or_default();
    let name = folder.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty());
    let (name, folder) = (name.map(String::from), folder.to_string());
    let inside = files
        .into_iter()
        .filter_map(|(path, file)| path.strip_prefix(&folder).map(|path| (path.to_string(), file)));
    (name, inside.collect())
}

fn too_large() -> OsError {
    OsError::Invalid(tr_with(
        "a skill can have {count} files and {size} MB at most",
        &[("count", &MAX_FILES), ("size", &(MAX_BYTES / 1024 / 1024))],
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::website::{page, website};
    use super::super::{PackageSource, github};
    use super::*;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const SKILL: &str = "---\nname: pdf\ndescription: Fills forms\n---\nDo it.";

    /// Reads `ana/skills/office/pdf` from a GitHub on this computer.
    fn read_with(files: &[(&str, &str)]) -> Result<(Package, PackageSource), OsError> {
        let refs = format!("001e# service=git-upload-pack\n0000{COMMIT} HEAD\0x\n");
        let head = "/ana/skills.git/info/refs?service=git-upload-pack";
        let entry =
            |path: &str| json!({ "path": path, "type": "blob", "mode": "100644", "size": 1 });
        let mut tree: Vec<_> = files.iter().map(|(path, _)| entry(path)).collect();
        tree.push(json!({ "path": "scripts", "type": "tree", "mode": "040000" }));
        tree.push(json!({ "path": "key", "type": "blob", "mode": LINK, "size": 1 }));
        tree.push(entry(".github/x"));
        let tree = json!({ "tree": tree, "truncated": false }).to_string();
        let list = format!("/repos/ana/skills/git/trees/{COMMIT}:office/pdf?recursive=1");
        let mut pages = vec![
            (head.into(), page("200 OK", refs.as_bytes())),
            (list, page("200 OK", tree.as_bytes())),
        ];
        for (path, text) in files {
            let path = format!("/ana/skills/{COMMIT}/office/pdf/{path}");
            pages.push((path, page("200 OK", text.as_bytes())));
        }
        let here = website(pages);
        let places = Places { git: here.clone(), files: here.clone(), api: here };
        github::read(&Address::read("ana/skills/office/pdf").unwrap(), &places)
    }

    fn fingerprint(source: &PackageSource) -> String {
        let PackageSource::Repo { fingerprint, .. } = source else { panic!() };
        fingerprint.clone()
    }

    #[test]
    fn a_folder_with_a_skill_needs_nothing_of_salmos() {
        let files = [("SKILL.md", SKILL), ("scripts/fill.py", "print(1)"), ("CHANGES.md", "New")];
        let (skill, source) = read_with(&files).unwrap();
        assert_eq!((&skill.id[..], &skill.news[..], skill.version.len()), ("pdf", "New", 7));
        assert_eq!(skill.text("scripts/fill.py"), Some("print(1)"));
        assert_eq!(skill.files.len(), 3, "no link, nothing hidden: {:?}", skill.files.keys());
        let other = [files[0], ("scripts/fill.py", "print(2)"), files[2]];
        let (changed, other) = read_with(&other).unwrap();
        assert_ne!(changed.version, skill.version);
        assert_ne!(fingerprint(&source), fingerprint(&other));
        assert!(os_core::checks::is_fingerprint(&fingerprint(&source)));
        let numbered = SKILL.replace("---\nDo", "metadata:\n  version: 1.2\n---\nDo");
        assert_eq!(read_with(&[("SKILL.md", &numbered)]).unwrap().0.version, "1.2");
    }

    #[test]
    fn a_folder_with_neither_is_no_package() {
        let error = read_with(&[("readme.md", "x")]).unwrap_err().to_string();
        assert!(error.contains("salmos.json") && error.contains("SKILL.md"), "{error}");
    }

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        for (path, text) in files {
            archive.start_file(*path, SimpleFileOptions::default()).unwrap();
            archive.write_all(text.as_bytes()).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn an_archive_is_a_skill_with_or_without_a_folder() {
        let plain = SKILL.replace("name: pdf\n", "");
        let files = [("a/pdf/SKILL.md", &plain[..]), ("a/pdf/b/x.md", "x"), ("__MACOSX/a", "")];
        let skill = unpack("got.zip", &archive(&files)).unwrap();
        assert_eq!(skill.id, "pdf");
        assert_eq!(skill.files.keys().collect::<Vec<_>>(), ["SKILL.md", "b/x.md"]);
        let skill = unpack("Forms.skill", &archive(&[("SKILL.md", &plain)])).unwrap();
        assert_eq!(skill.id, "forms");
        assert!(unpack("x.zip", b"PK").is_err());
        assert!(unpack("x.zip", &archive(&[("a.md", "x")])).is_err());
    }

    #[test]
    fn an_archive_reaches_no_other_folder_and_has_an_end() {
        let skill = archive(&[("SKILL.md", SKILL), ("../../evil", "x"), ("/evil", "x")]);
        let skill = unpack("x.zip", &skill).unwrap();
        assert!(skill.files.keys().all(|path| !path.contains("..") && !path.starts_with('/')));
        let large = "x".repeat(MAX_BYTES + 1);
        assert!(unpack("x.zip", &archive(&[("SKILL.md", SKILL), ("a", &large)])).is_err());
    }
}
