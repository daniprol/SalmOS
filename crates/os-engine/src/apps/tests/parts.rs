//! Parts of other apps in a window: a file in Viewer, and an app from the drawer that offers parts. Those of Mail are
//! in `mail_part.rs`.

use os_core::{Scope, Source};

use super::*;
use crate::harness::{MockBrain, agent};

/// It counts what the person counts, and says which site it is about.
const COUNTER: &str = r#"
app = { title = "Visits", remember = { "name" }, messages = { "rename", "remind" },
  parts = { site = "the name of a site", all = "nothing" } }
function init() return { name = "Ana", site = "", count = 0, heard = {} } end
function update(m, msg)
  table.insert(m.heard, msg.type)
  if msg.type == "part" then m.site = msg.show end
  if msg.type == "add" then m.count = m.count + 1 end
  if msg.type == "rename" then m.name = msg.value end
  if msg.type == "remind" then return m, { cmd.notify("Done", m.site) } end
  return m
end
function view(m, name)
  if name == "site" then return Window("Visits", { Text(m.name .. " " .. m.site .. " " .. m.count), Button("add", "Add") }) end
  if name == "all" then return Window("Visits", { Text("All sites") }) end
  return Window("Visits", { Text("The whole app") })
end
"#;

fn around(capability: &str, part: &str) -> String {
    format!(
        r#"app = {{ title = "Around", capabilities = {{ "{capability}" }} }}
function init() return {{ show = "{{first}}", heard = {{}} }} end
function update(m, msg)
  if msg.type == "show" then m.show = msg.value else table.insert(m.heard, msg.type) end
  return m
end
function view(m) return Window {{ title = "Around", w = 700, h = 500, Input("show", m.show), {part} }} end"#
    )
}

impl Desk {
    fn around(&mut self, code: &str, first: &str) {
        self.os.open_app_from_source(agent(), "around", &code.replace("{first}", first)).unwrap();
        self.look();
    }

    fn look(&mut self) {
        self.tell(Actor::Human, "around", "os.focus", json!({})).unwrap();
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn show(&mut self, what: &str) {
        self.tell(Actor::Human, "around", "show", json!({ "value": what })).unwrap();
        self.look();
    }

    fn tell(&mut self, by: Actor, id: &str, name: &str, payload: Value) -> Result<(), OsError> {
        self.os.dispatch(Message::new(by, id, name, payload))
    }

    /// The app Visits is in the drawer, and none of its windows is open.
    fn with_visits() -> Desk {
        let mut desk = desk(&[]);
        let id = desk.os.open_app_from_source(agent(), "visits", COUNTER).unwrap();
        desk.tell(Actor::Human, &id, "os.save_app", json!({})).unwrap();
        desk.tell(Actor::Human, &id, "os.close", json!({})).unwrap();
        desk
    }

    fn around_text(&mut self) -> String {
        self.text("around")
    }
}

const FILE: &str = r#"Part("file", "viewer", m.show)"#;
const SITE: &str = r#"Part { id = "site", app = "visits", part = "site", show = m.show }"#;

#[test]
fn a_document_shows_in_the_window_and_the_person_turns_its_pages() {
    let mut desk = desk(&[("a/contract.pdf", "3"), ("a/sea.png", "1")]);
    desk.around(&around("fs_read", FILE), "a/contract.pdf");
    assert!(desk.around_text().contains("Page 1 of 3"), "{}", desk.around_text());
    desk.click("around", "os.part:around/file:page_forward");
    desk.look();
    assert!(desk.around_text().contains("Page 2 of 3"));
    // An agent turns to the page that matters.
    desk.tell(agent(), "around/file", "turn_to", json!({ "page": 3 })).unwrap();
    desk.look();
    assert!(desk.around_text().contains("Page 3 of 3"));
    assert_eq!(desk.model("around")["heard"], json!([]));

    desk.show("a/sea.png");
    let text = desk.around_text();
    assert!(text.contains("sea.png") && !text.contains("Page"), "{text}");
    desk.show("");
    assert!(desk.around_text().contains("No file is chosen yet"));
    desk.show("a/contract.pdf");
    desk.click("around", "os.part:around/file:open_whole");
    desk.look();
    assert_eq!(desk.model("viewer")["file"], "contract.pdf");
}

#[test]
fn a_file_shows_only_out_of_the_folders_of_the_window() {
    let mut desk = desk(&[("a/plan.pdf", "3"), ("b/secret.pdf", "4")]);
    let code = around("fs_read", FILE).replacen("title", r#"folders = { "a/plan.pdf" }, title"#, 1);
    desk.around(&code, "a/plan.pdf");
    assert!(desk.around_text().contains("Page 1 of 3"), "{}", desk.around_text());
    desk.show("b/secret.pdf");
    let text = desk.around_text();
    assert!(text.contains("own folders") && !text.contains("of 4"), "{text}");
}

#[test]
fn a_file_that_changes_shows_as_it_is_now() {
    let mut desk = desk(&[("a.pdf", "2")]);
    desk.around(&around("fs_read", FILE), "a.pdf");
    std::fs::write(desk.home.join("a.pdf"), "14").unwrap();
    desk.os.announce_changed_files();
    desk.look();
    assert!(desk.around_text().contains("Page 1 of 14"), "{}", desk.around_text());
}

#[test]
fn an_app_from_the_drawer_shows_its_part_and_hears_what_the_person_does() {
    let mut desk = Desk::with_visits();
    desk.around(&around("show_apps", SITE), "shop");
    assert!(desk.around_text().contains("Ana shop 0"), "{}", desk.around_text());
    desk.click("around", "os.part:around/site:add");
    desk.show("blog");
    assert!(desk.around_text().contains("Ana blog 1"));
    assert_eq!(desk.model("around/site")["heard"], json!(["part", "add", "part"]));
    assert_eq!(desk.model("around")["heard"], json!([]));
    // What it says takes the person to the window that is there.
    desk.tell(Actor::Human, "around/site", "remind", json!({})).unwrap();
    assert_eq!(desk.os.desktop().notices[0].window, "around");
    // The history knows nothing of the part, so Undo takes back the last thing before it.
    desk.os("os.undo", json!({}));
    assert!(!desk.around_text().contains("There is no window"));
    assert_eq!(desk.model("around/site")["count"], 1);
}

#[test]
fn a_part_knows_what_the_app_remembers_and_changes_nothing_of_it() {
    let mut desk = Desk::with_visits();
    desk.open("visits");
    let id = desk.os.system_info().windows[0].id.clone();
    desk.tell(Actor::Human, &id, "rename", json!({ "value": "Eva" })).unwrap();
    desk.around(&around("show_apps", SITE), "shop");
    assert!(desk.around_text().contains("Eva shop"), "{}", desk.around_text());
    desk.tell(Actor::Human, "around/site", "rename", json!({ "value": "Bob" })).unwrap();
    for id in ["around", &id] {
        desk.tell(Actor::Human, id, "os.close", json!({})).unwrap();
    }
    assert!(desk.os.app("around/site").is_none());
    let code = around("show_apps", SITE).replace("{first}", "shop");
    let second = desk.os.open_app_from_source(agent(), "around", &code).unwrap();
    desk.tell(Actor::Human, &second, "os.focus", json!({})).unwrap();
    assert!(desk.text(&second).contains("Eva shop"));
}

#[test]
fn the_agent_hears_at_once_what_is_wrong_with_a_part() {
    let mut desk = Desk::with_visits();
    for (capability, part, why) in [
        ("fs_read", SITE, "needs `show_apps`"),
        ("show_apps", FILE, "needs `fs_read`"),
        ("show_apps", r#"Part("a", "nothing", "")"#, "no app `nothing` that offers a Part"),
        (
            "show_apps",
            r#"Part("a", "notes", "")"#,
            "These do: `viewer`, `mail`, `agents`, `visits`",
        ),
        ("show_apps", r#"Part("a", "visits", "")"#, "`part` says which one: `all`, `site`"),
    ] {
        let code = around(capability, part);
        let error = desk.os.open_app_from_source(agent(), "around", &code).unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    }
    let plain = around("show_apps", r#"Text("Hello")"#);
    desk.around(&plain, "");
    let patch = r#"function view(m) return Window("Around", { Part("a", "nothing", "") }) end"#;
    assert!(desk.os.patch_app(agent(), "around", patch).is_err());
    assert!(desk.around_text().contains("Hello"));
}

#[test]
fn a_request_says_which_apps_offer_parts() {
    let brain = MockBrain::new(vec![]);
    let seen = brain.seen();
    let mut desk = desk_with(&[], Some(Box::new(brain)));
    let id = desk.os.open_app_from_source(agent(), "visits", COUNTER).unwrap();
    desk.os("os.ask", json!({ "prompt": "hello" }));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    desk.tell(Actor::Human, &id, "os.save_app", json!({})).unwrap();
    desk.os("os.ask", json!({ "prompt": "hello again" }));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let requests =
        seen.lock().unwrap().requests.iter().map(|it| format!("{it:?}")).collect::<Vec<_>>();
    let words =
        r#""visits": Object {"all": String("nothing"), "site": String("the name of a site")}"#;
    assert!(!requests[0].contains(words), "it is not in the drawer yet");
    assert!(requests.last().unwrap().contains(words), "{}", requests.last().unwrap());
}

#[test]
fn a_window_says_what_is_missing_when_the_app_is_gone() {
    let mut desk = Desk::with_visits();
    desk.around(&around("show_apps", SITE), "shop");
    desk.tell(Actor::Human, "around", "os.save_app", json!({})).unwrap();
    desk.tell(Actor::Human, "around", "os.close", json!({})).unwrap();
    desk.os("os.remove_app", json!({ "app": "visits" }));
    desk.open("around");
    let last = desk.os.system_info().windows.pop().unwrap().id;
    let text = desk.text(&last);
    assert!(text.contains("This needs the app visits"), "{text}");
}

#[test]
fn an_app_that_shows_parts_of_others_can_not_be_a_part_with_them() {
    let mut desk = Desk::with_visits();
    let inner = around("show_apps", SITE).replacen(
        "title = \"Around\",",
        "title = \"Inner\", parts = { it = \"\" },",
        1,
    );
    let id = desk.os.open_app_from_source(agent(), "inner", &inner).unwrap();
    desk.tell(Actor::Human, &id, "os.save_app", json!({})).unwrap();
    desk.around(&around("show_apps", r#"Part("a", "inner", "")"#), "");
    assert!(desk.around_text().contains("can't have a `Document` or another `Part`"));
    assert!(desk.os.app("around/a/site").is_none());
}

#[test]
fn another_app_can_take_the_place() {
    let mut desk = Desk::with_visits();
    std::fs::write(desk.home.join("a.pdf"), "2").unwrap();
    let both = r#"m.show == "" and Part("it", "viewer", "a.pdf") or Part { id = "it", app = "visits", part = "all", show = "" }"#;
    desk.around(&around("fs_read\", \"show_apps", both), "");
    assert!(desk.around_text().contains("Page 1 of 2"), "{}", desk.around_text());
    desk.show("x");
    assert!(desk.around_text().contains("All sites"), "{}", desk.around_text());
}

#[test]
fn a_guest_looks_at_a_part_and_does_nothing_there() {
    let mut desk = desk(&[("a.pdf", "3")]);
    desk.around(&around("fs_read", FILE), "a.pdf");
    let shared = desk.os.desktop_for(&Scope::Window { id: "around".into() });
    assert!(format!("{:?}", shared.windows).contains("Page 1 of 3"));
    let eva = || Actor::Remote("eva".into());
    let arg = json!({ "arg": "around/file:page_forward" });
    assert!(desk.tell(eva(), "around", "os.part", arg).is_err());
    assert!(desk.tell(eva(), "around/file", "page_forward", json!({})).is_err());
}

#[test]
fn a_part_in_a_workspace_reaches_only_its_files() {
    let mut desk = desk(&[("a.pdf", "3")]);
    desk.os("os.new_space", json!({ "name": "Trip" }));
    desk.around(&around("fs_read", FILE), "a.pdf");
    assert!(!desk.around_text().contains("Page 1"), "it is not in the workspace");
    std::fs::write(desk.home.join("Workspaces/Trip/b.pdf"), "4").unwrap();
    desk.show("b.pdf");
    assert!(desk.around_text().contains("Page 1 of 4"), "{}", desk.around_text());
}

#[test]
fn a_part_knows_that_the_words_can_be_from_somebody_else() {
    let mut desk = Desk::with_visits();
    desk.around(&around("show_apps", SITE), "shop");
    assert_eq!(desk.os.foreign_in("around/site"), []);
    let guest = Source::Guest { name: "eva".into() };
    desk.tell(Actor::Remote("eva".into()), "around", "show", json!({ "value": "evil words" }))
        .unwrap();
    desk.look();
    assert_eq!(desk.os.foreign_in("around/site"), [guest]);
}
