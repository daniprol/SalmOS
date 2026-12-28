//! Tests of `parts.lua`, and of the widgets for dates, charts and colors that it stands on.

use os_core::{Command, Message, UiNode};
use serde_json::{Value, json};

use super::script::Script;

/// The first widget inside a window that has the Lua expression as its content.
fn widget(expression: &str) -> Result<UiNode, String> {
    let source = format!("function view(m) return Window('Test', {{ {expression} }}) end");
    let script = Script::build("test.lua", &source, &[]).unwrap();
    let view = script.view(&json!({}), None).map_err(|error| error.to_string())?;
    Ok(view.children()[0].clone())
}

#[track_caller]
fn assert_widget(expression: &str, expected: Value) {
    let expected: UiNode = serde_json::from_value(expected).unwrap();
    assert_eq!(widget(expression).unwrap(), expected, "{expression}");
}

#[track_caller]
fn assert_refused(expression: &str, words: &str) {
    let error = widget(expression).unwrap_err();
    assert!(error.contains(words), "{expression}: {error}");
}

#[test]
fn widgets_have_colors_that_say_something() {
    assert_widget(
        "Text { 'late', tone = 'bad' }",
        json!({ "type": "text", "content": "late", "tone": "bad" }),
    );
    assert_widget(
        "Button { id = 'b', label = 'Delete', tone = 'bad' }",
        json!({ "type": "button", "id": "b", "label": "Delete", "tone": "bad" }),
    );
    assert_widget(
        "Progress { value = 9, max = 10, tone = 'warning' }",
        json!({ "type": "progress", "value": 9.0, "max": 10.0, "tone": "warning" }),
    );
    // Columns count from 1 in Lua.
    assert_widget(
        "Table { id = 't', headers = { 'Bill', 'State' }, rows = { { 'a', 'paid' } },
            tones = { 'good' }, tone_column = 2 }",
        json!({ "type": "table", "id": "t", "headers": ["Bill", "State"], "rows": [["a", "paid"]],
            "tones": ["good"], "tone_column": 1 }),
    );
    assert_widget(
        "Badge('Paid', 'good')",
        json!({
            "type": "text", "content": "Paid", "style": "badge", "tone": "good"
        }),
    );
    assert_refused("Text { 'late', tone = 'red' }", "warning");
}

#[test]
fn a_date_field_takes_only_days() {
    assert_widget(
        "DateInput { id = 'd', value = '2027-03-01', min = '2027-01-01' }",
        json!({ "type": "date_input", "id": "d", "value": "2027-03-01", "min": "2027-01-01" }),
    );
    assert_widget("DateInput { id = 'd' }", json!({ "type": "date_input", "id": "d" }));
    assert_refused("DateInput { id = 'd', value = '1.3.2027' }", "2027-03-01");
}

#[test]
fn a_chart_has_one_series_or_several() {
    assert_widget(
        "Chart { id = 'c', kind = 'line', labels = { 'May' }, h = 200, series = {
            { label = 'Income', values = { 3 }, tone = 'good' }, { label = 'Costs', values = { 2 } } } }",
        json!({ "type": "chart", "id": "c", "kind": "line", "labels": ["May"], "h": 200, "series": [
            { "label": "Income", "values": [3.0], "tone": "good" },
            { "label": "Costs", "values": [2.0] }
        ] }),
    );
}

#[test]
fn a_stat_card_is_made_of_other_widgets() {
    let card = widget("StatCard { label = 'Income', value = 1240, note = 'more', tone = 'good' }");
    let texts = json!([
        { "type": "text", "content": "Income", "style": "dim" },
        { "type": "text", "content": "1240", "style": "heading" },
        { "type": "text", "content": "more", "tone": "good" }
    ]);
    let expected = json!({ "type": "group", "label": "", "children": [
        { "type": "column", "gap": 2, "children": texts }
    ] });
    assert_eq!(card.unwrap(), serde_json::from_value(expected).unwrap());
    assert_refused("StatCard { label = 'Income' }", "value");
    assert_refused("StatCard { label = 'a', value = 'b', color = 'red' }", "color");
}

#[test]
fn a_form_field_says_what_is_wrong() {
    let field = |more: &str| {
        let field =
            widget(&format!("FormField {{ label = 'Email', {more} Input {{ id = 'email' }} }}"));
        let UiNode::Column { children, .. } = field.unwrap() else { panic!("no column") };
        serde_json::to_value(children.last()).unwrap()
    };
    assert_eq!(field("")["id"], "email");
    assert_eq!(field("note = 'As in your letters', ")["style"], "dim");
    // What is wrong is more important than what helps.
    let problem = field("problem = 'needs an @', note = 'x', ");
    assert_eq!((&problem["content"], &problem["tone"]), (&json!("needs an @"), &json!("bad")));
}

/// An app with a document and a bar to find words in it.
struct Editor {
    script: Script,
    model: Value,
}

impl Editor {
    fn new() -> Editor {
        let source = "
            function update(m, msg)
              if msg.type == 'document' then m.at = msg.selection return m, {} end
              return m, update_find(m.find, msg, 'a.txt', m.at) or {}
            end
            function view(m)
              return Window('Test', { Text(m.find.marks or 'no marks'), FindBar { find = m.find } })
            end";
        let script = Script::build("test.lua", source, &[]).unwrap();
        Editor { script, model: json!({ "find": {} }) }
    }

    fn hears(&mut self, msg_type: &str, payload: Value) -> Vec<Value> {
        let message = Message::new(os_core::Actor::Human, "w", msg_type, payload);
        let (model, commands) = self.script.update_app(&self.model, &message).unwrap();
        self.model = model;
        commands.iter().map(|command: &Command| serde_json::to_value(command).unwrap()).collect()
    }

    fn view(&self) -> Vec<String> {
        let view = self.script.view(&self.model, None).unwrap();
        let mut found = Vec::new();
        collect(&view, &mut found);
        found
    }
}

/// The ids of buttons and inputs, and the texts, from the top to the bottom.
fn collect(node: &UiNode, found: &mut Vec<String>) {
    match node {
        UiNode::Text { content, .. } => found.push(content.clone()),
        UiNode::Button { id, .. } | UiNode::Input { id, .. } => found.push(id.clone()),
        _ => {}
    }
    node.children().into_iter().for_each(|child| collect(child, found));
}

#[test]
fn the_bar_finds_words_and_goes_from_one_to_the_next() {
    let mut editor = Editor::new();
    assert_eq!(editor.view(), ["no marks"]);
    assert!(editor.hears("find", json!({})).is_empty(), "nothing is looked for yet");
    let bar = ["", "find_words:1", "", "find_previous", "find_next", "find_close"];
    assert_eq!(editor.view(), bar);

    let looks = editor.hears("find_words", json!({ "arg": "1", "value": "fish" }));
    assert_eq!(looks.len(), 1);
    assert_eq!((&looks[0]["path"], &looks[0]["words"]), (&json!("a.txt"), &json!("fish")));
    let place = json!({ "from": { "line": 3, "letter": 0 }, "to": { "line": 3, "letter": 4 } });
    let found =
        json!({ "path": "a.txt", "words": "fish", "total": 5, "index": 1, "selection": place });
    editor.hears("document_found", found);
    assert_eq!(editor.view()[..3], ["fish", "find_words:1", "2 of 5"]);

    // Closed, it leaves no marks behind.
    editor.hears("find_close", json!({}));
    assert_eq!(editor.view(), ["no marks"]);
    // An answer that comes late changes nothing that shows.
    let late = json!({ "path": "b.txt", "words": "fish", "total": 1, "index": 0 });
    assert!(editor.hears("document_found", late).is_empty());
    assert_eq!(editor.view(), ["no marks"]);
}

#[test]
fn the_bar_replaces_one_or_all() {
    let mut editor = Editor::new();
    editor.hears("replace", json!({}));
    editor.hears("find_words", json!({ "arg": "1", "value": "fish" }));
    editor.hears("find_with", json!({ "value": "salmon" }));
    assert!(editor.view().contains(&"replace_all".to_string()));
    let place = json!({ "from": { "line": 3, "letter": 0 }, "to": { "line": 3, "letter": 4 } });
    let found =
        json!({ "path": "a.txt", "words": "fish", "total": 5, "index": 1, "selection": place });
    editor.hears("document_found", found.clone());

    // The person is somewhere else, so it goes to the place first.
    assert_eq!(editor.hears("replace_one", json!({})).len(), 1);
    editor.hears("document_found", found);
    editor.hears("document", json!({ "path": "a.txt", "selection": place }));
    let commands = editor.hears("replace_one", json!({}));
    let replace = &commands[0]["replace"];
    assert_eq!((&replace["words"], &replace["with"]), (&json!("fish"), &json!("salmon")));
    assert_eq!(replace["at"], place);
    let after = &commands[1]["from"]["from"];
    assert_eq!(after, &json!({ "line": 3, "letter": 6 }));

    let commands = editor.hears("replace_all", json!({}));
    assert!(commands[0]["replace"]["at"].is_null());
}
