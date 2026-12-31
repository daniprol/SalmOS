//! Rows, tasks and letters that go to another window: dragged there, or copied and pasted. What happens with them is
//! decided in [`os_core::handing`], and the engine asks it again when they arrive.
//!
//! An app does nothing for that. The keys that it has itself come first, such as those of Files.

use os_core::{
    Fit, GivenRow, HeldRows, Message, RowsGo, Target, UiNode, as_text, rows_given, rows_in_text,
    tr, where_rows_go,
};
use serde_json::json;

use super::holding::target_at;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::hit::{Hit, hit};
use crate::ui::view_state::{HeldFiles, WidgetKey};

const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false, meta: false };

/// What was copied last in a window, for as long as the clipboard stays the same.
pub struct CopiedRows {
    text: String,
    /// Where they are from.
    window: String,
    what: Copied,
}

enum Copied {
    Rows(Vec<GivenRow>),
    /// Cells of a table document, from this column on. The engine knows the names of its columns.
    Cells {
        widget: String,
        column: usize,
    },
}

impl Controller {
    /// Shows what happens with the rows when the person lets go of them here. Only over another window, because in its
    /// own one the app knows what its rows are for. Returns whether something takes them.
    pub(super) fn hold_rows(&mut self, from: &WidgetKey, rows: &[usize], scene: Scene) -> bool {
        self.view.held = self.rows_over(from, rows, scene);
        self.view.held.is_some()
    }

    fn rows_over(&self, from: &WidgetKey, rows: &[usize], scene: Scene) -> Option<HeldFiles> {
        let (x, y) = self.mouse;
        let given = rows_given(find::node(scene.desktop, from)?, rows)?;
        let target = target_at(scene.desktop, &self.view, scene.layout, x, y);
        let is_own = matches!(&target, Target::Window(id) if *id == from.window);
        if is_own || target == Target::Desktop {
            return None;
        }
        let held = HeldRows::new(&from.window, &given);
        let mut goes = where_rows_go(&target, scene.desktop, &held).words(given.len());
        let is_taken = match where_rows_go(&target, scene.desktop, &held) {
            RowsGo::In { .. } | RowsGo::Asked => true,
            RowsGo::NeedsAgent { .. } => false,
            RowsGo::Nowhere => {
                self.text_at_mouse(scene)?;
                let title = match &target {
                    Target::Window(id) => find::window(scene.desktop, id).and_then(title_of),
                    _ => None,
                };
                let [rows, _] = goes;
                goes = [tr("Put it here as text").into(), join(&rows, title.unwrap_or_default())];
                true
            }
        };
        Some(HeldFiles { at: Some((x, y)), target: is_taken.then_some(target), words: goes })
    }

    /// The text under the mouse, when somebody can type there.
    fn text_at_mouse(&self, scene: Scene) -> Option<WidgetKey> {
        let (x, y) = self.mouse;
        match hit(scene.layout, x, y)? {
            Hit::Input { key, .. } | Hit::Document { key, .. } => {
                let node = find::node(scene.desktop, &key)?;
                (!matches!(node, UiNode::Input { secret: true, .. })).then_some(key)
            }
            _ => None,
        }
    }

    /// The person let go of the rows over another window. `held` is what they saw there.
    pub(super) fn drop_rows(
        &mut self,
        from: &WidgetKey,
        rows: &[usize],
        held: HeldFiles,
        scene: Scene,
    ) -> Vec<Message> {
        let node = find::node(scene.desktop, from);
        let Some((node, given)) = node.and_then(|node| Some((node, rows_given(node, rows)?)))
        else {
            return Vec::new();
        };
        match held.target {
            Some(Target::Agent) => {
                self.ask_about(Some(from.clone()), scene);
                Vec::new()
            }
            Some(Target::Window(window)) => {
                let is_for_app = where_rows_go(
                    &Target::Window(window.clone()),
                    scene.desktop,
                    &HeldRows::new(&from.window, &given),
                ) != RowsGo::Nowhere;
                let mut messages = vec![os_message(&window, "os.focus", json!({}))];
                if is_for_app {
                    let what = json!({ "from": from.window, "rows": given });
                    messages.push(os_message(&window, "os.hand_over", what));
                } else {
                    messages.extend(self.drop_as_text(as_text(node, rows), scene));
                }
                messages
            }
            _ => Vec::new(),
        }
    }

    /// The same as a click there and Ctrl+V, but what was copied stays copied.
    fn drop_as_text(&mut self, text: String, scene: Scene) -> Vec<Message> {
        let (x, y) = self.mouse;
        let Some(target) = hit(scene.layout, x, y) else { return Vec::new() };
        let mut messages: Vec<Message> =
            self.press_on(target, false, Mods::default(), scene).into_iter().collect();
        self.press = None;
        let kept = std::mem::replace(&mut self.clipboard, text);
        // Not as a key: the window in front is still the one that gives, and it could take the rows for its own entries.
        let paste = Key::Char('v');
        let typed =
            self.document_key(paste, CTRL, scene).or_else(|| self.text_key(paste, CTRL, scene));
        messages.extend(typed.unwrap_or_default());
        self.clipboard = kept;
        messages
    }

    /// Ctrl+C on rows of a list, a table or a feed, or on a task. `None` when nothing is there to copy.
    pub(super) fn copy_rows(&mut self, key: Key, mods: Mods, scene: Scene) -> Option<Vec<Message>> {
        let focus = self.view.focus.clone().filter(|_| key == Key::Char('c') && mods == CTRL)?;
        let node = find::node(scene.desktop, &focus)?;
        let rows = rows_to_copy(node)?;
        let given = rows_given(node, &rows)?;
        let text = as_text(node, &rows);
        self.clipboard.clone_from(&text);
        self.copied_rows =
            Some(CopiedRows { text, window: focus.window, what: Copied::Rows(given) });
        Some(Vec::new())
    }

    /// The person copied cells of a table document.
    pub(super) fn remember_cells(&mut self, id: &WidgetKey, column: usize, text: &str) {
        let what = Copied::Cells { widget: id.widget.clone(), column };
        self.copied_rows = Some(CopiedRows { text: text.into(), window: id.window.clone(), what });
    }

    /// Ctrl+V in a window that makes an entry of each row. `None` when it is a usual paste: in a text that takes it, and
    /// for a line without several cells in a field.
    pub(super) fn paste_rows(
        &mut self,
        key: Key,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        if key != Key::Char('v') || mods != CTRL || self.is_in_box() {
            return None;
        }
        let window = scene.front()?;
        let Some(UiNode::Window { takes, .. }) = find::window(scene.desktop, window) else {
            return None;
        };
        let takes = takes.iter().find(|takes| takes.entries)?;
        let focused = self.view.focus.as_ref().filter(|focus| focus.window == window);
        let is_field = match focused.and_then(|focus| find::node(scene.desktop, focus)) {
            Some(UiNode::Input { rows: 1, secret: false, .. }) => true,
            Some(
                UiNode::Input { .. }
                | UiNode::Document { .. }
                | UiNode::Terminal { .. }
                | UiNode::BitmapBox { .. },
            ) => return None,
            _ => false,
        };
        // A window keeps its own ends of lines.
        let plain = |text: &str| text.replace("\r\n", "\n");
        let text = plain(&self.clipboard);
        let known = self.copied_rows.as_ref().filter(|it| plain(&it.text) == text);
        let known = known.filter(|it| it.window != window);
        let given = match known {
            Some(CopiedRows { what: Copied::Rows(rows), .. }) => rows.clone(),
            _ => rows_in_text(&text, None, &takes.fields),
        };
        // Several cells in each line are never meant for a field, and an app often begins with the keyboard in one.
        let is_table = text.lines().all(|line| line.contains('\t'));
        let is_field = is_field && !is_table;
        if given.is_empty() || is_field && given.len() < 2 {
            return None;
        }
        let held = HeldRows::new(known.map_or("", |it| &it.window), &given);
        let go = where_rows_go(&Target::Window(window.into()), scene.desktop, &held);
        // Nobody wants a model because they paste two lines into a field for remarks.
        if is_field && !matches!(go, RowsGo::In { fit: Fit::AsText | Fit::ByName { .. }, .. }) {
            return None;
        }
        // Only the engine knows the names of cells, so what fits isn't sure here.
        let is_sure = !matches!(known, Some(CopiedRows { what: Copied::Cells { .. }, .. }));
        let [what, how] = go.words(given.len());
        let words = if is_sure && !how.is_empty() { format!("{what}, {how}") } else { what };
        let count = self.view.pasted.as_ref().map_or(0, |(count, _)| *count);
        let payload = match known {
            Some(CopiedRows { window, what: Copied::Rows(rows), .. }) => {
                json!({ "from": window, "rows": rows })
            }
            Some(CopiedRows { window, what: Copied::Cells { widget, column }, .. }) => {
                json!({ "from": window, "text": text, "widget": widget, "column": column })
            }
            None => json!({ "text": text }),
        };
        self.view.pasted = Some((count + 1, words));
        Some(vec![os_message(window, "os.hand_over", payload)])
    }
}

/// The rows that a drag takes along when it starts on this one: all that are selected or marked, when it is one of them.
pub(super) fn rows_in_hand(node: &UiNode, index: usize) -> Option<Vec<usize>> {
    if let Some(selected) = find::selected_rows(node) {
        return selected.contains(&index).then(|| selected.to_vec());
    }
    match node {
        UiNode::Feed { rows, first, .. } => {
            let marked = marked_in(node);
            let row = rows.get(index.checked_sub(*first)?)?;
            Some(if row.marked { marked } else { vec![index] })
        }
        _ => Some(vec![index]),
    }
}

/// The rows that a copy is about. `None` for a widget without any, or when none is chosen.
pub fn rows_to_copy(node: &UiNode) -> Option<Vec<usize>> {
    let rows = match node {
        UiNode::Feed { selected_index, .. } => {
            let marked = marked_in(node);
            if marked.is_empty() { selected_index.iter().copied().collect() } else { marked }
        }
        UiNode::Checkbox { done_style: true, .. } => vec![0],
        UiNode::List { .. } | UiNode::Table { .. } => match find::selected_rows(node) {
            Some(selected) => selected.to_vec(),
            None => find::keyboard_row(node).into_iter().collect(),
        },
        _ => return None,
    };
    (!rows.is_empty()).then_some(rows)
}

fn marked_in(feed: &UiNode) -> Vec<usize> {
    let UiNode::Feed { rows, first, .. } = feed else { return Vec::new() };
    let marked = rows.iter().enumerate().filter(|(_, row)| row.marked);
    marked.map(|(at, _)| at + first).collect()
}

fn title_of(window: &UiNode) -> Option<&str> {
    if let UiNode::Window { title, .. } = window { Some(title) } else { None }
}

fn join(rows: &str, title: &str) -> String {
    if title.is_empty() { rows.into() } else { format!("{rows} · {title}") }
}

/// What the label says of a row in its own window.
pub(super) fn label_of(node: &UiNode, index: usize) -> String {
    let first = match node {
        UiNode::Table { rows, .. } => rows.get(index).and_then(|cells| cells.first()).cloned(),
        _ => rows_given(node, &[index]).and_then(|rows| rows.into_iter().next()).map(|it| it.line),
    };
    first.unwrap_or_default()
}
