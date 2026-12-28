//! Ideas come only when the person asks for them, and whole sessions with the demo brain.

use os_core::{Actor, Idea, IdeasState};

use super::*;
use crate::harness::{DemoBrain, RecordingBrain, ReplayBrain};

fn idea(label: &str, msg_type: &str, payload: Value) -> Idea {
    Idea { label: label.into(), msg_type: msg_type.into(), payload }
}

fn for_agent(label: &str, prompt: &str) -> Idea {
    idea(label, "os.ask", json!({ "prompt": prompt }))
}

/// A desk with a brain that has these ideas, one list for each time that somebody asks.
fn desk_with_ideas(ideas: Vec<Vec<Idea>>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let brain = MockBrain::new(vec![]).with_ideas(ideas);
    let seen = brain.seen();
    (desk_with(brain), seen)
}

impl TestDesk {
    fn suggest(&mut self, window_id: &str) {
        self.person(window_id, "os.suggest", json!({}));
        self.wait();
    }

    fn accept(&mut self, window_id: &str, index: usize) {
        self.person(window_id, "os.accept_idea", json!({ "index": index }));
        self.wait();
    }

    /// The labels in the agent box, or why there are none.
    fn ideas(&self) -> Vec<String> {
        match self.os.agent_status().ideas.map(|it| it.state) {
            Some(IdeasState::Found(ideas)) => ideas.into_iter().map(|idea| idea.label).collect(),
            Some(IdeasState::Failed(why)) => vec![why],
            Some(IdeasState::Looking) => vec!["…".into()],
            None => Vec::new(),
        }
    }
}

fn wishes(seen: &Arc<Mutex<Seen>>) -> Vec<Value> {
    seen.lock().unwrap().wishes.iter().map(|(_, state)| state.clone()).collect()
}

#[test]
fn nothing_is_suggested_until_the_person_asks() {
    let (mut desk, seen) = desk_with_ideas(vec![vec![idea("Do it", "clear", json!({}))]]);
    desk.person("desktop", "os.setting", json!({ "key": "clipboard", "value": true }));
    desk.person("pad", "body", json!({ "value": "hey" }));
    desk.os.copied("a text").unwrap();
    desk.now.set(desk.now.get() + 60_000);
    desk.wait();
    assert_eq!((wishes(&seen).len(), desk.ideas().len()), (0, 0));

    desk.person("pad", "os.suggest", json!({}));
    assert_eq!(desk.ideas(), ["…"]);
    desk.person("pad", "os.suggest", json!({}));
    desk.wait();
    let asked = wishes(&seen);
    assert_eq!(asked.len(), 1, "it was looking already");
    assert_eq!(asked[0]["model"], json!({ "body": "hey" }));
    assert_eq!((&asked[0]["window"], &asked[0]["copied"]), (&json!("pad"), &json!("a text")));
    assert_eq!((&asked[0]["selected"], &asked[0]["seen"]), (&Value::Null, &Value::Null));
    assert_eq!(desk.ideas(), ["Do it"]);
    assert_eq!(desk.model("pad")["body"], "hey", "it only offers");
    desk.accept("pad", 0);
    assert_eq!((desk.model("pad")["body"].as_str(), desk.ideas().len()), (Some(""), 0));
}

#[test]
fn only_what_can_be_done_is_offered_and_never_more_than_three() {
    let nonsense = vec![
        idea("Unknown", "unknown", json!({})),
        idea("Undo", "os.undo", json!({})),
        for_agent("Nothing", " "),
    ];
    let mut many = nonsense.clone();
    many.extend(["A", "B", "C", "D"].map(|label| idea(label, "clear", json!({}))));
    let (mut desk, _) = desk_with_ideas(vec![nonsense, many.clone(), many]);
    desk.suggest("pad");
    assert!(desk.ideas().is_empty());
    assert!(desk.os.agent_status().ideas.is_some(), "the box says that there is nothing");
    desk.suggest("pad");
    assert_eq!(desk.ideas(), ["A", "B", "C"]);
    for payload in [json!({ "index": 3 }), json!({})] {
        assert!(desk.send(Actor::Human, "pad", "os.accept_idea", payload).is_err());
    }
    assert_eq!(desk.ideas().len(), 3);
    desk.suggest("desktop");
    assert!(desk.ideas().is_empty(), "the desktop has no such messages");
}

#[test]
fn asking_again_wants_others_and_a_change_ends_them() {
    let one = |label| vec![idea(label, "clear", json!({}))];
    let (mut desk, seen) = desk_with_ideas(vec![one("First"), one("Second"), one("Third")]);
    desk.suggest("pad");
    desk.suggest("pad");
    assert_eq!(
        (desk.ideas(), &wishes(&seen)[1]["seen"]),
        (vec!["Second".into()], &json!(["First"]))
    );
    desk.person("pad", "body", json!({ "value": "x" }));
    assert!(desk.ideas().is_empty(), "they were about the text before");
    desk.suggest("pad");
    assert_eq!(wishes(&seen)[2]["seen"], Value::Null);
    desk.person("pad", "os.close", json!({}));
    assert!(desk.ideas().is_empty());
}

#[test]
fn an_answer_that_comes_too_late_is_not_shown() {
    let (mut desk, _) = desk_with_ideas(vec![vec![idea("Do it", "clear", json!({}))]]);
    desk.person("pad", "os.suggest", json!({}));
    desk.person("pad", "body", json!({ "value": "x" }));
    desk.wait();
    assert!(desk.ideas().is_empty());
}

#[test]
fn what_is_selected_goes_to_the_model_and_to_the_agent_and_not_into_the_log() {
    let ideas = vec![for_agent("Translate it", "Translate the selected text")];
    let brain = MockBrain::new(vec![vec![]]).with_ideas(vec![ideas]);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    desk.person("pad", "os.suggest", json!({ "selected": "un salmón fresco" }));
    desk.wait();
    assert_eq!(wishes(&seen)[0]["selected"], "un salmón fresco");
    let status = desk.os.agent_status().ideas.unwrap();
    assert!(status.for_selection);
    let IdeasState::Found(offered) = status.state else { panic!("no ideas") };
    assert_eq!(offered[0].request, "Translate the selected text", "the person sees what is asked");
    assert!(requests(&seen).is_empty(), "nothing happens before they choose");
    desk.accept("pad", 0);
    let request = &requests(&seen)[0];
    assert_eq!(request.prompt, "Translate the selected text");
    assert_eq!(request.input.as_deref(), Some("un salmón fresco"), "as data");
    assert!(desk.os.events().all(|it| !json!(it.message).to_string().contains("salmón")));
}

#[test]
fn the_box_says_why_there_are_no_ideas() {
    let brain = MockBrain::new(vec![]).with_failure("HTTP 404: no such model");
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    desk.suggest("pad");
    assert_eq!(desk.ideas(), ["HTTP 404: no such model"]);
    assert_eq!(desk.os.system_info().suggestion_problem, None);
    assert!(desk.os.desktop().notices.is_empty());

    desk.person("desktop", "os.pause_agent", json!({}));
    desk.suggest("pad");
    assert_ne!(desk.ideas(), ["HTTP 404: no such model"]);
    assert_eq!((desk.ideas().len(), wishes(&seen).len()), (1, 1));
}

#[test]
fn only_the_person_asks_for_ideas_and_chooses_one() {
    let (mut desk, seen) = desk_with_ideas(vec![vec![idea("Do it", "clear", json!({}))]]);
    let others = [Actor::Agent("salmos".into()), Actor::Remote("ana".into()), Actor::System];
    for actor in &others {
        assert!(desk.send(actor.clone(), "pad", "os.suggest", json!({})).is_err());
    }
    assert!(wishes(&seen).is_empty());
    desk.suggest("pad");
    for actor in others {
        assert!(desk.send(actor, "pad", "os.accept_idea", json!({ "index": 0 })).is_err());
    }
    assert_eq!(desk.ideas(), ["Do it"]);
}

#[test]
fn the_demo_brain_shows_the_whole_experience() {
    let mut desk = desk_with(DemoBrain::default());
    desk.person("pad", "body", json!({ "value": "now I have written enough" }));
    desk.suggest("pad");
    assert_eq!(desk.ideas(), ["Count the words", "Make a timer"]);
    desk.accept("pad", 0);
    assert!(format!("{:?}", desk.window("pad")).contains("Words: 5"));

    desk.suggest("desktop");
    assert_eq!(desk.ideas(), ["Make a timer"]);
    desk.accept("desktop", 0);
    desk.ask("desktop", "use the Windows 95 theme");
    desk.wait();
    assert_eq!(desk.os.desktop().theme, "win95");
    desk.person("timer", "start", json!({}));
    for _ in 0..3 {
        desk.now.set(desk.now.get() + 1000);
        desk.wait();
    }
    assert_eq!(desk.model("timer")["seconds"], 3);

    desk.ask("pad", "write a novel");
    desk.wait();
    assert!(desk.failure().unwrap().contains("run date"));
}

#[test]
fn a_recorded_session_can_be_replayed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("trace.jsonl");
    let play = |brain: Box<dyn Brain>| {
        let store = Box::new(InMemoryEventStore::default());
        let mut desk = TestDesk::with_brain(store, Some(brain));
        desk.open("pad");
        desk.person("pad", "body", json!({ "value": "now I have written enough" }));
        desk.suggest("pad");
        desk.accept("pad", 0);
        desk.ask("pad", "write a novel");
        desk.wait();
        desk.os.desktop()
    };
    let demo = Box::new(DemoBrain::default());
    let recorded = play(Box::new(RecordingBrain::new(demo, &path).unwrap()));
    let replayed = play(Box::new(ReplayBrain::from_file(&path).unwrap()));
    assert!(format!("{recorded:?}").contains("Words: 5"));
    assert_eq!(recorded, replayed);
}
