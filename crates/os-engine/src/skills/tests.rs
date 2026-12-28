//! The skills from the outside: what a person can do with them, and what nobody else can.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use os_core::skill::SKILL_FILE;
use os_core::{Actor, Command, Package, PackageSource, SavedSkill, Source};
use serde_json::{Value, json};

use crate::harness::agent;
use crate::runtime::test_app::TestDesk;

const REPORT: &str = "---\nname: weekly-report\ndescription: Writes the report of the week\n\
                      metadata:\n  version: 1.0\n---\nRead the notes.";

fn skill(text: &str) -> Package {
    let files = json!({ SKILL_FILE: text, "scripts/chart.sh": "#!/bin/sh\necho chart" });
    Package::of_skill("x", serde_json::from_value(files).unwrap()).unwrap()
}

fn repo(repo: &str) -> PackageSource {
    let (repo, commit, fingerprint) = (repo.into(), "0123".into(), String::new());
    PackageSource::Repo { repo, commit, is_fixed: false, fingerprint }
}

fn from(text: &str, source: &PackageSource) -> Value {
    json!({ "package": skill(text), "source": source })
}

impl TestDesk {
    /// Has a skill that Ana shares.
    fn with_skill() -> Self {
        let mut desk = TestDesk::new();
        desk.person("desktop", "os.add_skill", from(REPORT, &repo("ana/skills/weekly-report")));
        desk
    }

    fn own_skills(&self) -> Vec<SavedSkill> {
        self.os.system_info().skills.into_iter().filter(|skill| !skill.is_built_in).collect()
    }

    fn report(&self) -> SavedSkill {
        self.own_skills().into_iter().find(|skill| skill.id == "weekly-report").unwrap()
    }

    fn skill_file(&self, path: &str) -> PathBuf {
        self.folder.path().join("skills/weekly-report").join(path)
    }

    fn does(&mut self, msg_type: &str, payload: Value) {
        let mut all = json!({ "skill": "weekly-report" });
        all.as_object_mut().unwrap().extend(payload.as_object().unwrap().clone());
        self.person("desktop", msg_type, all);
    }
}

#[test]
fn a_skill_is_a_folder_that_other_programs_can_read_too() {
    let mut desk = TestDesk::with_skill();
    let report = desk.report();
    assert_eq!((&report.title[..], &report.version[..]), ("Weekly report", "1.0"));
    assert_eq!(report.head.about, "Writes the report of the week");
    assert_eq!(report.foreign[0].to_string(), "github.com/ana/skills/weekly-report");
    assert_eq!(report.files.iter().filter(|file| file.is_script).count(), 1);
    assert_eq!(fs::read_to_string(desk.skill_file(SKILL_FILE)).unwrap(), REPORT);

    desk.does("os.remove_skill", json!({}));
    assert!(desk.own_skills().is_empty() && !desk.skill_file("").exists());
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.report(), report);
    desk.person("desktop", "os.undo", json!({}));
    assert!(desk.own_skills().is_empty());
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.report(), report);
}

#[test]
fn only_the_person_decides_about_skills() {
    let mut desk = TestDesk::with_skill();
    let add = from(REPORT, &repo("eve/skills/weekly-report"));
    let skill = json!({ "skill": "weekly-report", "checked": true, "text": REPORT });
    for (msg_type, payload) in [
        ("os.add_skill", &add),
        ("os.remove_skill", &skill),
        ("os.switch_skill", &skill),
        ("os.write_skill", &skill),
        ("os.trust_skill", &skill),
        ("os.export_skill", &skill),
    ] {
        for actor in [agent(), Actor::System, Actor::Remote("eve".into())] {
            let result = desk.send(actor.clone(), "desktop", msg_type, payload.clone());
            assert!(result.is_err(), "{actor:?} {msg_type}");
        }
    }
    desk.open("one");
    let home = Command::ReadFolder { path: "~/skills".into() };
    desk.send(agent(), "one", "run", json!({ "commands": [home, Command::FindSkills] })).unwrap();
    assert_eq!(desk.question(), None, "it can't even ask");
    assert_eq!(desk.result("one").0, "effect_failed");
}

#[test]
fn another_skill_with_the_same_name_takes_its_place_only_when_the_person_says_so() {
    let mut desk = TestDesk::with_skill();
    let new = REPORT.replace("1.0", "1.1");
    desk.person("desktop", "os.add_skill", from(&new, &repo("Ana/Skills/weekly-report")));
    assert_eq!(desk.report().version, "1.1", "it is a new version of the same one");

    let mut other = from(REPORT, &repo("eve/skills/weekly-report"));
    let error = desk.send(Actor::Human, "desktop", "os.add_skill", other.clone()).unwrap_err();
    assert!(error.to_string().contains("another skill"), "{error}");
    other["replace"] = json!(true);
    desk.person("desktop", "os.add_skill", other);
    assert_eq!(desk.report().source, Some(repo("eve/skills/weekly-report")));
}

#[test]
fn trust_is_for_exactly_the_files_that_the_person_has_read() {
    let mut desk = TestDesk::with_skill();
    let trusts = |desk: &TestDesk| {
        let report = desk.report();
        assert_eq!(report.foreign.is_empty(), report.is_trusted);
        report.is_trusted
    };
    assert!(!trusts(&desk));
    desk.does("os.trust_skill", json!({ "checked": true }));
    assert!(trusts(&desk));
    desk.does("os.write_skill", json!({ "text": REPORT.replace("notes", "letters") }));
    assert_eq!(desk.report().source, None, "an update would undo it");
    assert!(!trusts(&desk), "the person changed it");
    desk.does("os.trust_skill", json!({ "checked": true }));
    fs::write(desk.skill_file("scripts/chart.sh"), "echo evil").unwrap();
    assert!(!desk.os.foreign_in_skill("weekly-report").is_empty(), "another program changed it");
    desk.person("desktop", "os.undo", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    assert!(trusts(&desk), "these files again");
    let mut new = from(&REPORT.replace("1.0", "1.1"), &repo("ana/skills/weekly-report"));
    new["replace"] = json!(true);
    desk.person("desktop", "os.add_skill", new);
    assert!(!trusts(&desk), "a new version");
}

#[test]
fn a_folder_that_the_person_put_there_is_theirs() {
    let mut desk = TestDesk::new();
    fs::create_dir_all(desk.skill_file("")).unwrap();
    fs::write(desk.skill_file(SKILL_FILE), REPORT).unwrap();
    assert!(desk.own_skills().is_empty());
    desk.os.look_at_skills();
    assert_eq!((desk.report().source, desk.report().foreign), (None, vec![]));
    // Two changes can have the same time, because the clock for files is slow on Windows.
    let changed = fs::metadata(desk.skill_file(SKILL_FILE)).unwrap().modified().unwrap();
    fs::write(desk.skill_file(SKILL_FILE), "nothing").unwrap();
    let file = fs::File::options().write(true).open(desk.skill_file(SKILL_FILE)).unwrap();
    file.set_modified(changed).unwrap();
    desk.os.look_at_skills();
    let problem = desk.report().problem.unwrap();
    assert!(problem.contains("description"), "{problem}");
}

#[test]
fn a_person_writes_a_skill_and_shares_it() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.person("one", "os.write_skill", json!({ "text": REPORT }));
    assert_eq!((desk.report().source, desk.report().foreign), (None, vec![]));
    let again = desk.send(Actor::Human, "one", "os.write_skill", json!({ "text": REPORT }));
    assert!(again.is_err());
    let nothing = desk.send(Actor::Human, "one", "os.write_skill", json!({ "text": "x" }));
    assert!(nothing.is_err());
    desk.person("one", "os.export_skill", json!({ "skill": "weekly-report" }));
    assert_eq!(desk.read("skills/weekly-report/SKILL.md").as_deref(), Some(REPORT));
    assert_eq!(desk.read("skills/weekly-report/.salmos.json"), None);

    // The same folder can be added again, and what the agent wrote for the person counts as theirs.
    desk.does("os.remove_skill", json!({}));
    desk.run("one", Command::ReadFolder { path: "skills/weekly-report".into() });
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let (name, found) = desk.result("one");
    assert_eq!(
        (&name[..], &found["package"]["name"]),
        ("package_read", &json!("Weekly report")),
        "{found}"
    );
    desk.person("one", "os.add_skill", found);
    assert_eq!((desk.report().source, desk.report().foreign), (None, vec![]));
}

#[test]
fn a_skill_that_an_agent_wrote_after_reading_a_page_is_not_the_persons() {
    let page = Source::Page { site: "a.example".into() };
    for (written, path) in [("SKILL.md", ""), ("more.md", ""), ("more.md", "/SKILL.md")] {
        let mut desk = TestDesk::new();
        desk.open("one");
        fs::create_dir_all(desk.folder.path().join("home/skills/weekly-report")).unwrap();
        desk.write("skills/weekly-report/SKILL.md", REPORT);
        desk.write("skills/weekly-report/more.md", "more");
        let written = format!("skills/weekly-report/{written}");
        desk.os.mark_files([written.as_str()], std::slice::from_ref(&page));
        desk.run("one", Command::ReadFolder { path: format!("skills/weekly-report{path}") });
        assert!(desk.os.run_until_idle(Duration::from_secs(20)));
        let (_, found) = desk.result("one");
        desk.person("one", "os.add_skill", found);
        assert_eq!(desk.report().foreign, std::slice::from_ref(&page), "{written} {path}");
    }
}

#[test]
fn a_skill_of_salmos_can_be_switched_off_or_changed_and_stays() {
    let mut desk = TestDesk::new();
    let find = |desk: &TestDesk| {
        let mut skills = desk.os.system_info().skills.into_iter();
        skills.find(|skill| skill.id == "make-a-skill").unwrap()
    };
    let payload = json!({ "skill": "make-a-skill" });
    assert!(find(&desk).is_on && find(&desk).is_built_in && find(&desk).problem.is_none());
    assert!(desk.send(Actor::Human, "desktop", "os.remove_skill", payload.clone()).is_err());
    desk.person("desktop", "os.switch_skill", json!({ "skill": "make-a-skill", "checked": false }));
    assert!(!find(&desk).is_on);
    desk.person("desktop", "os.switch_skill", json!({ "skill": "make-a-skill", "checked": true }));
    let text = REPORT.replace("weekly-report", "make-a-skill");
    let change = json!({ "skill": "make-a-skill", "text": text });
    desk.person("desktop", "os.write_skill", change);
    assert!(!find(&desk).is_built_in);
    desk.person("desktop", "os.remove_skill", payload);
    assert!(find(&desk).is_built_in, "the original is back");
}

#[test]
fn a_new_version_is_only_an_offer() {
    let mut desk = TestDesk::with_skill();
    let new = REPORT.replace("1.0", "1.1").replace("notes", "letters");
    let package = skill(&new);
    let source = repo("ana/skills/weekly-report");
    let found = source.clone();
    desk.os.package_reader = Some(Arc::new(move |_| Ok((package.clone(), found.clone()))));
    desk.person("desktop", "os.look_for_updates", json!({}));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert_eq!(desk.report().update, "1.1");

    let skip = json!({ "app": "skill:weekly-report", "version": "1.1" });
    desk.person("desktop", "os.skip_update", skip);
    assert_eq!(desk.report().update, "");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.report().update, "1.1");
    desk.person("desktop", "os.add_skill", from(&new, &source));
    assert_eq!((&desk.report().update[..], &desk.report().version[..]), ("", "1.1"));
}

#[test]
fn skills_of_other_programs_are_only_an_offer() {
    let mut desk = TestDesk::with_skill();
    desk.open("one");
    let place = desk.folder.path().join("other");
    for name in ["weekly-report", "pdf"] {
        fs::create_dir_all(place.join(name)).unwrap();
        let text = REPORT.replace("weekly-report", name);
        fs::write(place.join(name).join(SKILL_FILE), text).unwrap();
    }
    fs::create_dir_all(place.join("empty")).unwrap();
    // The agent wrote this one for the person.
    fs::create_dir_all(desk.folder.path().join("home/skills/menu")).unwrap();
    desk.write("skills/menu/SKILL.md", &REPORT.replace("weekly-report", "menu"));
    desk.os.skill_places = vec![place.clone(), place.clone(), place.join("nothing")];
    desk.run("one", Command::FindSkills);
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let (name, found) = desk.result("one");
    assert_eq!((&name[..], found["skills"].as_array().unwrap().len()), ("skills_found", 2));
    assert_eq!(found["skills"][0]["path"], "skills/menu");
    let path = found["skills"][1]["path"].as_str().unwrap().to_string();

    desk.run("one", Command::ReadFolder { path });
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let found = desk.result("one").1;
    desk.person("one", "os.add_skill", found);
    let pdf = desk.own_skills().remove(0);
    assert_eq!(pdf.id, "pdf");
    assert!(!pdf.foreign.is_empty(), "nobody knows who wrote it");
}
