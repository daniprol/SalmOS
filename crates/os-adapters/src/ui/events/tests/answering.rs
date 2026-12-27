//! Questions of the agent in the agent box.

use os_core::{AnswerWords, Outcome, Run};

use super::asking::run;
use super::*;
use crate::ui::card::{BOX_ALLOW, BOX_ALWAYS, BOX_DENY, BOX_STOP, BOX_TRUST};
use crate::ui::layout::CARD_DETAIL;
use crate::ui::view_state::DESKTOP;

fn question(id: &str) -> UiNode {
    node(json!({
        "type": "permission", "id": id, "actor": "agent:salmos", "run": "1",
        "action": format!("The agent wants to do {id}"), "because": "It has read a.example.",
        "detail": "line\n".repeat(30), "lasting": "Allow for this request"
    }))
}

impl Person {
    /// While the person writes a note, the agent works on a request and asks `ids`.
    fn agent_asks(&mut self, ids: &[&str]) {
        self.desktop.questions = ids.iter().map(|id| question(id)).collect();
        self.view();
    }

    pub(super) fn ask_label(&mut self) -> String {
        self.see(|_, _, layout| match &*layout.find(DESKTOP, "box.ask").unwrap().node {
            UiNode::Button { label, .. } => label.clone(),
            other => panic!("{other:?}"),
        })
    }
}

fn writing_while_it_asks() -> Person {
    let mut person = notes_and_files();
    person.clicks("notes", "body");
    person.agent_says(run("1", "", Outcome::Working));
    person.agent_asks(&["7", "8"]);
    person
}

#[test]
fn a_question_comes_into_the_box_and_the_person_can_go_on() {
    let mut person = writing_while_it_asks();
    assert!(person.box_is_open());
    for words in ["The agent wants to do 7", "It has read a.example.", "For “request 1”"] {
        assert!(person.finds(words).is_some(), "{words}");
    }
    assert!(person.finds("1 more question waits").is_some());
    let sent = person.types("x");
    assert_eq!((sent.len(), sent[0].window_id.as_str()), (1, "notes"));

    person.waits();
    assert_sent(&person.clicks(DESKTOP, BOX_ALLOW), &[r#"desktop os.permit {"arg":"7"}"#]);
    person.agent_asks(&["8"]);
    person.waits();
    let sent = person.clicks(DESKTOP, BOX_ALWAYS);
    assert_sent(&sent, &[r#"desktop os.permit {"always":true,"arg":"8"}"#]);
    person.agent_asks(&[]);
    assert!(!person.has(BOX_ALLOW));
}

#[test]
fn trust_is_the_last_answer_and_never_the_first_one() {
    let mut person = writing_while_it_asks();
    let mut asked = question("7");
    if let UiNode::Permission { lasting, trust, .. } = &mut asked {
        (*lasting, *trust) = (String::new(), "Allow, and trust a.example here".into());
    }
    person.desktop.questions = vec![asked];
    assert!(person.has(BOX_TRUST) && !person.has(BOX_ALWAYS));
    person.waits();
    person.clicks(DESKTOP, "box.input");
    while !person.view().is_focused(DESKTOP, BOX_DENY) {
        person.presses(Key::Tab);
        assert!(!person.view().is_focused(DESKTOP, BOX_TRUST), "the safe answer comes first");
    }
    let sent = person.clicks(DESKTOP, BOX_TRUST);
    assert_sent(&sent, &[r#"desktop os.permit {"arg":"7","trust":true}"#]);
}

#[test]
fn a_question_can_have_its_own_words_for_yes_and_no() {
    let mut person = writing_while_it_asks();
    let mut asked = question("7");
    if let UiNode::Permission { words, .. } = &mut asked {
        let (allow, deny) = ("Answer once".into(), "Don't answer".into());
        *words = Some(Box::new(AnswerWords { allow, deny }));
    }
    person.desktop.questions = vec![asked];
    let labels = [BOX_DENY, BOX_ALLOW].map(|id| {
        person.see(|_, _, layout| match layout.find(DESKTOP, id).unwrap().node.as_ref() {
            UiNode::Button { label, .. } => label.clone(),
            other => panic!("{other:?}"),
        })
    });
    assert_eq!(labels, ["Don't answer", "Answer once"]);
    person.waits();
    let sent = person.clicks(DESKTOP, BOX_ALLOW);
    assert_sent(&sent, &[r#"desktop os.permit {"arg":"7"}"#]);
}

#[test]
fn stop_ends_the_request_that_the_asking_agent_helps() {
    let mut person = writing_while_it_asks();
    let other = Run { conversation: "files".into(), ..run("0", "", Outcome::Working) };
    person.desktop.agent.runs.insert(0, other);
    let helper = &mut person.desktop.agent.runs[1];
    (helper.parent, helper.name) = (Some("main".into()), "Docs".into());
    person.agent_says(run("main", "", Outcome::Working));
    assert!(person.finds("Docs, for “request main”").is_some());
    let sent = person.clicks(DESKTOP, BOX_STOP);
    assert_sent(&sent, &[r#"desktop os.cancel {"id":"main"}"#]);
    assert!(person.finds("Working on Notes").is_some(), "the other one goes on");
}

#[test]
fn nobody_answers_a_question_that_has_only_just_come() {
    let mut person = writing_while_it_asks();
    assert_sent(&person.clicks(DESKTOP, BOX_ALLOW), &[]);
    person.waits();
    // The next one takes the place of the first one between two clicks.
    let (x, y) = person.middle_of(DESKTOP, BOX_ALLOW);
    person.presses_mouse(x, y);
    person.agent_asks(&["8"]);
    assert_sent(&person.releases_mouse(x, y), &[]);
}

#[test]
fn a_question_waits_in_the_taskbar_when_the_box_is_closed() {
    let mut person = writing_while_it_asks();
    assert_eq!(person.ask_label(), "Question");
    person.clicks("notes", "body");
    assert!(person.box_is_open(), "a click beside it does not hide it");
    assert_sent(&person.presses(Key::Escape), &[]);
    assert!(!person.box_is_open());
    assert_eq!(person.ask_label(), "Question");
    person.agent_asks(&["8"]);
    assert!(!person.box_is_open(), "the person knows about it");
    person.agent_asks(&["8", "9"]);
    assert!(person.box_is_open());
}

#[test]
fn the_keyboard_answers_only_after_it_was_moved_there() {
    let mut person = writing_while_it_asks();
    person.opens_the_box();
    person.waits();
    assert_sent(&person.presses(Key::Enter), &[]);
    let is_on = |person: &mut Person, widget| person.view().is_focused(DESKTOP, widget);
    for _ in 0..20 {
        person.presses(Key::Tab);
        if is_on(&mut person, BOX_DENY) {
            break;
        }
    }
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.deny {"arg":"7"}"#]);
    person.agent_asks(&["8"]);
    assert!(person.view().is_asking(), "the next question needs a new decision");
    person.agent_asks(&["8"]);
    person.presses_shift(Key::Tab);
    person.agent_asks(&[]);
    assert_sent(&person.types("hi"), &[]);
    assert!(person.view().is_asking());
}

#[test]
fn a_long_command_scrolls_and_nobody_writes_in_it() {
    let mut person = writing_while_it_asks();
    let (x, y) = person.middle_of(DESKTOP, CARD_DETAIL);
    let offset = |person: &mut Person| person.view().scroll_offset(DESKTOP, CARD_DETAIL);
    person.does(Input::MouseMove { x, y });
    person.does(Input::Wheel { dy: 40 });
    assert_eq!(offset(&mut person), 40);
    person.clicks_at(x, y);
    assert_eq!(person.view().focus, Some(key("notes", "body")));
}

#[test]
fn a_guest_sees_that_somebody_is_asked_and_has_no_buttons() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Working));
    person.agent_asks(&[""]);
    assert!(!person.box_is_open());
    assert_eq!(person.ask_label(), "Working");
    person.opens_the_box();
    assert!(person.finds("The person at that computer is being asked.").is_some());
    assert!(!person.has(BOX_ALLOW) && !person.has(BOX_DENY));
}

#[test]
fn a_question_of_an_app_still_covers_the_desktop() {
    let mut person = writing_while_it_asks();
    person.desktop.questions.push(node(json!({
        "type": "permission", "id": "9", "actor": "app", "action": "delete", "detail": ""
    })));
    person.waits();
    person.view();
    person.waits();
    assert!(!person.has(BOX_ALLOW));
    assert_sent(&person.presses(Key::Escape), &[r#"desktop os.deny {"arg":"9"}"#]);
}

#[test]
fn shortcuts_work_while_a_question_waits_and_none_answers_it() {
    let mut person = writing_while_it_asks();
    person.opens_the_box();
    person.waits();
    assert_sent(&person.holds("alt+left"), &[r#"notes os.snap {"side":"left"}"#]);
    assert_sent(&person.holds("ctrl+shift+x"), &[r#"desktop os.cancel {"id":"1"}"#]);
    for shortcut in person.desktop.shortcuts.0.clone() {
        for keys in shortcut.keys {
            let sent = person.holds(&keys.to_string());
            let answers = |it: &Message| ["os.permit", "os.deny"].contains(&&*it.msg_type);
            assert!(!sent.iter().any(answers), "{keys}");
        }
    }
}
