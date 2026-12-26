//! The search in Files, and what the search in the agent box opens there.

use super::*;

const FILES: [(&str, &str); 5] = [
    (".gitignore", "build/"),
    ("build/milk.txt", "milk"),
    ("shop/milk.txt", ""),
    ("shop/list.txt", "bread\noat milk"),
    ("shop/photo.raw", ""),
];

fn status(desk: &mut Desk) -> String {
    match desk.window("files").children().last() {
        Some(UiNode::Text { content, .. }) => content.clone(),
        other => panic!("no status: {other:?}"),
    }
}

impl Desk {
    fn finds(&mut self, words: &str) -> Vec<String> {
        self.write("files", "find", words);
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
        self.items("files", "hit")
    }
}

#[test]
fn files_searches_names_and_texts_below_the_open_folder() {
    let mut desk = desk(&FILES);
    desk.open("files");
    desk.click("files", "search");
    assert_eq!(status(&mut desk), "Searches names and texts in Home");
    assert_eq!(desk.finds("milk"), ["milk.txt", "list.txt"]);
    assert_eq!(status(&mut desk), "2 found in Home. Enter opens the first one");
    assert!(desk.text("files").contains("oat milk"));

    desk.act("files", "hit", Interaction::Open(1));
    assert!(desk.text("notes").contains("bread"));
    desk.click("files", "search");
    assert!(desk.window("files").find("hit").is_none());
    assert_eq!(desk.items("files", "pick"), ["build", "shop", ".gitignore"]);
}

#[test]
fn what_no_app_can_show_is_selected_in_its_folder() {
    let mut desk = desk(&FILES);
    desk.open("files");
    desk.click("files", "search");
    assert_eq!(desk.finds("photo"), ["photo.raw"]);
    desk.act("files", "find", Interaction::Submit("photo".into()));
    assert_eq!(desk.model("files")["folder"], "shop");
    assert_eq!(desk.model("files")["selected"], json!(["photo.raw"]));
}

#[test]
fn the_search_follows_the_files_and_drops_late_answers() {
    let mut desk = desk(&FILES);
    desk.open("files");
    desk.click("files", "search");
    desk.finds("milk");
    std::fs::write(desk.home.join("milky way.txt"), "").unwrap();
    desk.os.files_changed();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert_eq!(desk.items("files", "hit").len(), 3);

    desk.write("files", "find", "mil");
    desk.write("files", "find", "nothing like it");
    assert_eq!(status(&mut desk), "Searching…");
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert_eq!(status(&mut desk), "Nothing found in Home");
}

#[test]
fn a_result_of_the_agent_box_opens_in_files() {
    let mut desk = desk(&FILES);
    desk.os.search("photo");
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let found = desk.os.new_found().unwrap();
    desk.os.dispatch(found[0].message.clone()).unwrap();
    assert_eq!(desk.model("files")["selected"], json!(["photo.raw"]));
    desk.os.search("shop");
    let folder = desk.os.new_found().unwrap().remove(0);
    assert!(folder.by_name);
    desk.os.dispatch(folder.message).unwrap();
    assert_eq!(desk.items("files", "pick").len(), 3);
}
