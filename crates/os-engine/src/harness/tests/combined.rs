//! Windows that an agent makes of several files at once.

use super::*;

fn new_app(source: &str) -> ToolCall {
    ToolCall::PatchWindow {
        window_id: "both".into(),
        lua: source.into(),
        new_window: true,
        old: String::new(),
    }
}

/// The answer to an agent that makes this app beside the files `a.toy` and `b.txt`.
fn made(source: &str) -> (TestDesk, ToolResult) {
    let (mut desk, seen) = desk(vec![vec![new_app(source)]]);
    desk.write("a.toy", "red|one\nblue|two\n");
    desk.write("b.txt", "three");
    desk.ask("pad", "put both into one window");
    desk.wait();
    let result = requests(&seen).last().unwrap().history[0].1.clone();
    (desk, result)
}

#[test]
fn a_new_app_is_tried_with_the_text_of_files_that_are_no_text() {
    let source = "app = { title = 'Both', capabilities = { 'fs_read' }, messages = { 'files_changed' } }
        function init() return { a = '', b = '' } end
        function update(m, msg)
          if msg.type == 'files_changed' then return m, { cmd.read_file('a.toy'), cmd.read_file('b.txt') } end
          if msg.type == 'file_read' then m[msg.path:sub(1, 1)] = msg.content end
          return m
        end
        function view(m) return Window('Both', { Text(m.a), Text(m.b) }) end";
    let (desk, result) = made(source);
    assert_eq!(result.output["opened"], "both", "{result:?}");
    assert_eq!(desk.model("both"), json!({ "a": "one\ntwo", "b": "three" }));
}

#[test]
fn a_document_that_the_app_never_opens_is_a_mistake() {
    let source = |commands: &str| {
        format!(
            "app = {{ title = 'Both', capabilities = {{ 'fs_read' }}, messages = {{ 'files_changed' }} }}
            function init() return {{}} end
            function update(m, msg)
              if msg.type == 'files_changed' then return m, {{ {commands} }} end
              return m
            end
            function view(m) return Window('Both', {{ Document('page', 'b.txt') }}) end"
        )
    };
    let (_, result) = made(&source(""));
    let problem = result.output.as_str().unwrap_or_default();
    assert!(!result.ok && problem.contains("cmd.open_document(\"b.txt\")"), "{result:?}");
    let (_, result) = made(&source("cmd.open_document('b.txt')"));
    assert!(result.ok, "{result:?}");
}

#[test]
fn new_code_of_an_open_app_gets_its_files_at_once() {
    let app =
        "app = { title = 'Both', capabilities = { 'fs_read' }, messages = { 'files_changed' } }
        function init() return {} end
        function update(m, msg) return m end
        function view(m) return Window('Both', { Text(m.b or '') }) end";
    let more = "function update(m, msg)
          if msg.type == 'files_changed' then return m, { cmd.read_file('b.txt') } end
          if msg.type == 'file_read' then m.b = msg.content end
          return m
        end";
    let change = ToolCall::PatchWindow {
        window_id: "both".into(),
        lua: more.into(),
        new_window: false,
        old: String::new(),
    };
    let (mut desk, _) = desk(vec![vec![new_app(app)], vec![change]]);
    desk.write("b.txt", "three");
    desk.ask("pad", "show the file");
    desk.wait();
    assert_eq!(desk.model("both"), json!({ "b": "three" }));
}
