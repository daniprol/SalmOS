//! One widget for the screen reader: its role, its name, its state, and what can be done with it.

use accesskit::{Action, HasPopup, Node, NodeId, Role, Toggled};
use os_core::ui::{ChatLine, RECORD_KEYS};
use os_core::{DiffLine, TextStyle, UiNode, tr};

use super::Goal;
use super::letters::{runs_of, runs_of_terminal, selection_of};
use super::names::{change_words, joined, picture_name, picture_words, tone_words};
use super::writer::{Writer, named};
use crate::ui::hit::Hit;
use crate::ui::layout::key_caps::PRESS_THE_KEYS;
use crate::ui::layout::{Parts, Placed, date_words, numbers_of};
use crate::ui::rect::Rect;
use crate::ui::view_state::{BOX_INPUT, DESKTOP, WidgetKey};

/// A longer text before a widget is more than its name.
const LONGEST_NAME: usize = 100;
/// The last lines of a conversation, and the first ones of a change.
const MOST_LINES: usize = 200;

impl Writer<'_> {
    /// `path` is the way to the widget, for one without an id. `None` for what says nothing, such as a line.
    pub fn widget(&mut self, placed: &Placed, path: &[usize]) -> Option<NodeId> {
        let node = &*placed.node;
        let rect = placed.rect.intersect(placed.clip);
        let key = WidgetKey::new(placed.window, node.id().unwrap_or_default());
        let place = if key.widget.is_empty() { path } else { &[] };
        let id = self.id((&key, place));
        let button = |key: &WidgetKey| Goal::Click(Hit::Button(key.clone()));
        match (node, &placed.parts) {
            (UiNode::Text { content, style, tone, .. }, _) => {
                let text = content.trim();
                if text.is_empty() {
                    return None;
                }
                let is_heading = *style == TextStyle::Heading;
                let role = if is_heading { Role::Heading } else { Role::Label };
                let mut node = named(role, text, rect);
                if is_heading {
                    node.set_level(2);
                }
                describe(&mut node, tone_words(*tone));
                self.add(id, node);
                self.text_before = (text.chars().count() <= LONGEST_NAME)
                    .then(|| text.trim_end_matches(':').into());
            }
            (UiNode::Link { label, .. }, _) => {
                self.press(id, &key, named(Role::Link, label, rect), button(&key));
            }
            (UiNode::Button { label, disabled, icon, tip, active, tone, .. }, _) => {
                let name = [label, tip].into_iter().find(|it| !it.is_empty()).cloned();
                let name = name.unwrap_or_else(|| picture_name(*icon));
                let mut node = named(Role::Button, &*name, rect);
                let is_recording = self.view.recording.as_ref() == Some(&key);
                let keys = key.widget.starts_with(RECORD_KEYS) && is_recording;
                let keys = keys.then(|| tr(PRESS_THE_KEYS));
                let more = Some(&**tip).filter(|tip| *tip != name);
                describe(&mut node, Some(&*joined([keys, tone_words(*tone), more])));
                if *disabled {
                    node.set_disabled();
                }
                if *active {
                    node.set_toggled(Toggled::True);
                }
                self.press(id, &key, node, button(&key));
            }
            (UiNode::Icon { name, label, .. }, _) => {
                let words =
                    picture_words(*name).map_or_else(|| picture_name(Some(*name)), String::from);
                let words = if label.is_empty() { &words } else { label };
                let goal = Goal::Click(Hit::Icon(key.clone()));
                self.press(id, &key, named(Role::Button, words, rect), goal);
            }
            (UiNode::Preview { label, theme, selected, .. }, _) => {
                let label = if label.is_empty() { theme } else { label };
                let mut node = named(Role::RadioButton, label, rect);
                node.set_toggled(Toggled::from(*selected));
                self.press(id, &key, node, button(&key));
            }
            (UiNode::Checkbox { label, checked, .. }, _) => {
                let name = if label.is_empty() { self.take_name() } else { Some(label.clone()) };
                let mut node = named(Role::CheckBox, name.unwrap_or_default(), rect);
                node.set_toggled(Toggled::from(*checked));
                let goal = Hit::Checkbox { key: key.clone(), checked: *checked };
                self.press(id, &key, node, Goal::Click(goal));
            }
            (UiNode::Select { options, selected_index, .. }, _) => {
                let value = options.get(*selected_index).cloned().unwrap_or_default();
                self.opener(id, &key, (Role::ComboBox, HasPopup::Listbox), value, rect);
            }
            (UiNode::DateInput { value, placeholder, .. }, _) => {
                let value = if value.is_empty() { placeholder.clone() } else { date_words(value) };
                self.opener(id, &key, (Role::ComboBox, HasPopup::Grid), value, rect);
            }
            (UiNode::Menu { label, .. }, _) => {
                self.text_before = Some(label.clone());
                self.opener(id, &key, (Role::Button, HasPopup::Menu), String::new(), rect);
            }
            (UiNode::Slider { min, max, step, .. }, Parts::Slider(part)) => {
                let mut node = named(Role::Slider, self.take_name().unwrap_or_default(), rect);
                node.set_numeric_value(part.value);
                node.set_min_numeric_value(*min);
                node.set_max_numeric_value(*max);
                node.set_numeric_value_step(*step);
                for action in [Action::Increment, Action::Decrement, Action::SetValue] {
                    node.add_action(action);
                }
                let goal = Goal::Click(Hit::Slider(key.clone()));
                self.press(id, &key, node, goal);
            }
            (UiNode::Progress { value, max, tone }, _) => {
                let mut node =
                    named(Role::ProgressIndicator, self.take_name().unwrap_or_default(), rect);
                node.set_numeric_value(f64::from(*value));
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(f64::from(*max));
                describe(&mut node, tone_words(*tone));
                self.add(id, node);
            }
            (UiNode::Input { .. }, Parts::TextArea(_)) => self.input(id, &key, placed, rect),
            (UiNode::Terminal { .. }, Parts::Terminal(part)) => {
                let mut node = named(Role::Terminal, tr("Terminal"), rect);
                node.add_action(Action::SetTextSelection);
                node.add_action(Action::ReplaceSelectedText);
                let (runs, selection) = runs_of_terminal(part);
                self.write_letters(&mut node, &key, runs, Some(selection));
                let goal = Hit::Terminal { key: key.clone(), at: part.typed_at };
                self.press(id, &key, node, Goal::Click(goal));
            }
            (UiNode::Chart { .. }, _) => {
                let name = self.take_name();
                let chart = numbers_of(node)?;
                let count = chart.rows.iter().map(|row| row.values.len()).max().unwrap_or(0);
                let numbers: Vec<_> = (0..count).map(|at| chart.words_at(at)).collect();
                let limit = chart.limit.map(|limit| format!("{} {limit}", tr("chart|limit")));
                let name = joined([Some(tr("chart|Chart")), name.as_deref(), limit.as_deref()]);
                let mut node = named(Role::Image, name, rect);
                node.set_description(numbers.join("; "));
                self.add(id, node);
            }
            (UiNode::BitmapBox { id: page, .. }, _) => {
                let words = if page.is_empty() {
                    tr("Picture")
                } else {
                    tr("Picture of a web page. A screen reader can't read it")
                };
                self.add(id, named(Role::Image, words, rect));
                self.claim_if_focused(&key, id);
            }
            (UiNode::Diff { lines }, _) => {
                self.lines(id, rect, Role::List, &key, lines.iter().filter_map(line_words))
            }
            (UiNode::ChatLog { lines, .. }, _) => {
                let earlier = lines.len().saturating_sub(MOST_LINES);
                self.lines(id, rect, Role::Log, &key, lines[earlier..].iter().map(said));
            }
            (_, Parts::Rows(part)) => self.rows(id, &key, placed, part),
            (_, Parts::Feed(part)) => self.feed(id, &key, placed, part),
            (_, Parts::Tabs(part)) => self.tabs(id, &key, placed, part),
            (_, Parts::Options(options)) => self.radio(id, &key, placed, options),
            (_, Parts::Document(part)) => self.document(id, key, placed, part),
            _ => return None,
        }
        Some(id)
    }

    /// A widget that does one thing.
    fn press(&mut self, id: NodeId, key: &WidgetKey, node: Node, goal: Goal) {
        self.text_before = None;
        self.claim_if_focused(key, id);
        self.add_goal(id, node, goal);
    }

    /// Something that opens a list, a menu or a calendar.
    fn opener(
        &mut self,
        id: NodeId,
        key: &WidgetKey,
        (role, popup): (Role, HasPopup),
        value: String,
        rect: Rect,
    ) {
        // Not every system says the value of such a widget, but all of them say its name.
        let name = joined([self.take_name().as_deref(), Some(&*value)]);
        let mut node = named(role, name, rect);
        node.set_has_popup(popup);
        node.set_expanded(self.view.open.as_ref() == Some(key));
        node.add_action(Action::Expand);
        node.add_action(Action::Collapse);
        self.press(id, key, node, Goal::Click(Hit::Opener(key.clone())));
    }

    fn input(&mut self, id: NodeId, key: &WidgetKey, placed: &Placed, rect: Rect) {
        let UiNode::Input { rows, placeholder, secret, .. } = &*placed.node else { return };
        let Parts::TextArea(area) = &placed.parts else { return };
        let role = match (secret, rows) {
            (true, _) => Role::PasswordInput,
            (_, 0..=1) => Role::TextInput,
            _ => Role::MultilineTextInput,
        };
        let is_empty = area.text.is_empty();
        let name = self.take_name();
        let hint = (!placeholder.is_empty()).then(|| placeholder.clone());
        // Outside of the box and of the windows nobody writes: it is the detail of a question.
        let is_question = !self.desktop.windows.iter().any(|it| it.id() == Some(&key.window));
        let is_read_only = is_question && key.widget != BOX_INPUT;
        let name = match (&name, &hint) {
            _ if is_read_only => tr("Details").into(),
            _ if key.window == DESKTOP => tr("Ask the agent").into(),
            (Some(name), _) => name.clone(),
            (None, Some(hint)) => hint.clone(),
            (None, None) => String::new(),
        };
        let mut node = named(role, &*name, rect);
        if let Some(hint) = hint.filter(|hint| is_empty && *hint != name) {
            node.set_placeholder(hint);
        }
        if is_read_only {
            node.set_read_only();
        } else {
            node.add_action(Action::SetTextSelection);
            node.add_action(Action::ReplaceSelectedText);
            node.add_action(Action::SetValue);
        }
        let has_keyboard = self.view.focus.as_ref() == Some(key);
        let caret = has_keyboard.then(|| selection_of(self.view.caret, &area.text));
        self.write_letters(&mut node, key, runs_of(area), caret);
        self.press(
            id,
            key,
            node,
            Goal::Click(Hit::Input { key: key.clone(), position: usize::MAX }),
        );
    }

    /// Lines that can only be read.
    fn lines(
        &mut self,
        id: NodeId,
        rect: Rect,
        role: Role,
        key: &WidgetKey,
        lines: impl Iterator<Item = String>,
    ) {
        let mut node = named(role, self.take_name().unwrap_or_default(), rect);
        let mut children = Vec::new();
        for (at, words) in lines.take(MOST_LINES).enumerate() {
            let mut line = Node::new(Role::Label);
            line.set_value(words);
            let line_id = self.id(("line", key, id.0, at));
            children.push(self.add(line_id, line));
        }
        node.set_children(children);
        self.add(id, node);
    }
}

fn describe(node: &mut Node, words: Option<&str>) {
    if let Some(words) = words.filter(|words| !words.is_empty()) {
        node.set_description(words);
    }
}

fn line_words(line: &DiffLine) -> Option<String> {
    let words = match change_words(line.kind) {
        Some(change) => format!("{change}: {}", line.text),
        None => line.text.clone(),
    };
    (!line.text.is_empty()).then_some(words)
}

/// Such as `ana: hello, 14:02`.
pub fn said(line: &ChatLine) -> String {
    let words = if line.who.is_empty() {
        line.text.clone()
    } else {
        format!("{}: {}", line.who, line.text)
    };
    joined([Some(&*words), Some(&*line.time)])
}
