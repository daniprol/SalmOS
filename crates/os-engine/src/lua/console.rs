//! A line of Lua in the terminal: `:os.windows()`, or `cat users.json | : ui.table()`. It computes
//! with the output of the stage before and has no commands, so it can't change anything.
//!
//! `console.lua` has the functions that such a line can use.

use mlua::{Function, Value as LuaValue};
use os_core::{OsError, UiNode, WindowInfo};
use serde_json::Value;

use super::data;
use super::sandbox::readable;
use super::script::Script;

/// What a line of Lua makes.
#[derive(Debug)]
pub enum Answer {
    /// `text` is for the terminal. The next stage gets the value itself as JSON, when there is one.
    Text {
        text: String,
        value: Option<Value>,
    },
    Window(UiNode),
}

pub fn evaluate(
    code: &str,
    input: Option<&str>,
    windows: &[WindowInfo],
) -> Result<Answer, OsError> {
    let script = Script::build("line", "cmd = nil", &[])?;
    let lua = script.sandbox.lua();
    lua.globals().set("input", input.unwrap_or_default()).map_err(readable)?;
    let from_json = lua.create_function(|lua, text: mlua::LuaString| {
        let value = serde_json::from_slice::<Value>(&text.as_bytes());
        let value = value.map_err(|error| mlua::Error::runtime(format!("no JSON: {error}")))?;
        data::to_lua(lua, &value).map_err(mlua::Error::external)
    });
    let to_json = lua.create_function(|_, value: LuaValue| {
        let value = data::from_lua(value, "value").map_err(mlua::Error::external)?;
        Ok(value.to_string())
    });
    let windows = serde_json::to_value(windows).unwrap_or_default();
    let windows = data::to_lua(lua, &windows)?;
    let tools = (
        from_json.map_err(readable)?,
        to_json.map_err(readable)?,
        windows,
        script.check_view.clone(),
    );
    let finish: Function = script.sandbox.run("console", include_str!("console.lua"), tools)?;

    // `1 + 1` is a value, and `local t = json() return #t` is code that returns one.
    let as_value = format!("return {code}");
    let is_value = lua.load(&as_value).into_function().is_ok();
    let result: LuaValue =
        script.sandbox.run("line", if is_value { &as_value } else { code }, ())?;
    let (kind, text, value): (String, String, LuaValue) = script.sandbox.call(&finish, result)?;
    Ok(match kind.as_str() {
        "window" => Answer::Window(data::view_from_lua(value)?),
        "data" => Answer::Text { text, value: Some(data::from_lua(value, "result")?) },
        _ => Answer::Text { text, value: None },
    })
}

#[cfg(test)]
mod tests {
    use os_core::IconName;

    use super::*;

    fn run(code: &str, input: &str) -> Result<Answer, String> {
        let window = |id: &str, title: &str| WindowInfo {
            id: id.into(),
            title: title.into(),
            icon: IconName::Notes,
            focused: id == "notes",
            minimized: false,
            away: false,
            unsaved: false,
            news: 0,
        };
        let windows = [window("notes", "Notes"), window("todo", "To-do")];
        evaluate(code, Some(input), &windows).map_err(|error| error.to_string())
    }

    #[track_caller]
    fn text(code: &str, input: &str) -> String {
        match run(code, input).unwrap() {
            Answer::Text { text, .. } => text,
            other => panic!("no text: {other:?}"),
        }
    }

    #[test]
    fn a_line_is_a_value_or_code_that_returns_one() {
        for (code, input, expected) in [
            ("1 + 1", "", "2"),
            ("local n = #lines() return n * 2", "a\nb\n", "4"),
            ("input:upper()", "hi", "HI"),
            ("lines()", "a\r\nb\n\n", "a\nb"),
            ("json().name", r#"{"name": "Ana"}"#, "Ana"),
            ("rows()[1].COMMAND", "PID COMMAND\n 12   sh -c x", "sh -c x"),
            ("rows(',')[2].b", "a,b\n1,\n3,4", "4"),
            ("rows(',')[1].b == ''", "a,b\n1,", "true"),
            ("os.windows()[2].title", "", "To-do"),
            ("nil", "", ""),
            ("{}", "", "(nothing)"),
        ] {
            assert_eq!(text(code, input), expected, "{code}");
        }
    }

    #[test]
    fn data_is_aligned_for_a_person_and_stays_data_for_the_next_stage() {
        let input = r#"[{"name": "Ana", "age": 30}, {"name": "Bo", "age": 4, "tags": ["x"]}]"#;
        let Answer::Text { text, value } = run("json()", input).unwrap() else { panic!() };
        assert_eq!(text, "name  age  tags\nAna   30   \nBo    4    [\"x\"]");
        assert_eq!(value.unwrap(), serde_json::from_str::<Value>(input).unwrap());
    }

    #[test]
    fn a_widget_opens_a_window() {
        let table = |code: &str, input: &str| match run(code, input).unwrap() {
            Answer::Window(UiNode::Window { title, children, .. }) => match &children[..] {
                [UiNode::Table { headers, rows, .. }] => (title, headers.clone(), rows.clone()),
                other => panic!("no table: {other:?}"),
            },
            other => panic!("no window: {other:?}"),
        };
        let (title, headers, rows) = table("ui.table()", r#"[{"id": 1, "a": null}, {"id": 2}]"#);
        assert_eq!((title.as_str(), headers), ("Output", vec!["id".to_string()]));
        assert_eq!(rows, [["1"], ["2"]]);
        assert_eq!(table("ui.table()", "PID CMD\n1 sh").2, [["1", "sh"]]);
        assert_eq!(table("ui.table(json())", r#"{"b": 1, "a": "x"}"#).2, [["b", "1"], ["a", "x"]]);
        assert_eq!(table("ui.table(lines())", "x\ny").2, [["x"], ["y"]]);
        let counted = "Window('Lines', { Text(#lines()) })";
        assert!(matches!(run(counted, "a"), Ok(Answer::Window(_))));
    }

    #[test]
    fn mistakes_are_explained_and_nothing_can_be_changed() {
        for (code, expected) in [
            ("json()", "no JSON"),
            ("cmd.shell('rm x')", "cmd"),
            ("lines", "brackets"),
            ("while true do end", "ran too long"),
            ("os.remove('x')", "remove"),
        ] {
            let error = run(code, "no json").unwrap_err();
            assert!(error.contains(expected), "{code}: {error}");
        }
    }
}
