//! What a right click offers. The apps say what their own widgets have, and every text, window and widget
//! has the same things everywhere.
//!
//! The items are made from the latest desktop for each picture, so a choice is always about what the
//! person sees.

use os_core::{
    AgentMark, Desktop, DocumentLook, IconName, Keys, MarkKind, MenuItem, TITLE_MENU, UiNode,
    WidgetMenu, WordHere, tr, tr_with,
};
use os_look::widgets::Act;

use super::events::find;
use super::events::handing::rows_to_copy;
use super::layout::{Parts, Placed, ScreenLayout, WindowPart, file_name};
use super::view_state::{DESKTOP, ViewState, WidgetKey};

/// The open menu. Which items it has is not a part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenu {
    pub about: About,
    /// The mark there, by its id. What can be done with it comes first.
    pub mark: Option<u64>,
    /// Where it opens.
    pub at: (i32, i32),
    /// What is highlighted.
    pub picked: Option<Does>,
    /// It was opened with a key, so its first item is highlighted.
    pub by_keys: bool,
}

/// What a menu is about.
#[derive(Debug, Clone, PartialEq)]
pub enum About {
    /// A widget with items of its own, or a text.
    Widget(WidgetKey),
    /// A place without such a widget. There may be another one, for the agent.
    Place(WidgetKey),
    /// The title bar of a window, or its button in the taskbar. In a dock, the icon of an app is there
    /// together with its window.
    Window { id: String, icon: Option<String> },
    /// Only the mark of the menu, after a usual click on it.
    Mark { window: String },
}

/// What an item of a menu does.
#[derive(Debug, Clone, PartialEq)]
pub enum Does {
    /// A dividing line, or an item that can't be chosen now.
    Nothing,
    /// Of a usual menu.
    Pick(usize),
    /// A day of a calendar, or an empty one to choose none.
    Day(String),
    /// So many months further. The calendar stays open.
    Month(i64),
    /// The app hears of it by this id.
    App(String),
    /// The same for the window of a title, also when the menu is about an icon in a dock.
    Title(String),
    Cut,
    Copy,
    Paste,
    SelectAll,
    /// The empty cells of a column, like the others in it.
    FillRest,
    /// Takes the place of a word that is spelled wrong.
    Spell(String),
    /// From now on this word is right, or with `forget` not any more.
    Learn {
        word: String,
        forget: bool,
    },
    /// Brings a minimized window back.
    Show,
    Minimize,
    Zoom,
    LeftHalf,
    RightHalf,
    Close,
    Ask,
    /// Only this change of an agent, by the id of its mark.
    PutBack(u64),
    /// A mark that isn't needed any more, or all of the window.
    IsRight(Option<u64>),
    /// The file that something is from.
    OpenSource(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub label: String,
    pub icon: Option<IconName>,
    /// As people write them.
    pub keys: String,
    pub does: Does,
}

impl Entry {
    fn new(label: &str, icon: Option<IconName>, keys: String, does: Does) -> Entry {
        Entry { label: label.into(), icon, keys, does }
    }

    fn enabled(self, enabled: bool) -> Entry {
        if enabled { self } else { Entry { does: Does::Nothing, ..self } }
    }
}

/// The items of the open menu, from top to bottom. None when there is nothing to offer.
pub fn entries(
    menu: &ContextMenu,
    desktop: &Desktop,
    view: &ViewState,
    layout: &ScreenLayout,
) -> Vec<Entry> {
    let about = &menu.about;
    let mark = menu.mark.and_then(|id| mark_with(desktop, id));
    let mut parts = vec![mark.map(mark_entries).unwrap_or_default()];
    match about {
        About::Mark { .. } => {}
        About::Widget(key) => {
            parts.push(spelling_entries(key, desktop, view));
            let mut own = app_entries(desktop, &key.window, &key.widget);
            let with = "ctrl+c".parse::<Keys>().map_or(String::new(), |keys| keys.for_people());
            let has_rows = find::node(desktop, key).and_then(rows_to_copy).is_some();
            if has_rows && !own.iter().any(|entry| entry.keys == with) {
                own.push(Entry::new(tr("Copy"), Some(IconName::Copy), with, Does::Copy));
            }
            parts.push(own);
            parts.push(text_entries(key, desktop, view, layout));
        }
        About::Place(key) => parts.push(app_entries(desktop, &key.window, "")),
        About::Window { id, icon } => {
            if let Some(icon) = icon {
                parts.push(app_entries(desktop, "", icon));
            }
            parts.push(window_entries(id, desktop, layout));
            parts.push(title_entries(id, desktop));
            if desktop.marks.contains_key(id) {
                let does = Does::IsRight(None);
                let words = tr("Remove the marks");
                parts.push(vec![Entry::new(words, Some(IconName::Agent), String::new(), does)]);
            }
        }
    }
    if can_ask(about, desktop) {
        let words = tr("Ask the agent about this");
        parts.push(vec![Entry::new(words, Some(IconName::Agent), String::new(), Does::Ask)]);
    }
    let line = Entry::new("-", None, String::new(), Does::Nothing);
    let mut all: Vec<Entry> = Vec::new();
    for part in parts.into_iter().filter(|part| !part.is_empty()) {
        if !all.is_empty() {
            all.push(line.clone());
        }
        all.extend(part);
    }
    all
}

/// The mark with this id, in any window.
pub fn mark_with(desktop: &Desktop, id: u64) -> Option<&AgentMark> {
    desktop.marks.values().flat_map(|it| &it.marks).find(|mark| mark.id == id)
}

fn mark_entries(mark: &AgentMark) -> Vec<Entry> {
    let entry = |label: &str, icon, does| Entry::new(label, Some(icon), String::new(), does);
    let mut all = Vec::new();
    if let Some(source) = &mark.source {
        let words = tr_with("Open {file}", &[("file", &file_name(&source.path))]);
        all.push(entry(&words, IconName::File, Does::OpenSource(source.path.clone())));
    }
    if mark.can_put_back {
        let is_new = mark.kind == MarkKind::New;
        let words = if is_new { tr("Take it out again") } else { tr("Put it back") };
        all.push(entry(words, IconName::Undo, Does::PutBack(mark.id)));
    }
    let is_right = Does::IsRight(Some(mark.id));
    match mark.kind {
        _ if mark.doubt.is_some() => all.push(entry(tr("It is right"), IconName::Check, is_right)),
        MarkKind::Note { .. } => all.push(entry(tr("Remove the note"), IconName::Check, is_right)),
        _ => {}
    }
    all
}

/// The menus of a window, or of the desktop for the window `""`.
pub fn menus_of<'d>(desktop: &'d Desktop, window: &str) -> &'d [WidgetMenu] {
    if window.is_empty() {
        return &desktop.menus;
    }
    match find::window(desktop, window) {
        Some(UiNode::Window { menus, .. }) => menus,
        _ => &[],
    }
}

pub fn menu_of<'d>(desktop: &'d Desktop, window: &str, widget: &str) -> Option<&'d WidgetMenu> {
    menus_of(desktop, window).iter().find(|menu| menu.of == widget && !menu.items.is_empty())
}

/// The keys of an item. An app can give several, with spaces between them.
pub fn keys_of(item: &MenuItem) -> impl Iterator<Item = Keys> {
    item.keys.split_whitespace().filter_map(|keys| keys.parse().ok())
}

pub fn can_choose(item: &MenuItem) -> bool {
    !item.is_line() && !item.disabled && !item.id.is_empty()
}

fn app_entries(desktop: &Desktop, window: &str, widget: &str) -> Vec<Entry> {
    items_of(desktop, window, widget, Does::App)
}

fn items_of(desktop: &Desktop, window: &str, widget: &str, does: fn(String) -> Does) -> Vec<Entry> {
    let items = menu_of(desktop, window, widget).map_or(&[][..], |menu| &menu.items);
    let entry = |item: &MenuItem| {
        let keys = keys_of(item).next().map_or(String::new(), |keys| keys.for_people());
        let does = does(item.id.clone());
        Entry::new(&item.label, item.icon, keys, does).enabled(can_choose(item))
    };
    items.iter().map(entry).collect()
}

/// What the OS offers for a window.
fn title_entries(id: &str, desktop: &Desktop) -> Vec<Entry> {
    let mut entries = app_entries(desktop, id, TITLE_MENU);
    for entry in &mut entries {
        if let Does::App(item) = &entry.does {
            entry.does = Does::Title(item.clone());
        }
    }
    entries
}

/// A widget with text that can be selected or typed.
struct Text {
    has_selection: bool,
    is_empty: bool,
    can_type: bool,
    is_secret: bool,
}

pub fn is_text(node: &UiNode) -> bool {
    matches!(
        node,
        UiNode::Input { .. }
            | UiNode::Terminal { .. }
            | UiNode::ChatLog { .. }
            | UiNode::Document { .. }
    )
}

fn text_of(
    key: &WidgetKey,
    desktop: &Desktop,
    view: &ViewState,
    placed: Option<&Placed>,
) -> Option<Text> {
    let typed = |text: &str, is_secret| {
        let count = text.chars().count();
        let (from, to) = (view.caret.anchor.min(count), view.caret.position.min(count));
        Text {
            has_selection: from != to && view.focus.as_ref() == Some(key),
            is_empty: count == 0,
            can_type: true,
            is_secret,
        }
    };
    if *key == WidgetKey::box_input() {
        return Some(typed(&view.agent_box.draft, false));
    }
    let shown = |text: &str, selection: &std::ops::Range<usize>, can_type| Text {
        has_selection: !selection.is_empty(),
        is_empty: text.trim().is_empty(),
        can_type,
        is_secret: false,
    };
    match (find::node(desktop, key)?, placed.map(|placed| &placed.parts)) {
        (UiNode::Input { value, secret, .. }, _) => Some(typed(value, *secret)),
        (UiNode::Document { id, .. }, Some(Parts::Document(part))) => Some(Text {
            has_selection: !view.document(&key.window, id).selection.is_empty(),
            is_empty: part.total == 0,
            can_type: part.total > 0,
            is_secret: false,
        }),
        (UiNode::Terminal { .. }, Some(Parts::Terminal(part))) => {
            Some(shown(&part.text, &part.selection, true))
        }
        (UiNode::ChatLog { .. }, Some(Parts::ChatLog(part))) => {
            let window = find::window(desktop, &key.window)?;
            Some(shown(&part.text, &part.selection, find::conversation_line(window).is_some()))
        }
        _ => None,
    }
}

fn text_entries(
    key: &WidgetKey,
    desktop: &Desktop,
    view: &ViewState,
    layout: &ScreenLayout,
) -> Vec<Entry> {
    let placed = layout.find(&key.window, &key.widget);
    let Some(text) = text_of(key, desktop, view, placed) else { return Vec::new() };
    let node = find::node(desktop, key);
    let is_input =
        node.is_none_or(|it| matches!(it, UiNode::Input { .. } | UiNode::Document { .. }));
    let is_terminal = matches!(node, Some(UiNode::Terminal { .. }));
    let keys = |keys: &str| keys.parse::<Keys>().map_or(String::new(), |keys| keys.for_people());
    let entry = |label, icon, with: &str, does| Entry::new(label, icon, keys(with), does);
    let mut all = Vec::new();
    if is_input && !text.is_secret {
        let cut = entry(tr("Cut"), Some(IconName::Cut), "ctrl+x", Does::Cut);
        all.push(cut.enabled(text.has_selection));
    }
    if !text.is_secret {
        let with = if is_terminal { "ctrl+shift+c" } else { "ctrl+c" };
        let copy = entry(tr("Copy"), Some(IconName::Copy), with, Does::Copy);
        all.push(copy.enabled(text.has_selection));
    }
    if text.can_type {
        all.push(entry(tr("Paste"), Some(IconName::Paste), "ctrl+v", Does::Paste));
    }
    let with = if is_input { "ctrl+a" } else { "" };
    all.push(entry(tr("Select everything"), None, with, Does::SelectAll).enabled(!text.is_empty));
    if matches!(node, Some(UiNode::Document { look: DocumentLook::Table, .. })) {
        let label = tr("Fill the rest of the column");
        all.push(entry(label, None, "ctrl+e", Does::FillRest).enabled(text.can_type));
    }
    all
}

/// What somebody could have meant with the word where they are. It comes a moment after the menu.
fn spelling_entries(key: &WidgetKey, desktop: &Desktop, view: &ViewState) -> Vec<Entry> {
    let Some(UiNode::Document { id, seen: Some(seen), .. }) = find::node(desktop, key) else {
        return Vec::new();
    };
    let at = view.document(&key.window, id).selection.to;
    let is_here = |word: &&WordHere| {
        word.from.line == at.line && (word.from.letter..=word.to).contains(&at.letter)
    };
    let Some(here) = seen.word.as_ref().filter(is_here) else { return Vec::new() };
    let entry = |label: &str, does| Entry::new(label, None, String::new(), does);
    let learn = |forget| Does::Learn { word: here.word.clone(), forget };
    if here.is_own {
        return vec![entry(tr("Remove from my words"), learn(true))];
    }
    let mut all: Vec<Entry> = match &here.suggestions {
        Some(words) if words.is_empty() => vec![entry(tr("No suggestions"), Does::Nothing)],
        Some(words) => words.iter().map(|word| entry(word, Does::Spell(word.clone()))).collect(),
        None => vec![entry(tr("Looking for suggestions…"), Does::Nothing)],
    };
    all.push(entry(tr("Add to my words"), learn(false)));
    all
}

fn window_entries(id: &str, desktop: &Desktop, layout: &ScreenLayout) -> Vec<Entry> {
    let hint = |action: &str| {
        let is_front = desktop.focused.as_deref() == Some(id);
        desktop.shortcuts.hint(action).filter(|_| is_front).unwrap_or_default()
    };
    let entry = |label, action: &str, does| Entry::new(label, None, hint(action), does);
    let close = || Entry::new(tr("Close"), Some(IconName::Close), hint("close"), Does::Close);
    let line = || Entry::new("-", None, String::new(), Does::Nothing);
    let frame = layout.windows.iter().filter_map(|boxes| boxes.first()).find(|it| it.window == id);
    let Some(Placed { parts: Parts::Window(WindowPart { frame, buttons, .. }), .. }) = frame else {
        return vec![entry(tr("Show"), "", Does::Show), line(), close()];
    };
    let has = |act| buttons.iter().any(|(it, _)| *it == act);
    let mut all = Vec::new();
    if has(Act::Minimize) {
        all.push(entry(tr("Minimize"), "minimize", Does::Minimize));
    }
    if has(Act::Zoom) {
        let is_full = *frame == layout.area;
        let words = if is_full { tr("Restore") } else { tr("Maximize") };
        all.push(entry(words, "fill", Does::Zoom));
        all.push(entry(tr("Left half"), "left", Does::LeftHalf));
        all.push(entry(tr("Right half"), "right", Does::RightHalf));
    }
    if !all.is_empty() {
        all.push(line());
    }
    all.push(close());
    all
}

/// Nobody shows a key to the agent, and the empty desktop is nothing to ask about.
fn can_ask(about: &About, desktop: &Desktop) -> bool {
    let is_something = match about {
        About::Widget(key) => key.window != DESKTOP && !is_secret(desktop, key),
        About::Place(key) => !key.window.is_empty() && !is_secret(desktop, key),
        About::Window { .. } => true,
        About::Mark { .. } => false,
    };
    desktop.agent.connected && is_something
}

pub fn is_secret(desktop: &Desktop, key: &WidgetKey) -> bool {
    matches!(find::node(desktop, key), Some(UiNode::Input { secret: true, .. }))
}
