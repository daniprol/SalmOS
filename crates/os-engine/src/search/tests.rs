use std::time::Duration;

use os_core::{Command, Found};
use serde_json::{Value, json};

use crate::runtime::test_app::TestDesk;

impl TestDesk {
    /// What the box shows once everything has been looked at.
    fn searches(&mut self, words: &str) -> Vec<Found> {
        self.os.search(words);
        assert!(self.os.run_until_idle(Duration::from_secs(10)));
        self.os.new_found().unwrap()
    }
}

fn names(found: &[Found]) -> Vec<(&str, &str)> {
    found.iter().map(|found| (found.title.as_str(), found.detail.as_str())).collect()
}

#[test]
fn it_finds_windows_apps_files_and_texts() {
    let mut desk = TestDesk::new();
    desk.write("weak points.txt", "");
    desk.write("list.txt", "one\n the weak one ");
    desk.open("weak");
    let found = desk.searches("weak");
    assert_eq!(
        names(&found),
        [("Test", "Open window"), ("weak points.txt", "File"), ("list.txt", "the weak one")]
    );
    assert!(found[0].by_name && !found[2].by_name);
}

#[test]
fn each_result_opens_what_it_names() {
    let mut desk = TestDesk::new();
    desk.write("ideas.txt", "");
    desk.write("photo.png", "");
    desk.write("song.mp3", "");
    desk.open("two");
    desk.open("one");
    let window = desk.searches("two").into_iter().find(|it| it.detail == "Open window").unwrap();
    desk.os.dispatch(window.message).unwrap();
    assert_eq!(desk.os.desktop().focused.as_deref(), Some("two"));
    assert!(desk.searches("two").iter().all(|it| it.detail != "App"), "once is enough");
    let first = desk.searches("weak").remove(0);
    desk.os.dispatch(first.message).unwrap();
    assert_eq!(desk.os.desktop().focused.as_deref(), Some("weak"));

    let opens = |found: &Found| -> (Value, Value) {
        let payload = &found.message.payload;
        (payload["app"].clone(), payload["message"]["msg_type"].clone())
    };
    assert_eq!(opens(&desk.searches("ideas")[0]), (json!("notes"), json!("open_file")));
    assert_eq!(opens(&desk.searches("photo")[0]), (json!("viewer"), json!("open_file")));
    assert_eq!(opens(&desk.searches("song")[0]), (json!("files"), json!("show")));
}

#[test]
fn a_request_for_the_agent_never_means_a_name() {
    let mut desk = TestDesk::new();
    desk.write("one.txt", "make a timer for one egg");
    for words in ["one more timer please", "make a timer", "close one"] {
        assert!(desk.searches(words).iter().all(|found| !found.by_name), "{words}");
    }
}

#[test]
fn steps_are_found_and_lead_to_the_history() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.run("one", Command::WriteFile { path: "budget.csv".into(), content: "1".into() });
    let found = desk.searches("created budget");
    assert_eq!(found[0].title, "Created budget.csv");
    assert!(found[0].detail.starts_with("History, "), "{}", found[0].detail);
    assert_eq!(
        found[0].message.payload["message"]["payload"],
        json!({ "value": "created budget" })
    );
}

#[test]
fn a_new_file_is_found_by_the_next_search() {
    let mut desk = TestDesk::new();
    desk.open("one");
    assert_eq!(desk.searches("salmon"), []);
    desk.run("one", Command::WriteFile { path: "salmon.txt".into(), content: String::new() });
    assert_eq!(names(&desk.searches("salm"))[0], ("salmon.txt", "File"));
    desk.write("salmon soup.txt", "");
    desk.os.files_changed();
    assert_eq!(desk.searches("soup").len(), 1);
}

#[test]
fn a_search_is_no_event_and_old_answers_are_dropped() {
    let mut desk = TestDesk::new();
    desk.write("a.txt", "herring");
    let (events, version) = (desk.os.events().count(), desk.os.version());
    desk.searches("");
    desk.os.search("herring");
    assert_eq!(desk.searches("mackerel"), []);
    assert_eq!((desk.os.events().count(), desk.os.version()), (events, version));
}
