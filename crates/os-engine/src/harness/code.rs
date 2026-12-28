//! The Lua code of a window, as the agent sees it. It can't change what an app does before it knows how the
//! app does it, so the code is in every request.

use serde_json::{Value, json};

use super::cut;
use crate::runtime::Runtime;

/// Instead of the code of an app that is written in Rust, so that nobody looks for it.
const IN_RUST: &str = "-- This app is written in Rust, so there is no code to read. A patch can change its view, \
                       with the default as its second argument. The model is read-only.";
/// Added to an app that starts over like this. With such notes a model writes its patch right in one go, and
/// without them it often finds out only from an error.
const STARTS_OVER: &str = "-- NOTE: this app starts over with `return init()`. What your patch keeps in the model is \
                           lost then, unless your `update` puts it back.";
/// Instead of the code of a long app in a request. With its outline there, a small model read the code and patched
/// the app when it only had to change the document in it.
const IS_LONG: &str = "-- The code of this app is long. Only if you have to change how the app looks or works, `inspect_ui` \
                       with this window shows which part is on which line. To read or change the file that is open \
                       in it, you don't need the code.";
/// An app with more characters is described by its parts.
const MAX_CODE: usize = 16_000;

impl Runtime {
    /// What a request has of the code.
    pub(super) fn code_for_request(&self, window_id: &str) -> Vec<String> {
        let mut code = self.code_in_brief(window_id);
        let is_long = self.source_of(window_id).is_some_and(|it| it.chars().count() > MAX_CODE);
        if is_long && let Some(source) = code.first_mut() {
            *source = IS_LONG.into();
        }
        code
    }

    /// What agents wrote for a window: the app itself, if it is theirs, and then the patches.
    pub(super) fn agent_code(&self, window_id: &str) -> Vec<String> {
        let source = self.windows.get(window_id).and_then(|window| window.source.clone());
        source.into_iter().chain(self.patches_of(window_id)).collect()
    }

    /// The whole code of a window: the app itself, unless it is written in Rust, and then the patches. A long
    /// app is only an outline here.
    pub(super) fn code_in_brief(&self, window_id: &str) -> Vec<String> {
        if self.app(window_id).is_none() {
            return Vec::new();
        }
        let source = match self.source_of(window_id) {
            Some(source) => {
                let notes = notes_for_a_patch(&source);
                let is_long = source.chars().count() > MAX_CODE;
                let code = if is_long { outline(&source) } else { source };
                format!("{code}{notes}")
            }
            None => IN_RUST.into(),
        };
        let patches = self.patches_of(window_id).into_iter().map(|patch| cut(&patch, MAX_CODE));
        [source].into_iter().chain(patches).collect()
    }

    /// Some lines of an app that is too long for [`Runtime::code_in_brief`].
    pub(super) fn lines_of_code(
        &self,
        window_id: &str,
        [first, last]: [usize; 2],
    ) -> Result<Value, String> {
        let source = self.source_of(window_id);
        let source =
            source.ok_or("this window has no Lua code of its own: it is written in Rust")?;
        let lines: Vec<&str> = source.lines().collect();
        let end = last.min(lines.len());
        let start = first.saturating_sub(1).min(end);
        Ok(json!({
            "code": lines[start..end].join("\n"), "lines": [start + 1, end], "total": lines.len(),
        }))
    }

    pub(super) fn source_of(&self, window_id: &str) -> Option<String> {
        let window = self.windows.get(window_id)?;
        window.source.clone().or_else(|| window.app.code().map(String::from))
    }

    fn patches_of(&self, window_id: &str) -> Vec<String> {
        self.app(window_id).map(|app| app.snapshot().patches).unwrap_or_default()
    }
}

/// What goes wrong easily in a patch of this app.
fn notes_for_a_patch(source: &str) -> String {
    let mut notes = String::new();
    let locals = source.lines().filter_map(|line| line.strip_prefix("local function "));
    let names: Vec<&str> = locals.filter_map(|line| Some(line.split_once('(')?.0)).collect();
    if !names.is_empty() {
        notes += &format!(
            "\n-- NOTE: these functions are local, so your patch can't replace or call them: {}. Write your own, \
             and replace each function that calls them too.",
            names.join(", ")
        );
    }
    if source.contains("return init()") {
        notes += &format!("\n{STARTS_OVER}");
    }
    notes
}

/// Which function and which global table of an app begins on which line.
fn outline(source: &str) -> String {
    let is_table = |line: &str| {
        line.split_once(" = {").is_some_and(|(name, _)| {
            name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        })
    };
    let begins = |line: &str| {
        line.starts_with("function ") || line.starts_with("local function ") || is_table(line)
    };
    let parts = (1..).zip(source.lines()).filter(|(_, line)| begins(line));
    let parts: Vec<String> = parts.map(|(number, line)| format!("{number}: {line}")).collect();
    format!(
        "-- The code of this app has {} lines. These are the lines where its parts begin. Before you change \
         one, read it with `inspect_ui` and `code_lines`.\n{}",
        source.lines().count(),
        parts.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_hears_what_it_cannot_reach_and_what_gets_lost() {
        let code = "local function add(m) end\nfunction update(m)\n  return init()\nend\nlocal function sum(m) end";
        let notes = notes_for_a_patch(code);
        assert!(notes.contains("call them: add, sum."), "{notes}");
        assert!(notes.contains("starts over"), "{notes}");
        assert_eq!(notes_for_a_patch("function init() end"), "");
    }

    #[test]
    fn a_long_app_is_described_by_its_parts() {
        let code =
            "app = {}\n\nfunction init()\n  local x = {\n  }\nend\nlocal function a() end\nx = 1";
        let outline = outline(code);
        assert!(outline.contains("has 8 lines"), "{outline}");
        let parts: Vec<&str> = outline.lines().skip(1).collect();
        assert_eq!(parts, ["1: app = {}", "3: function init()", "7: local function a() end"]);
    }
}
