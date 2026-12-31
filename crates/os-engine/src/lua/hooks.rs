//! Lua patches for the built-in Rust apps ("thick Rust, thin Lua"). A patch may define one or
//! both of these:
//!
//! ```lua
//! function view(m, default) -- changes the window: gets the Rust app's tree, returns a tree
//!   table.insert(default.children, Button { id = "count", label = "Count files" })
//!   return default
//! end
//!
//! function update(m, msg) -- replaces what a message does: returns a list of commands
//!   if msg.type == "count" then return { cmd.shell("ls | wc -l") } end
//! end                       -- or nil, and the Rust app handles the message
//! ```
//!
//! A message of its own that no widget sends is in `app = { messages = { "tick" } }`.
//!
//! A hook can read the model but not change it. Positions inside the model count from 0,
//! because it is the Rust app's own data; those in widgets and messages count from 1.

use std::collections::BTreeSet;

use os_core::{Command, Message, OsError, UiNode};
use serde_json::Value;

use super::app::{collect_messages, error_text, manifest};
use super::script::Script;
use crate::taking::keep_folders;

/// What the hooks do without a patch. It also lets a patch extend an earlier one with
/// `local old = view`, just like in a Lua app.
const NO_HOOKS: &str = "app = {}
function view(m, default) return default end
function update(m, msg) end";

#[derive(Default)]
pub struct LuaHooks {
    patches: Vec<String>,
    /// Missing while there are no patches, so an unpatched app pays nothing.
    script: Option<Script>,
}

impl LuaHooks {
    pub fn new() -> LuaHooks {
        LuaHooks::default()
    }

    /// Adds a patch if the app's window can still be shown with it. Otherwise nothing changes.
    pub fn apply(
        &mut self,
        code: &str,
        model: &Value,
        default_view: &UiNode,
    ) -> Result<(), OsError> {
        let mut patches = self.patches.clone();
        patches.push(code.into());
        let script = Script::build("hooks", NO_HOOKS, &patches)?;
        script.required("update")?;
        manifest(&script)?;
        script.view(model, Some(default_view))?;
        self.patches = patches;
        self.script = Some(script);
        Ok(())
    }

    /// The patched window. When the patch fails, the Rust app's own window with the error in it.
    pub fn view(&self, model: &Value, default: UiNode) -> UiNode {
        let Some(script) = &self.script else { return default };
        match script.view(model, Some(&default)) {
            Ok(mut view) => {
                keep_folders(&mut view, Some(&default));
                view
            }
            Err(error) => with_error(default, &error),
        }
    }

    /// The commands to run instead of the Rust app's `update`, or `None` to let it run. A patch
    /// that fails reports its error and the Rust app does nothing.
    pub fn update(&self, model: &Value, msg: &Message) -> Option<Vec<Command>> {
        let report = |error: OsError| Some(vec![Command::ReportError { error: error.to_string() }]);
        self.script.as_ref()?.update_hook(model, msg).unwrap_or_else(report)
    }

    /// The messages of the Rust app, and those that the patches added: from widgets in the patched
    /// `view`, and from the list `app.messages`.
    pub fn messages(&self, own: &[&str], view: &UiNode) -> Vec<String> {
        let mut messages: Vec<String> = own.iter().map(ToString::to_string).collect();
        let Some(script) = &self.script else { return messages };
        let mut added = BTreeSet::new();
        collect_messages(view, &mut added);
        added.extend(manifest(script).unwrap_or_default().messages);
        added.retain(|name| !messages.contains(name));
        messages.extend(added);
        messages
    }

    pub fn patches(&self) -> &[String] {
        &self.patches
    }

    /// Goes back to exactly these patches, for undo and after a restart.
    pub fn restore(&mut self, patches: &[String]) -> Result<(), OsError> {
        if patches == self.patches {
            return Ok(());
        }
        self.script = match patches {
            [] => None,
            _ => Some(Script::build("hooks", NO_HOOKS, patches)?),
        };
        self.patches = patches.to_vec();
        Ok(())
    }
}

fn with_error(mut view: UiNode, error: &OsError) -> UiNode {
    if let UiNode::Window { children, .. } = &mut view {
        children.push(error_text(error));
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use os_core::Actor;
    use serde_json::json;

    fn files() -> UiNode {
        serde_json::from_value(json!({ "type": "window", "title": "Files", "children": [
            { "type": "list", "id": "pick", "items": ["a", "b"], "selected_index": 0 }
        ]}))
        .unwrap()
    }

    fn patched(code: &str) -> LuaHooks {
        let mut hooks = LuaHooks::new();
        hooks.apply(code, &json!({ "path": "." }), &files()).unwrap();
        hooks
    }

    fn click(msg_type: &str) -> Message {
        Message::new(Actor::Human, "files", msg_type, json!({ "index": 1 }))
    }

    const ADD_BUTTON: &str = "local old = view
        function view(m, default)
          local tree = old(m, default)
          table.insert(tree.children, Button { id = 'count', label = 'Count ' .. m.path })
          return tree
        end";

    #[test]
    fn without_patches_nothing_changes() {
        let hooks = LuaHooks::new();
        assert_eq!(hooks.view(&json!({}), files()), files());
        assert_eq!(hooks.update(&json!({}), &click("pick")), None);
    }

    #[test]
    fn a_patch_extends_the_default_view_and_leaves_messages_alone() {
        let hooks = patched(ADD_BUTTON);
        let view = hooks.view(&json!({ "path": "src" }), files());
        assert_eq!(view.children()[0], files().children()[0], "the selection must not move");
        let label = serde_json::to_value(view.find("count").unwrap()).unwrap()["label"].clone();
        assert_eq!(label, "Count src");
        assert_eq!(hooks.update(&json!({}), &click("pick")), None);
    }

    #[test]
    fn a_patch_can_replace_what_a_message_does() {
        let hooks = patched(
            "function update(m, msg)
               if msg.type == 'pick' then return { cmd.read_file(m.path .. msg.index) } end
               if msg.type == 'ignore' then return {} end
             end",
        );
        let model = json!({ "path": "file" });
        let read = Command::ReadFile { path: "file2".into(), lines: None };
        assert_eq!(hooks.update(&model, &click("pick")), Some(vec![read]));
        assert_eq!(hooks.update(&model, &click("ignore")), Some(vec![]));
        assert_eq!(hooks.update(&model, &click("other")), None);
    }

    #[test]
    fn the_messages_of_a_patch_are_known() {
        let own = ["pick", "open"];
        assert_eq!(LuaHooks::new().messages(&own, &files()), own);
        let hooks = patched(&format!("app.messages = {{ 'tick' }} {ADD_BUTTON}"));
        let view = hooks.view(&json!({ "path": "." }), files());
        assert_eq!(hooks.messages(&own, &view), ["pick", "open", "count", "tick"]);
    }

    #[test]
    fn a_bad_patch_leaves_the_earlier_ones_working() {
        let mut hooks = patched(ADD_BUTTON);
        let list = "app = { messages = 1 }";
        for bad in ["function view(m, d) return nil end", "syntax error", "view = nil", list] {
            assert!(hooks.apply(bad, &json!({ "path": "." }), &files()).is_err(), "{bad}");
        }
        assert_eq!(hooks.patches(), [ADD_BUTTON]);
        assert!(hooks.view(&json!({ "path": "." }), files()).find("count").is_some());
    }

    #[test]
    fn errors_while_running_are_shown_and_reported() {
        let hooks = patched(
            "function view(m, default) if m.broken then error('oh no') end return default end
             function update(m, msg) error('not now') end",
        );
        let view = hooks.view(&json!({ "broken": true }), files());
        assert_eq!(view.children().len(), 2);
        assert!(format!("{:?}", view.children()[1]).contains("oh no"));
        let commands = hooks.update(&json!({}), &click("pick")).unwrap();
        assert!(
            matches!(&commands[..], [Command::ReportError { error }] if error.contains("not now"))
        );
    }

    #[test]
    fn restore_goes_back_and_forward() {
        let mut hooks = patched(ADD_BUTTON);
        hooks.restore(&[]).unwrap();
        assert_eq!(hooks.view(&json!({ "path": "." }), files()), files());
        hooks.restore(&[ADD_BUTTON.into()]).unwrap();
        assert!(hooks.view(&json!({ "path": "." }), files()).find("count").is_some());
    }
}
