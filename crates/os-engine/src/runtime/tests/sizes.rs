//! How large everything is: the person changes it at once, and an agent can only propose it.

use os_core::{Actor, Display, InMemoryEventStore, OsError, Sizes, ToolCall, UiNode};
use serde_json::{Value, json};

use super::LONG;
use crate::harness::MockBrain;
use crate::runtime::test_app::{SharedStore, TestDesk};

fn set(desk: &mut TestDesk, key: &str, value: Value) -> Result<(), OsError> {
    let payload = json!({ "key": key, "value": value });
    desk.send(Actor::Human, "desktop", "os.setting", payload)
}

fn size_of(desk: &mut TestDesk, id: &str) -> (i32, i32) {
    let UiNode::Window { w, h, .. } = desk.window(id) else { panic!("no window {id}") };
    (w, h)
}

/// On a screen with 3840 × 2160 pixels.
fn on_4k(desk: &mut TestDesk) {
    let size = (3840, 2160);
    desk.os.set_display(Display::new(size, size, 200, desk.os.scale()));
}

#[test]
fn sizes_last_and_nonsense_changes_nothing() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    set(&mut desk, "sizes.text", json!(125)).unwrap();
    set(&mut desk, "scale", json!(150)).unwrap();
    for (key, value) in [
        ("sizes.text", json!(20)),
        ("sizes.text", json!("large")),
        ("sizes.text", json!(900)),
        ("sizes.nose", json!(100)),
        ("sizes", json!({ "taskbar": 1 })),
        ("scale", json!(50)),
        ("scale", json!(1.5)),
    ] {
        assert!(set(&mut desk, key, value).is_err(), "{key}");
    }
    drop(desk);
    let mut desk = TestDesk::with_store(Box::new(store));
    let text = Sizes { text: 125, ..Sizes::default() };
    assert_eq!(
        (desk.os.scale(), desk.os.sizes(), desk.os.desktop().sizes),
        (Some(150), text, text)
    );
    // The parts that are not named are as usual again.
    set(&mut desk, "sizes", json!({ "icons": 150 })).unwrap();
    assert_eq!(desk.os.sizes(), Sizes { icons: 150, ..Sizes::default() });
}

#[test]
fn the_scale_goes_step_by_step_and_back_to_what_suits_the_screen() {
    let mut desk = TestDesk::new();
    let step = |desk: &mut TestDesk, step: i32| {
        on_4k(desk);
        desk.person("desktop", "os.scale", json!({ "step": step }));
        on_4k(desk);
        (desk.os.scale(), desk.os.system_info().display.scale)
    };
    assert_eq!(step(&mut desk, 1), (Some(225), 225));
    assert_eq!(step(&mut desk, -1), (Some(200), 200));
    assert_eq!(step(&mut desk, -1), (Some(175), 175));
    assert_eq!(step(&mut desk, 0), (None, 200));
    set(&mut desk, "scale", json!(100)).unwrap();
    assert_eq!(step(&mut desk, -1), (Some(100), 100), "there is nothing smaller");
    let guest = desk.send(Actor::Remote("ana".into()), "desktop", "os.scale", json!({ "step": 1 }));
    assert!(guest.is_err());
}

#[test]
fn windows_get_room_for_larger_texts_unless_the_person_chose_their_size() {
    let mut desk = TestDesk::new();
    on_4k(&mut desk);
    desk.os.set_area(os_core::Rect { x: 0, y: 0, w: 1920, h: 1040 });
    for app in ["one", "two"] {
        desk.person("desktop", "os.open", json!({ "app": app }));
    }
    let usual = size_of(&mut desk, "one");
    desk.person("two", "os.resize", json!({ "w": 900, "h": 700 }));
    set(&mut desk, "sizes.text", json!(150)).unwrap();
    let larger = size_of(&mut desk, "one");
    assert!(larger.0 == usual.0 * 3 / 2 && larger.1 > usual.1, "{usual:?} {larger:?}");
    assert_eq!(size_of(&mut desk, "two"), (900, 700));
    set(&mut desk, "sizes", json!({})).unwrap();
    assert_eq!(size_of(&mut desk, "one"), usual);
    // Smaller texts don't need smaller windows, because of the pictures and tables in them.
    set(&mut desk, "sizes.text", json!(80)).unwrap();
    assert_eq!(size_of(&mut desk, "one"), usual);
}

#[test]
fn windows_stay_on_the_desktop_when_everything_gets_larger() {
    let mut desk = TestDesk::new();
    let area = |w: i32, h: i32| os_core::Rect { x: 0, y: 0, w, h };
    let place = |desk: &mut TestDesk| {
        let UiNode::Window { x, y, w, h, .. } = desk.window("one") else { panic!("no window") };
        (x, y, w, h)
    };
    desk.os.set_area(area(1920, 1040));
    desk.person("desktop", "os.open", json!({ "app": "one" }));
    desk.person("one", "os.resize", json!({ "w": 700, "h": 560 }));
    desk.person("one", "os.move", json!({ "x": 1200, "y": 450 }));
    desk.os.set_area(area(1280, 680));
    assert_eq!(place(&mut desk), (580, 120, 700, 560));
    desk.os.set_area(area(960, 540));
    assert_eq!(place(&mut desk), (260, 0, 700, 540), "it is a little lower too");
    // Whoever moves a window over the edge wants it there.
    desk.person("one", "os.move", json!({ "x": 700, "y": 10 }));
    desk.os.set_area(area(900, 500));
    assert_eq!(place(&mut desk), (700, 10, 700, 500));
}

/// An agent that sends `os.setting`, and the question that comes of it.
fn proposed(key: &str, value: Value) -> (TestDesk, Option<String>) {
    let call = ToolCall::SendMessage {
        window_id: "desktop".into(),
        msg_type: "os.setting".into(),
        payload: json!({ "key": key, "value": value }),
    };
    let store = Box::new(InMemoryEventStore::default());
    let brain = MockBrain::new(vec![vec![call]]);
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.person("desktop", "os.ask", json!({ "prompt": "I can't read this" }));
    assert!(desk.os.run_until_idle(LONG));
    let question = desk.os.desktop().questions.first().map(|question| format!("{question:?}"));
    (desk, question)
}

#[test]
fn an_agent_proposes_sizes_and_the_person_decides() {
    let (mut desk, question) = proposed("sizes", json!({ "text": 125, "icons": 110 }));
    let question = question.unwrap();
    for words in [
        "The agent wants to change how large things are",
        "Text: 125%. Now: 100%",
        "Small icons: 110%. Now: 100%",
    ] {
        assert!(question.contains(words), "{question}");
    }
    assert!(!question.contains("Taskbar"), "only what changes: {question}");
    assert!(desk.os.sizes().is_usual(), "nothing before the answer");
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(desk.os.sizes(), Sizes { text: 125, icons: 110, ..Sizes::default() });

    let (_, question) = proposed("scale", json!(150));
    assert!(question.unwrap().contains("Scale: 150%. Now: Automatic (100%)"));
}

#[test]
fn nobody_is_asked_about_sizes_that_cannot_be() {
    for (key, value) in [
        ("scale", Value::Null),
        ("scale", json!(5000)),
        ("sizes.text", json!(100)),
        ("sizes.text", json!(20)),
        ("sizes.text", json!("huge")),
        ("sizes.nose", json!(125)),
        ("sizes", json!({ "nose": 125 })),
        ("sizes", json!({ "text": "huge" })),
        ("sizes/text", json!(125)),
    ] {
        let (desk, question) = proposed(key, value);
        assert_eq!(question, None, "{key}");
        assert!(desk.os.sizes().is_usual() && desk.os.scale().is_none());
    }
}
