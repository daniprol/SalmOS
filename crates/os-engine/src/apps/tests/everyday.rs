//! What a person does to files all day: select several, cut, copy, paste, drag, rename, delete, and
//! what an agent can do of it. `everyday_bin` and `everyday_icons` have the rest.

use super::*;
use crate::harness::agent;

impl Desk {
    /// Chooses in the menu of a right click.
    #[track_caller]
    pub(super) fn menu(&mut self, window: &str, id: &str) {
        assert!(self.offers(window, id), "`{id}` is disabled in `{window}`");
        self.now.set(self.now.get() + 5000);
        let message = Interaction::Click.into_message(Actor::Human, window, id);
        self.os.dispatch(message).unwrap();
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    pub(super) fn offers(&mut self, window: &str, id: &str) -> bool {
        let window = self.window(window);
        window.menu_items().any(|item| item.id == id && !item.disabled)
    }

    pub(super) fn select(&mut self, window: &str, rows: &[usize]) {
        let choose = Interaction::Choose { index: rows.last().copied(), selected: rows.to_vec() };
        self.act(window, "pick", choose);
    }

    pub(super) fn selected(&self) -> Value {
        self.model("files")["selected"].clone()
    }

    pub(super) fn drop_on(&mut self, widget: &str, index: usize) {
        self.act("files", widget, Interaction::Drop { index, from: "pick".into() });
    }

    pub(super) fn status(&mut self, window: &str) -> String {
        match self.window(window).children().last() {
            Some(UiNode::Text { content, .. }) => content.clone(),
            other => panic!("no status: {other:?}"),
        }
    }

    pub(super) fn icons(&mut self) -> Vec<String> {
        let icons = self.os.desktop().icons;
        icons.iter().filter_map(|icon| icon.id().map(String::from)).collect()
    }

    pub(super) fn questions(&mut self) -> usize {
        self.os.desktop().questions.len()
    }
}

pub(super) const THREE: [(&str, &str); 4] =
    [("a.txt", "a"), ("b.txt", "b"), ("c.txt", "c"), ("docs/plan.txt", "plan")];

#[test]
fn several_files_are_copied_in_one_step() {
    let mut desk = desk(&THREE);
    desk.open("files");
    assert!(!desk.offers("files", "copy") && !desk.offers("files", "paste"));
    desk.select("files", &[1, 2]);
    assert_eq!(desk.status("files"), "4 items, 2 selected");
    assert!(!desk.offers("files", "open") && !desk.offers("files", "rename"));
    desk.menu("files", "copy");
    desk.double_click("docs");
    desk.menu("files", "paste");
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt", "plan.txt"]);
    assert_eq!(desk.selected(), json!(["a.txt", "b.txt"]));

    desk.menu("files", "paste");
    let twice = ["a (2).txt", "a.txt", "b (2).txt", "b.txt", "plan.txt"];
    assert_eq!(desk.items("files", "pick"), twice, "nothing is replaced");
    assert_eq!(desk.selected(), json!(["a (2).txt", "b (2).txt"]));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt", "plan.txt"], "one step");
    desk.os("os.redo", json!({}));
    assert_eq!(desk.items("files", "pick"), twice);
    assert_eq!(desk.file("a.txt").unwrap(), "a");
}

#[test]
fn what_is_cut_moves_once_and_undo_brings_it_back() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2]);
    desk.menu("files", "cut");
    assert_eq!(desk.file("a.txt").unwrap(), "a", "nothing happens before the paste");
    desk.double_click("docs");
    desk.menu("files", "paste");
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt", "plan.txt"]);
    assert_eq!(desk.file("a.txt"), None);
    assert!(!desk.offers("files", "paste"), "they are not there any more");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick"), ["plan.txt"]);
    assert_eq!(desk.file("a.txt").unwrap() + &desk.file("b.txt").unwrap(), "ab");
}

#[test]
fn files_go_where_they_are_dropped() {
    let mut desk = desk(&THREE);
    desk.open("files");
    let Some(UiNode::Table { drops, .. }) = desk.window("files").find("pick").cloned() else {
        panic!("no table")
    };
    assert_eq!(drops, [0], "only folders take something");
    // The folder itself is selected too, and stays.
    desk.select("files", &[0, 1, 3]);
    desk.drop_on("pick", 0);
    assert_eq!(desk.items("files", "pick"), ["docs", "b.txt"]);
    assert_eq!(desk.file("docs/c.txt").unwrap(), "c");

    desk.double_click("docs");
    desk.select("files", &[0]);
    desk.drop_on("place", 0);
    assert_eq!(desk.file("a.txt").unwrap(), "a");
    // A file as a target, and the folder where they are already.
    desk.drop_on("pick", 0);
    desk.drop_on("place", 1);
    assert_eq!(desk.items("files", "pick"), ["c.txt", "plan.txt"]);
}

#[test]
fn a_new_folder_and_another_name() {
    let mut desk = desk(&[("a.txt", "a"), ("b.txt", "b")]);
    desk.open("files");
    desk.click("files", "new_folder");
    assert_eq!(desk.status("files"), "Type a name");
    desk.act("files", "name", Interaction::Submit("old".into()));
    assert_eq!(desk.selected(), json!(["old"]));
    assert!(desk.home.join("old").is_dir());

    desk.menu("files", "rename");
    let Some(UiNode::Input { value, .. }) = desk.window("files").find("name").cloned() else {
        panic!("no input")
    };
    assert_eq!(value, "old", "the person changes the name that it has");
    desk.act("files", "name", Interaction::Submit("b.txt".into()));
    assert_eq!(desk.status("files"), "There is a file with this name");
    desk.act("files", "name", Interaction::Submit("new".into()));
    assert_eq!(desk.items("files", "pick"), ["new", "a.txt", "b.txt"]);
    assert_eq!(desk.selected(), json!(["new"]));
    // The same name is no change.
    desk.menu("files", "rename");
    desk.act("files", "name", Interaction::Submit("new".into()));
    assert!(desk.window("files").find("name").is_none());

    desk.os("os.undo", json!({}));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt"]);
}

#[test]
fn a_new_name_keeps_the_ending_and_another_click_gives_up() {
    let mut desk = desk(&[(".env", ""), ("a.txt", "a")]);
    desk.open("files");
    desk.select("files", &[1]);
    desk.menu("files", "rename");
    desk.write("files", "name", "plans");
    assert_eq!(desk.status("files"), "Enter renames a.txt to plans.txt");
    desk.select("files", &[0]);
    assert!(desk.window("files").find("name").is_none());

    for (row, name, new) in [(1, "plans", "plans.txt"), (1, "b.md", "b.md"), (0, "x", "x")] {
        desk.select("files", &[row]);
        desk.menu("files", "rename");
        desk.act("files", "name", Interaction::Submit(name.into()));
        assert_eq!(desk.selected(), json!([new]));
    }
}

#[test]
fn only_the_person_deletes_without_a_question() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2]);
    // An agent presses the same button.
    let by_agent = |desk: &mut Desk| {
        let message = Interaction::Click.into_message(agent(), "files", "delete");
        desk.os.dispatch(message).unwrap();
        assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    };
    by_agent(&mut desk);
    assert_eq!(desk.questions(), 1, "one for both files");
    desk.answer("os.deny");
    assert_eq!(desk.items("files", "pick").len(), 4);
    assert_eq!(desk.questions(), 0);

    desk.menu("files", "delete");
    assert_eq!(desk.questions(), 0);
    assert_eq!(desk.items("files", "pick"), ["docs", "c.txt"]);
    assert_eq!(desk.selected(), json!(["c.txt"]), "the next one");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick").len(), 4);
}

#[test]
fn an_agent_can_copy_and_not_empty_the_bin_or_move_icons() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1]);
    desk.menu("files", "delete");
    desk.open("bin");
    let icons = desk.icons();
    for (window, msg_type, payload) in [
        ("bin", "empty", json!({})),
        ("desktop", "os.unpin", json!({ "arg": "os.open:files" })),
        ("desktop", "os.pin", json!({ "arg": "os.open:files", "at": 3 })),
        ("desktop", "os.copy_files", json!({ "paths": ["b.txt"] })),
    ] {
        let _ = desk.os.dispatch(Message::new(agent(), window, msg_type, payload));
        assert_eq!(desk.questions(), 0, "{msg_type}");
    }
    assert_eq!(desk.items("bin", "pick"), ["a.txt"]);
    assert_eq!(desk.icons(), icons);
    assert!(!desk.offers("files", "paste"));
}

#[test]
fn what_no_app_opens_says_so() {
    let mut desk = desk(&[("old.zip", "")]);
    desk.open("files");
    desk.double_click("old.zip");
    assert_eq!(desk.status("files"), "No app can open old.zip");
}

#[test]
fn undo_waits_for_a_copy_that_goes_on() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2]);
    desk.menu("files", "copy");
    desk.double_click("docs");
    // What was undone before ends when the copy starts, not when it is done.
    desk.click("files", "new_folder");
    desk.act("files", "name", Interaction::Submit("old".into()));
    desk.os("os.undo", json!({}));
    let send = |id: &str| Message::new(Actor::Human, "desktop", id, json!({}));
    let paste = Interaction::Click.into_message(Actor::Human, "files", "paste");
    desk.os.dispatch(paste).unwrap();
    for id in ["os.undo", "os.redo"] {
        let error = desk.os.dispatch(send(id)).unwrap_err();
        assert!(error.to_string().contains("still being copied"), "{error}");
    }
    // Something else happens before it is done.
    let folder = Message::new(Actor::Human, "files", "new_folder", json!({}));
    desk.os.dispatch(folder).unwrap();
    let name = Interaction::Submit("fresh".into()).into_message(Actor::Human, "files", "name");
    desk.os.dispatch(name).unwrap();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert_eq!(desk.items("files", "pick"), ["fresh", "a.txt", "b.txt", "plan.txt"]);

    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt", "plan.txt"], "the later one");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick"), ["plan.txt"], "both copies at once");
    desk.os("os.redo", json!({}));
    desk.os("os.redo", json!({}));
    assert_eq!(desk.items("files", "pick").len(), 4);
}

#[test]
fn a_name_that_a_person_types_stays_when_a_copy_is_done() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1]);
    desk.menu("files", "copy");
    assert!(desk.offers("files", "paste"));
    let paste = Interaction::Click.into_message(Actor::Human, "files", "paste");
    desk.os.dispatch(paste).unwrap();
    let folder = Message::new(Actor::Human, "files", "new_folder", json!({}));
    desk.os.dispatch(folder).unwrap();
    let name = Interaction::Type("dra".into()).into_message(Actor::Human, "files", "name");
    desk.os.dispatch(name).unwrap();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert_eq!(desk.model("files")["naming"]["name"], "dra");
    assert!(desk.file("a (2).txt").is_some());
}

#[test]
fn what_is_cut_never_replaces_anything() {
    let mut desk = desk(&[("a.txt", "one"), ("docs/a.txt", "two"), ("docs/a (2).txt", "three")]);
    desk.open("files");
    desk.select("files", &[1]);
    desk.menu("files", "cut");
    desk.double_click("docs");
    desk.menu("files", "paste");
    assert_eq!(desk.items("files", "pick"), ["a (2).txt", "a (3).txt", "a.txt"]);
    assert_eq!(desk.file("docs/a (3).txt").unwrap(), "one");
}

#[test]
fn when_a_folder_goes_away_files_shows_the_one_around_it() {
    let mut desk = desk(&[("one/two/a.txt", "a")]);
    desk.open("files");
    desk.double_click("one");
    desk.double_click("two");
    std::fs::remove_dir_all(desk.home.join("one/two")).unwrap();
    let changed = Message::new(Actor::System, "files", "files_changed", json!({}));
    desk.os.dispatch(changed).unwrap();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert_eq!(desk.model("files")["folder"], "one");
    assert!(desk.window("files").find("os.dismiss_error").is_none());
}
