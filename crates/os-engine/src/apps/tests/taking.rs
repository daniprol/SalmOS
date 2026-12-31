//! Files that the person drops or pastes, from the computer around the workspace to the app that gets them.

use os_core::{DOWNLOADS, Handed, Target};

use super::mail_post::{MAIL, post};
use super::*;
use crate::harness::agent;
use crate::runtime::test_app::SharedStore;

/// It takes receipts, and shows which paths it got.
const CLAIMS: &str = r#"
app = { title = "Claims", capabilities = { "fs_read" } }
function init() return { got = {}, n = 0 } end
function update(m, msg)
  if msg.type == "add" then m.got = msg.paths end
  return m
end
function view(m)
  return Window { title = "Claims", takes = { { id = "add", label = "Add the receipts", endings = { "pdf", "JPG" } } },
    Text(table.concat(m.got, ", ")) }
end
"#;

impl Desk {
    /// Files outside of the workspace, such as in the downloads of the browser.
    fn outside(&self, files: &[&str]) -> Vec<Handed> {
        let there = self.folder.path().join("computer");
        let make = |file: &&str| {
            let path = there.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, *file).unwrap();
            Handed::Path(path)
        };
        files.iter().map(make).collect()
    }

    fn take(&mut self, target: Target, files: Vec<Handed>) {
        self.now.set(self.now.get() + 5000);
        self.os.take_in(target, files);
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn drop_in(&mut self, window: &str, files: &[&str]) {
        let files = self.outside(files);
        self.take(Target::Window(window.into()), files);
    }

    fn there(&self, path: &str) -> bool {
        self.home.join(path).exists()
    }

    fn claims(&mut self) {
        self.os.open_app_from_source(agent(), "claims", CLAIMS).unwrap();
    }

    fn front(&mut self) -> String {
        self.os.desktop().focused.unwrap_or_default()
    }
}

#[test]
fn an_app_gets_what_it_takes_and_one_undo_takes_all_of_it_back() {
    let mut desk = desk(&[]);
    desk.claims();
    desk.drop_in("claims", &["taxi.pdf", "hotel.jpg"]);
    let got = json!(["Downloads/taxi.pdf", "Downloads/hotel.jpg"]);
    assert_eq!(desk.model("claims")["got"], got);
    assert_eq!(desk.file("Downloads/taxi.pdf").unwrap(), "taxi.pdf");

    desk.os("os.undo", json!({}));
    assert_eq!(desk.model("claims")["got"], json!([]));
    assert!(!desk.there(DOWNLOADS), "the folder was new too");
    assert!(desk.folder.path().join("computer/taxi.pdf").exists(), "the file of the person stays");
    desk.os("os.redo", json!({}));
    assert_eq!(desk.model("claims")["got"], got);
    assert_eq!(desk.file("Downloads/hotel.jpg").unwrap(), "hotel.jpg");
}

#[test]
fn no_app_and_no_event_hears_of_a_path_outside() {
    let store = SharedStore::default();
    let mut desk = desk_from(&[], |config| config.store = Box::new(store.clone()));
    desk.claims();
    desk.drop_in("claims", &["taxi.pdf"]);
    desk.drop_in("claims", &["letter.txt"]);
    let outside = desk.folder.path().join("computer").to_string_lossy().into_owned();
    let events = format!("{:?}", desk.os.store().events_since(0).unwrap());
    let shown = format!("{:?}", desk.os.desktop());
    assert!(!events.contains(&outside) && !shown.contains(&outside));
}

#[test]
fn what_a_window_does_not_take_opens_in_the_app_for_it() {
    let mut desk = desk(&[]);
    desk.claims();
    desk.drop_in("claims", &["letter.txt"]);
    assert_eq!(desk.front(), "notes");
    assert_eq!(desk.model("notes")["body"], "letter.txt");
    assert_eq!(desk.model("claims")["got"], json!([]));
    // All of them must fit, so that nothing happens to only some.
    desk.drop_in("claims", &["taxi.pdf", "more.txt"]);
    assert_eq!(desk.front(), "files");
    assert_eq!(desk.items("files", "pick"), ["letter.txt", "more.txt", "taxi.pdf"]);
    assert_eq!(desk.selected(), json!(["more.txt", "taxi.pdf"]));
}

#[test]
fn a_file_shows_in_an_app_that_had_another_one_open() {
    let mut desk = desk(&[("notes/plan.txt", "plan")]);
    desk.open("notes");
    desk.act("notes", "pick", Interaction::Pick(0));
    assert_eq!(desk.model("notes")["body"], "plan");
    desk.drop_in("none", &["letter.txt"]);
    assert_eq!(desk.model("notes")["body"], "letter.txt");
}

#[test]
fn nothing_is_replaced_and_a_file_that_is_here_needs_no_copy() {
    let mut desk = desk(&[("Downloads/taxi.pdf", "mine"), ("trip/plan.pdf", "plan")]);
    desk.claims();
    desk.drop_in("claims", &["taxi.pdf"]);
    assert_eq!(desk.model("claims")["got"], json!(["Downloads/taxi (2).pdf"]));
    assert_eq!(desk.file("Downloads/taxi.pdf").unwrap(), "mine");

    let here = Handed::Path(desk.home.join("trip/plan.pdf"));
    desk.take(Target::Window("claims".into()), vec![here]);
    assert_eq!(desk.model("claims")["got"], json!(["trip/plan.pdf"]));
    desk.os("os.undo", json!({}));
    assert!(desk.there("trip/plan.pdf"), "it was here before");
}

#[test]
fn all_of_them_come_or_none() {
    let mut desk = desk(&[]);
    desk.claims();
    let mut files = desk.outside(&["taxi.pdf"]);
    files.push(Handed::Path(desk.folder.path().join("computer/gone.pdf")));
    desk.take(Target::Window("claims".into()), files);
    assert!(!desk.there("Downloads/taxi.pdf"));
    assert!(desk.text("claims").contains("gone.pdf"), "the window says why");
}

#[test]
fn a_pasted_picture_gets_a_name_with_the_time() {
    let mut desk = desk(&[]);
    desk.take(Target::Window("none".into()), vec![Handed::Picture(b"1".to_vec())]);
    let names: Vec<_> = std::fs::read_dir(desk.home.join(DOWNLOADS)).unwrap().collect();
    let name = names[0].as_ref().unwrap().file_name().into_string().unwrap();
    assert!(name.starts_with("Picture 1970-01-01") && name.ends_with(".png"), "{name}");
    assert_eq!(desk.front(), "viewer");
}

#[test]
fn files_takes_them_where_the_person_is_also_folders() {
    let mut desk = desk(&[("trip/plan.txt", "plan")]);
    desk.open("files");
    desk.double_click("trip");
    let files = desk.outside(&["photos/sea.png", "map.txt"]);
    let folder = Handed::Path(desk.folder.path().join("computer/photos"));
    desk.take(Target::Window("files".into()), vec![folder, files[1].clone()]);
    assert_eq!(desk.items("files", "pick"), ["photos", "map.txt", "plan.txt"]);
    assert_eq!(desk.selected(), json!(["photos", "map.txt"]));
    assert_eq!(desk.file("trip/photos/sea.png").unwrap(), "photos/sea.png");

    // The same in a Files that somebody has changed.
    let patch = "function view(m, default)
          table.insert(default.children, Button('hello', 'Hello'))
          return default
        end";
    desk.os.patch_app(agent(), "files", patch).unwrap();
    desk.drop_in("files", &["late.txt"]);
    assert_eq!(desk.file("trip/late.txt").unwrap(), "late.txt");
}

#[test]
fn a_folder_does_not_go_into_itself() {
    let mut desk = desk(&[("trip/plan.txt", "plan")]);
    desk.open("files");
    let around = Handed::Path(desk.folder.path().to_path_buf());
    desk.take(Target::Window("files".into()), vec![around]);
    assert!(desk.text("files").contains("copied into itself"), "{}", desk.text("files"));
    assert_eq!(desk.items("files", "pick"), ["trip"]);
}

#[test]
fn between_the_windows_they_become_icons() {
    let mut desk = desk(&[]);
    let files = desk.outside(&["a.txt", "b.txt"]);
    desk.take(Target::Desktop, files);
    let icons = desk.icons();
    for path in ["Downloads/a.txt", "Downloads/b.txt"] {
        assert!(icons.contains(&format!("os.open_path:{path}")), "{icons:?}");
    }
}

#[test]
fn the_agent_box_gets_paths_that_go_along_with_the_question() {
    let mut desk = desk(&[]);
    let files = desk.outside(&["a.pdf", "b.pdf"]);
    desk.take(Target::Agent, files);
    assert_eq!(desk.os.files_for_agent().unwrap(), ["Downloads/a.pdf", "Downloads/b.pdf"]);
    assert_eq!(desk.os.files_for_agent(), None, "only once");
}

#[test]
fn an_app_with_folders_of_its_own_gets_the_copies_there() {
    let mut desk = desk(&[]);
    let limited = CLAIMS.replace("app = {", r#"app = { folders = { "claims" },"#);
    desk.os.open_app_from_source(agent(), "claims", &limited).unwrap();
    desk.drop_in("claims", &["taxi.pdf"]);
    assert_eq!(desk.model("claims")["got"], json!(["claims/taxi.pdf"]));
}

#[test]
fn in_a_workspace_they_stay_in_its_folder() {
    let mut desk = desk(&[]);
    desk.os("os.new_space", json!({ "name": "Trip" }));
    desk.claims();
    desk.drop_in("claims", &["taxi.pdf"]);
    assert_eq!(desk.model("claims")["got"], json!(["Downloads/taxi.pdf"]), "as the app sees it");
    assert!(!desk.there("Downloads") && !desk.there("Downloads/taxi.pdf"));
}

#[test]
fn a_window_can_not_take_files_with_a_message_to_the_os() {
    for id in ["os.delete_app", ""] {
        let mut desk = desk(&[]);
        let code = CLAIMS.replace(r#"id = "add""#, &format!("id = {id:?}"));
        let opened = desk.os.open_app_from_source(agent(), "claims", &code);
        let shown = opened.map(|id| desk.text(&id));
        let is_refused = shown.as_ref().map_or(true, |text| text.contains("can't be shown"));
        assert!(is_refused, "{shown:?}");
    }
}

#[test]
fn no_script_chooses_the_folder() {
    let mut desk = desk(&[]);
    let code = CLAIMS.replace(r#"id = "add","#, r#"id = "add", folder = "notes","#);
    let error = desk.os.open_app_from_source(agent(), "claims", &code).unwrap_err().to_string();
    assert!(error.contains("no field `folder`"), "{error}");
}

#[test]
fn files_go_into_the_letter_that_somebody_writes_also_before_its_first_save() {
    let mut post = post();
    let files = post.desk.outside(&["a.pdf", "b.pdf"]);
    post.click("write");
    post.desk.os.take_in(Target::Window(MAIL.into()), files);
    post.wait();
    let office = post.office();
    let mut names: Vec<_> = office.drafts[0].files.iter().map(|file| file.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["a.pdf", "b.pdf"]);
}

#[test]
fn files_do_not_go_into_another_letter() {
    let mut post = post();
    let files = post.desk.outside(&["a.pdf"]);
    post.click("write");
    post.desk.os.take_in(Target::Window(MAIL.into()), files);
    // The copies are not there yet.
    post.click("throw_away");
    post.click("write");
    post.wait();
    assert!(post.office().drafts.iter().all(|draft| draft.files.is_empty()));
    assert!(post.desk.there("Downloads/a.pdf"), "but they are not lost");
}
