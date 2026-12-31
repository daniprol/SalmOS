//! What a person can read in a view, as a list in reading order: a row of a table, a task, a line of a text. Buttons
//! and icons are not in it, because they are how somebody uses an app and not what is in it.

use os_core::UiNode;

/// One of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    /// The way to its widget, as positions in [`UiNode::children`].
    pub path: Vec<usize>,
    /// The kind of the widget, with its id when it says more, such as `list:mails`.
    pub widget: String,
    /// The row of a list, or the line of a text in a widget.
    pub row: Option<usize>,
    /// Its texts. A row of a table has several.
    pub cells: Vec<String>,
    /// A checkbox is ticked.
    pub is_on: bool,
    /// Its widget is only for this one text, so another text there took its place.
    pub is_field: bool,
    /// Everything in the `Row` that it is in. It says which one of several boxes named `Returned` this is.
    pub around: String,
}

impl Thing {
    /// The same words in the same kind of place.
    pub fn is_like(&self, other: &Thing) -> bool {
        self.widget == other.widget && self.cells == other.cells
    }

    pub fn text(&self) -> String {
        let cells: Vec<&str> =
            self.cells.iter().map(String::as_str).filter(|cell| !cell.is_empty()).collect();
        cells.join(" · ")
    }
}

pub fn things_in(view: &UiNode) -> Vec<Thing> {
    let mut things = Vec::new();
    see(view, &mut Vec::new(), &mut things);
    things.retain(|thing| thing.cells.iter().any(|cell| !cell.trim().is_empty()));
    things
}

fn see(node: &UiNode, path: &mut Vec<usize>, things: &mut Vec<Thing>) {
    let mut add = |widget: &str, row: Option<usize>, cells: Vec<String>| {
        let (is_on, is_field) = (false, false);
        let widget = widget.to_string();
        let around = String::new();
        things.push(Thing { path: path.clone(), widget, row, cells, is_on, is_field, around });
    };
    match node {
        UiNode::Text { content, .. } => add("text", None, vec![content.clone()]),
        UiNode::Checkbox { label, checked, .. } => {
            add("checkbox", None, vec![label.clone()]);
            if let Some(thing) = things.last_mut() {
                thing.is_on = *checked;
            }
        }
        // What is secret stays where it is.
        UiNode::Input { secret: true, .. } => {}
        UiNode::Input { id, value, rows, .. } if *rows > 1 => {
            let widget = format!("input:{id}");
            for (row, line) in value.split('\n').enumerate() {
                add(&widget, Some(row), vec![line.into()]);
            }
        }
        UiNode::Input { id, value, .. } | UiNode::DateInput { id, value, .. } => {
            add(&format!("input:{id}"), None, vec![value.clone()]);
        }
        UiNode::Select { id, options, selected_index }
        | UiNode::Radio { id, options, selected_index } => {
            let chosen = options.get(*selected_index).cloned().unwrap_or_default();
            add(&format!("choice:{id}"), None, vec![chosen]);
        }
        UiNode::List { id, items, notes, .. } => {
            let widget = format!("list:{id}");
            for (row, item) in items.iter().enumerate() {
                let note = notes.get(row).cloned();
                add(&widget, Some(row), [item.clone()].into_iter().chain(note).collect());
            }
        }
        UiNode::Table { id, rows, .. } => {
            let widget = format!("table:{id}");
            for (row, cells) in rows.iter().enumerate() {
                add(&widget, Some(row), cells.clone());
            }
        }
        _ => {}
    }
    if matches!(
        node,
        UiNode::Input { rows: 0..=1, .. }
            | UiNode::DateInput { .. }
            | UiNode::Select { .. }
            | UiNode::Radio { .. }
    ) && let Some(thing) = things.last_mut().filter(|thing| thing.path == *path)
    {
        thing.is_field = true;
    }
    let first = things.len();
    for (index, child) in node.children().into_iter().enumerate() {
        path.push(index);
        see(child, path, things);
        path.pop();
    }
    if matches!(node, UiNode::Row { .. }) {
        let words: Vec<String> = things[first..].iter().map(Thing::text).collect();
        let is_free = |thing: &&mut Thing| thing.around.is_empty();
        things[first..].iter_mut().filter(is_free).for_each(|it| it.around = words.join(" · "));
    }
}

/// The widget at the end of a way.
pub fn at<'n>(view: &'n UiNode, path: &[usize]) -> Option<&'n UiNode> {
    path.iter().try_fold(view, |node, index| node.children().get(*index).copied())
}
