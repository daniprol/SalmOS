//! `salmos skill`: the skills of the agent, for people who like the command line, and for scripts. See
//! [`os_engine::skills`]. SalmOS can be running meanwhile.
//!
//! A skill from somebody else is shown before it is added, and its words stay theirs: only in SalmOS itself can a
//! person say that they trust it. The words here are in English like the rest of the command line.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Subcommand};
use os_adapters::package::{pack, read as read_address, unpack};
use os_core::package::Address;
use os_core::skill::{SKILL_FILE, SkillHead, skill_id, title_of};
use os_core::{OsError, Package, PackageKind, PackageSource, PackedFile, SavedSkill};
use os_engine::skills::{SkillShelf, from_home, read_path, to_keep};
use os_engine::visible;

use crate::folders::Folders;

const NEW_SKILL: &str = include_str!("skills/new.md");
/// An agent reads all of the instructions each time. What is longer belongs into another file.
const MANY_LINES: usize = 500;

#[derive(Debug, Clone, PartialEq, Args)]
pub struct SkillOptions {
    #[command(subcommand)]
    job: SkillJob,

    /// The folder with the skills of your agent
    #[arg(long, global = true, value_name = "FOLDER", default_value_os_t = Folders::new().skills)]
    skills: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Subcommand)]
enum SkillJob {
    /// Show a skill, and add it after your yes. The same command updates it later
    Add {
        /// A folder with SKILL.md, a .zip or .skill file, a link, or an address on GitHub such as
        /// ana/skills/weekly-report
        from: String,

        /// Add it without a question, also in place of another one with the same name
        #[arg(long, short)]
        yes: bool,
    },

    /// List the skills of your agent
    List,

    /// Remove a skill
    Remove {
        /// Such as weekly-report
        name: String,
    },

    /// Make a folder with a new skill, for you to write
    New {
        /// Its last part becomes the name of the skill, such as weekly-report
        folder: PathBuf,
    },

    /// Look if a skill is ready for others
    Check {
        /// The folder with SKILL.md, or an address
        #[arg(default_value = ".")]
        from: String,
    },

    /// Write a skill to one file here, such as weekly-report.zip
    Pack {
        /// The folder with SKILL.md, or an address
        #[arg(default_value = ".")]
        from: String,
    },
}

pub fn run(options: &SkillOptions) -> Result<ExitCode, OsError> {
    let mut shelf = SkillShelf::open(options.skills.clone());
    match &options.job {
        SkillJob::Add { from, yes } => {
            let mut answers = io::stdin().lock();
            return add(&mut shelf, read(from)?, *yes, &mut answers, &mut io::stdout());
        }
        SkillJob::List => shelf.skills().for_each(|skill| println!("{}", in_a_line(skill))),
        SkillJob::Remove { name } => {
            let id = skill_id(name);
            if shelf.own(&id).is_none() {
                let problem = match shelf.find(&id) {
                    Some(_) => format!("{id} belongs to SalmOS. You can switch it off in SalmOS"),
                    None => format!("you have no skill {name}. `salmos skill list` lists them"),
                };
                return Err(OsError::Invalid(problem));
            }
            shelf.put(&id, None)?;
            println!("Removed {}.", title_of(&id));
        }
        SkillJob::New { folder } => {
            create(folder)?;
            println!("Made {}. Write it, and then: salmos skill add {0}", folder.display());
        }
        SkillJob::Check { from } => {
            let (package, _) = read(from)?;
            let problems = problems(&package, &folder_name(from))?;
            println!("{}", about(&package)?);
            problems.iter().for_each(|problem| println!("  {problem}"));
            if !problems.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
            println!("Ready for others.");
        }
        SkillJob::Pack { from } => {
            let (package, _) = read(from)?;
            let file = PathBuf::from(format!("{}.zip", package.id));
            fs::write(&file, pack(&package)?).map_err(|error| problem(&file, &error))?;
            println!("Wrote {}", file.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Reads a skill. A folder or a file here comes before an address with the same letters.
fn read(from: &str) -> Result<(Package, PackageSource), OsError> {
    let place = Path::new(from);
    if !place.exists() && (from.contains("://") || Address::read(from).is_some()) {
        let (package, source) = read_address(from)?;
        if package.kind != PackageKind::Skill {
            let text = format!("{} is no skill. Open SalmOS to get it", visible(&package.name));
            return Err(OsError::Invalid(text));
        }
        return Ok((package, source));
    }
    let place = place.canonicalize().map_err(|error| problem(place, &error))?;
    let path = from_home(&place);
    Ok((read_path(&place, Some(unpack))?, PackageSource::File { path }))
}

/// Shows a skill, asks, and puts it on the shelf.
fn add(
    shelf: &mut SkillShelf,
    (package, source): (Package, PackageSource),
    is_sure: bool,
    answers: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<ExitCode, OsError> {
    let marks = vec![source.mark()];
    let (package, kept) = to_keep(package, source, marks)?;
    print(output, &format!("{}\n", about(&package)?))?;
    if let Some(old) = shelf.own(&package.id) {
        let from = old.source.as_ref().map_or("yours".into(), |it| visible(&it.to_string()));
        let old = format!("It takes the place of the one that you have: {from} {}", old.version);
        print(output, &format!("{}\n", old.trim_end()))?;
    }
    if !is_sure && !agrees(&package, answers, output)? {
        print(output, "Nothing was added.\n")?;
        return Ok(ExitCode::FAILURE);
    }
    shelf.put(&package.id, Some(&kept))?;
    let (title, id) = (&package.name, &package.id);
    let words = format!(
        "Added {title}. Your agent uses it when it fits, or write /{id}. It still asks you before it changes \
         something with it. You can end that in SalmOS: App drawer, Skills.\n"
    );
    print(output, &words)?;
    Ok(ExitCode::SUCCESS)
}

/// Asks until there is an answer. The person can read everything first.
fn agrees(
    package: &Package,
    answers: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<bool, OsError> {
    loop {
        print(output, "Add it? [y/N, r to read all of it] ")?;
        let mut answer = String::new();
        answers.read_line(&mut answer).map_err(|error| OsError::Screen(error.to_string()))?;
        match answer.trim().to_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "r" => print(output, &whole_text(package))?,
            _ => return Ok(false),
        }
    }
}

fn print(output: &mut impl Write, text: &str) -> Result<(), OsError> {
    let done = write!(output, "{text}").and_then(|()| output.flush());
    done.map_err(|error| OsError::Screen(error.to_string()))
}

/// `Weekly report: writes the report of the week. 1 text, 1 script (totals.py)`.
fn about(package: &Package) -> Result<String, OsError> {
    let head = SkillHead::read(package.code().unwrap_or_default())?.0;
    let files = package.skill_files();
    let (scripts, texts): (Vec<_>, Vec<_>) = files.iter().partition(|file| file.is_script);
    let number = |count: usize, one: &str| match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    };
    let mut words = format!("{}: {}", package.name, visible(&head.about));
    if !words.ends_with('.') {
        words.push('.');
    }
    words += &format!(" {}", number(texts.len(), "file"));
    if !scripts.is_empty() {
        let names: Vec<String> = scripts.iter().map(|file| visible(&file.path)).collect();
        words += &format!(", {} ({})", number(scripts.len(), "script"), names.join(", "));
    }
    if !head.needs.is_empty() {
        words += &format!("\nIt needs: {}", visible(&head.needs));
    }
    Ok(words)
}

/// Everything that an agent could read in it.
fn whole_text(package: &Package) -> String {
    let texts = package.files.iter().map(|(path, file)| {
        let text = match file {
            PackedFile::Text(text) => {
                text.lines().map(|line| visible(line) + "\n").collect::<String>()
            }
            PackedFile::Bytes { .. } => "(not a text)\n".into(),
        };
        format!("\n--- {}\n{text}", visible(path))
    });
    texts.collect::<String>() + "\n"
}

fn in_a_line(skill: &SavedSkill) -> String {
    let from = match &skill.source {
        Some(source) => visible(&source.to_string()),
        None if skill.is_built_in => "SalmOS".into(),
        None => "yours".into(),
    };
    let about = skill.problem.as_deref().map_or_else(
        || visible(&skill.head.about),
        |problem| format!("can't be used: {}", visible(problem)),
    );
    format!("{:<23} {from:<31} {about}", skill.id)
}

/// What somebody else would stumble over.
fn problems(package: &Package, folder: &str) -> Result<Vec<String>, OsError> {
    let code = package.code().unwrap_or_default();
    let (head, text) = SkillHead::read(code)?;
    let mut problems = head.mistakes(folder);
    // SalmOS understands it, but it is no YAML.
    let about = code.lines().find_map(|line| line.strip_prefix("description:")).unwrap_or_default();
    if about.contains(": ") && !about.trim_start().starts_with(['"', '\'']) {
        problems.push(
            "the description has a colon, so other programs can't read it. Put it in quotes".into(),
        );
    }
    let lines = text.lines().count();
    if lines == 0 {
        problems.push(format!("{SKILL_FILE} has no instructions below its description"));
    }
    if lines > MANY_LINES {
        problems.push(format!(
            "{SKILL_FILE} has {lines} lines, and an agent reads all of them. Move what it rarely needs to another file"
        ));
    }
    // `[the table](references/table.md)`
    let links = text.split("](").skip(1).filter_map(|rest| rest.split([')', '#', ' ']).next());
    let missing = links.filter(|link| {
        let is_here = !link.is_empty() && !link.contains(':') && !link.starts_with('/');
        is_here && !package.files.contains_key(link.trim_start_matches("./"))
    });
    problems.extend(missing.map(|link| format!("the text links to {link}, which isn't there")));
    Ok(problems)
}

/// A skill that works, with hints for whoever writes the rest.
fn create(folder: &Path) -> Result<(), OsError> {
    let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if name.is_empty() || skill_id(&name) != name {
        let text = format!("`{name}` is no name for a skill. Use a-z, 0-9 and single hyphens");
        return Err(OsError::Invalid(text));
    }
    let file = folder.join(SKILL_FILE);
    if file.exists() {
        return Err(OsError::Invalid(format!("there is a {} already", file.display())));
    }
    fs::create_dir_all(folder)
        .and_then(|()| fs::write(&file, NEW_SKILL.replace("NAME", &name)))
        .map_err(|error| problem(&file, &error))
}

/// `.` is the folder where the person is.
fn folder_name(from: &str) -> String {
    let place = Path::new(from).canonicalize().unwrap_or_else(|_| from.into());
    let place = if place.is_file() { place.with_extension("") } else { place };
    let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
    name.split('@').next().unwrap_or_default().into()
}

fn problem(path: &Path, error: &io::Error) -> OsError {
    OsError::File(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(shelf: &mut SkillShelf, folder: &Path, words: &str) -> String {
        let mut output = Vec::new();
        let skill = read(folder.to_str().unwrap()).unwrap();
        let _ = add(shelf, skill, false, &mut words.as_bytes(), &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn a_new_skill_can_be_checked_added_and_packed() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("weekly-report");
        create(&folder).unwrap();
        assert!(create(&folder).is_err(), "it is there already");
        assert!(create(&place.path().join("Weekly Report")).is_err());
        let (package, _) = read(folder.to_str().unwrap()).unwrap();
        assert_eq!(problems(&package, "weekly-report").unwrap(), Vec::<String>::new());

        fs::create_dir(folder.join("scripts")).unwrap();
        fs::write(folder.join("scripts/totals.py"), "print(1)\u{1b}[2J").unwrap();
        let mut shelf = SkillShelf::open(place.path().join("skills"));
        let output = answer(&mut shelf, &folder, "\n");
        assert!(output.contains("1 file, 1 script (scripts/totals.py)"), "{output}");
        assert!(output.ends_with("Nothing was added.\n") && shelf.own("weekly-report").is_none());
        let output = answer(&mut shelf, &folder, "r\ny\n");
        assert!(output.contains("print(1)") && !output.contains('\u{1b}'), "{output}");
        let skill = shelf.own("weekly-report").unwrap();
        assert!(!skill.foreign.is_empty(), "nobody said who wrote it");
        assert!(in_a_line(skill).starts_with("weekly-report  "));
        assert!(answer(&mut shelf, &folder, "y\n").contains("takes the place of"));

        let file = place.path().join("weekly-report.zip");
        fs::write(&file, pack(&package).unwrap()).unwrap();
        assert_eq!(read(file.to_str().unwrap()).unwrap().0.files, package.files);
    }

    #[test]
    fn a_check_finds_what_others_would_stumble_over() {
        let text = "---\nname: Report\ndescription: Two parts: x\n---\nSee [the table](a/table.md) and [it](https://a.b).";
        let files = [(SKILL_FILE.to_string(), PackedFile::Text(text.into()))].into();
        let package = Package::of_skill("x", files).unwrap();
        let problems = problems(&package, "report").unwrap().join("\n");
        assert!(problems.contains("a/table.md") && !problems.contains("https"), "{problems}");
        assert!(problems.contains("`name`") && problems.contains("has a colon"), "{problems}");
    }
}
