use super::*;

#[test]
fn a_letter_goes_to_the_first_empty_input() {
    let mut person = notes_and_files();
    person.clicks("notes", "save");
    assert_sent(&person.types("x"), &[]);
    person.app_sets("notes", "title", "");
    assert_sent(
        &person.types("Hi"),
        &[r#"notes title {"value":"H"}"#, r#"notes title {"value":"Hi"}"#],
    );
    assert_eq!(person.view().focus, Some(key("notes", "title")));
}

fn calculator() -> Person {
    let keys = json!([
        { "type": "button", "id": "digit:7", "label": " 7 " },
        { "type": "button", "id": "digit:8", "label": " 8 ", "disabled": true },
        { "type": "button", "id": "clear", "label": "C" },
        { "type": "button", "id": "back", "label": "Del" },
        { "type": "button", "id": "equals", "label": " = ", "kind": "primary" }
    ]);
    person(vec![window("calculator", [50, 50, 200, 200], keys)])
}

#[test]
fn a_letter_presses_the_button_with_that_label_and_enter_the_main_one() {
    let mut person = calculator();
    person.clicks("calculator", "digit:7");
    assert_sent(
        &person.types("78x="),
        &[r#"calculator digit {"arg":"7"}"#, "calculator equals {}"],
    );
    assert_sent(&person.types("c"), &["calculator clear {}"]);
    assert_sent(&person.presses(Key::Backspace), &["calculator back {}"]);
    assert_sent(&person.presses(Key::Enter), &["calculator equals {}"]);
    person.presses_ctrl(Key::Char('k'));
    assert_sent(&person.types("7"), &[]);
}

fn dialog(buttons: Value) -> Person {
    let mut person = person(vec![window("ask", [50, 50, 200, 200], buttons)]);
    let UiNode::Window { modal, .. } = &mut person.desktop.windows[0] else { panic!() };
    *modal = true;
    person
}

#[test]
fn enter_agrees_to_a_dialog_and_escape_leaves_it() {
    let ok = json!({ "type": "button", "id": "ok", "label": "OK", "kind": "primary" });
    let mut person = dialog(json!([ok, { "type": "button", "id": "cancel", "label": "No" }]));
    assert_sent(&person.presses(Key::Enter), &["ask ok {}"]);
    assert_sent(&person.presses(Key::Escape), &["ask cancel {}"]);
    let mut person = dialog(json!([ok]));
    assert_sent(&person.presses(Key::Escape), &["ask os.close {}"]);
}
