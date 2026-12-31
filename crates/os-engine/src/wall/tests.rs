use os_core::{Actor, AppInfo, ChangeKind};
use serde_json::json;

use super::*;
use crate::runtime::test_app::TestDesk;

/// Crashes at the message `crash`, and in its view while its model has `"broken": true`.
struct Shaky {
    model: Value,
    is_system_app: bool,
}

impl App for Shaky {
    fn id(&self) -> &str {
        "shaky"
    }
    fn title(&self) -> &str {
        "Shaky"
    }
    fn state_json(&self) -> Value {
        self.model.clone()
    }
    fn available_messages(&self) -> Vec<String> {
        ["set", "crash"].map(String::from).to_vec()
    }
    fn update(&mut self, msg: Message) -> Vec<Command> {
        self.model = msg.payload;
        assert!(msg.msg_type != "crash", "no luck");
        Vec::new()
    }
    fn view(&self) -> UiNode {
        assert!(self.model["broken"] != true, "nothing to show");
        UiNode::window("Shaky", vec![UiNode::text(self.model.to_string(), TextStyle::Normal)])
    }
    fn apply_lua_patch(&mut self, _: &str) -> Result<(), OsError> {
        panic!("no patches")
    }
    fn snapshot(&self) -> AppState {
        let model = if self.is_system_app { json!({}) } else { self.model.clone() };
        AppState { model, patches: Vec::new() }
    }
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.model = state.model.clone();
        Ok(())
    }
}

fn new(is_system_app: bool) -> Result<Box<dyn App>, OsError> {
    Ok(Box::new(Shaky { model: json!({}), is_system_app }))
}

fn shaky(is_system_app: bool) -> Box<dyn App> {
    walled(Rc::new(move || new(is_system_app))).unwrap()
}

fn desk() -> TestDesk {
    let mut desk = TestDesk::new();
    let (id, title) = ("shaky".into(), "Shaky".into());
    let info = AppInfo {
        id,
        title,
        icon: IconName::File,
        has_card: false,
        parts: Default::default(),
        tells: Default::default(),
    };
    desk.os.registry.add(info, Box::new(|| new(false)), false);
    desk.open("one");
    desk.open("shaky");
    desk.person("shaky", "set", json!({ "words": "mine" }));
    desk
}

#[test]
fn a_crash_takes_back_one_message_and_nothing_else() {
    let mut desk = desk();
    let error = desk.send(Actor::Human, "shaky", "crash", json!({ "words": "gone" })).unwrap_err();
    assert!(error.to_string().contains("no luck"), "{error}");
    assert_eq!(desk.model("shaky"), json!({ "words": "mine" }));
    assert!(format!("{:?}", desk.window("shaky")).contains("that step didn't happen: no luck"));

    desk.person("one", "add", json!({}));
    desk.person("shaky", "set", json!({ "words": "new" }));
    assert_eq!(desk.model("shaky"), json!({ "words": "new" }), "the app goes on");
    let steps = desk.os.history.part(0..desk.os.history.position());
    let of_app = steps.iter().filter(|it| it.window_id == "shaky");
    assert!(of_app.clone().all(|it| matches!(it.kind, ChangeKind::App { .. })));
    assert_eq!(of_app.count(), 2, "the crash is no step");
}

#[test]
fn an_app_that_cannot_show_itself_leaves_the_others_alone_until_undo() {
    let mut desk = desk();
    desk.person("shaky", "set", json!({ "broken": true }));
    assert!(format!("{:?}", desk.window("shaky")).contains("This app made a mistake"));
    assert!(format!("{:?}", desk.window("one")).contains("0 of 2"));
    desk.person("shaky", "os.undo", json!({}));
    assert!(format!("{:?}", desk.window("shaky")).contains("mine"));
}

#[test]
fn a_system_app_keeps_what_its_history_does_not_have() {
    let mut app = shaky(true);
    app.update(Message::new(Actor::Human, "shaky", "crash", json!({ "folder": "trips" })));
    assert!(app.crash().is_some());
    app.restore(&app.snapshot()).unwrap();
    assert_eq!((app.crash(), app.state_json()), (None, json!({ "folder": "trips" })));
}

#[test]
fn a_patch_that_crashes_is_an_error() {
    assert!(shaky(false).apply_lua_patch("").unwrap_err().to_string().contains("no patches"));
}
