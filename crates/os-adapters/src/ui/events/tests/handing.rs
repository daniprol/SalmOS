//! Rows, tasks and letters that a person takes to another window.

use super::*;
use crate::ui::layout::Parts;

const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false, meta: false };

/// Bills and a list on the left, and a window that makes an entry of each row on the right.
fn bills(fields: &[&str]) -> Person {
    let table = json!([
        { "type": "table", "id": "bills", "headers": ["Shop", "Total"], "selected": [0, 1],
          "rows": [["Ruiz", "3,50"], ["Paz", "007"], ["Sol", "1"]] },
        { "type": "checkbox", "id": "done:1", "label": "Call Ann", "checked": false, "done_style": true }
    ]);
    let claims = json!([
        { "type": "text", "content": "Nothing yet" },
        { "type": "input", "id": "add", "value": "" },
        { "type": "input", "id": "about", "value": "", "rows": 3 }
    ]);
    let mut claims = window("claims", [330, 40, 280, 300], claims);
    if let UiNode::Window { takes, .. } = &mut claims {
        let entries = json!([{ "id": "add", "entries": true, "fields": fields }]);
        *takes = serde_json::from_value(entries).unwrap();
    }
    person(vec![claims, window("bills", [20, 40, 280, 300], table)])
}

impl Person {
    fn row_of(&mut self, index: usize) -> (i32, i32) {
        self.look_at(&key("bills", "bills"), |placed| {
            let Parts::Rows(part) = &placed.parts else { panic!("no rows") };
            let (_, row) = part.rows.iter().find(|(it, _)| *it == index).unwrap();
            (row.x + row.w / 2, row.y + row.h / 2)
        })
    }

    /// The words beside the mouse, when it holds something over a window that takes it, or that says why not.
    fn label(&mut self) -> Option<[String; 2]> {
        self.view().held.as_ref().map(|held| held.words.clone())
    }
}

/// Free space in the window that gets the rows.
const THERE: (i32, i32) = (590, 320);

const TWO: &str = r#"claims os.hand_over {"from":"bills","rows":[{"line":"Ruiz, 3,50","values":{"Shop":"Ruiz","Total":"3,50"}},{"line":"Paz, 007","values":{"Shop":"Paz","Total":"007"}}]}"#;
const TASK: &str = r#"claims os.hand_over {"from":"bills","rows":[{"line":"Call Ann","values":{"done":false,"text":"Call Ann"}}]}"#;

#[test]
fn all_selected_rows_go_along_and_the_label_says_where() {
    let mut person = bills(&["shop", "total"]);
    let from = person.row_of(1);
    person.presses_mouse(from.0, from.1);
    person.moves(THERE.0, THERE.1);
    assert_eq!(person.label().unwrap(), ["Add 2 entries", "claims"]);
    let sent = person.releases_mouse(THERE.0, THERE.1);
    assert_sent(&sent, &["claims os.focus {}", TWO]);
    assert_eq!(person.label(), None);
}

#[test]
fn over_its_own_window_and_the_desktop_nothing_happens() {
    let mut person = bills(&["shop", "total"]);
    let from = person.row_of(0);
    for to in [person.row_of(2), (315, 420)] {
        person.presses_mouse(from.0, from.1);
        person.moves(to.0, to.1);
        assert_eq!(person.label(), None);
        assert!(person.releases_mouse(to.0, to.1).is_empty());
    }
}

#[test]
fn names_that_do_not_fit_need_an_agent() {
    let mut person = bills(&["who", "amount"]);
    let from = person.row_of(0);
    person.presses_mouse(from.0, from.1);
    person.moves(THERE.0, THERE.1);
    assert_eq!(person.label().unwrap()[1], "claims · with AI");
    person.releases_mouse(THERE.0, THERE.1);

    person.desktop.agent.connected = false;
    person.presses_mouse(from.0, from.1);
    person.moves(THERE.0, THERE.1);
    assert!(person.label().unwrap()[0].contains("needs an agent"));
    let sent = person.releases_mouse(THERE.0, THERE.1);
    assert!(sent.iter().all(|it| it.msg_type != "os.hand_over"), "{sent:?}");
}

#[test]
fn a_task_can_be_dragged_and_still_be_done() {
    let mut person = bills(&["value"]);
    let at = person.middle_of("bills", "done:1");
    let sent = person.drags(at, THERE);
    assert_sent(&sent, &["claims os.focus {}", TASK]);
    person.waits();
    let sent = person.clicks("bills", "done:1");
    assert_sent(&sent, &[r#"bills done {"arg":"1","checked":true}"#]);
}

#[test]
fn copied_rows_become_entries_where_they_are_pasted() {
    let mut person = bills(&["shop", "total"]);
    let at = person.row_of(0);
    person.clicks_at(at.0, at.1);
    let at = person.row_of(1);
    person.does(Input::MouseDown { x: at.0, y: at.1, mods: CTRL });
    person.releases_mouse(at.0, at.1);
    person.presses_ctrl(Key::Char('c'));
    let text = person.controller.clipboard.clone();
    assert!(
        text.starts_with("Ruiz\t3,50\nPaz"),
        "a text for others: {text:?} {:?}",
        person.view().focus
    );
    person.desktop.windows.rotate_left(1);
    person.desktop.focused = Some("claims".into());
    let sent = person.does(Input::Key { key: Key::Char('v'), mods: CTRL });
    assert_sent(&sent, &[TWO]);

    // In a long text it is a text.
    person.clicks("claims", "about");
    let sent = person.presses_ctrl(Key::Char('v'));
    assert!(sent.iter().all(|it| it.msg_type == "about"), "{sent:?}");
    assert!(!sent.is_empty());

    // Another text in between, from another program.
    person.clicks("claims", "add");
    person.controller.clipboard = "one line".into();
    let sent = person.presses_ctrl(Key::Char('v'));
    assert_eq!(sent[0].msg_type, "add", "a single line is typed: {sent:?}");
    person.controller.clipboard = "Sol\t1\nLuna\t2\n".into();
    person.waits();
    assert!(person.controller.copied_rows.is_some());
    let sent = person.presses_ctrl(Key::Char('v'));
    assert!(sent.iter().all(|it| it.payload.get("from").is_none()), "{sent:?}");
}

#[test]
fn a_table_never_goes_into_the_field_where_the_keyboard_is() {
    let mut person = bills(&["where", "price"]);
    person.desktop.windows.rotate_left(1);
    person.desktop.focused = Some("claims".into());
    person.clicks("claims", "add");
    person.controller.clipboard = "Sol\t1\nLuna\t2\n".into();
    let sent = person.presses_ctrl(Key::Char('v'));
    assert_sent(&sent, &[r#"claims os.hand_over {"text":"Sol\t1\nLuna\t2\n"}"#]);

    // Lines without cells can be anything.
    person.controller.clipboard = "Sol\nLuna\n".into();
    person.waits();
    assert_eq!(person.presses_ctrl(Key::Char('v'))[0].msg_type, "add");
}

#[test]
fn over_a_field_of_an_app_that_takes_no_rows_they_are_a_text() {
    let mut person = bills(&[]);
    if let UiNode::Window { takes, .. } = &mut person.desktop.windows[0] {
        takes.clear();
    }
    // The one that gives them takes entries too, and stays in front until they are dropped.
    if let UiNode::Window { takes, .. } = &mut person.desktop.windows[1] {
        let entries = json!([{ "id": "add", "entries": true, "fields": ["a", "b"] }]);
        *takes = serde_json::from_value(entries).unwrap();
    }
    person.desktop.focused = Some("bills".into());
    person.controller.clipboard = "kept".into();
    let (from, to) = (person.row_of(1), person.middle_of("claims", "about"));
    person.presses_mouse(from.0, from.1);
    person.moves(to.0, to.1);
    assert_eq!(person.label().unwrap()[0], "Put it here as text");
    let sent = person.releases_mouse(to.0, to.1);
    let text = sent.iter().find(|it| it.msg_type == "about").and_then(|it| it.text("value"));
    assert!(text.unwrap().contains("Ruiz\t3,50"), "{sent:?}");
    assert_eq!(person.controller.clipboard, "kept");
}

#[test]
fn a_letter_of_a_feed_goes_along_with_what_its_app_gives() {
    let mut letters = super::feed::feed(0..5, json!({ "selected_index": 0 }));
    letters["rows"][1]["gives"] = json!({ "text": "Boat (Ann)", "from": "Ann" });
    let mut person = bills(&["value"]);
    person.desktop.windows[1] = super::feed::mail(letters);
    person.desktop.focused = Some("mail".into());
    let rect = person.feed().lines[1].rect;
    let from = (rect.x + rect.w / 2, rect.y + 8);
    let sent = person.drags(from, THERE);
    let handed = sent
        .iter()
        .find(|it| it.msg_type == "os.hand_over")
        .unwrap_or_else(|| panic!("{sent:?} {from:?}"));
    assert_eq!(handed.payload["rows"][0]["line"], "Boat (Ann)");
}

#[test]
fn a_row_with_a_button_can_be_dragged_and_its_button_still_works() {
    let row = |id: &str, who: &str| {
        json!({ "type": "row", "gives": { "who": who, "what": "Drill" }, "children": [
            { "type": "text", "content": who }, { "type": "button", "id": id, "label": "Back" }] })
    };
    let list = json!([row("back:1", "Marta"), row("back:2", "Jon")]);
    let mut todo =
        window("todo", [330, 40, 280, 300], json!([{ "type": "text", "content": "Tasks" }]));
    if let UiNode::Window { takes, .. } = &mut todo {
        let entries = json!([{ "id": "add", "entries": true, "fields": ["value"] }]);
        *takes = serde_json::from_value(entries).unwrap();
    }
    let mut person = person(vec![todo, window("lent", [20, 40, 280, 300], list)]);
    let button =
        person.look_at(&key("lent", "back:2"), |placed| (placed.rect.x + 9, placed.rect.y + 9));
    let from =
        person.look_at(&key("lent", "os.row:1"), |placed| (placed.rect.x + 3, placed.rect.y + 9));

    person.presses_mouse(from.0, from.1);
    assert_sent(&person.releases_mouse(from.0, from.1), &[]);
    person.presses_mouse(from.0, from.1);
    person.moves(THERE.0, THERE.1);
    assert_eq!(person.label().unwrap(), ["Add 1 entry", "todo"]);
    let given = r#"todo os.hand_over {"from":"lent","rows":[{"line":"Jon","values":{"what":"Drill","who":"Jon"}}]}"#;
    assert_sent(&person.releases_mouse(THERE.0, THERE.1), &["todo os.focus {}", given]);

    person.presses_mouse(button.0, button.1);
    assert_sent(&person.releases_mouse(button.0, button.1), &["lent back {\"arg\":\"2\"}"]);
}
