//! `salmos app`, for people who write apps: starts a package, checks it, and puts it in one file. The words
//! are for developers, so they are in English like the rest of the command line.
//!
//! A package is in a folder here, or at an address on GitHub such as `ana/apps/trips@v1`. That one is read as
//! everybody gets it.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use os_adapters::package::packed;
use os_adapters::ui::fit_check;
use os_core::package::{Address, CHANGES, ENDING, MANIFEST};
use os_core::{May, OsError, Package, PackageKind, Version};
use os_engine::checks::{
    Files, MAIN, Report, SAMPLES, TESTS, check_app, check_program, program_in,
};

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
        /// The folder with salmos.json, a folder with several apps, or an address such as ana/apps/trips
        #[arg(default_value = ".")]
        package: PathBuf,
    },

    /// Write the package to one file here, such as coffee-list.salmos
    Pack {
        /// The folder with salmos.json, or an address such as ana/apps/trips@v1
        #[arg(default_value = ".")]
        package: PathBuf,
    },
}

pub fn run(job: &AppJob) -> Result<ExitCode, OsError> {
    match job {
        AppJob::New { folder } => {
            create(folder)?;
            println!("Made {}. Next: salmos app check {0}", folder.display());
        }
        AppJob::Check { package } => {
            let folders = packages_in(package)?;
            let mut is_right = true;
            for folder in &folders {
                if folders.len() > 1 {
                    println!("{}", folder.display());
                }
                match check(folder) {
                    Ok((package, report)) => {
                        print!("{}", in_words(&package, &report, folder.join(TESTS).exists()));
                        is_right &= report.problems.is_empty();
                    }
                    // The others are still worth a look.
                    Err(error) if folders.len() > 1 => {
                        println!("{error}");
                        is_right = false;
                    }
                    Err(error) => return Err(error),
                }
            }
            if !is_right {
                return Ok(ExitCode::FAILURE);
            }
        }
        AppJob::Pack { package } => {
            let package = read(package)?;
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
        needs: Version::own().to_string(),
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

/// The folder itself when it is a package. Otherwise those in it that are one, so that a repository with many
/// apps is checked with one command.
fn packages_in(folder: &Path) -> Result<Vec<PathBuf>, OsError> {
    if folder.join(MANIFEST).exists() || !folder.is_dir() {
        return Ok(vec![folder.into()]);
    }
    let entries = fs::read_dir(folder).map_err(|error| problem(folder, &error))?;
    let inside = entries.filter_map(|entry| Some(entry.ok()?.path()));
    let mut found: Vec<PathBuf> = inside.filter(|it| it.join(MANIFEST).exists()).collect();
    found.sort();
    Ok(if found.is_empty() { vec![folder.into()] } else { found })
}

/// The package in a folder, as people get it from its repository: only with the files that they need. A folder
/// comes before an address with the same letters.
fn read(folder: &Path) -> Result<Package, OsError> {
    if !folder.exists()
        && let Some(address) = folder.to_str().and_then(Address::read)
    {
        return os_adapters::package::read(&address.to_string()).map(|(package, _)| package);
    }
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
    if package.kind != PackageKind::App {
        let text = format!("only apps can be checked, and {} is none", package.name);
        return Err(OsError::Invalid(text));
    }
    package.fits()?;
    let tests = text(&folder.join(TESTS))?.unwrap_or_else(|| NO_TESTS.into());
    let mut files = Files::from([(TESTS.to_string(), tests)]);
    add_samples(folder, SAMPLES.trim_end_matches('/'), &mut files)?;
    let place = tempfile::tempdir().map_err(|error| OsError::File(error.to_string()))?;
    let (room, fits) = (place.path().join("room"), fit_check());
    let mut report = match (program_in(&package), package.code()) {
        (Some(program), _) => check_program(&package.id, &program?, &files, &room, Some(&fits)),
        (None, code) => {
            files.insert(MAIN.into(), code.unwrap_or_default().into());
            check_app(&package.id, &files, &room, Some(&fits))
        }
    };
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
    let needs = match package.needs.as_str() {
        "" => format!("any SalmOS, because {MANIFEST} has no `needs`"),
        needs => format!("SalmOS {needs} or newer"),
    };
    let mut text = format!("{} {}\n", package.name, package.version);
    for (name, value) in [
        ("may", list(&can, "nothing outside of its window")),
        ("folders", list(folders, no_folders)),
        ("websites", list(sites, "none")),
        ("needs", needs),
        ("tests", tests),
    ] {
        text += &format!("  {name:<10}{value}\n");
    }
    if report.problems.is_empty() {
        let ready = "Ready to publish.\n";
        let plain = format!("Without a {MANIFEST} it has no version, so it can't be published.\n");
        return text + if package.has_manifest() { ready } else { &plain };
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
    fn a_folder_can_have_many_packages() {
        let place = tempfile::tempdir().unwrap();
        let names = || {
            let found = packages_in(place.path()).unwrap().into_iter();
            found.map(|it| it.strip_prefix(place.path()).unwrap().into()).collect::<Vec<PathBuf>>()
        };
        assert_eq!(names(), [PathBuf::new()], "the folder that has none");
        for name in ["water", "trips"] {
            create(&place.path().join(name)).unwrap();
        }
        fs::create_dir(place.path().join("docs")).unwrap();
        assert_eq!(names(), [PathBuf::from("trips"), "water".into()]);
        // One at the top is alone.
        fs::copy(place.path().join("trips/salmos.json"), place.path().join(MANIFEST)).unwrap();
        assert_eq!(names(), [PathBuf::new()]);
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
        let problems = check(&folder).unwrap().1.problems.join("\n");
        assert!(problems.contains("the program of this app"), "{problems}");
    }
}
