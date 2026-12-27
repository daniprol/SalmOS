//! The lines of a document in the outline, with their numbers. A document can be very long, so there are only
//! those that the person sees.

use std::fmt::Write;

use os_core::document::column_name;
use os_core::document::results::ShownCell;
use os_core::{LineKind, Seen, UiNode};

use super::{MAX_ROWS, one_line};
use crate::ui::layout::{Parts, ScreenLayout};
use crate::ui::view_state::WidgetKey;

/// Such as `document #text src/main.rs 420 lines`.
pub(super) fn describe_document(id: &str, path: &str, seen: Option<&Seen>) -> String {
    let what = match seen {
        Some(seen) if seen.problem.is_empty() => format!("{} lines", seen.total),
        Some(seen) => seen.problem.clone(),
        None => "0 lines".into(),
    };
    format!("document #{id} {path} {what}")
}

pub(super) fn write_document(out: &mut String, indent: &str, seen: &Seen) {
    let results = seen.results.iter().map(Vec::as_slice).chain(std::iter::repeat(&[][..]));
    let lines = seen.lines.iter().zip(results).take(MAX_ROWS);
    for ((line, results), number) in lines.zip(seen.first + 1..) {
        let text = match line.kind {
            LineKind::Row => line.in_words().replace('\t', " | "),
            _ => line.in_words(),
        };
        let text = one_line(&text);
        let show =
            |cell: &ShownCell| format!("{}{number} shows {}", column_name(cell.column), cell.text);
        let shown = results.iter().map(show).collect::<Vec<_>>().join(", ");
        let gap = if shown.is_empty() { "" } else { "   " };
        // Writing to a String can't fail.
        let _ = writeln!(out, "{indent}  {number:>4} {text}{gap}{shown}");
    }
}

/// Leaves only the lines that are on the screen.
pub(super) fn keep_visible(node: &mut UiNode, window: &str, layout: &ScreenLayout) {
    let UiNode::Document { id, seen: Some(seen), .. } = node else { return };
    let key = WidgetKey::new(window, id.as_str());
    let mut placed = layout.windows.iter().flatten();
    let shown = placed.find_map(|placed| match &placed.parts {
        Parts::Document(part) if key.is(placed.window, placed.id()?) => Some(part.lines()),
        _ => None,
    });
    let shown = shown.unwrap_or(0..0);
    let known = seen.first..seen.first + seen.lines.len();
    let (start, end) = (shown.start.max(known.start), shown.end.min(known.end));
    let kept = if start < end { start - known.start..end - known.start } else { 0..0 };
    seen.results = seen.results.get(kept.clone()).unwrap_or_default().to_vec();
    seen.lines = seen.lines[kept].to_vec();
    (seen.first, seen.colors) = (start, Vec::new());
}
