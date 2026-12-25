//! The conversation in the agent box.

use os_core::{Outcome, Run, RunStep, StepKind, StepState};

use super::asking::run;
use super::*;
use crate::ui::agent_box::{CLOSE_ANSWER, GROW, UNDO};
use crate::ui::layout::{Parts, TalkPart};
use crate::ui::view_state::DESKTOP;

impl Person {
    fn talk(&mut self) -> TalkPart {
        self.see(|_, _, layout| {
            let Parts::AgentBox(part) = &layout.agent_box[0].parts else { panic!("no box") };
            part.talk.clone()
        })
    }

    /// The top of a text in the box, and whether it can be seen.
    pub(super) fn finds(&mut self, words: &str) -> Option<(i32, bool)> {
        self.see(|_, _, layout| {
            let is_it = |it: &&Placed| {
                matches!(it.node.as_ref(), UiNode::Text { content, .. } if content == words)
            };
            let text = layout.agent_box.iter().find(is_it)?;
            Some((text.rect.y, text.rect.intersect(text.clip).h > 0))
        })
    }
}

#[test]
fn a_second_request_after_an_answer_shows_the_conversation() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.agent_says(run("1", "Eva owes you 12 euros.", Outcome::Done));
    assert!(person.has(CLOSE_ANSWER) && person.talk().bubbles.is_empty());

    person.types("since when?");
    person.presses(Key::Enter);
    let read = |path: &str, state| RunStep {
        kind: StepKind::Look,
        label: format!("Read {path}"),
        state,
        at_ms: 0,
        took_ms: None,
        input: String::new(),
        output: String::new(),
    };
    let mut working = Run {
        steps: vec![read("a.txt", StepState::Done), read("b.txt", StepState::Running)],
        ..run("2", "", Outcome::Working)
    };
    person.agent_says(working.clone());
    assert_eq!(person.talk().bubbles.len(), 2);
    assert_eq!(person.talk().signs.len(), 1, "only what is finished is in the conversation");
    let top = |person: &mut Person, words| person.finds(words).expect(words).0;
    let order = ["request 1", "Eva owes you 12 euros.", "request 2", "Read a.txt", "Read b.txt"];
    assert!(order.map(|words| top(&mut person, words)).is_sorted());

    working.steps[1].state = StepState::Done;
    person.agent_says(Run { reply: "Since May.".into(), outcome: Outcome::Done, ..working });
    assert!(top(&mut person, "Read b.txt") < top(&mut person, "Since May."));
    let sent = person.clicks(DESKTOP, UNDO);
    assert_sent(&sent, &[r#"desktop os.undo_run {"arg":"2"}"#]);
    assert_eq!(person.talk().bubbles.len(), 2, "undo leaves the conversation there");
}

#[test]
fn the_button_shows_and_hides_what_was_said_about_the_window() {
    let mut person = notes_and_files();
    person.opens_the_box();
    assert!(!person.has(GROW), "nothing was said yet");
    person.agent_says(run("1", "Here.", Outcome::Done));
    let other = Run { conversation: "files".into(), ..run("2", "There.", Outcome::Done) };
    person.agent_says(other);
    person.clicks(DESKTOP, GROW);
    assert!(person.finds("Here.").is_some() && person.finds("There.").is_none());
    person.clicks(DESKTOP, GROW);
    assert!(person.talk().bubbles.is_empty() && person.finds("Here.").is_none());
}

#[test]
fn a_long_conversation_shows_its_end_until_the_person_scrolls_up() {
    let mut person = notes_and_files();
    person.opens_the_box();
    for id in 1..20 {
        let id = id.to_string();
        person.agent_says(run(&id, &format!("answer {id}"), Outcome::Done));
    }
    person.clicks(DESKTOP, GROW);
    let sees = |person: &mut Person, words| person.finds(words).expect(words).1;
    assert!(sees(&mut person, "answer 19") && !sees(&mut person, "answer 1"));
    person.agent_says(run("20", "answer 20", Outcome::Done));
    assert!(sees(&mut person, "answer 20"), "it follows what is new");

    let clip = person.talk().clip;
    for _ in 0..20 {
        person.does(Input::MouseMove { x: clip.x + 20, y: clip.y + 20 });
        person.does(Input::Wheel { dy: -99 });
    }
    assert!(sees(&mut person, "answer 1") && !sees(&mut person, "answer 20"));
    person.agent_says(run("21", "answer 21", Outcome::Done));
    assert!(sees(&mut person, "answer 1"), "it stays where the person reads");
}

#[test]
fn the_wheel_scrolls_a_long_answer() {
    let mut person = notes_and_files();
    let answer = "line\n".repeat(30);
    person.agent_says(run("1", &answer, Outcome::Done));
    let top = person.finds(answer.trim_end()).unwrap().0;
    person.does(Input::MouseMove { x: 320, y: top + 20 });
    person.does(Input::Wheel { dy: 30 });
    assert_eq!(person.finds(answer.trim_end()).unwrap().0, top - 30);
}

#[test]
fn an_answer_about_another_window_is_not_hidden_by_the_conversation() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.agent_says(run("1", "Here.", Outcome::Done));
    person.clicks(DESKTOP, GROW);
    let other = Run { conversation: "files".into(), ..run("2", "There.", Outcome::Done) };
    person.agent_says(other);
    assert!(person.finds("There.").is_some() && person.has(CLOSE_ANSWER));
}
