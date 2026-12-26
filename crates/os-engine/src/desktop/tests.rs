use std::time::Duration;

use os_core::{Actor, Command, InMemoryEventStore, OsError, Rect, ShellMode, UiNode};
use serde_json::{Value, json};

use super::Hint;
use crate::harness::MockBrain;
use crate::runtime::test_app::TestDesk;

fn rect(window: &UiNode) -> (i32, i32, i32, i32) {
    match window {
        UiNode::Window { x, y, w, h, .. } => (*x, *y, *w, *h),
        _ => panic!("not a window"),
    }
}

#[test]
fn windows_open_in_front_with_their_own_ids() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("one");
    let message = json!({ "msg_type": "type", "payload": { "value": "hello" } });
    desk.person("desktop", "os.open", json!({ "arg": "two", "message": message }));
    assert_eq!(desk.model("two")["text"], "hello");

    let desktop = desk.os.desktop();
    let ids: Vec<_> = desktop.windows.iter().filter_map(UiNode::id).collect();
    assert_eq!(ids, ["one", "one-2", "two"]);
    assert_eq!(desktop.focused.as_deref(), Some("two"));
    assert_ne!(rect(&desktop.windows[0]), rect(&desktop.windows[1]));

    desk.person("one", "os.focus", json!({}));
    desk.person("one", "os.minimize", json!({}));
    let desktop = desk.os.desktop();
    assert_eq!((desktop.windows.len(), desktop.focused.as_deref()), (2, Some("two")));
    desk.person("one", "os.focus", json!({}));
    assert_eq!(desk.os.desktop().focused.as_deref(), Some("one"));
}

#[test]
fn new_windows_leave_the_title_bars_of_the_others_visible() {
    let mut desk = TestDesk::new();
    for _ in 0..4 {
        desk.open("one");
    }
    let places = |desk: &mut TestDesk| -> Vec<(i32, i32)> {
        let windows = desk.os.desktop().windows;
        windows.iter().map(rect).map(|(x, y, ..)| (x, y)).collect()
    };
    // The windows are 200 wide and 120 high. The second one is at the other end of the line.
    assert_eq!(places(&mut desk), [(188, 20), (396, 80), (292, 50), (240, 35)]);
    desk.person("one", "os.close", json!({}));
    desk.open("one");
    assert_eq!(places(&mut desk).last(), Some(&(188, 20)), "the free place is used again");
}

#[test]
fn an_open_app_can_be_used_again() {
    let mut desk = TestDesk::new();
    let open = |desk: &mut TestDesk, text: &str| {
        let message = json!({ "msg_type": "type", "payload": { "value": text } });
        let payload = json!({ "app": "one", "reuse": true, "message": message });
        desk.person("desktop", "os.open", payload);
    };
    open(&mut desk, "first");
    desk.open("two");
    desk.person("one", "os.minimize", json!({}));
    open(&mut desk, "second");
    let desktop = desk.os.desktop();
    assert_eq!((desktop.windows.len(), desktop.focused.as_deref()), (2, Some("one")));
    assert_eq!(desk.model("one")["text"], "second");
}

#[test]
fn agents_can_close_only_the_apps_that_they_made() {
    let mut desk = TestDesk::new();
    let agent = Actor::Agent("claude".into());
    desk.open("one");
    let source = r#"{ "type": "separator" }"#;
    desk.os.open_app_from_source(agent.clone(), "timer", source).unwrap();
    let refused = desk.send(agent.clone(), "one", "os.close", json!({})).unwrap_err();
    assert!(refused.to_string().contains("ask them to close it"), "{refused}");
    desk.send(agent, "timer", "os.close", json!({})).unwrap();
    assert_eq!(desk.os.desktop().windows.len(), 1);
}

#[test]
fn a_window_can_always_be_reached() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.person("one", "os.move", json!({ "x": -5000, "y": -5000 }));
    assert_eq!(rect(&desk.window("one")), (-128, 0, 200, 120));
    desk.person("one", "os.move", json!({ "x": 5000, "y": 5000 }));
    assert_eq!(rect(&desk.window("one")), (1208, 656, 200, 120));
    desk.person("one", "os.resize", json!({ "w": 1, "h": 1 }));
    assert_eq!(rect(&desk.window("one")), (1208, 656, 200, 120));
    desk.os.set_area(Rect { x: 0, y: 0, w: 320, h: 200 });
    assert_eq!(rect(&desk.window("one")), (248, 172, 200, 120));
}

#[test]
fn zoom_goes_back_to_the_old_place() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let before = rect(&desk.window("one"));
    desk.person("one", "os.zoom", json!({}));
    assert_eq!(rect(&desk.window("one")), (0, 0, 1280, 684));
    desk.person("one", "os.zoom", json!({}));
    assert_eq!(rect(&desk.window("one")), before);
}

#[test]
fn a_window_fills_half_of_the_desktop_also_when_that_changes_its_size() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let before = rect(&desk.window("one"));
    let mut snap = |side: &str| {
        desk.person("one", "os.snap", json!({ "side": side }));
        rect(&desk.window("one"))
    };
    assert_eq!(snap("left"), (0, 0, 640, 684));
    assert_eq!(snap("right"), (640, 0, 640, 684));
    assert_eq!(snap("right"), before, "the second time it goes back");
    snap("left");
    desk.os.set_area(Rect { x: 0, y: 0, w: 1921, h: 1080 });
    assert_eq!(rect(&desk.window("one")), (0, 0, 960, 1080));
    desk.person("one", "os.zoom", json!({}));
    assert_eq!(rect(&desk.window("one")), (0, 0, 1921, 1080));
    desk.person("one", "os.zoom", json!({}));
    assert_eq!(rect(&desk.window("one")), before);
    desk.person("one", "os.snap", json!({ "side": "left" }));
    desk.person("one", "os.move", json!({ "x": 30, "y": 40 }));
    desk.os.set_area(Rect { x: 0, y: 0, w: 1280, h: 684 });
    assert_eq!(rect(&desk.window("one")), (30, 40, 960, 684), "moved, so it is a normal window");
    assert!(desk.send(Actor::Human, "one", "os.snap", json!({ "side": "top" })).is_err());
}

#[test]
fn undo_brings_back_the_place_of_a_window_that_an_agent_put_aside() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let before = rect(&desk.window("one"));
    let agent = Actor::Agent("claude".into());
    desk.send(agent, "one", "os.snap", json!({ "side": "left" })).unwrap();
    assert_eq!(rect(&desk.window("one")), (0, 0, 640, 684));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(rect(&desk.window("one")), before);
    desk.os.set_area(Rect { x: 0, y: 0, w: 1000, h: 684 });
    assert_eq!(rect(&desk.window("one")), before, "it is a normal window again");
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(rect(&desk.window("one")), (0, 0, 500, 684));
}

#[test]
fn the_desktop_has_a_bar_and_icons() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let desktop = desk.os.desktop();
    let icons: Vec<_> = desktop.icons.iter().filter_map(UiNode::id).collect();
    assert_eq!(icons, ["os.open:one", "os.open:two", "os.open:weak"]);
    let bar = serde_json::to_value(desktop.bar.unwrap()).unwrap();
    assert_eq!(bar["type"], "row");
    assert_eq!(bar["children"][0]["content"], "0 of 1", "the bar observes the open windows");
}

#[test]
fn the_bar_controls_the_desktop_without_filling_the_history() {
    let mut desk = TestDesk::new();
    let payload = json!({ "id": "win95" });
    desk.run("os_bar", Command::Send { window_id: None, msg_type: "os.theme".into(), payload });
    assert_eq!(desk.os.desktop().theme, "win95");
    desk.person("os_bar", "add", json!({}));
    assert!(desk.send(Actor::Human, "desktop", "os.undo", json!({})).is_err());
}

#[test]
fn errors_and_hints_come_after_the_app() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.os.set_error("one", Some("it broke\nin line 7".into()));
    let hint = Hint { label: "Add one".into(), msg_type: "add".into(), payload: json!({}) };
    desk.os.set_hint("one", Some(hint));

    let window = serde_json::to_value(desk.window("one")).unwrap();
    let children = window["children"].as_array().unwrap();
    let types: Vec<_> = children.iter().map(|child| child["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["text", "row", "button"]);
    let error = children[1]["children"].as_array().unwrap();
    assert_eq!(error[0]["content"], "it broke…", "only the first line");
    assert_eq!(error[1]["id"], "os.dismiss_error", "nobody is there to fix it");
    assert_eq!(children[2]["id"], "os.accept_ghost");
}

#[test]
fn a_hint_that_nobody_wants_goes_away() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let hint = Hint { label: "Add one".into(), msg_type: "add".into(), payload: json!({}) };
    desk.os.set_hint("one", Some(hint));
    let is_there = |desk: &mut TestDesk| desk.window("one").find("os.accept_ghost").is_some();
    desk.now.set(desk.now.get() + 19_000);
    desk.os.tick();
    assert!(is_there(&mut desk));
    desk.now.set(desk.now.get() + 1_000);
    assert!(desk.os.tick(), "the screen has to show it");
    assert!(!is_there(&mut desk));
}

#[test]
fn an_accepted_hint_has_the_rights_of_an_agent() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let commands = [Command::RunShell {
        command: "echo hi".into(),
        ask_first: false,
        network: false,
        mode: ShellMode::Quick,
    }];
    let payload = json!({ "commands": commands });
    let hint = Hint { label: "Summarize".into(), msg_type: "run".into(), payload };
    desk.os.set_hint("one", Some(hint));

    let agent = Actor::Agent("claude".into());
    let accepted = desk.send(agent, "one", "os.accept_ghost", json!({}));
    assert!(matches!(accepted, Err(OsError::Denied(_))));
    desk.person("one", "os.accept_ghost", json!({}));
    assert_eq!(desk.question().unwrap().1, "agent:hint");
    assert!(desk.window("one").find("os.accept_ghost").is_none());
}

#[test]
fn requests_and_the_fix_button_reach_the_agent() {
    let brain = MockBrain::new(vec![]);
    let seen = brain.seen();
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("one");
    let ask = json!({ "value": "add a clock", "target": "add" });
    desk.person("one", "os.ask", ask);
    desk.os.set_error("one", Some("it broke".into()));
    desk.person("one", "os.fix", json!({}));
    assert!(desk.window("one").find("os.dismiss_error").is_none());
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let requests = &seen.lock().unwrap().requests;
    assert_eq!(requests[0].prompt, "add a clock");
    assert_eq!(requests[0].target.as_deref(), Some("add"));
    assert_eq!(requests[1].prompt, "Fix the error of this window");
    assert_eq!(requests[1].input.as_deref(), Some("it broke"), "it may quote a program");
    assert!(desk.send(Actor::Human, "one", "os.ask", json!({ "value": " " })).is_err());
}

#[test]
fn closing_a_window_drops_its_questions() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.write("a.txt", "keep me");
    let delete = json!({ "commands": [Command::DeletePath { path: "a.txt".into() }] });
    desk.send(Actor::System, "one", "run", delete).unwrap();
    assert!(desk.question().is_some());
    desk.person("one", "os.close", json!({}));
    assert_eq!(desk.question(), None);
}

#[test]
fn a_first_message_cannot_smuggle_in_an_answer() {
    let mut desk = TestDesk::new();
    let message = json!({ "msg_type": "os.permit", "payload": { "arg": "1" } });
    let payload = json!({ "app": "one", "message": message });
    assert!(desk.send(Actor::Human, "desktop", "os.open", payload).is_err());
}

#[test]
fn a_view_with_a_fake_os_widget_is_replaced_by_an_error() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let fake = json!({ "type": "permission", "id": "", "actor": "", "action": "", "detail": "" });
    let state = os_core::AppState {
        model: json!({ "count": 0, "result": Value::Null }),
        patches: vec![fake.to_string()],
    };
    desk.os.windows.get_mut("one").unwrap().app.restore(&state).unwrap();

    let window = desk.window("one");
    assert!(matches!(window.children()[0], UiNode::Text { content, .. }
        if content.starts_with("This app can't be shown")));
    assert_eq!(window.children().len(), 1);
}

#[test]
fn the_version_grows_only_when_something_happens() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let version = desk.os.version();
    desk.os.desktop();
    desk.os.tick();
    assert_eq!(desk.os.version(), version);
    desk.person("one", "os.move", json!({ "x": 50, "y": 50 }));
    assert!(desk.os.version() > version);
}

/// An app that shows a line more with each click.
const LINES: &str = "app = { title = 'Lines', capabilities = {} }
function init() return { n = 1 } end
function update(m) m.n = m.n + 1 return m end
function view(m)
  local lines = {}
  for n = 1, m.n do lines[n] = Button { id = 'more', label = 'Line ' .. n } end
  return Window('Lines', lines)
end";

#[test]
fn a_window_grows_with_its_content_until_somebody_chooses_its_size() {
    let mut desk = TestDesk::new();
    desk.os.set_area(Rect { x: 0, y: 0, w: 1000, h: 500 });
    desk.os.open_app_from_source(Actor::Agent("claude".into()), "lines", LINES).unwrap();
    desk.person("lines", "os.move", json!({ "x": 200, "y": 300 }));
    let place = |desk: &mut TestDesk| rect(&desk.window("lines"));
    let first = place(&mut desk);

    desk.person("lines", "more", json!({}));
    let second = place(&mut desk);
    assert!(second.3 > first.3, "{second:?}");
    assert_eq!((second.0, second.1, second.2), (200, 300, first.2));
    for _ in 0..4 {
        desk.person("lines", "more", json!({}));
    }
    let (_, y, _, h) = place(&mut desk);
    assert!(y < 300 && y + h == 500, "it goes up at the lower edge: {y} {h}");
    for _ in 0..20 {
        desk.person("lines", "more", json!({}));
    }
    assert_eq!(place(&mut desk), (200, 0, first.2, 500), "never larger than the desktop");

    desk.person("lines", "os.resize", json!({ "w": 300, "h": 200 }));
    desk.person("lines", "more", json!({}));
    assert_eq!(place(&mut desk), (200, 0, 300, 200));
}
