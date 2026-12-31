use super::*;

fn texts(all: &[&str]) -> Vec<String> {
    all.iter().map(ToString::to_string).collect()
}

fn table() -> UiNode {
    let row = |cells: &[&str]| texts(cells);
    serde_json::from_value(json!({
        "type": "table", "id": "pick", "headers": ["Payee", "Due date", "Amount"],
        "rows": [row(&["Ruiz", "2027-03-01", "385,00"]), row(&["Pino", "", "9\t1"])],
    }))
    .unwrap()
}

#[test]
fn the_headers_are_the_names_and_every_value_stays_as_it_is() {
    let rows = rows_given(&table(), &[0, 1, 7]).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].line, "Ruiz, 2027-03-01, 385,00");
    let entry = rows[0].entry(&texts(&["due_date", "payee"])).unwrap();
    assert_eq!(entry, json!({ "due_date": "2027-03-01", "payee": "Ruiz" }));
    assert_eq!(rows[1].entry(&texts(&["value"])).unwrap(), json!({ "value": "Pino, 9\t1" }));
    assert_eq!(rows[0].entry(&texts(&["name", "amount"])), None, "nobody guesses");
    assert_eq!(as_text(&table(), &[0, 1]), "Ruiz\t2027-03-01\t385,00\nPino\t\t\"9\t1\"");
}

#[test]
fn an_app_can_say_better_what_a_row_has() {
    let list: UiNode = serde_json::from_value(json!({
        "type": "list", "id": "a", "items": ["Lunch · 12.50", "Tea"],
        "gives": [{ "what": "Lunch", "amount": 12.5, "text": "Lunch for 12.50" }],
    }))
    .unwrap();
    let rows = rows_given(&list, &[0, 1]).unwrap();
    assert_eq!(rows[0].line, "Lunch for 12.50");
    let fields = texts(&["amount", "what"]);
    assert_eq!(rows[0].entry(&fields).unwrap(), json!({ "amount": 12.5, "what": "Lunch" }));
    assert_eq!(rows[1].values["text"], "Tea");
}

#[test]
fn a_row_with_values_has_the_words_that_people_read() {
    let row = |gives: serde_json::Value| -> UiNode {
        serde_json::from_value(json!({ "type": "row", "gives": gives, "children": [
            { "type": "checkbox", "id": "back:1", "label": "Returned", "checked": false },
            { "type": "text", "content": "Marta Ruiz" },
            { "type": "text", "content": "Due 2027-01-10" },
            { "type": "text", "content": "late", "style": "badge" }] }))
        .unwrap()
    };
    let lent = row(json!({ "who": "Marta Ruiz", "day": "2027-01-10" }));
    assert_eq!(rows_given(&lent, &[0]).unwrap()[0].line, "Marta Ruiz, Due 2027-01-10");
    assert_eq!(as_text(&lent, &[0]), "Marta Ruiz\t2027-01-10");
    assert_eq!(rows_given(&row(json!({})), &[0]), None);
}

#[test]
fn a_task_can_go_and_a_switch_can_not() {
    let task = |done_style| UiNode::Checkbox {
        id: "toggle:1".into(),
        label: "Buy milk".into(),
        checked: true,
        done_style,
    };
    let rows = rows_given(&task(true), &[0]).unwrap();
    assert_eq!((rows[0].line.as_str(), &rows[0].values["done"]), ("Buy milk", &json!(true)));
    assert_eq!(rows_given(&task(false), &[0]), None);
}

#[test]
fn the_first_row_of_a_text_is_only_taken_for_names_when_it_has_all_of_them() {
    let read = |text: &str, fields: &[&str]| rows_in_text(text, None, &texts(fields));
    let rows = read("Name\tAge\nAnn\t9\n\nBen\t\"1\n0\"\n", &["name", "age"]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].values["Age"], "1\n0");
    assert_eq!(read("Milk\r\nEggs\r\n", &["value"]).len(), 2);
    assert_eq!(read("Name\tAge\nAnn\t9", &["name", "city"]).len(), 2);
    let named = rows_in_text("Ann\t9", Some(&texts(&["Name"])), &[]);
    assert_eq!(named[0].values["Name"], "Ann");
    assert_eq!(named[0].values["Column 2"], "9");
}

fn desktop(connected: bool) -> Desktop {
    let mut window = UiNode::window("Bills", Vec::new());
    if let UiNode::Window { id, takes, .. } = &mut window {
        *id = "bills".into();
        let fields = texts(&["payee", "amount"]);
        *takes = vec![Takes { id: "add".into(), entries: true, fields, ..Takes::default() }];
    }
    let mut desktop = Desktop { windows: vec![window], ..Desktop::default() };
    desktop.agent.connected = connected;
    desktop
}

#[test]
fn the_words_say_what_stays_behind_and_when_a_model_looks_at_it() {
    let words = |names: &[&str], connected| {
        let rows = HeldRows { window: "a".into(), names: texts(names), count: 2 };
        where_rows_go(&Target::Window("bills".into()), &desktop(connected), &rows).words(2)
    };
    let named = words(&["Payee", "Amount", "Phone"], false);
    assert_eq!(named, ["Add 2 entries", "Bills · without Phone"]);
    assert_eq!(words(&["Who", "Amount"], true)[1], "Bills · with AI");
    assert!(words(&["Who", "Amount"], false)[0].starts_with("This needs an agent"));
}

#[test]
fn rows_go_nowhere_in_their_own_window() {
    let rows = HeldRows { window: "bills".into(), names: texts(&["payee", "amount"]), count: 1 };
    let go = |target| where_rows_go(&target, &desktop(true), &rows);
    assert_eq!(go(Target::Window("bills".into())), RowsGo::Nowhere);
    assert_eq!(go(Target::Desktop), RowsGo::Nowhere);
}
