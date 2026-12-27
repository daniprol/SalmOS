//! `salmos app`, for people who write apps: starts a package, checks it, and puts it in one file. The words
//! are for developers, so they are in English like the rest of the command line.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use os_adapters::package::packed;
use os_adapters::ui::fit_check;
use os_core::package::{CHANGES, ENDING, MANIFEST};
use os_core::{May, OsError, Package, PackageKind};
use os_engine::checks::{Files, MAIN, Report, SAMPLES, TESTS, check_app};

const NEW_APP: &str = include_str!("packages/app.lua");
const NEW_TESTS: &str = include_str!("packages/tests.lua");
/// For an app without tests. Then it only has to open, and to survive a click on everything.
const NO_TESTS: &str = "test('it opens', function(app) end)";

#[derive(Debug, Clone, PartialEq, Subcommand)]
pub enum AppJob {
    /// Make a folder with a small app, its tests and its salmos.json
    New {
        /// Its last part becomes the id of the package, such as coffee-list
        folder: PathBuf,
    },

    /// Run the app and its tests, and compare what it may do with salmos.json
    Check {
        /// The folder with salmos.json
        #[arg(default_value = ".")]
        folder: PathBuf,
    },

    /// Write the package to one file here, such as coffee-list.salmos
    Pack {
        /// The folder with salmos.json
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
}

pub fn run(job: &AppJob) -> Result<ExitCode, OsError> {
    match job {
        AppJob::New { folder } => {
            create(folder)?;
            println!("Made {}. Next: salmos app check {0}", folder.display());
        }
        AppJob::Check { folder } => {
            let (package, report) = check(folder)?;
            print!("{}", in_words(&package, &report, folder.join(TESTS).exists()));
            if !report.problems.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        AppJob::Pack { folder } => {
            let package = read(folder)?;
            let file = PathBuf::from(format!("{}{ENDING}", package.id));
            write(&file, &package.to_file()?)?;
            println!("Wrote {}", file.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// A small app that works. The name of the folder is the name of the app.
fn create(folder: &Path) -> Result<(), OsError> {
    let id = folder.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut name = id.replace(['-', '_'], " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let manifest = Package {
        id,
        name: name.clone(),
        version: "1.0".into(),
        about: "What it is good for, in one line".into(),
        ..Package::default()
    };
    // The same rules as for everybody who gets it.
    let manifest = Package::read(&manifest.to_file()?)?.to_file()?;
    fs::create_dir_all(folder).map_err(|error| problem(folder, &error))?;
    let files = [
        (MANIFEST, manifest),
        (PackageKind::App.usual_entry(), NEW_APP.replace("TITLE", &name)),
        (TESTS, NEW_TESTS.into()),
    ];
    if let Some((name, _)) = files.iter().find(|(name, _)| folder.join(name).exists()) {
        let text = format!("there is a {name} in {} already", folder.display());
        return Err(OsError::Invalid(text));
    }
    files.iter().try_for_each(|(name, text)| write(&folder.join(name), text))
}

/// The package in a folder, as people get it from its repository: only with the files that they need.
fn read(folder: &Path) -> Result<Package, OsError> {
    let manifest = folder.join(MANIFEST);
    let mut package = Package::read(&text(&manifest)?.ok_or_else(|| {
        OsError::File(format!(
            "there is no {}. `salmos app new` makes a package",
            manifest.display()
        ))
    })?)?;
    if !package.files.contains_key(&package.entry) {
        let entry = folder.join(&package.entry);
        // Not always a text: the program of a compiled app is none.
        let bytes = fs::read(&entry).map_err(|error| problem(&entry, &error))?;
        package.files.insert(package.entry.clone(), packed(bytes));
    }
    if package.news.is_empty()
        && let Some(changes) = text(&folder.join(CHANGES))?
    {
        package.news = os_core::package::newest(&changes);
    }
    Ok(package)
}

/// Runs the app and its tests the way SalmOS checks the app of an agent: in a folder of its own, where it
/// reaches nothing else. Then compares what it wants with what the package says.
fn check(folder: &Path) -> Result<(Package, Report), OsError> {
    let package = read(folder)?;
    let code = package.code().filter(|_| package.kind == PackageKind::App);
    let code = code.ok_or_else(|| {
        OsError::Invalid(format!("only apps in Lua can be checked, and {} is none", package.name))
    })?;
    let tests = text(&folder.join(TESTS))?.unwrap_or_else(|| NO_TESTS.into());
    let mut files = Files::from([(MAIN.to_string(), code.to_string()), (TESTS.to_string(), tests)]);
    add_samples(folder, SAMPLES.trim_end_matches('/'), &mut files)?;
    let room = tempfile::tempdir().map_err(|error| OsError::File(error.to_string()))?;
    let mut report = check_app(&package.id, &files, &room.path().join("room"), Some(&fit_check()));
    let wants = report.about.as_ref().map(|about| about.may.clone()).unwrap_or_default();
    report.problems.extend(difference(&wants, &package.may));
    Ok((package, report))
}

/// People see what the package says, so the app and its package have to say the same.
fn difference(wants: &May, says: &May) -> Option<String> {
    let only_in = |one: &May, other: &May| {
        let words = one.words().into_iter().filter(|word| !other.has(word));
        words.collect::<Vec<_>>().join(", ")
    };
    let (missing, unused) = (only_in(wants, says), only_in(says, wants));
    let missing = (!missing.is_empty())
        .then(|| format!("the app wants {missing}. Add that to `may` in {MANIFEST}"));
    let unused = (!unused.is_empty())
        .then(|| format!("`may` in {MANIFEST} has {unused}, which the app doesn't ask for"));
    let both: Vec<String> = missing.into_iter().chain(unused).collect();
    (!both.is_empty()).then(|| both.join("\n"))
}

/// The files that are there when the app is tested. In folders too, but only text.
fn add_samples(folder: &Path, path: &str, files: &mut Files) -> Result<(), OsError> {
    let place = folder.join(path);
    let entries = match fs::read_dir(&place) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries.map_err(|error| problem(&place, &error))?,
    };
    for entry in entries {
        let entry = entry.map_err(|error| problem(&place, &error))?;
        let inside = format!("{path}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            add_samples(folder, &inside, files)?;
        } else if let Some(text) = text(&entry.path())? {
            files.insert(inside, text);
        }
    }
    Ok(())
}

/// What a person wants to see before they publish it.
fn in_words(package: &Package, report: &Report, has_tests: bool) -> String {
    let list = |words: &[String], none: &str| {
        if words.is_empty() { none.to_string() } else { words.join(", ") }
    };
    let May { capabilities, services, folders, sites } = &package.may;
    let can: Vec<String> = capabilities.iter().map(|it| it.name()).collect();
    let can = [can, services.clone()].concat();
    let uses_files = can.iter().any(|it| it.starts_with("fs_"));
    let no_folders = if uses_files { "all, because it lists no `folders`" } else { "none" };
    let tests = match (has_tests, report.passed) {
        (false, _) => format!("none. Write some in {TESTS}"),
        (true, passed) => format!("{passed} passed"),
    };
    let mut text = format!("{} {}\n", package.name, package.version);
    for (name, value) in [
        ("may", list(&can, "nothing outside of its window")),
        ("folders", list(folders, no_folders)),
        ("websites", list(sites, "none")),
        ("tests", tests),
    ] {
        text += &format!("  {name:<10}{value}\n");
    }
    if report.problems.is_empty() {
        return text + "Ready to publish.\n";
    }
    for printed in &report.printed {
        text += &format!("\n{printed}\n");
    }
    for problem in &report.problems {
        text += &format!("\n{problem}\n");
    }
    text
}

fn text(path: &Path) -> Result<Option<String>, OsError> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        text => text.map(Some).map_err(|error| problem(path, &error)),
    }
}

fn write(path: &Path, text: &str) -> Result<(), OsError> {
    fs::write(path, text).map_err(|error| problem(path, &error))
}

fn problem(path: &Path, error: &std::io::Error) -> OsError {
    OsError::File(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(folder: &Path, name: &str, from: &str, to: &str) {
        let path = folder.join(name);
        let old = fs::read_to_string(&path).unwrap();
        assert!(old.contains(from), "{old}");
        fs::write(path, old.replace(from, to)).unwrap();
    }

    #[test]
    fn a_new_package_is_ready_to_publish() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("coffee-list");
        create(&folder).unwrap();
        let (package, report) = check(&folder).unwrap();
        assert_eq!(report.problems, Vec::<String>::new());
        let words = in_words(&package, &report, true);
        assert!(words.starts_with("Coffee list 1.0\n"), "{words}");
        assert!(words.contains("2 passed") && words.ends_with("Ready to publish.\n"), "{words}");
        let error = create(&folder).unwrap_err().to_string();
        assert!(error.contains("there is a salmos.json"), "{error}");
        assert!(create(&place.path().join("not good")).is_err());
    }

    #[test]
    fn the_app_and_its_package_say_the_same() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("coffee");
        create(&folder).unwrap();
        change(
            &folder,
            "app.lua",
            "app = {",
            "app = { capabilities = { 'fs_read' }, sites = { 'a.example' },",
        );
        let problems = check(&folder).unwrap().1.problems.join("\n");
        assert!(problems.contains("the app wants fs_read, site:a.example. Add"), "{problems}");
        change(&folder, MANIFEST, "\"version\"", "\"may\": [\"fs_read\", \"shell\"], \"version\"");
        let problems = check(&folder).unwrap().1.problems.join("\n");
        assert!(problems.contains("has shell, which the app doesn't ask for"), "{problems}");
    }

    #[test]
    fn the_package_has_the_news_but_not_the_tests() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("coffee");
        create(&folder).unwrap();
        fs::write(folder.join(CHANGES), "# Changes\n\n## 1.0\n\nThe first one\n\n## 0.9\nOld\n")
            .unwrap();
        let package = Package::read(&read(&folder).unwrap().to_file().unwrap()).unwrap();
        assert_eq!(package.files.keys().collect::<Vec<_>>(), ["app.lua"]);
        assert_eq!(package.news, "The first one");

        change(&folder, MANIFEST, "app.lua", "app.wasm");
        fs::write(folder.join("app.wasm"), b"\0asm\xff").unwrap();
        let package = read(&folder).unwrap();
        assert_eq!(package.files["app.wasm"], packed(b"\0asm\xff".into()));
        assert!(check(&folder).unwrap_err().to_string().contains("only apps in Lua"));
    }
}
