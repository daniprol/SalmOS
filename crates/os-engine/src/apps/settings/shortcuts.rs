//! The page of the settings where a person changes the keys of the shortcuts, and adds their own.

use os_core::shortcut::{ACTIONS, ASK, ChangedKeys, Group, OPEN, with_keys};
use os_core::ui::RECORD_KEYS;
use os_core::{
    AppInfo, ButtonKind, Command, Keys, Message, OsError, Shortcut, SystemInfo, to_translate, tr,
    tr_with,
};
use os_core::{TextStyle, UiNode};
use serde::Serialize;
use serde_json::{Value, json};

use crate::apps::widgets::{button, dim, input, row, section, send, spaced, text};

const HOW: &str = to_translate(
    "Click on some keys, and then press the new ones. Backspace takes them away. If \
                   nothing happens, the desktop around SalmOS uses these keys itself.",
);
const ADD: &str = to_translate("Add keys");
/// The buttons that give keys to what was chosen or written next to them.
const NEW_APP: &str = "new_app";
const NEW_REQUEST: &str = "new_request";

/// What the person is doing on this page.
#[derive(Default, Serialize)]
pub struct Draft {
    /// The last keys, when they can't be used.
    refused: Option<Refused>,
    /// The place of an app in the list of those without a shortcut.
    app: usize,
    request: String,
    wants_reset: bool,
}

#[derive(Serialize)]
struct Refused {
    action: String,
    keys: String,
    why: String,
    /// The action that has these keys now.
    other: Option<String>,
}

pub fn update(draft: &mut Draft, system: &SystemInfo, msg: &Message) -> Vec<Command> {
    let arg = msg.text("arg").unwrap_or_default();
    draft.wants_reset = msg.msg_type == "reset_all";
    match msg.msg_type.as_str() {
        "record_keys" => {
            let Some(keys) = msg.text("keys") else { return Vec::new() };
            let action = match arg {
                NEW_APP => {
                    let app = other_apps(system).into_iter().nth(draft.app);
                    app.map(|app| format!("{OPEN}{}", app.id))
                }
                NEW_REQUEST => Some(format!("{ASK}{}", draft.request.trim())),
                action => Some(action.into()),
            };
            return action.map(|it| change(draft, system, it, keys)).unwrap_or_default();
        }
        "use_here" => {
            if let Some(refused) = draft.refused.take() {
                forget_new(draft, &refused.action);
                return take_over(refused, system);
            }
        }
        "reset_keys" => {
            draft.refused = None;
            return vec![set(arg, Value::Null)];
        }
        "reset_all_now" => {
            *draft = Draft::default();
            return vec![send("os.setting", json!({ "key": "shortcuts", "value": {} }))];
        }
        NEW_APP => draft.app = msg.index("index").unwrap_or_default(),
        NEW_REQUEST => draft.request = msg.text("value").unwrap_or_default().into(),
        _ => {}
    }
    Vec::new()
}

fn set(action: &str, keys: Value) -> Command {
    send("os.setting", json!({ "key": format!("shortcuts.{action}"), "value": keys }))
}

fn change(draft: &mut Draft, system: &SystemInfo, action: String, keys: &str) -> Vec<Command> {
    draft.refused = None;
    match with_keys(&system.settings.shortcuts, &action, Some(keys)) {
        Ok(_) => {
            forget_new(draft, &action);
            vec![set(&action, keys.into())]
        }
        Err(error) => {
            let why = match error {
                OsError::Invalid(why) => why,
                other => other.to_string(),
            };
            let taken = keys.parse().ok().and_then(|keys: Keys| system.shortcuts.find(&keys));
            let other = taken.map(|other| other.action.clone()).filter(|other| *other != action);
            draft.refused = Some(Refused { action, keys: keys.into(), why, other });
            Vec::new()
        }
    }
}

/// A new shortcut has a row of its own now.
fn forget_new(draft: &mut Draft, action: &str) {
    if action.starts_with(ASK) {
        draft.request.clear();
    }
    draft.app = 0;
}

/// The other action keeps the rest of its keys.
fn take_over(refused: Refused, system: &SystemInfo) -> Vec<Command> {
    let without = |other: String| {
        let rest = system.shortcuts.keys_of(&other).iter().map(Keys::to_string);
        let rest: Vec<String> = rest.filter(|keys| *keys != refused.keys).collect();
        set(&other, rest.join(" ").into())
    };
    let own = set(&refused.action, refused.keys.clone().into());
    refused.other.map(without).into_iter().chain([own]).collect()
}

pub fn view(draft: &Draft, system: &SystemInfo) -> Vec<UiNode> {
    let part = |group: Group| {
        let all = system.shortcuts.0.iter().filter(|shortcut| shortcut.group == group);
        let mut rows: Vec<UiNode> =
            all.map(|it| shortcut_row(it, draft, &system.settings.shortcuts)).collect();
        match group {
            Group::Apps => rows.extend(new_app(draft, system)),
            Group::Agent => rows.extend(new_request(draft, system)),
            Group::Windows | Group::Editing => {}
        }
        section(group.name(), vec![spaced(4, rows)])
    };
    let groups = [Group::Windows, Group::Agent, Group::Apps, Group::Editing].map(part);
    let mut parts = vec![dim(tr(HOW))];
    parts.extend(groups);
    parts.push(reset_all(draft, &system.settings.shortcuts));
    if let Some(keys) = system.shortcuts.hint("shortcuts") {
        parts.push(dim(tr_with(
            "{keys} shows all shortcuts, also those for writing text, which stay as they are.",
            &[("keys", &keys)],
        )));
    }
    vec![spaced(22, parts)]
}

fn shortcut_row(shortcut: &Shortcut, draft: &Draft, changed: &ChangedKeys) -> UiNode {
    let Shortcut { action, name, keys, .. } = shortcut;
    let keys: Vec<String> = keys.iter().map(Keys::to_string).collect();
    let label = if keys.is_empty() { tr(ADD).into() } else { keys.join(" ") };
    let mut parts = vec![text(name, TextStyle::Normal)];
    if changed.contains_key(action) {
        let is_usual = ACTIONS.iter().any(|it| it.id == action);
        let back = if is_usual { tr("Reset") } else { tr("Remove") };
        parts.push(UiNode::button(&format!("reset_keys:{action}"), back, ButtonKind::Plain));
    }
    parts.push(button(&format!("{RECORD_KEYS}{action}"), &label, true));
    with_problem(row(parts), problem(draft, action))
}

/// The empty line below the problem shows that it is about the row above it.
fn with_problem(row: UiNode, problem: Option<UiNode>) -> UiNode {
    match problem {
        Some(problem) => spaced(0, vec![row, problem, text("", TextStyle::Normal)]),
        None => row,
    }
}

/// Why the new keys of this action can't be used.
fn problem(draft: &Draft, action: &str) -> Option<UiNode> {
    let refused = draft.refused.as_ref().filter(|refused| refused.action == action)?;
    let words = text(&refused.why, TextStyle::Error);
    Some(match refused.other {
        Some(_) => row(vec![words, button("use_here", tr("Use it here"), true)]),
        None => words,
    })
}

fn new_app(draft: &Draft, system: &SystemInfo) -> Vec<UiNode> {
    let apps = other_apps(system);
    let Some(chosen) = apps.get(draft.app).or(apps.first()) else { return Vec::new() };
    let action = format!("{OPEN}{}", chosen.id);
    let select = UiNode::Select {
        id: NEW_APP.into(),
        options: apps.iter().map(|app| tr_with("Open {app}", &[("app", &app.title)])).collect(),
        selected_index: draft.app.min(apps.len() - 1),
    };
    // The empty text keeps the button at the end of the row, like those above it.
    let empty = text("", TextStyle::Normal);
    let add = button(&format!("{RECORD_KEYS}{NEW_APP}"), tr(ADD), true);
    vec![with_problem(row(vec![select, empty, add]), problem(draft, &action))]
}

fn new_request(draft: &Draft, system: &SystemInfo) -> Vec<UiNode> {
    let request = draft.request.trim();
    let action = format!("{ASK}{request}");
    let example = tr("Your own request, such as: tidy up my windows");
    let can_add = !request.is_empty() && system.shortcuts.keys_of(&action).is_empty();
    let row = row(vec![
        input(NEW_REQUEST, &draft.request, example),
        button(&format!("{RECORD_KEYS}{NEW_REQUEST}"), tr(ADD), can_add),
    ]);
    let problem = problem(draft, &action).filter(|_| can_add);
    vec![with_problem(row, problem)]
}

/// The apps that have no shortcut, also those in the drawer.
fn other_apps(system: &SystemInfo) -> Vec<AppInfo> {
    let saved = system.saved_apps.iter().map(|app| &app.info);
    let has_none = |app: &&AppInfo| {
        let action = format!("{OPEN}{}", app.id);
        !system.shortcuts.0.iter().any(|shortcut| shortcut.action == action)
    };
    system.apps.iter().chain(saved).filter(has_none).cloned().collect()
}

fn reset_all(draft: &Draft, changed: &ChangedKeys) -> UiNode {
    if !draft.wants_reset {
        return row(vec![button("reset_all", tr("Reset all"), !changed.is_empty())]);
    }
    row(vec![
        text(tr("All keys as they were at first, and your own shortcuts gone?"), TextStyle::Normal),
        button("reset_all_now", tr("Reset all"), true),
        button("keep_keys", tr("Cancel"), true),
    ])
}
