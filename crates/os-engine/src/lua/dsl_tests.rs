//! Tests of `dsl.lua` and `check.lua`: what Lua code says and what the OS gets.

use os_core::{Command, ShellMode, UiNode};
use serde_json::{Value, json};

use super::app::load;
use super::script::Script;

/// The first widget inside a window that has the Lua expression as its content.
fn widget(expression: &str) -> Result<UiNode, String> {
    let source = format!("function view(m) return Window('Test', {{ {expression} }}) end");
    let script = Script::build("test.lua", &source, &[]).unwrap();
    let view = script.view(&json!({}), None).map_err(|error| error.to_string())?;
    Ok(view.children()[0].clone())
}

fn commands(expression: &str) -> Result<Vec<Command>, String> {
    let source = format!("function update(m, msg) return {expression} end");
    let script = Script::build("test.lua", &source, &[]).unwrap();
    let message = os_core::Message::new(os_core::Actor::Human, "w", "go", Value::Null);
    let commands = script.update_hook(&json!({}), &message).map_err(|error| error.to_string())?;
    Ok(commands.unwrap())
}

#[track_caller]
fn assert_widget(expression: &str, expected: Value) {
    let expected: UiNode = serde_json::from_value(expected).unwrap();
    assert_eq!(widget(expression).unwrap(), expected, "{expression}");
}

#[test]
fn every_widget_can_be_built() {
    let hi = json!({ "type": "text", "content": "hi" });
    assert_widget(
        "Row { gap = 4, Text('hi') }",
        json!({ "type": "row", "gap": 4, "children": [hi] }),
    );
    assert_widget(
        "Flow { Text('hi'), Link('go', 'there', 'mono') }",
        json!({ "type": "flow", "children": [
            hi, { "type": "link", "id": "go", "label": "there", "style": "mono" }
        ]}),
    );
    assert_widget("Column { Text('hi') }", json!({ "type": "column", "children": [hi] }));
    assert_widget(
        "SplitPane { ratio = 0.25, Text('hi'), Separator() }",
        json!({ "type": "split_pane", "ratio": 0.25, "left": hi, "right": { "type": "separator" } }),
    );
    assert_widget(
        "Group('Box', { Text('hi') })",
        json!({ "type": "group", "label": "Box", "children": [hi] }),
    );
    assert_widget(
        "Scroll { id = 's', follow = true, Text('hi') }",
        json!({ "type": "scroll", "id": "s", "follow": true, "children": [hi] }),
    );
    assert_widget(
        "Tabs { id = 't', labels = { 'A', 'B' }, selected_index = 2, Text('hi') }",
        json!({ "type": "tabs", "id": "t", "labels": ["A", "B"], "selected_index": 1, "children": [hi] }),
    );
    assert_widget(
        "Icon { id = 'i', name = 'folder', label = 'Files' }",
        json!({ "type": "icon", "id": "i", "name": "folder", "label": "Files" }),
    );
    assert_widget(
        "Progress { value = 1, max = 4 }",
        json!({ "type": "progress", "value": 1.0, "max": 4.0 }),
    );
    assert_widget(
        "Chart { kind = 'bars', values = { 1, 2.5 }, labels = { 'Mon', 'Tue' }, limit = 2 }",
        json!({ "type": "chart", "kind": "bars", "values": [1.0, 2.5], "labels": ["Mon", "Tue"],
            "limit": 2.0 }),
    );
    assert_widget(
        "Diff { lines = { { kind = 'added', text = 'a', number = 3 } } }",
        json!({ "type": "diff", "lines": [{ "kind": "added", "text": "a", "number": 3 }] }),
    );
    assert_widget(
        "Steps { id = 's', selected_index = 2, follow = true, items = {
            { stage = 'done', label = 'Read a.txt', detail = '2 s' },
            { stage = 'working', label = 'Tests', depth = 1 } } }",
        json!({ "type": "steps", "id": "s", "selected_index": 1, "follow": true, "items": [
            { "stage": "done", "label": "Read a.txt", "detail": "2 s" },
            { "stage": "working", "label": "Tests", "depth": 1 }] }),
    );
    assert_widget(
        "BitmapBox { w = 2, h = 1, pixels = { 0, 0xFFFFFF } }",
        json!({ "type": "bitmap_box", "w": 2, "h": 1, "pixels": [0, 0xFFFFFF] }),
    );
    assert_widget(
        "Button { id = 'b', label = 'B', kind = 'primary', disabled = true }",
        json!({ "type": "button", "id": "b", "label": "B", "kind": "primary", "disabled": true }),
    );
    assert_widget(
        "Input { id = 'n', value = 'v', placeholder = 'p', rows = 5 }",
        json!({ "type": "input", "id": "n", "value": "v", "placeholder": "p", "rows": 5 }),
    );
    assert_widget(
        "Checkbox { id = 'c', label = 'C', checked = true }",
        json!({ "type": "checkbox", "id": "c", "label": "C", "checked": true }),
    );
    assert_widget(
        "Slider { id = 's', value = 2, min = 1, max = 3, step = 0.5 }",
        json!({ "type": "slider", "id": "s", "value": 2.0, "min": 1.0, "max": 3.0, "step": 0.5 }),
    );
    assert_widget(
        "Slider('s', 40)",
        json!({ "type": "slider", "id": "s", "value": 40.0, "min": 0.0, "max": 100.0, "step": 1.0 }),
    );
    for name in ["Radio", "Select"] {
        assert_widget(
            &format!("{name} {{ id = 'r', options = {{ 'A', 'B' }}, selected_index = 2 }}"),
            json!({ "type": name.to_lowercase(), "id": "r", "options": ["A", "B"], "selected_index": 1 }),
        );
    }
    assert_widget(
        "Menu { id = 'm', label = 'File', items = { 'Open', '-', 'Quit' } }",
        json!({ "type": "menu", "id": "m", "label": "File", "items": ["Open", "-", "Quit"] }),
    );
    assert_widget(
        "List { id = 'l', items = { 'a', 'b' }, selected_index = 1 }",
        json!({ "type": "list", "id": "l", "items": ["a", "b"], "selected_index": 0 }),
    );
    assert_widget(
        "List { id = 'l', items = { 'a', 'b' }, notes = { '', 3 } }",
        json!({ "type": "list", "id": "l", "items": ["a", "b"], "notes": ["", "3"] }),
    );
    assert_widget(
        "ChatLog('log', { { who = 'ana', text = 'hi', tone = 2 }, { text = 'today', kind = 'divider' } })",
        json!({ "type": "chat_log", "id": "log", "lines": [
            { "who": "ana", "text": "hi", "tone": 2 }, { "text": "today", "kind": "divider" }
        ] }),
    );
    assert_widget(
        "Input { id = 'say', keys = true }",
        json!({ "type": "input", "id": "say", "value": "", "keys": true }),
    );
    assert_widget(
        "Table { id = 't', headers = { 'n' }, rows = { { 1 }, { 'x' } }, selected_index = 2 }",
        json!({ "type": "table", "id": "t", "headers": ["n"], "rows": [["1"], ["x"]], "selected_index": 1 }),
    );
    assert_widget(
        "Feed { id = 'f', first = 101, total = 5000, selected_index = 102, rows = {
            { title = 'Anna', line = 'Lunch?', icons = { 'attach' }, strong = true, hint = 'Yes' },
            { title = 'Bo', marked = true } } }",
        json!({ "type": "feed", "id": "f", "first": 100, "total": 5000, "selected_index": 101, "rows": [
            { "title": "Anna", "line": "Lunch?", "icons": ["attach"], "strong": true, "hint": "Yes" },
            { "title": "Bo", "marked": true }] }),
    );
    assert_widget(
        "Feed('f', { { title = 'Anna' } })",
        json!({ "type": "feed", "id": "f", "first": 0, "total": 1, "rows": [{ "title": "Anna" }] }),
    );
    assert_widget(
        "Document { id = 'd', path = 'a.rs', show = { from = { line = 3, letter = 2 } } }",
        json!({ "type": "document", "id": "d", "path": "a.rs", "look": "code",
            "show": { "from": { "line": 2, "letter": 1 }, "to": { "line": 2, "letter": 1 } } }),
    );
}

#[test]
fn every_style_kind_and_icon_is_known_to_rust() {
    for style in ["normal", "heading", "strong", "dim", "mono", "error"] {
        widget(&format!("Text('hi', '{style}')")).unwrap();
    }
    for kind in ["normal", "primary", "ghost", "fix"] {
        widget(&format!("Button {{ id = 'b', label = 'B', kind = '{kind}' }}")).unwrap();
    }
    for icon in "folder file notes terminal globe gear trash computer agent info warning question"
        .split(' ')
    {
        widget(&format!("Icon('i', '{icon}')")).unwrap();
    }
}

#[test]
fn shorthands_mean_the_same_as_the_long_form() {
    for (short, long) in [
        ("Text('hi')", "Text { content = 'hi' }"),
        ("Text('hi', 'dim')", "Text { content = 'hi', style = 'dim' }"),
        ("Text(10 / 2)", "Text { content = '5' }"),
        ("Button('b', 'B')", "Button { id = 'b', label = 'B' }"),
        (
            "Button { id = 'b', label = 'B', ghost = true }",
            "Button { id = 'b', label = 'B', kind = 'ghost' }",
        ),
        ("Column(Text('a'), Text('b'))", "Column { Text('a'), Text('b') }"),
        ("Column { { Text('a') }, { Text('b') } }", "Column { Text('a'), Text('b') }"),
        ("Column { nil, Text('a'), false, Text('b'), nil }", "Column { Text('a'), Text('b') }"),
        ("Group('G', Text('a'))", "Group { label = 'G', children = { Text('a') } }"),
        (
            "SplitPane(Text('a'), Text('b'))",
            "SplitPane { left = Text('a'), right = Text('b'), ratio = 0.5 }",
        ),
        ("{ type = 'row', Text('a') }", "Row { Text('a') }"),
    ] {
        assert_eq!(widget(short).unwrap(), widget(long).unwrap(), "{short}");
    }
}

#[test]
fn a_window_can_ask_for_a_size() {
    let source = "function view() return Window('T', { w = 300, h = 220, Text('hi') }) end";
    let view = Script::build("t", source, &[]).unwrap().view(&json!({}), None).unwrap();
    assert!(
        matches!(&view, UiNode::Window { w: 300, h: 220, children, .. } if children.len() == 1)
    );
}

#[test]
fn mistakes_are_explained() {
    for (expression, expected) in [
        (
            "Button { id = 'b', lable = 'B' }",
            "Button \"b\" has no field `lable`. Its fields are: active, disabled",
        ),
        ("Button { id = 'b' }", "test.lua:1: Button \"b\" needs the field `label` or `icon`"),
        (
            "Button { id = 'b', label = {} }",
            "Button \"b\" is wrong: `label` must be text, not a table",
        ),
        (
            "Button { id = 'b', label = 'B', kind = 'big' }",
            "`kind` must be one of normal, primary, ghost, fix, plain, accent, quiet, not the text",
        ),
        ("Text(nil)", "Text needs the field `content`"),
        ("Text('a', 'dim', 'c')", "Text takes at most 2 values without a name"),
        ("Checkbox { id = 'c', label = 'C', checked = 'yes' }", "`checked` must be true or false"),
        ("List { id = 'l', items = { 'a', {} } }", "`items` has a wrong item 2: it must be text"),
        (
            "List { id = 'l', items = {}, selected_index = 0 }",
            "`selected_index` must be a whole number from 1 up, not 0",
        ),
        (
            "Steps { id = 's', items = { { stage = 'ready', label = 'a' } } }",
            "Steps \"s\" is wrong: `items` has a wrong item 1: it has the field `stage`, which must be \
             one of waiting, working, paused, asking, done, stopped, failed, not the text \"ready\"",
        ),
        (
            "Steps { id = 's', items = { { label = 'a' } } }",
            "Steps \"s\" is wrong: `items` has a wrong item 1: it needs the field `stage`",
        ),
        ("Feed { id = 'f' }", "Feed \"f\" needs the field `rows`"),
        (
            "Window('T', { takes = { { id = 'add', label = 'Add' } } })",
            "`takes` has a wrong item 1: it needs the field `endings`",
        ),
        ("Feed('f', { { line = 'a' } })", "needs the field `title`"),
        ("Row { 'hi' }", "Row is wrong: its children must be widgets, not the text \"hi\""),
        ("Row { Separator }", "not a function (are the brackets missing?)"),
        ("Row { { label = 'x' } }", "not a table with the field `label`"),
        ("Column('hi')", "Column takes at most 0 values without a name"),
        ("Window('Inner', {})", "a Window can't be inside another widget"),
        ("{ type = 'spinner' }", "there is no widget of type the text \"spinner\""),
        (
            "{ type = 'button', id = 'b', label = 'B', colour = 'red' }",
            "Button \"b\" has no field `colour`",
        ),
    ] {
        let error = widget(expression).unwrap_err();
        assert!(error.contains(expected), "{expression}\n  got: {error}");
    }
}

#[test]
fn a_mistake_in_a_returned_widget_or_command_names_its_line() {
    let source = "function view(m)
          return m.nested and Row(rows()) or Button {
            id = 'b' }
        end
        function rows()
          return Text()
        end
        function update()
          return cmd.read_file()
        end";
    let script = Script::build("test.lua", source, &[]).unwrap();
    let message = os_core::Message::new(os_core::Actor::Human, "w", "go", Value::Null);
    for (error, expected) in [
        (script.view(&json!({}), None).unwrap_err(), "test.lua:2: Button \"b\" needs"),
        (script.view(&json!({ "nested": true }), None).unwrap_err(), "test.lua:6: Text needs"),
        (script.update_hook(&json!({}), &message).unwrap_err(), "test.lua:9: cmd.read_file needs"),
    ] {
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn nobody_can_fake_what_only_the_os_may_show() {
    assert!(
        widget("MagicBar and Separator() or Text('none')").unwrap()
            == widget("Text('none')").unwrap()
    );
    for fake in [
        "{ type = 'permission', id = 'p', actor = 'human', action = 'a', detail = 'd' }",
        "{ type = 'magic_bar', value = '', hint = '', busy = false }",
        "Row { Group('Harmless', { { type = 'permission', id = 'p', actor = '', action = '', detail = '' } }) }",
    ] {
        assert!(widget(fake).unwrap_err().contains("there is no widget of type"), "{fake}");
    }
}

#[test]
fn every_command_can_be_built() {
    let built = commands(
        "{
            cmd.read_file('a'), cmd.write_file { path = 'a', content = 'b' }, cmd.list_dir('.'),
            cmd.rename('a', 'b'), cmd.delete('a'), cmd.shell('ls'), cmd.ask('help'), false,
            cmd.send { msg_type = 'os.open', payload = { app = 'notes' } },
            cmd.schedule { delay_ms = 1.5 * 1000, msg_type = 'tick' },
            cmd.error('oops'), cmd.notify('Tea', 'It is ready'),
            cmd.tell('ready', { cup = 1 }), cmd.make_folder('a'), cmd.copy('a', 'b'),
        }",
    );
    let path = || "a".to_string();
    assert_eq!(
        built.unwrap(),
        vec![
            Command::ReadFile { path: path(), lines: None },
            Command::WriteFile { path: path(), content: "b".into() },
            Command::ListDir { path: ".".into() },
            Command::RenamePath { path: path(), new_path: "b".into() },
            Command::DeletePath { path: path() },
            Command::RunShell {
                command: "ls".into(),
                ask_first: false,
                network: false,
                mode: ShellMode::Quick
            },
            Command::AskAgent { prompt: "help".into(), input: None },
            Command::Send {
                window_id: None,
                msg_type: "os.open".into(),
                payload: json!({ "app": "notes" })
            },
            Command::Schedule { delay_ms: 1500, msg_type: "tick".into(), payload: Value::Null },
            Command::ReportError { error: "oops".into() },
            Command::Notify { title: "Tea".into(), text: "It is ready".into() },
            Command::Tell { event: "ready".into(), fields: [("cup".to_string(), json!(1))].into() },
            Command::MakeFolder { path: path() },
            Command::CopyPath { path: path(), new_path: "b".into() },
        ]
    );
}

#[test]
fn payloads_count_from_zero_outside_lua() {
    let sent = commands("cmd.send { msg_type = 'pick', payload = { index = 1 } }").unwrap();
    let payload = json!({ "index": 0 });
    assert_eq!(sent, [Command::Send { window_id: None, msg_type: "pick".into(), payload }]);
}

#[test]
fn wrong_commands_are_explained() {
    for (expression, expected) in [
        ("{ cmd.write_file { path = 'a' } }", "cmd.write_file needs the field `content`"),
        (
            "{ cmd.send { type = 'x' } }",
            "cmd.send has no field `type`. Its fields are: msg_type, payload, window_id",
        ),
        ("{ 'ls' }", "must return commands such as cmd.read_file(path), not the text \"ls\""),
        ("{ { cmd = 'format_disk' } }", "must return commands"),
    ] {
        let error = commands(expression).unwrap_err();
        assert!(error.contains(expected), "{expression}\n  got: {error}");
    }
}

#[test]
fn apps_may_reuse_the_names_of_lua_functions() {
    let source = "app = {}
        function next() end function type() end function select() end function error() end
        function update(m) end
        function view(m) return Window('T', { Column { Text('hi') } }) end";
    load("names", source).unwrap();
}

#[test]
fn an_app_can_have_menus_and_let_people_select_several_rows() {
    let source = "function view(m) return Window('Mail', {
            List { id = 'mail', items = { 'a', 'b', 'c' }, selected = { 1, 3 }, drops = { 2 } },
            menus = {
                { of = 'mail', items = {
                    { id = 'archive', label = 'Archive', icon = 'archive', keys = 'e' },
                    { label = '-' },
                    { id = 'delete', label = 'Delete', disabled = true },
                } },
                { items = { { id = 'new', label = 'New' } } },
            },
        }) end";
    let script = Script::build("test.lua", source, &[]).unwrap();
    let window = script.view(&json!({}), None).unwrap();
    let UiNode::Window { menus, children, .. } = &window else { panic!("{window:?}") };
    assert_eq!(menus.iter().map(|menu| menu.of.as_str()).collect::<Vec<_>>(), ["mail", ""]);
    assert!(menus[0].items[2].disabled && menus[0].items[0].keys == "e");
    let UiNode::List { selected, drops, .. } = &children[0] else { panic!("{children:?}") };
    assert_eq!((selected, drops), (&Some(vec![0, 2]), &vec![1]), "Lua counts from 1");
    assert_eq!(window.menu_items().count(), 4);
    let none = widget("List { id = 'mail', items = {}, selected = {} }").unwrap();
    assert!(matches!(none, UiNode::List { selected: Some(rows), .. } if rows.is_empty()));
}

#[test]
fn a_window_that_collects_things_needs_one_line_and_rows_can_say_more() {
    let code = "function view() return Window('T', { takes = { { id = 'add', entries = true } },
          List { id = 'l', items = { 'a', 'b' }, gives = { { text = 'A', day = 3 }, {} } },
          Feed { id = 'f', rows = { { title = 'x', gives = { from = 'Ann' } } } } }) end";
    let view = Script::build("t", code, &[]).unwrap().view(&json!({}), None).unwrap();
    let UiNode::Window { takes, .. } = &view else { panic!() };
    assert!(takes[0].entries && takes[0].label.is_empty());
    let Some(UiNode::List { gives, .. }) = view.find("l") else { panic!() };
    assert_eq!((gives.len(), &gives[0]["day"]), (2, &serde_json::json!(3)));
    let Some(UiNode::Feed { rows, .. }) = view.find("f") else { panic!() };
    assert_eq!(rows[0].gives["from"], "Ann");
}
