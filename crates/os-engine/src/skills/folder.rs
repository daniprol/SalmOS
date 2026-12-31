//! Reads a skill from this computer: a folder with `SKILL.md`, that file alone, or all of it in one file. The command
//! line uses it too.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::STANDARD};
use os_core::package::ENDING;
use os_core::skill::{MAX_BYTES, MAX_FILES, SKILL_FILE, SkillHead};
use os_core::{NearbySkill, OsError, Package, PackageKind, PackedFile, tr, tr_with};

use crate::effects::beneath;

/// Reads a skill that somebody sent as an archive, from the name of the file and what is in it.
pub type Unpack = fn(&str, &[u8]) -> Result<Package, OsError>;

/// Folders in folders end here.
const MAX_DEPTH: usize = 8;
/// More skills of other programs than this are no offer.
const MAX_NEARBY: usize = 100;

/// Whether words mean a place outside of the workspace.
pub(crate) fn is_outside(words: &str) -> bool {
    words.starts_with(['~', '/', '\\']) || Path::new(words).is_absolute()
}

/// `~` is the home of the person.
pub(super) fn real_place(words: &str) -> Result<PathBuf, OsError> {
    let place = match words.strip_prefix('~') {
        Some(rest) => {
            env::home_dir().unwrap_or_default().join(rest.trim_start_matches(['/', '\\']))
        }
        None => PathBuf::from(words),
    };
    if place.exists() { Ok(place) } else { Err(no_skill(&place)) }
}

/// The other way around: a place as a person would write it, because that is shorter to read.
pub fn from_home(place: &Path) -> String {
    let inside = env::home_dir().and_then(|home| place.strip_prefix(home).ok().map(PathBuf::from));
    inside.map_or_else(
        || place.to_string_lossy().into_owned(),
        |inside| Path::new("~").join(inside).to_string_lossy().into_owned(),
    )
}

fn no_skill(place: &Path) -> OsError {
    let place = place.display();
    OsError::Invalid(tr_with(
        "there is no skill at {place}. A skill is a folder with the file SKILL.md",
        &[("place", &place)],
    ))
}

/// Reads whatever a person means with a path.
pub fn read_path(place: &Path, unpack: Option<Unpack>) -> Result<Package, OsError> {
    if place.is_dir() {
        return read_at(place, place, Path::new(""), unpack);
    }
    let real = place.canonicalize().map_err(|error| failed(place, &error))?;
    let (Some(root), Some(name)) = (real.parent(), real.file_name()) else {
        return Err(no_skill(place));
    };
    read_at(place, root, Path::new(name), unpack)
}

/// The same for `path` in the folder `root`, and nothing outside of that is read. `place` is how the person knows it.
pub(super) fn read_at(
    place: &Path,
    root: &Path,
    path: &Path,
    unpack: Option<Unpack>,
) -> Result<Package, OsError> {
    let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if root.join(path).is_dir() {
        return match read_folder_at(root, path)? {
            files if files.contains_key(SKILL_FILE) => Package::of_skill(&name, files),
            _ => Err(no_skill(place)),
        };
    }
    if name == SKILL_FILE
        && let Some(folder) = place.parent().filter(|it| !it.as_os_str().is_empty())
    {
        return read_at(folder, root, path.parent().unwrap_or(path), unpack);
    }
    let failed = |error| failed(place, &error);
    let mut file = beneath::open(root, path).map_err(failed)?;
    if file.metadata().map_err(failed)?.len() > MAX_BYTES as u64 {
        return Err(OsError::Invalid(tr("that file is too large for a skill").into()));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(failed)?;
    if bytes.starts_with(b"PK") {
        return unpack.ok_or_else(|| no_skill(place))?(&name, &bytes);
    }
    let text = String::from_utf8(bytes).map_err(|_| no_skill(place))?;
    let package = Package::of_file(&name, &text)?;
    if package.kind != PackageKind::Skill {
        return Err(no_skill(place));
    }
    if !name.ends_with(ENDING) {
        return Ok(package);
    }
    let version = package.version.clone();
    Ok(Package { version, ..Package::of_skill(&package.id, package.files)? })
}

/// All files in a folder. What is hidden stays out, such as `.git`, and so do links, which could lead anywhere.
pub fn read_folder(folder: &Path) -> Result<BTreeMap<String, PackedFile>, OsError> {
    read_folder_at(folder, Path::new(""))
}

fn read_folder_at(root: &Path, path: &Path) -> Result<BTreeMap<String, PackedFile>, OsError> {
    let (mut files, mut bytes) = (BTreeMap::new(), 0);
    add_folder((root, path), "", MAX_DEPTH, &mut files, &mut bytes)?;
    Ok(files)
}

fn add_folder(
    (root, folder): (&Path, &Path),
    prefix: &str,
    depth: usize,
    files: &mut BTreeMap<String, PackedFile>,
    bytes: &mut u64,
) -> Result<(), OsError> {
    let problem = |place: &Path, error| failed(&root.join(place), &error);
    let entries = beneath::entries(root, folder).map_err(|error| problem(folder, error))?;
    for (name, details) in entries {
        let place = folder.join(&name);
        let name = name.to_string_lossy().into_owned();
        if name.starts_with('.') || name == "node_modules" || name == "__pycache__" {
            continue;
        }
        let path = format!("{prefix}{name}");
        if details.is_dir() && depth > 0 {
            add_folder((root, &place), &format!("{path}/"), depth - 1, files, bytes)?;
        } else if details.is_file() {
            // Nobody waits for a folder that is no skill, such as the whole home.
            *bytes += details.len();
            if files.len() >= MAX_FILES || *bytes > MAX_BYTES as u64 {
                let most = MAX_BYTES / 1024 / 1024;
                return Err(OsError::Invalid(tr_with(
                    "a skill can have {count} files and {size} MB at most",
                    &[("count", &MAX_FILES), ("size", &most)],
                )));
            }
            let mut content = Vec::new();
            let read = beneath::open(root, &place).and_then(|mut it| it.read_to_end(&mut content));
            read.map_err(|error| problem(&place, error))?;
            files.insert(path, packed(content));
        }
    }
    Ok(())
}

fn packed(bytes: Vec<u8>) -> PackedFile {
    String::from_utf8(bytes)
        .map(PackedFile::Text)
        .unwrap_or_else(|error| PackedFile::Bytes { base64: STANDARD.encode(error.as_bytes()) })
}

/// The names of the skills in some folders. Reads no more than the first file of each, with `read`.
pub(super) fn nearby(places: &[&Path], read: impl Fn(&Path) -> Option<String>) -> Vec<NearbySkill> {
    let mut found: Vec<NearbySkill> = Vec::new();
    for place in places {
        for entry in fs::read_dir(place).into_iter().flatten().flatten().take(MAX_NEARBY) {
            let Some(text) = read(&entry.path().join(SKILL_FILE)) else { continue };
            let Ok((head, _)) = SkillHead::read(&text) else { continue };
            let folder = entry.file_name().to_string_lossy().into_owned();
            let name = if head.name.is_empty() { folder } else { head.name };
            // The same skill can be there for several programs.
            if !found.iter().any(|known| known.name == name) {
                let path = from_home(&entry.path());
                found.push(NearbySkill { path, name, about: head.about });
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

pub(super) fn failed(place: &Path, error: &io::Error) -> OsError {
    OsError::File(format!("{}: {error}", place.display()))
}
