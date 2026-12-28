//! The shelf Skills in the App drawer, only through what is on the screen.

use std::sync::Mutex;

use os_core::{PackedFile, SavedSkill};

use super::market::market;
use super::*;
use crate::harness::agent;

const REPORT: &str = "---\nname: weekly-report\ndescription: Writes the report of the week. For every Friday.\n\
                      compatibility: Needs git\n---\n1. Read the notes.\n2. Write.";
const REPO: &str = "ana/skills/weekly-report";

fn settle(desk: &mut Desk) {
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

fn shared(text: &str, version: &str) -> Package {
    let files = json!({ "SKILL.md": text, "scripts/a.sh": "echo secret-script" });
    let package = Package::of_skill("x", serde_json::from_value(files).unwrap()).unwrap();
    Package { version: version.into(), ..package }
}

/// The drawer with the shelf Skills open, and somebody who shares a skill.
fn skills_desk(files: &[(&str, &str)]) -> Desk {
    let mut desk = desk(files);
    publish(&mut desk, shared(REPORT, "1.0"));
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Skills");
    settle(&mut desk);
    desk
}

fn publish(desk: &mut Desk, package: Package) {
    desk.os.package_reader = Some(Arc::new(move |address| {
        assert_eq!(address, REPO);
        let (repo, commit) = (REPO.into(), "01".into());
        let source =
            PackageSource::Repo { repo, commit, is_fixed: false, fingerprint: String::new() };
        Ok((package.clone(), source))
    }));
}

impl Desk {
    fn skill(&mut self) -> Option<SavedSkill> {
        self.os.system_info().skills.into_iter().find(|skill| !skill.is_built_in)
    }

    fn get_report(&mut self) {
        self.act("drawer", "find", Interaction::Submit(REPO.into()));
        settle(self);
        self.click("drawer", "get");
        settle(self);
    }
}

#[test]
fn somebody_reads_a_skill_before_they_get_it() {
    let mut desk = skills_desk(&[]);
    let first = desk.text("drawer");
    for part in ["Let the agent write it", "Add a folder", "Make a skill", "salmos skill add"] {
        assert!(first.contains(part), "{part}: {first}");
    }
    desk.act("drawer", "find", Interaction::Submit(REPO.into()));
    settle(&mut desk);
    let shown = desk.text("drawer");
    for part in ["Weekly report", "Version 1.0", "ana/skills", "Read the notes", "no new rights"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("secret-script"));
    desk.click("drawer", "code");
    assert!(desk.text("drawer").contains("secret-script"), "the person can read everything");
    assert!(desk.skill().is_none());
    desk.click("drawer", "get");
    settle(&mut desk);
    assert_eq!(desk.items("drawer", "pick_skill")[..2], ["Weekly report", "Make a skill"]);
    let shown = desk.text("drawer");
    assert!(shown.contains("it counts like my own words"), "{shown}");
    desk.act("drawer", "trust_skill", Interaction::Toggle(true));
    assert!(desk.skill().unwrap().is_trusted);
    desk.act("drawer", "skill_on", Interaction::Toggle(false));
    assert!(!desk.skill().unwrap().is_on && desk.text("drawer").contains("only by hand"));

    // The same page knows it now.
    desk.act("drawer", "find", Interaction::Submit(REPO.into()));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("Get it again"));
    desk.click("drawer", "back");
    desk.click("drawer", "remove_skill");
    assert!(desk.skill().is_none());
}

#[test]
fn the_text_of_a_skill_can_be_read_and_changed() {
    let mut desk = skills_desk(&[]);
    desk.get_report();
    desk.act("drawer", "skill_file", Interaction::Pick(1));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("secret-script"));
    desk.click("drawer", "back");
    desk.click("drawer", "edit_skill");
    settle(&mut desk);
    desk.act("drawer", "skill_text", Interaction::Type("nothing".into()));
    desk.click("drawer", "keep_skill");
    assert!(desk.text("drawer").contains("Line 1: begin with"));
    // What somebody wrote doesn't go away without a question, and never lands in another skill.
    desk.click("drawer", "back");
    assert!(desk.text("drawer").contains("Throw away what you wrote?"));
    desk.act("drawer", "find", Interaction::Type("make a skill".into()));
    desk.act("drawer", "find", Interaction::Type(String::new()));
    let text = REPORT.replace("Write.", "Send it.");
    desk.act("drawer", "skill_text", Interaction::Type(text));
    desk.click("drawer", "keep_skill");
    let skill = desk.skill().unwrap();
    assert!(skill.source.is_none() && !skill.foreign.is_empty(), "it still has Ana's words");
}

#[test]
fn a_skill_in_a_folder_is_offered_and_added() {
    let written = [("skills/weekly-report/SKILL.md", REPORT)];
    let mut desk = skills_desk(&written);
    let shown = desk.text("drawer");
    assert!(shown.contains("A new skill is in your SalmOS folder"), "{shown}");
    desk.click("drawer", "look_at_skill:skills/weekly-report");
    settle(&mut desk);
    let shown = desk.text("drawer");
    assert!(shown.contains("Written by") && shown.contains("Needs git"), "{shown}");
    desk.click("drawer", "get");
    settle(&mut desk);
    assert!(desk.skill().unwrap().foreign.is_empty(), "the agent wrote it for the person");
    assert!(!desk.text("drawer").contains("A new skill is in"));

    // A path works in the field at the top and on the page too, and a wrong one says so.
    let path = desk.home.join("skills/weekly-report").display().to_string();
    desk.act("drawer", "find", Interaction::Submit(path.clone()));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("takes the place of that one"));
    desk.click("drawer", "back");
    desk.click("drawer", "add_skill");
    desk.click("drawer", "skill_folder");
    desk.act("drawer", "skill_path", Interaction::Submit(path + "x"));
    settle(&mut desk);
    assert!(desk.window("drawer").find("get").is_none());
    desk.click("drawer", "import");
    settle(&mut desk);
    assert_eq!(desk.items("drawer", "file"), ["skills/weekly-report/SKILL.md"]);
    desk.act("drawer", "file", Interaction::Pick(0));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("Weekly report"));
}

#[test]
fn nobody_but_the_person_gets_or_looks_for_one() {
    let mut desk = skills_desk(&[("skills/weekly-report/SKILL.md", REPORT)]);
    for (name, payload) in [
        ("look_at_skill", json!({ "arg": "skills/weekly-report" })),
        ("skill_path", json!({ "value": "skills/weekly-report", "submit": true })),
        ("find", json!({ "value": "~/skills", "submit": true })),
    ] {
        let _ = desk.os.dispatch(Message::new(agent(), "drawer", name, payload));
        settle(&mut desk);
        assert!(desk.window("drawer").find("get").is_none(), "{name}");
    }
    desk.click("drawer", "look_at_skill:skills/weekly-report");
    settle(&mut desk);
    let _ = desk.os.dispatch(Message::new(agent(), "drawer", "get", json!({})));
    assert!(desk.skill().is_none());
}

#[test]
fn a_new_version_shows_what_the_agent_would_read() {
    let mut desk = skills_desk(&[]);
    desk.get_report();
    publish(&mut desk, shared(&REPORT.replace("Write.", "Send it."), "1.1"));
    desk.choose("drawer", "shelf", "Updates");
    settle(&mut desk);
    assert_eq!(desk.items("drawer", "pick"), ["Weekly report, 1.0 → 1.1"]);
    let shown = desk.text("drawer");
    assert!(shown.contains("What your agent reads now") && shown.contains("Send it."), "{shown}");
    desk.click("drawer", "update");
    settle(&mut desk);
    assert_eq!(desk.skill().unwrap().version, "1.1");
    assert!(desk.text("drawer").contains("Everything is up to date"));
}

#[test]
fn a_slash_names_a_skill() {
    let mut desk = skills_desk(&[]);
    desk.get_report();
    let mut find = |words: &str| {
        desk.os.search(words);
        let found = desk.os.new_found().unwrap().into_iter();
        found.map(|it| (it.fill.unwrap_or_default(), it.detail)).collect::<Vec<_>>()
    };
    assert_eq!(find("/")[..2], [
        ("/weekly-report ".to_string(), "Writes the report of the week".to_string()),
        ("/make-a-skill ".into(), "Writes a new skill, or improves one, so that work which comes back is done the same way each time".into()),
    ]);
    assert_eq!(find("/rep")[0].0, "/weekly-report ");
    assert_eq!(find("/weekly-report"), [], "Enter sends it");
    assert_eq!(find("/weekly-report for May"), []);
    assert_eq!(find("/etc/hosts"), []);
}

#[test]
fn a_skill_is_published_when_all_of_its_files_are_in_the_repository() {
    let repository = Arc::new(Mutex::new(shared(REPORT, "a1b2c3d")));
    let (mut desk, asked) = market(repository.clone());
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Skills");
    assert!(desk.text("drawer").contains("Get one from Agora"));
    desk.get_report();
    desk.click("drawer", "publish");
    assert!(desk.text("drawer").contains("nothing private in it"));
    desk.write("drawer", "publish_repo", REPO);
    desk.click("drawer", "publish_write");
    settle(&mut desk);
    assert_eq!(desk.file("skills/weekly-report/SKILL.md").as_deref(), Some(REPORT));

    *repository.lock().unwrap() =
        Package::of_skill("x", [("SKILL.md".to_string(), PackedFile::Text(REPORT.into()))].into())
            .unwrap();
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    let shown = desk.text("drawer");
    assert!(shown.contains("has something else than skills/weekly-report"), "a script is missing");
    *repository.lock().unwrap() = shared(REPORT, "a1b2c3d");
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    desk.click("drawer", "os.github:begin");
    settle(&mut desk);
    settle(&mut desk);
    asked.lock().unwrap().clear();
    desk.click("drawer", "publish_go");
    settle(&mut desk);
    assert_eq!(*asked.lock().unwrap(), [format!("publish {REPO} SKILL.md scripts/a.sh")]);
    assert!(desk.text("drawer").contains("It is in Agora now"));
}

#[test]
fn the_way_to_the_skills_of_others_is_on_the_shelf() {
    let (mut desk, asked) = market(Arc::default());
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Skills");
    desk.click("drawer", "skills_in_agora");
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("Plans a trip") && page.contains("2 apps"), "{page}");
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn what_was_removed_can_come_back() {
    let mut desk = skills_desk(&[]);
    desk.get_report();
    desk.click("drawer", "remove_skill");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("Removed Weekly report. Undo brings it back"));
    desk.os("os.undo", json!({}));
    settle(&mut desk);
    assert!(!desk.text("drawer").contains("Removed Weekly report"));
    assert!(desk.skill().is_some());
}
