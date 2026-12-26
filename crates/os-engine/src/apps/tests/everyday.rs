//! What a person does to files all day: select several, cut, copy, paste, drag, rename, delete, and
//! bring things back from the bin.

use super::*;
use crate::harness::agent;

impl Desk {
    /// Chooses in the menu of a right click.
    #[track_caller]
    fn menu(&mut self, window: &str, id: &str) {
        assert!(self.offers(window, id), "`{id}` is disabled in `{window}`");
        self.now.set(self.now.get() + 5000);
        let message = Interaction::Click.into_message(Actor::Human, window, id);
        self.os.dispatch(message).unwrap();
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn offers(&mut self, window: &str, id: &str) -> bool {
        let window = self.window(window);
        window.menu_items().any(|item| item.id == id && !item.disabled)
    }

    fn select(&mut self, window: &str, rows: &[usize]) {
        let choose = Interaction::Choose { index: rows.last().copied(), selected: rows.to_vec() };
        self.act(window, "pick", choose);
    }

    fn selected(&self) -> Value {
        self.model("files")["selected"].clone()
    }

    fn drop_on(&mut self, widget: &str, index: usize) {
        self.act("files", widget, Interaction::Drop { index, from: "pick".into() });
    }

    fn status(&mut self, window: &str) -> String {
        match self.window(window).children().last() {
            Some(UiNode::Text { content, .. }) => content.clone(),
            other => panic!("no status: {other:?}"),
        }
    }

    fn icons(&mut self) -> Vec<String> {
        let icons = self.os.desktop().icons;
        icons.iter().filter_map(|icon| icon.id().map(String::from)).collect()
    }

    fn questions(&mut self) -> usize {
        self.os.desktop().questions.len()
    }
}

const THREE: [(&str, &str); 4] =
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
fn several_files_are_deleted_with_one_question() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2]);
    desk.menu("files", "delete");
    assert_eq!(desk.questions(), 1);
    desk.answer("os.deny");
    assert_eq!(desk.items("files", "pick").len(), 4);
    assert_eq!(desk.questions(), 0);

    desk.menu("files", "delete");
    desk.answer("os.permit");
    assert_eq!(desk.items("files", "pick"), ["docs", "c.txt"]);
    assert_eq!(desk.selected(), json!(["c.txt"]), "the next one");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick").len(), 4);
}

#[test]
fn the_bin_puts_things_back_where_they_were() {
    let mut desk = desk(&THREE);
    desk.open("bin");
    assert_eq!(desk.status("bin"), "The bin is empty");
    desk.open("files");
    desk.double_click("docs");
    desk.select("files", &[0]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    assert_eq!(desk.items("bin", "pick"), ["plan.txt"]);
    assert!(desk.text("bin").contains(r#"["plan.txt","docs","#));

    std::fs::remove_dir(desk.home.join("docs")).unwrap();
    std::fs::write(desk.home.join("docs"), "").unwrap();
    std::fs::remove_file(desk.home.join("docs")).unwrap();
    desk.select("bin", &[0]);
    desk.menu("bin", "restore");
    assert_eq!(desk.file("docs/plan.txt").unwrap(), "plan", "with its folder");
    assert_eq!(desk.status("bin"), "The bin is empty");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("bin", "pick"), ["plan.txt"]);
    assert_eq!(desk.file("docs/plan.txt"), None);
}

#[test]
fn what_is_deleted_for_good_is_gone_and_undo_says_so() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2, 3]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    desk.open("bin");
    desk.select("bin", &[0]);
    desk.menu("bin", "delete");
    assert_eq!(desk.questions(), 1, "always a question");
    desk.answer("os.permit");
    assert_eq!(desk.items("bin", "pick").len(), 2);
    desk.menu("bin", "empty");
    desk.answer("os.deny");
    assert_eq!(desk.items("bin", "pick").len(), 2);
    desk.menu("bin", "empty");
    desk.answer("os.permit");
    assert_eq!(desk.status("bin"), "The bin is empty");
    let undone = desk.os.dispatch(Message::new(Actor::Human, "desktop", "os.undo", json!({})));
    let words = format!("{undone:?}{}", desk.text("files"));
    assert!(words.contains("bin") && !words.contains("os error"), "{words}");
}

#[test]
fn a_file_goes_to_the_desktop_and_opens_from_there() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[0, 1]);
    desk.menu("files", "pin");
    let icons = desk.icons();
    assert_eq!(icons[icons.len() - 2..], ["os.open_path:docs", "os.open_path:a.txt"]);

    desk.select("files", &[1]);
    desk.menu("files", "rename");
    desk.act("files", "name", Interaction::Submit("ideas.txt".into()));
    assert_eq!(desk.icons().last().unwrap(), "os.open_path:ideas.txt");
    desk.os("os.open_path", json!({ "arg": "ideas.txt" }));
    assert_eq!(desk.model("notes")["body"], "a");

    // The icon goes with the file, and comes back with it.
    desk.menu("files", "delete");
    desk.answer("os.permit");
    assert_eq!(desk.icons().last().unwrap(), "os.open_path:docs");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.icons().last().unwrap(), "os.open_path:ideas.txt");
}

#[test]
fn icons_can_be_moved_removed_and_put_back() {
    let mut desk = desk(&[]);
    let all = desk.icons();
    assert_eq!(all[0], "os.open:files");
    desk.os("os.pin", json!({ "arg": "os.open:files", "at": 2 }));
    assert_eq!(desk.icons()[..3], [all[1].clone(), all[2].clone(), all[0].clone()]);
    desk.os("os.unpin", json!({ "arg": "os.open:files" }));
    assert_eq!(desk.icons().len(), all.len() - 1);
    assert!(!desk.icons().contains(&all[0]));
    desk.os("os.reset_icons", json!({}));
    assert_eq!(desk.icons().len(), all.len());
    assert!(desk.icons().contains(&all[0]));
    for wrong in ["os.open:nothing", "os.open_path:nothing", "os.quit", "", "os.open_path:../x"] {
        let message = Message::new(Actor::Human, "desktop", "os.pin", json!({ "arg": wrong }));
        let _ = desk.os.dispatch(message);
        assert_eq!(desk.icons().len(), all.len(), "{wrong}");
    }
}

#[test]
fn an_agent_can_copy_and_not_empty_the_bin_or_move_icons() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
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
