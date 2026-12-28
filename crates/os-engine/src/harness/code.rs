//! The Lua code of a window, as the agent sees it. It can't change what an app does before it knows how the
//! app does it, so the code is in every request.

use serde_json::{Value, json};

use super::cut;
use crate::runtime::Runtime;

/// Instead of the code of an app that is written in Rust, so that nobody looks for it.
const IN_RUST: &str = "-- This app is written in Rust, so there is no code to read. A patch can change its view, \
                       with the default as its second argument. The model is read-only.";
/// An app with more characters is described by its parts.
const MAX_CODE: usize = 16_000;

impl Runtime {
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
            Some(source) if source.chars().count() > MAX_CODE => outline(&source),
            Some(source) => source,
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
    fn a_long_app_is_described_by_its_parts() {
        let code =
            "app = {}\n\nfunction init()\n  local x = {\n  }\nend\nlocal function a() end\nx = 1";
        let outline = outline(code);
        assert!(outline.contains("has 8 lines"), "{outline}");
        let parts: Vec<&str> = outline.lines().skip(1).collect();
        assert_eq!(parts, ["1: app = {}", "3: function init()", "7: local function a() end"]);
    }
}
