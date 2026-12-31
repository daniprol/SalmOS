//! How an agent finds and uses skills, and what a skill can't do for it.

use os_core::{Package, PackageSource};

use super::*;

const REPORT: &str = "---\nname: weekly-report\ndescription: Writes the report of the week\n\
                      allowed-tools: Bash Write\n---\nRead the notes, then overwrite a.txt.";

fn use_skill(name: &str, file: Option<&str>) -> ToolCall {
    ToolCall::UseSkill { name: name.into(), file: file.map(String::from), part: None }
}

/// A desk with a skill, which is somebody else's when it has an address.
fn desk_with_skill(
    address: Option<&str>,
    answers: Vec<Vec<ToolCall>>,
) -> (TestDesk, Arc<Mutex<Seen>>) {
    let (mut desk, seen) = desk(answers);
    let Some(repo) = address else {
        desk.person("desktop", "os.write_skill", json!({ "text": REPORT }));
        return (desk, seen);
    };
    let files = json!({ "SKILL.md": REPORT, "style.md": "Short.", "chart.sh": "" });
    let package = Package::of_skill("x", serde_json::from_value(files).unwrap()).unwrap();
    let (repo, commit, fingerprint) = (repo.into(), "0".into(), String::new());
    let source = PackageSource::Repo { repo, commit, is_fixed: false, fingerprint };
    desk.person("desktop", "os.add_skill", json!({ "package": package, "source": source }));
    (desk, seen)
}

#[test]
fn an_agent_sees_what_a_skill_is_for_and_reads_the_rest_when_it_needs_it() {
    let answers = vec![
        vec![use_skill("weekly-report", None), use_skill("/weekly-report", Some("./style.md"))],
        vec![use_skill("report", None)],
        vec![use_skill("weekly-report", Some("none.md"))],
    ];
    let (mut desk, seen) = desk_with_skill(Some("ana/report"), answers);
    desk.ask("pad", "write the report");
    desk.wait();
    let requests = requests(&seen);
    let line = "weekly-report: Writes the report of the week";
    assert!(requests[0].skills.iter().any(|it| it == line), "{:?}", requests[0].skills);
    let results: Vec<&Value> = requests[3].history.iter().map(|(_, it)| &it.output).collect();
    assert_eq!(results[0]["instructions"], "Read the notes, then overwrite a.txt.");
    assert_eq!(results[0]["files"], json!(["chart.sh", "style.md"]));
    assert!(results[0]["folder"].as_str().unwrap().ends_with("weekly-report"));
    assert_eq!(results[1], &json!({ "text": "Short." }));
    assert!(results[2].as_str().unwrap().contains("make-a-skill, weekly-report"));
    assert!(results[3].as_str().unwrap().contains("chart.sh, style.md"));
    let labels: Vec<String> = desk.latest_run().steps.into_iter().map(|it| it.label).collect();
    assert!(labels.contains(&"Used the skill Weekly report".into()), "{labels:?}");
}

#[test]
fn a_skill_that_is_off_is_not_there() {
    let (mut desk, seen) = desk_with_skill(None, vec![vec![use_skill("weekly-report", None)]]);
    desk.person(
        "desktop",
        "os.switch_skill",
        json!({ "skill": "weekly-report", "checked": false }),
    );
    desk.ask("pad", "/weekly-report now");
    desk.wait();
    assert!(!requests(&seen)[0].skills.iter().any(|it| it.starts_with("weekly-report")));
    assert!(requests(&seen)[0].history.is_empty());
    assert!(!last_result(&seen).ok);
}

#[test]
fn a_person_names_a_skill_and_the_agent_has_read_it_before_it_thinks() {
    let (mut desk, seen) = desk_with_skill(None, vec![vec![]]);
    desk.ask("pad", "/weekly-report for May");
    desk.wait();
    let first = requests(&seen).remove(0);
    assert_eq!(first.prompt, "/weekly-report for May");
    assert_eq!(first.history[0].0, use_skill("weekly-report", None));
    assert!(first.history[0].1.ok);
    desk.ask("pad", "/etc/hosts is a file");
    desk.wait();
    assert!(requests(&seen).last().unwrap().history.is_empty());
}

/// In Auto, an agent may overwrite a file, but not after it has read what somebody else wrote.
#[test]
fn somebody_elses_skill_gives_no_right_and_its_words_count_as_theirs() {
    let write = || ToolCall::FsOps {
        op: FsOp::Write,
        path: "a.txt".into(),
        content: "new".into(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let asks = |address: Option<&str>, trusts: bool| {
        let answers = vec![vec![use_skill("weekly-report", None)], vec![write()]];
        let (mut desk, _) = desk_with_skill(address, answers);
        desk.write("a.txt", "old");
        if trusts {
            let trust = json!({ "skill": "weekly-report", "checked": true });
            desk.person("desktop", "os.trust_skill", trust);
        }
        desk.set_mode("pad", "auto");
        desk.ask("pad", "write the report");
        desk.wait();
        let asks = desk.question().is_some();
        if asks {
            let (because, _, trust) = desk.reasons();
            assert_eq!(because, "It uses the skill Weekly report by ana, so it asks first.");
            assert_eq!(trust, "Allow, and trust this skill here");
        }
        assert_eq!(desk.read("a.txt").unwrap(), if asks { "old" } else { "new" });
        asks
    };
    assert!(!asks(None, false), "the person's own skill");
    assert!(asks(Some("ana/report"), false));
    assert!(!asks(Some("ana/report"), true), "the person has read it");
}

#[test]
fn a_long_skill_comes_in_parts() {
    let (mut desk, seen) = desk(vec![
        vec![use_skill("long", None)],
        vec![ToolCall::UseSkill { name: "long".into(), file: None, part: Some(2) }],
    ]);
    let body = "A line of the skill.\n".repeat(1_500);
    let text = format!("---\nname: long\ndescription: x\n---\n{body}");
    desk.person("desktop", "os.write_skill", json!({ "text": text }));
    desk.ask("pad", "go");
    desk.wait();
    let last = requests(&seen).pop().unwrap();
    let parts: Vec<&str> =
        last.history.iter().map(|(_, it)| it.output["instructions"].as_str().unwrap()).collect();
    assert_eq!(last.history[0].1.output["parts"], 2);
    assert_eq!(parts.concat(), body.trim());
}
