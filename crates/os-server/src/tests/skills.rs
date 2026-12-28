//! Skills in Agora. A repository has no manifest for one, only its `SKILL.md`.

use os_core::checks::fingerprint_of_skill;
use os_core::online::Publish;
use os_core::package::in_web_address;

use super::*;

const REPORT: &str =
    "---\nname: weekly-report\ndescription: Writes the report of the week\n---\n1. Read my notes.";

impl World {
    /// Puts files into `ana/skills/weekly-report`.
    fn push_skill(&self, files: &[(&str, &str)]) {
        let commit = "a".repeat(40);
        let mut pages = self.pages.lock().unwrap();
        pages.insert(
            "https://github.com/ana/skills.git/info/refs?service=git-upload-pack".into(),
            format!("003f{commit} HEAD\0ofs-delta\n"),
        );
        let folder = format!("https://raw.githubusercontent.com/ana/skills/{commit}/weekly-report");
        pages.retain(|place, _| !place.starts_with(&folder));
        for (path, text) in files {
            pages.insert(format!("{folder}/{}", in_web_address(path)), (*text).into());
        }
    }

    fn publish_skill(&self, files: &[&str]) -> (StatusCode, Value) {
        let ana = Person::new(b'a');
        self.sign_in(&ana, b'a'.into(), "ana");
        let files = files.iter().map(|path| (*path).to_string()).collect();
        let order = Publish { repo: "ana/skills/weekly-report".into(), files, at_ms: NOW };
        self.ask("POST", "/api/apps", ana.sign(order))
    }

    fn count(&self, search: &str) -> usize {
        self.ask("GET", &format!("/api/apps?{search}"), Value::Null).1.as_array().unwrap().len()
    }
}

#[test]
fn a_skill_is_listed_for_those_who_know_what_it_is() {
    let world = World::new();
    world.push_skill(&[("SKILL.md", REPORT), ("my template.md", "# Week")]);
    let (status, listing) = world.publish_skill(&["SKILL.md", "my template.md"]);
    assert_eq!(status, 200, "{listing}");
    let package = &listing["package"];
    assert_eq!((&package["name"], &package["kind"]), (&json!("Weekly report"), &json!("skill")));
    assert_eq!(package.get("files"), None);
    // What SalmOS works out from the same files.
    let hashes = [("SKILL.md", REPORT), ("my template.md", "# Week")];
    let hashes = hashes.map(|(path, text)| (path.to_string(), hash(text.as_bytes())));
    let (fingerprint, version) = fingerprint_of_skill(&hashes.into(), hash);
    assert_eq!(
        (&listing["fingerprint"], &package["version"]),
        (&json!(fingerprint), &json!(version))
    );

    assert_eq!(world.count("folders=true&skills=true"), 1);
    assert_eq!(world.count("folders=true&skills=true&kind=skill&words=week"), 1);
    assert_eq!(world.count("folders=true"), 0, "SalmOS 0.5.0 doesn't know skills");
    let (status, page) = world.page("/agora/ana/skills/weekly-report");
    assert_eq!(status, 200);
    assert!(page.contains("Gives your agent no rights") && page.contains("Skills"), "{page}");
    assert!(world.page("/agora?kind=skill").1.contains("Weekly report"));

    world.push_skill(&[]);
    assert_eq!(world.publish_skill(&[]).0, 404);
    assert_eq!(world.count("folders=true&skills=true"), 0, "its author took it away");
}

#[test]
fn a_skill_that_is_not_right_stays_outside() {
    let world = World::new();
    world.push_skill(&[("SKILL.md", REPORT), ("a.md", "a")]);
    for (files, words) in [
        (vec!["SKILL.md", "b.md"], "`b.md`"),
        (vec!["../../other/a.md"], "`../../other/a.md`"),
        (vec!["a.md"; 41], "40 files"),
    ] {
        let (status, answer) = world.publish_skill(&files);
        assert!(status == 400 && answer["problem"].as_str().unwrap().contains(words), "{answer}");
    }
    world.push_skill(&[("SKILL.md", "---\nname: x\n---\nNothing")]);
    assert!(world.publish_skill(&[]).1["problem"].as_str().unwrap().contains("description"));
}
