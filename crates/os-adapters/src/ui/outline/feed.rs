//! The rows of a feed in the outline. Its list can be very long, so there are only those that the person
//! sees too.

use std::fmt::Write;

use os_core::ui::FeedRow;
use os_core::{Desktop, UiNode};

use super::{MAX_ROWS, one_line, quote};
use crate::ui::layout::{Parts, ScreenLayout};
use crate::ui::view_state::WidgetKey;

/// Such as ` >3 Anna | Lunch? | 13:41 new marked hint="Archive"`, with the index that picks it.
pub(super) fn write_feed(
    out: &mut String,
    indent: &str,
    first: usize,
    rows: &[FeedRow],
    selected: Option<usize>,
) {
    for (at, row) in rows.iter().enumerate().take(MAX_ROWS) {
        let index = first.saturating_add(at);
        let mark = if selected == Some(index) { '>' } else { ' ' };
        let FeedRow { title, line, note, strong, marked, hint, .. } = row;
        let words = [title, line, note].into_iter().filter(|words| !words.is_empty());
        let mut text = words.map(|words| one_line(words)).collect::<Vec<_>>().join(" | ");
        text.push_str(if *strong { " new" } else { "" });
        text.push_str(if *marked { " marked" } else { "" });
        if !hint.is_empty() {
            text += &format!(" hint={}", quote(hint));
        }
        // Writing to a String can't fail.
        let _ = writeln!(out, "{indent} {mark}{index} {text}");
    }
}

/// The desktop with only those rows of each feed that are on the screen.
pub fn with_visible_rows(desktop: &Desktop, layout: &ScreenLayout) -> Desktop {
    let mut desktop = desktop.clone();
    for window in &mut desktop.windows {
        let id = window.id().unwrap_or_default().to_string();
        keep_visible(window, &id, layout);
    }
    desktop
}

fn keep_visible(node: &mut UiNode, window: &str, layout: &ScreenLayout) {
    match node {
        UiNode::Feed { id, rows, first, .. } => {
            let key = WidgetKey::new(window, id.as_str());
            let mut visible =
                layout.windows.iter().flatten().filter_map(|placed| match &placed.parts {
                    Parts::Feed(part) if key.is(placed.window, placed.id()?) => {
                        let known = || part.lines.iter().filter_map(|line| line.known);
                        Some(known().min()?..known().max()? + 1)
                    }
                    _ => None,
                });
            let visible = visible.next().unwrap_or(0..0);
            *first = first.saturating_add(visible.start);
            *rows = rows[visible].to_vec();
        }
        UiNode::Document { .. } => super::document::keep_visible(node, window, layout),
        UiNode::Window { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Column { children, .. }
        | UiNode::Grid { children, .. }
        | UiNode::Group { children, .. }
        | UiNode::Tabs { children, .. } => {
            children.iter_mut().for_each(|child| keep_visible(child, window, layout));
        }
        UiNode::SplitPane { left, right, .. } => {
            keep_visible(left, window, layout);
            keep_visible(right, window, layout);
        }
        _ => {}
    }
}
