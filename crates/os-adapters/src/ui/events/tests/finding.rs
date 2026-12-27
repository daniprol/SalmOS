//! The results in the agent box.

use os_core::{Actor, Found, IconName};

use super::*;
use crate::ui::view_state::DESKTOP;

fn found(title: &str, by_name: bool) -> Found {
    let message = os_message(DESKTOP, "os.open", json!({ "app": title }));
    let (title, detail) = (title.into(), "App".into());
    Found { icon: IconName::File, title, detail, by_name, message, fill: None }
}

const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false, meta: false };

impl Person {
    /// The screen sends the words away, as the window does after each input.
    fn searched(&mut self) -> Option<String> {
        self.controller.new_search()
    }

    fn sees(&mut self, results: &[(&str, bool)]) {
        let results = results.iter().map(|(title, by_name)| found(title, *by_name)).collect();
        self.controller.show_found(results, &self.desktop);
    }

    fn picked(&self) -> Option<usize> {
        self.controller.view.agent_box.picked
    }

    fn looks_for(&mut self, words: &str, results: &[(&str, bool)]) {
        self.presses_ctrl(Key::Char('k'));
        assert_eq!(self.searched().as_deref(), Some(""), "the box gets ready");
        self.sees(&[]);
        self.types(words);
        assert_eq!(self.searched().as_deref(), Some(words));
        assert_eq!(self.searched(), None, "once is enough");
        self.sees(results);
    }
}

#[test]
fn enter_opens_what_the_words_name_and_ctrl_enter_asks() {
    let mut person = notes_and_files();
    person.looks_for("not", &[("Notes", true), ("Knots", false)]);
    assert_eq!(person.picked(), Some(0));
    let asked = person.does(Input::Key { key: Key::Enter, mods: CTRL });
    assert_sent(&asked, &[r#"notes os.ask {"prompt":"not"}"#]);

    person.presses(Key::Escape);
    person.looks_for("not", &[("Notes", true)]);
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.open {"app":"Notes"}"#]);
    let agent_box = &person.view().agent_box;
    assert!(!agent_box.open && agent_box.draft.is_empty() && agent_box.found.is_empty());
}

#[test]
fn somebody_s_name_is_completed_and_the_box_stays_open() {
    let mut person = notes_and_files();
    person.looks_for("ask @mar", &[]);
    let marta = Found { fill: Some("ask @marta ".into()), ..found("Marta", true) };
    person.controller.show_found(vec![marta], &person.desktop);
    person.presses(Key::Down);
    person.presses(Key::Up);
    assert_eq!(person.picked(), Some(0));
    assert_sent(&person.presses(Key::Enter), &[]);
    person.types("when");
    let agent_box = &person.view().agent_box;
    assert!(agent_box.open && agent_box.found.is_empty());
    assert_eq!(agent_box.draft, "ask @marta when");
}

#[test]
fn enter_asks_when_the_words_name_nothing() {
    let mut person = notes_and_files();
    person.looks_for("sort them", &[("Resort theme", false)]);
    assert_eq!(person.picked(), None);
    assert_sent(&person.presses(Key::Enter), &[r#"notes os.ask {"prompt":"sort them"}"#]);
}

#[test]
fn the_arrows_choose_and_later_results_do_not_move_the_choice() {
    let mut person = notes_and_files();
    person.looks_for("a", &[("One", false), ("Two", false)]);
    for (key, expected) in
        [(Key::Down, None), (Key::Up, Some(1)), (Key::Up, Some(0)), (Key::Up, Some(0))]
    {
        person.presses(key);
        assert_eq!(person.picked(), expected);
    }
    person.sees(&[("New", true), ("One", false), ("Two", false)]);
    assert_eq!(person.picked(), Some(1), "still One");
    person.sees(&[("New", true)]);
    assert_eq!(person.picked(), None, "Enter never opens something else instead");
    person.sees(&[("New", true), ("Newer", true)]);
    assert_eq!(person.picked(), None);
}

#[test]
fn the_box_works_without_an_agent_where_there_is_a_search() {
    let mut person = notes_and_files();
    person.desktop.agent.connected = false;
    person.presses_ctrl(Key::Char('k'));
    assert!(!person.view().is_asking(), "a guest only sees the notice");
    person.presses_ctrl(Key::Char('k'));
    person.sees(&[]);
    person.looks_for("wat", &[("Sweat", false)]);
    assert_eq!(person.picked(), Some(0), "there is nobody to ask");
    person.types("e");
    person.searched();
    person.sees(&[]);
    person.sees(&[("a text with it", false)]);
    assert_eq!(person.picked(), Some(0), "also when it was found late");
    person.presses(Key::Down);
    let sent = person.presses(Key::Enter);
    assert_eq!(sent[0].payload["app"], "settings");
    assert_eq!(sent[0].actor, Actor::Human);
}

#[test]
fn an_earlier_request_that_comes_back_is_no_search() {
    let mut person = notes_and_files();
    person.desktop.agent.runs.push(os_core::Run {
        id: "1".into(),
        window_id: "notes".into(),
        window_title: "Notes".into(),
        request: "notes".into(),
        outcome: os_core::Outcome::Done,
        ..os_core::Run::default()
    });
    person.presses_ctrl(Key::Char('k'));
    assert_eq!(person.searched().as_deref(), Some(""));
    person.presses(Key::Up);
    assert_eq!(person.view().agent_box.draft, "notes");
    assert_eq!(person.searched(), None);
}
