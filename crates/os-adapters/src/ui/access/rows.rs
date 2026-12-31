//! What has rows or choices: lists, tables, steps, feeds, tabs and radio buttons.
//!
//! A long list has only the rows around those that show, and each says which one of how many it is.

use std::ops::Range;

use accesskit::{Node, NodeId, Role, Toggled};
use os_core::ui::{FeedRow, StepItem};
use os_core::{UiNode, tr_with};

use super::Goal;
use super::names::{joined, news_words, picture_words, stage_words, tone_words};
use super::writer::{Claim, Writer, named};
use crate::ui::events::find::{keyboard_row, row_count, selected_rows};
use crate::ui::hit::Hit;
use crate::ui::layout::{FeedPart, FeedSpot, Placed, RowsPart, TabsPart};
use crate::ui::rect::Rect;
use crate::ui::view_state::WidgetKey;

/// Rows above and below those that show.
const BESIDE: usize = 10;

/// One row for the screen reader.
struct Row {
    index: usize,
    words: String,
    details: String,
    place: Option<Rect>,
    is_selected: bool,
    /// How far it is below another one, for a list that has such rows.
    level: Option<usize>,
}

impl Writer<'_> {
    /// `List`, `Table` and `Steps`.
    pub fn rows(&mut self, id: NodeId, key: &WidgetKey, placed: &Placed, part: &RowsPart) {
        let node = &*placed.node;
        let count = row_count(node);
        let chosen = keyboard_row(node).filter(|row| *row < count);
        let all_chosen = selected_rows(node);
        let place_of = |index: usize| {
            let (_, rect) = part.rows.iter().find(|(row, _)| *row == index)?;
            Some(rect.intersect(part.view).intersect(placed.clip)).filter(|it| it.h > 0)
        };
        let shown = match (part.rows.first(), part.rows.last()) {
            (Some(first), Some(last)) => first.0..last.0 + 1,
            _ => 0..0,
        };
        let is_tree = matches!(node, UiNode::List { depths, .. } if !depths.is_empty());
        let row = |index: usize| {
            let (words, details, level) = words_of(node, index);
            let is_selected = match all_chosen {
                Some(rows) => rows.contains(&index),
                None => chosen == Some(index),
            };
            Row { index, words, details, place: place_of(index), is_selected, level }
        };
        let rows: Vec<Row> = around(shown, count, chosen).into_iter().map(row).collect();
        let role = if is_tree { Role::Tree } else { Role::ListBox };
        let name = self.take_name().unwrap_or_default();
        let mut list = named(role, name, placed.rect.intersect(placed.clip));
        if all_chosen.is_some() {
            list.set_multiselectable();
        }
        if let UiNode::Table { headers, .. } = node {
            list.set_description(joined(headers.iter().map(|it| Some(&**it))));
        }
        let goal = |index| Goal::Click(Hit::Item { key: key.clone(), index });
        self.list(id, key, list, rows, (count, chosen), goal);
    }

    pub fn feed(&mut self, id: NodeId, key: &WidgetKey, placed: &Placed, part: &FeedPart) {
        let UiNode::Feed { rows, first, selected_index, .. } = &*placed.node else { return };
        let known = |index: usize| rows.get(index.checked_sub(*first)?);
        let chosen = selected_index.filter(|index| known(*index).is_some());
        let shown = match (part.lines.first(), part.lines.last()) {
            (Some(first), Some(last)) => first.index..last.index + 1,
            _ => 0..0,
        };
        let row = |index: usize| {
            let (words, details) = feed_words(known(index)?);
            let line = part.lines.iter().find(|line| line.index == index);
            let place = line.map(|line| line.rect.intersect(part.view).intersect(placed.clip));
            let place = place.filter(|it| it.h > 0);
            let is_selected = chosen == Some(index);
            Some(Row { index, words, details, place, is_selected, level: None })
        };
        let shown = around(shown, part.total, chosen).into_iter().filter_map(row).collect();
        let name = self.take_name().unwrap_or_default();
        let list = named(Role::ListBox, name, placed.rect.intersect(placed.clip));
        let goal =
            |index| Goal::Click(Hit::FeedRow { key: key.clone(), index, spot: FeedSpot::Row });
        let row = self.list(id, key, list, shown, (part.total, chosen), goal);
        // Keys go to the feed of the window in front as long as nothing else has them.
        if self.view.focus.is_none() && self.desktop.focused.as_deref() == Some(&key.window) {
            self.claim(Claim::Usual, row.unwrap_or(id));
        }
    }

    /// Returns the row with the keyboard.
    fn list(
        &mut self,
        id: NodeId,
        key: &WidgetKey,
        mut list: Node,
        rows: Vec<Row>,
        (count, chosen): (usize, Option<usize>),
        goal: impl Fn(usize) -> Goal,
    ) -> Option<NodeId> {
        let is_tree = list.role() == Role::Tree;
        list.set_size_of_set(count);
        self.claim_if_focused(key, id);
        let (mut children, mut with_keyboard) = (Vec::new(), None);
        for Row { index, words, details, place, is_selected, level } in rows {
            let role = if is_tree { Role::TreeItem } else { Role::ListBoxOption };
            let mut node = Node::new(role);
            node.set_label(words);
            if !details.is_empty() {
                node.set_description(details);
            }
            if let Some(rect) = place {
                node.set_bounds(super::bounds(rect));
            }
            node.set_position_in_set(index);
            node.set_size_of_set(count);
            self.choose(key, &mut node, is_selected);
            if let Some(level) = level {
                node.set_level(level);
            }
            let row = self.id(("entry", key, index));
            if chosen == Some(index) {
                self.claim_if_focused(key, row);
                with_keyboard = Some(row);
            }
            children.push(self.add_goal(row, node, goal(index)));
        }
        list.set_children(children);
        self.add(id, list);
        with_keyboard
    }

    /// The tabs. The page below them is a group of its own.
    pub fn tabs(&mut self, id: NodeId, key: &WidgetKey, placed: &Placed, part: &TabsPart) {
        let UiNode::Tabs { labels, selected_index, .. } = &*placed.node else { return };
        let mut children = Vec::new();
        for (index, (label, rect)) in labels.iter().zip(&part.tabs).enumerate() {
            let mut node = named(Role::Tab, label, rect.intersect(placed.clip));
            node.set_position_in_set(index);
            node.set_size_of_set(labels.len());
            self.choose(key, &mut node, index == *selected_index);
            let tab = self.id(("entry", key, index));
            if index == *selected_index {
                self.claim_if_focused(key, tab);
            }
            let goal = Goal::Click(Hit::Item { key: key.clone(), index });
            children.push(self.add_goal(tab, node, goal));
        }
        let mut node = Node::new(Role::TabList);
        node.set_size_of_set(labels.len());
        node.set_children(children);
        self.add(id, node);
    }

    pub fn radio(&mut self, id: NodeId, key: &WidgetKey, placed: &Placed, options: &[Rect]) {
        let UiNode::Radio { options: labels, selected_index, .. } = &*placed.node else { return };
        let mut children = Vec::new();
        for (index, (label, rect)) in labels.iter().zip(options).enumerate() {
            let mut node = named(Role::RadioButton, label, rect.intersect(placed.clip));
            node.set_position_in_set(index);
            node.set_size_of_set(labels.len());
            node.set_toggled(Toggled::from(index == *selected_index));
            let option = self.id(("entry", key, index));
            if index == *selected_index {
                self.claim_if_focused(key, option);
            }
            let goal = Goal::Click(Hit::Item { key: key.clone(), index });
            children.push(self.add_goal(option, node, goal));
        }
        let name = self.take_name().unwrap_or_default();
        let mut node = named(Role::RadioGroup, name, placed.rect.intersect(placed.clip));
        node.set_size_of_set(labels.len());
        node.set_children(children);
        self.add(id, node);
    }
}

/// The rows that show and some beside them, and always the one with the keyboard.
fn around(shown: Range<usize>, count: usize, chosen: Option<usize>) -> Vec<usize> {
    let near = shown.start.saturating_sub(BESIDE)..(shown.end + BESIDE).min(count);
    let chosen = chosen.filter(|row| !near.contains(row) && *row < count);
    let mut rows: Vec<usize> = near.chain(chosen).collect();
    rows.sort_unstable();
    rows
}

/// What a row says, more about it, and its level in a tree.
fn words_of(node: &UiNode, index: usize) -> (String, String, Option<usize>) {
    match node {
        UiNode::List { items, icons, notes, depths, tones, .. } => {
            let icon = icons.get(index).copied().and_then(picture_words);
            let tone = tones.get(index).copied().and_then(tone_words);
            let words = joined([Some(&*items[index]), notes.get(index).map(|it| &**it)]);
            let level = depths.get(index).map(|depth| usize::from(*depth) + 1);
            (words, joined([icon, tone]), level)
        }
        UiNode::Table { headers, rows, icons, tones, .. } => {
            let cell = |(column, cell): (usize, &String)| match headers.get(column) {
                // The first cell says what the row is about.
                Some(header) if column > 0 && !header.is_empty() && !cell.is_empty() => {
                    format!("{header} {cell}")
                }
                _ => cell.clone(),
            };
            let cells: Vec<String> = rows[index].iter().enumerate().map(cell).collect();
            let icon = icons.get(index).copied().and_then(picture_words);
            let tone = tones.get(index).copied().and_then(tone_words);
            (joined(cells.iter().map(|it| Some(&**it))), joined([icon, tone]), None)
        }
        UiNode::Steps { items, .. } => {
            let StepItem { stage, label, detail, .. } = &items[index];
            (joined([Some(&**label), Some(stage_words(*stage))]), detail.clone(), None)
        }
        _ => Default::default(),
    }
}

fn feed_words(row: &FeedRow) -> (String, String) {
    let FeedRow { title, line, start, note, icons, strong, marked, hint, .. } = row;
    let (is_new, is_marked) = news_words(*strong, *marked);
    let words = [is_new, is_marked, Some(title), Some(line), Some(start), Some(note)];
    let mut details: Vec<_> = icons.iter().map(|icon| picture_words(*icon)).collect();
    let hint = (!hint.is_empty()).then(|| tr_with("Tab: {what}", &[("what", hint)]));
    details.push(hint.as_deref());
    (joined(words), joined(details))
}
