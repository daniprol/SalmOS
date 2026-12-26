//! A person uses the picture of a web page, and an address line.

use super::*;

/// The picture has half as many pixels as it takes up on the screen.
fn at_page() -> Person {
    let picture = json!({
        "type": "bitmap_box", "id": "picture", "fit": "page",
        "w": 400, "h": 300, "pixels": vec![0; 400 * 300]
    });
    let tools = json!({ "type": "row", "children": [
        { "type": "input", "id": "address", "value": "a.org", "select_all": true }
    ] });
    let mut page = window("web", [20, 40, 400, 330], json!([tools, picture]));
    if let UiNode::Window { flush, .. } = &mut page {
        *flush = true;
    }
    person(vec![page])
}

fn touches(messages: &[Message]) -> Vec<Value> {
    let ours = messages.iter().filter(|message| message.msg_type == "os.touch");
    ours.map(|message| message.payload["touch"].clone()).collect()
}

#[test]
fn a_page_hears_how_large_it_is_only_once() {
    let mut person = at_page();
    let told = touches(&person.does(Input::MouseMove { x: 1, y: 1 }));
    assert!(told[0]["size"]["w"].as_u64() > Some(300), "{told:?}");
    assert_eq!(person.does(Input::MouseMove { x: 2, y: 2 }), []);
}

#[test]
fn a_page_gets_the_mouse_where_it_is_on_the_picture() {
    let mut person = at_page();
    let (x, y) = person.middle_of("web", "picture");
    person.does(Input::MouseMove { x, y });
    let sent = person.presses_mouse(x, y);
    assert_eq!(touches(&sent), [json!({ "press": { "x": 200, "y": 150, "clicks": 1 } })]);
    let sent = person.does(Input::MouseMove { x: x + 10, y });
    let moved = touches(&sent)[0]["drag"]["x"].as_i64().unwrap();
    assert!((210..230).contains(&moved), "{moved}");
    // The mouse was let go outside of the window, and the page has to know.
    assert!(touches(&person.releases_mouse(0, 0))[0]["release"].is_object());
    person.does(Input::MouseMove { x, y });
    let sent = person.does(Input::Wheel { dy: 60 });
    assert_eq!(touches(&sent), [json!({ "wheel": { "x": 200, "y": 150, "dy": 60 } })]);
}

#[test]
fn a_page_gets_the_keys_after_a_click_on_it() {
    let mut person = at_page();
    person.clicks("web", "picture");
    assert_eq!(touches(&person.types("a ")), [json!({ "text": "a" }), json!({ "text": " " })]);
    for (key, name) in [(Key::Enter, "enter"), (Key::Tab, "tab"), (Key::PageDown, "pagedown")] {
        assert_eq!(touches(&person.presses(key)), [json!({ "key": name })]);
    }
    assert_eq!(touches(&person.presses_ctrl(Key::Char('a'))), [json!({ "key": "ctrl+a" })]);
    person.controller.clipboard = "from elsewhere".into();
    let pasted = touches(&person.presses_ctrl(Key::Char('v')));
    assert_eq!(pasted, [json!({ "text": "from elsewhere" })]);
    // The shortcuts of SalmOS come first.
    person.presses_ctrl(Key::Char('k'));
    assert!(person.view().is_asking());
}

#[test]
fn the_first_click_selects_an_address_to_replace_it() {
    let mut person = at_page();
    person.clicks("web", "picture");
    person.clicks("web", "address");
    assert_sent(&person.types("b"), &[r#"web address {"value":"b"}"#]);
    person.app_sets("web", "address", "b");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"web address {"submit":true,"value":"b"}"#]);
    // The page has the final word on its address.
    person.app_sets("web", "address", "https://b.org/");
    person.clicks("web", "address");
    assert_sent(&person.types("c"), &[r#"web address {"value":"c"}"#]);
    person.app_sets("web", "address", "c");
    person.clicks("web", "address");
    let sent = person.types("d");
    assert!(!format!("{sent:?}").contains(r#""value":"d""#), "the second click is for a place");
}
