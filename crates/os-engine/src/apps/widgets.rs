//! Short ways to write the widgets and commands that the built-in apps use.

use os_core::ui::StepItem;
use os_core::{
    ButtonKind, Command, IconName, Message, Picture, PictureFit, SystemInfo, Takes, TextAlign,
    TextStyle, Tone, UiNode, WidgetMenu, fill, tr, tr_with,
};
use serde_json::{Value, json};

use super::BROWSER_ID;
use crate::desktop::DESKTOP_ID;

pub fn window(title: impl Into<String>, w: i32, h: i32, children: Vec<UiNode>) -> UiNode {
    let (id, title) = (String::new(), title.into());
    UiNode::Window {
        id,
        title,
        x: 0,
        y: 0,
        w,
        h,
        modal: false,
        flush: false,
        menus: Vec::new(),
        takes: Vec::new(),
        children,
    }
}

/// A window from edge to edge, without space around its content.
pub fn page(title: &str, w: i32, h: i32, children: Vec<UiNode>) -> UiNode {
    let mut page = window(title, w, h, children);
    if let UiNode::Window { flush, .. } = &mut page {
        *flush = true;
    }
    page
}

/// What a right click in the window offers.
pub fn with_menus(mut window: UiNode, items: Vec<WidgetMenu>) -> UiNode {
    if let UiNode::Window { menus, .. } = &mut window {
        *menus = items;
    }
    window
}

/// The same window, for files that the person drops on it or pastes.
pub fn with_takes(mut window: UiNode, all: Vec<Takes>) -> UiNode {
    if let UiNode::Window { takes, .. } = &mut window {
        *takes = all;
    }
    window
}

pub fn row(children: Vec<UiNode>) -> UiNode {
    UiNode::Row { gives: Default::default(), gap: None, children }
}

pub fn column(children: Vec<UiNode>) -> UiNode {
    UiNode::Column { gap: None, children }
}

/// A column with this much space between its parts.
pub fn spaced(gap: u16, children: Vec<UiNode>) -> UiNode {
    UiNode::Column { gap: Some(gap), children }
}

/// A part of a page with its name above it.
pub fn section(title: &str, children: Vec<UiNode>) -> UiNode {
    spaced(10, [vec![text(title, TextStyle::Strong)], children].concat())
}

pub fn split(ratio: f32, left: UiNode, right: UiNode) -> UiNode {
    UiNode::SplitPane { ratio, left: Box::new(left), right: Box::new(right), id: String::new() }
}

/// Rows with pictures. The list is a sidebar at the left of a `split` in a window without margins.
pub fn icon_list(
    id: &str,
    rows: impl IntoIterator<Item = (IconName, String)>,
    selected_index: Option<usize>,
) -> UiNode {
    let (icons, items) = rows.into_iter().unzip();
    UiNode::List {
        depths: Vec::new(),
        selected: None,
        drops: Vec::new(),
        gives: Vec::new(),
        id: id.into(),
        items,
        icons,
        notes: Vec::new(),
        selected_index,
        tones: Vec::new(),
    }
}

/// Rows with a picture, some words, and quiet ones at the right end. A row cuts off what doesn't fit.
pub fn noted_list(rows: impl IntoIterator<Item = (IconName, String, String)>) -> UiNode {
    let (rows, words): (Vec<_>, Vec<_>) =
        rows.into_iter().map(|(icon, item, note)| ((icon, item), note)).unzip();
    let mut list = icon_list("", rows, None);
    if let UiNode::List { notes, .. } = &mut list {
        *notes = words;
    }
    list
}

/// Keeps the selected rows as long as they are there. When all of them are gone, the next one is selected, so
/// that the keyboard can go on from there.
/// `old` are the rows as they were, and `is_there` says whether a row is there now.
pub fn kept_or_next(
    old: &[&str],
    selected: &[String],
    is_there: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut kept = Vec::new();
    for name in selected {
        if is_there(name) {
            kept.push(name.clone());
        }
    }
    if !kept.is_empty() {
        return kept;
    }
    // All of them are gone. The search starts at the last row that was selected.
    let is_selected = |name: &&str| selected.iter().any(|it| it == name);
    let Some(last) = old.iter().rposition(is_selected) else { return Vec::new() };
    // First the rows below it, then those above it, from near to far.
    for name in &old[last..] {
        if is_there(name) {
            return vec![name.to_string()];
        }
    }
    for name in old[..last].iter().rev() {
        if is_there(name) {
            return vec![name.to_string()];
        }
    }
    Vec::new()
}

/// The rows that are selected after a click on a list or table where a person can select several. Agents
/// and tests may say only which row they click.
pub fn chosen_rows(msg: &Message) -> Vec<usize> {
    let rows = msg.payload["selected"]
        .as_array()
        .map(|rows| rows.iter().filter_map(|row| usize::try_from(row.as_u64()?).ok()).collect());
    rows.unwrap_or_else(|| msg.index("index").into_iter().collect())
}

pub fn scroll(id: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::Scroll { id: id.into(), follow: false, children }
}

pub fn text(content: impl Into<String>, style: TextStyle) -> UiNode {
    UiNode::text(content, style)
}

pub fn dim(content: impl Into<String>) -> UiNode {
    text(content, TextStyle::Dim)
}

pub fn input(id: &str, value: &str, placeholder: &str) -> UiNode {
    UiNode::input(id, value, placeholder)
}

pub fn button(id: &str, label: &str, enabled: bool) -> UiNode {
    let mut button = UiNode::button(id, label, ButtonKind::Normal);
    if let UiNode::Button { disabled, .. } = &mut button {
        *disabled = !enabled;
    }
    button
}

/// Steps of a plan or of a check, one below the other, with what each one has come to.
pub fn steps(id: &str, items: Vec<StepItem>, selected_index: Option<usize>) -> UiNode {
    UiNode::Steps { id: id.into(), items, selected_index, follow: false }
}

pub fn checkbox(id: &str, label: &str, checked: bool) -> UiNode {
    UiNode::Checkbox { id: id.into(), label: label.into(), checked, done_style: false }
}

pub fn bitmap(picture: Picture, fit: PictureFit) -> UiNode {
    let Picture { w, h, pixels } = picture;
    UiNode::BitmapBox { w, h, pixels, fit, id: String::new() }
}

/// The picture of a web page. The page gets the mouse and the keys.
pub fn page_picture(id: &str, picture: Picture) -> UiNode {
    let Picture { w, h, pixels } = picture;
    UiNode::BitmapBox { w, h, pixels, fit: PictureFit::Page, id: id.into() }
}

/// Quiet words at the right end of a row, such as in a toolbar.
pub fn note(content: impl Into<String>) -> UiNode {
    UiNode::Text {
        content: content.into(),
        style: TextStyle::Dim,
        align: TextAlign::Right,
        tone: Tone::Neutral,
    }
}

pub fn table(
    id: &str,
    headers: &[&str],
    rows: Vec<Vec<String>>,
    icons: Vec<IconName>,
    selected: Option<usize>,
) -> UiNode {
    UiNode::Table {
        selected: None,
        drops: Vec::new(),
        gives: Vec::new(),
        id: id.into(),
        headers: headers.iter().map(|header| header.to_string()).collect(),
        rows,
        icons,
        selected_index: selected,
        tones: Vec::new(),
        tone_column: None,
    }
}

/// A message to this window. `os.` messages control the desktop.
pub fn send(msg_type: &str, payload: Value) -> Command {
    Command::Send { window_id: None, msg_type: msg_type.into(), payload }
}

pub fn send_to(window_id: &str, msg_type: &str, payload: Value) -> Command {
    Command::Send { window_id: Some(window_id.into()), msg_type: msg_type.into(), payload }
}

/// Opens an app and gives it a first message, as if a person clicked there. With `reuse`, a window of the
/// app that is open already gets the message, instead of a new window.
pub fn open_app(app: &str, msg_type: &str, payload: Value, reuse: bool) -> Command {
    send("os.open", opening(app, msg_type, payload, reuse))
}

/// The same as [`open_app`], but the desktop asks for it and not this window, as for the taskbar.
pub fn open_app_from_desktop(app: &str, msg_type: &str, payload: Value, reuse: bool) -> Command {
    send_to(DESKTOP_ID, "os.open", opening(app, msg_type, payload, reuse))
}

/// The payload of `os.open`. The OS reads a missing `reuse` as false, so it is only there when it is true.
fn opening(app: &str, msg_type: &str, payload: Value, reuse: bool) -> Value {
    let message = json!({ "msg_type": msg_type, "payload": payload });
    let mut opening = json!({ "app": app, "message": message });
    if reuse {
        opening["reuse"] = json!(true);
    }
    opening
}

/// Opens a web page in the Browser, where its address stands at the top.
pub fn browse(url: &str) -> Command {
    open_app(BROWSER_ID, "go", json!({ "value": url }), false)
}

/// Changes a setting of the OS, such as `language`.
pub fn change_setting(key: &str, value: Value) -> Command {
    send("os.setting", json!({ "key": key, "value": value }))
}

/// Forgets a password or a key that the OS keeps under this name.
pub fn forget_secret(name: &str) -> Command {
    send("os.secret", json!({ "name": name, "value": "" }))
}

/// Takes away the error that the window shows.
pub fn dismiss_error() -> Command {
    send("os.dismiss_error", json!({}))
}

/// How to reach the agent, such as `Press Ctrl+K`.
pub fn press_to_ask(system: &SystemInfo) -> String {
    match system.shortcuts.hint("ask") {
        Some(keys) => tr_with("Press {keys}", &[("keys", &keys)]),
        None => tr("Click on Ask").into(),
    }
}

/// Such as `1 line` or `12 lines`, from a translated text for one and one for all other numbers, where
/// `{count}` stands for the number.
pub fn count(number: usize, one: &str, many: &str) -> String {
    if number == 1 { one.into() } else { fill(many, &[("count", &number)]) }
}

/// Such as `18:42`, or `12-24 18:42` when it was not on the same day as `latest`. Both times are written
/// like `2026-12-24 18:42`.
pub fn short_time<'a>(time: &'a str, latest: &str) -> &'a str {
    let day = "2026-12-24".len();
    let is_same_day = time.get(..day) == latest.get(..day);
    let from = if is_same_day { day + 1 } else { "2026-".len() };
    time.get(from..).unwrap_or_default()
}

/// At most `max` characters of a text.
pub fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some(_) => text.chars().take(max.saturating_sub(1)).chain(['…']).collect(),
        None => text.into(),
    }
}

/// For a path, where the beginning and the end say the most.
pub fn shorten_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.into();
    }
    let kept = max.saturating_sub(1);
    let start = kept / 3;
    let end = count - (kept - start);
    text.chars().take(start).chain(['…']).chain(text.chars().skip(end)).collect()
}
