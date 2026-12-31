//! Work on a copy, from the agent box.

use os_core::{
    Attempt, Branch, BranchChanges, BranchState, Conversation, OtherAgent, OtherState, Outcome, Run,
};

use super::asking::run;
use super::*;
use crate::ui::agent_box::{RETRY, content};
use crate::ui::mode::MODE;
use crate::ui::on_copy::{COPY, DISCARD_COPY, DROP_COPY, KEEP_COPY, LOOK_AT_COPY};
use crate::ui::view_state::DESKTOP;
use crate::ui::with_other::WITH;

const ON_A_COPY: &str = "box.copy:1";
const THREE_TIMES: &str = "box.copy:3";

/// Somebody at this computer, with the box open about Notes.
fn person_with_box() -> Person {
    let mut person = notes_and_files();
    let conversation = Conversation { id: DESKTOP.into(), ..Conversation::default() };
    person.desktop.agent.conversations.push(conversation);
    person.controller.view.agent_box.can_search = true;
    person.opens_the_box();
    person
}

fn copy(id: &str, run: &str) -> Branch {
    let changed = BranchChanges { changed: 3, added: 1, ..BranchChanges::default() };
    let (id, run, conversation) = (id.into(), run.into(), "notes".into());
    Branch { id, run, conversation, changed, state: BranchState::Ready, ..Branch::default() }
}

fn run_on(copy: &str, id: &str, reply: &str) -> Run {
    Run { branch: Some(copy.into()), can_undo: false, ..run(id, reply, Outcome::Done) }
}

impl Person {
    fn picks_copies(&mut self, row: &str) {
        self.clicks(DESKTOP, MODE);
        assert_sent(&self.clicks(DESKTOP, row), &[]);
        assert!(!self.has(row) && self.view().is_asking(), "the person goes on writing");
    }

    fn asks(&mut self, words: &str) -> Vec<Message> {
        self.types(words);
        self.presses(Key::Enter)
    }

    fn sees_answer(&mut self) -> Option<String> {
        self.see(|controller, desktop, _| {
            content(desktop, &controller.view).answer.map(|answer| answer.text)
        })
    }

    fn sees_hint(&mut self) -> String {
        self.see(|controller, desktop, _| content(desktop, &controller.view).hint)
    }
}

#[test]
fn the_choice_stays_for_the_conversation_until_it_is_dropped() {
    let mut person = person_with_box();
    person.picks_copies(ON_A_COPY);
    for words in ["one", "two"] {
        let request = format!(r#"notes os.ask {{"copies":1,"prompt":"{words}"}}"#);
        assert_sent(&person.asks(words), &[&request]);
    }
    person.clicks(DESKTOP, DROP_COPY);
    assert!(!person.has(DROP_COPY));
    assert_sent(&person.asks("three"), &[r#"notes os.ask {"prompt":"three"}"#]);
    person.picks_copies(THREE_TIMES);
    assert_sent(&person.asks("four"), &[r#"notes os.ask {"copies":3,"prompt":"four"}"#]);
}

#[test]
fn the_next_request_goes_on_in_the_copy_that_waits() {
    let mut person = person_with_box();
    person.desktop.agent.branches = vec![copy("copy-1", "1")];
    assert!(person.has(DROP_COPY));
    assert_eq!(person.sees_hint(), "Ask for a change on the copy");
    assert_sent(&person.asks("more"), &[r#"notes os.ask {"prompt":"more"}"#]);
    person.clicks(DESKTOP, DROP_COPY);
    assert!(!person.has(DROP_COPY));
    assert_sent(&person.asks("real"), &[r#"notes os.ask {"copies":0,"prompt":"real"}"#]);
}

#[test]
fn below_the_answer_the_person_decides_about_the_copy() {
    let mut person = person_with_box();
    person.desktop.agent.branches = vec![copy("copy-1", "1")];
    person.agent_says(run_on("copy-1", "1", "Tidy."));
    let expected = "Tidy.\n\nOn a copy: 3 changed, 1 new. Your files are as before.";
    assert_eq!(person.sees_answer().as_deref(), Some(expected));
    let sent = person.clicks(DESKTOP, KEEP_COPY);
    assert_sent(&sent, &[r#"desktop os.keep_branch {"branch":"copy-1"}"#]);
    let sent = person.clicks(DESKTOP, DISCARD_COPY);
    assert_sent(&sent, &[r#"desktop os.discard_branch {"branch":"copy-1"}"#]);

    person.desktop.agent.branches[0].changed.conflicts = 1;
    assert_sent(&person.clicks(DESKTOP, KEEP_COPY), &[]);
    let sent = person.clicks(DESKTOP, LOOK_AT_COPY);
    assert!(short(&sent)[0].contains(r#"{"msg_type":"show","payload":{"copy":"copy-1"}}"#));
    assert!(!person.box_is_open());
}

#[test]
fn attempts_are_compared_where_all_of_them_show() {
    let mut person = person_with_box();
    let attempt = |number: usize| {
        let of = Some(Attempt { of: "1".into(), number });
        Branch { attempt: of, ..copy(&format!("copy-{number}"), &format!("try-{number}")) }
    };
    person.desktop.agent.branches = vec![attempt(1), attempt(2), attempt(3)];
    person.agent_says(run("1", "Look at them.", Outcome::Done));
    let expected = "Look at them.\n\n3 attempts are ready. Your files are as before.";
    assert_eq!(person.sees_answer().as_deref(), Some(expected));
    assert!(person.has(LOOK_AT_COPY) && !person.has(KEEP_COPY) && !person.has(DROP_COPY));
}

#[test]
fn trying_again_never_leaves_the_copy() {
    let mut person = person_with_box();
    person.picks_copies(ON_A_COPY);
    person.asks("tidy");
    person.agent_says(run("1", "", Outcome::Failed("no room for a copy".into())));
    let sent = person.clicks(DESKTOP, RETRY);
    assert_sent(&sent, &[r#"notes os.ask {"copies":1,"prompt":"request 1"}"#]);
}

#[test]
fn a_guest_reads_about_the_copy_and_decides_nothing() {
    let mut person = person_with_box();
    person.controller.view.agent_box.can_search = false;
    person.desktop.agent.branches = vec![copy("copy-1", "1")];
    person.agent_says(run_on("copy-1", "1", "Tidy."));
    assert!(person.sees_answer().unwrap().contains("On a copy"));
    person.clicks(DESKTOP, MODE);
    for button in [LOOK_AT_COPY, KEEP_COPY, DISCARD_COPY, DROP_COPY, COPY, ON_A_COPY] {
        assert!(!person.has(button), "{button}");
    }
}

fn codex() -> OtherAgent {
    let (id, name) = ("codex".into(), "Codex".into());
    OtherAgent { id, name, state: OtherState::Ready, ..OtherAgent::default() }
}

#[test]
fn another_agent_does_the_requests_until_it_is_dropped() {
    let mut person = person_with_box();
    person.desktop.agent.others = vec![codex()];
    person.picks_copies("box.with:codex");
    assert!(person.has(WITH) && !person.has(DROP_COPY));
    assert_sent(&person.asks("one"), &[r#"notes os.ask {"prompt":"one","with":"codex"}"#]);
    // Only the agent of SalmOS tries it three times.
    person.picks_copies(THREE_TIMES);
    assert_sent(&person.asks("two"), &[r#"notes os.ask {"copies":3,"prompt":"two"}"#]);
    person.picks_copies("box.with:codex");
    person.clicks(DESKTOP, WITH);
    assert!(!person.has(WITH));
    assert_sent(&person.asks("three"), &[r#"notes os.ask {"prompt":"three"}"#]);
}

#[test]
fn the_box_works_with_only_another_agent_but_not_for_a_guest() {
    let mut person = person_with_box();
    person.desktop.agent.connected = false;
    person.desktop.agent.others = vec![codex()];
    assert_sent(&person.asks("one"), &[r#"notes os.ask {"prompt":"one","with":"codex"}"#]);
    person.controller.view.agent_box.can_search = false;
    assert!(!person.has(WITH));
}
