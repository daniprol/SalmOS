//! What each widget says.

use super::*;

#[test]
fn widgets_say_their_role_name_and_state() {
    let mut it = listener(json!([
        { "type": "text", "content": "Trip", "style": "heading" },
        { "type": "text", "content": "Budget:" },
        { "type": "slider", "id": "budget", "value": 30, "min": 0, "max": 100, "step": 5 },
        { "type": "checkbox", "id": "paid", "label": "Paid", "checked": true },
        { "type": "button", "id": "del", "label": "", "icon": "trash", "tip": "Delete", "disabled": true },
        { "type": "select", "id": "city", "options": ["Rome", "Vigo"], "selected_index": 1 },
    ]));
    let all = it.hear();
    for line in [
        "> Window \"App\"",
        "Heading \"Trip\"",
        "Slider \"Budget\" \"30\"",
        "CheckBox \"Paid\" (on)",
        "Button \"Delete\" (disabled)",
        "ComboBox \"Vigo\"",
        "MenuItem",
    ] {
        assert_eq!(all.contains(line), line != "MenuItem", "{line}\n{all}");
    }
}

#[test]
fn rows_say_which_one_of_how_many_they_are() {
    let mut it = listener(json!([
        { "type": "table", "id": "costs", "headers": ["What", "Amount"],
          "rows": [["Rent", "500"], ["Food", "120"]], "selected_index": 1 },
    ]));
    assert!(it.hear().contains("ListBoxOption \"Rent, Amount 500\" (1 of 2)"), "{}", it.hear());
    it.controller.view.focus = Some(crate::ui::WidgetKey::new("app", "costs"));
    assert_eq!(it.focus(), "ListBoxOption \"Food, Amount 120\" (selected, 2 of 2)");
}

#[test]
fn a_long_list_has_only_the_rows_around_the_screen() {
    let items: Vec<String> = (0..5000).map(|at| format!("row {at}")).collect();
    let list = json!([{ "type": "list", "id": "all", "items": items, "selected_index": 4000 }]);
    let mut it = listener(list);
    it.controller.view.focus = Some(crate::ui::WidgetKey::new("app", "all"));
    let all = it.hear();
    assert!(all.contains("\"row 4000\" (selected, 4001 of 5000)"), "{all}");
    assert!(it.told().nodes.len() < 100, "{}", it.told().nodes.len());
}

#[test]
fn a_key_is_never_read_aloud() {
    let mut it = listener(json!([{ "type": "input", "id": "key", "value": "", "secret": true }]));
    it.controller.view.focus = Some(crate::ui::WidgetKey::new("app", "key"));
    it.input(Input::Text("sk-very-secret".into()));
    it.hear();
    let told = format!("{:?}", it.told());
    assert!(told.contains("PasswordInput") && !told.contains("secret"), "{told}");
}

#[test]
fn a_document_stays_the_same_text_while_the_keyboard_moves_in_it() {
    let line = |text: &str| json!({ "text": text });
    let lines = [line("# Trip"), line("We go to **Vigo**"), line("")];
    let sign = |from: usize, to: usize| json!({ "from": from, "to": to, "look": "sign" });
    let colors = json!([[sign(0, 2)], [sign(9, 11), sign(15, 17)], []]);
    let seen = json!({ "lines": lines, "colors": colors, "first": 0, "total": 3, "version": 1 });
    let mut it = listener(json!([
        { "type": "document", "id": "text", "path": "trip.md", "look": "page", "seen": seen }
    ]));
    let first = it.hear();
    assert!(first.contains(r##""trip.md" "# Trip\nWe go to **Vigo**\n""##), "{first}");
    it.controller.view.focus = Some(crate::ui::WidgetKey::new("app", "text"));
    it.key(Key::Down);
    assert_eq!(it.hear().replace("> ", ""), first.replace("> ", ""));
}

#[test]
fn an_open_menu_and_its_highlighted_item_have_the_keyboard() {
    let mut it = listener(json!([]));
    it.press("System");
    assert_eq!(it.focus(), "Menu \"System\"");
    it.key(Key::Down);
    assert_eq!(it.focus(), "MenuItem \"About\" (1 of 2)");
}

#[test]
fn every_theme_and_every_size_of_the_window_says_the_same_widgets() {
    let mut it = listener(json!([
        { "type": "tabs", "id": "tabs", "labels": ["One", "Two"], "children": [
            { "type": "input", "id": "words", "value": "a\nb", "rows": 4 } ] },
        { "type": "radio", "id": "how", "options": ["Slow", "Fast"], "selected_index": 0 },
        { "type": "progress", "value": 3, "max": 10 },
    ]));
    let names = |it: &mut Listener| {
        it.hear();
        let nodes = it.told().nodes.iter();
        let mut roles: Vec<_> = nodes.map(|(_, node)| format!("{:?}", node.role())).collect();
        // Not every theme has the same buttons in the title, or a taskbar that has room for a clock.
        roles.retain(|role| ["Tab", "TextRun", "RadioButton", "TextInput"].contains(&&**role));
        roles.sort();
        roles
    };
    let first = names(&mut it);
    assert_eq!(first.len(), 6);
    for theme in ["upstream", "shadcn", "macos", "material", "xfce", "contrast"] {
        it.desktop.theme = theme.into();
        assert_eq!(names(&mut it), first, "{theme}");
    }
}

#[test]
fn what_the_agent_did_is_said_at_its_place() {
    let mut it = listener(json!([
        { "type": "table", "id": "costs", "headers": ["What", "Amount"],
          "rows": [["Rent", "500"], ["Food", "120"], ["Gas", "80"]] },
        { "type": "input", "id": "note", "value": "Dear Ana, it costs 20" },
        { "type": "button", "id": "pay", "label": "Pay" },
    ]));
    let mark = |id: u64, path: usize, more: Value| {
        let mut mark = json!({ "id": id, "place": { "path": [path] }, "kind": { "kind": "new" } });
        for (key, value) in more.as_object().unwrap() {
            match key.as_str() {
                "rows" | "part" => mark["place"][key] = value.clone(),
                _ => mark[key] = value.clone(),
            }
        }
        serde_json::from_value(mark).unwrap()
    };
    let was = json!({ "kind": "changed", "old": "30" });
    let marks = vec![
        mark(1, 0, json!({ "rows": [0, 1] })),
        mark(2, 0, json!({ "rows": [1, 1], "doubt": "Not sure" })),
        mark(3, 1, json!({ "kind": was, "rows": [0, 1], "part": [19, 21] })),
    ];
    it.desktop.marks.insert("app".into(), os_core::WindowMarks { words: Vec::new(), marks });
    let all = it.hear();
    for line in [
        "ListBoxOption \"Rent, Amount 500\" (1 of 3, \"new\")",
        "ListBoxOption \"Food, Amount 120\" (2 of 3, \"Not sure, new\")",
        "ListBoxOption \"Gas, Amount 80\" (3 of 3)",
        "TextInput \"Dear Ana, it costs 20\" (\"Before: 30\")",
        "Button \"Pay\"\n",
    ] {
        assert!(all.contains(line), "{line}\n{all}");
    }
}
