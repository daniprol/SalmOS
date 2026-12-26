//! What a person reads in a feed stays where it is when the list changes: a new letter at the top moves
//! nothing on the screen, unless the person is at the top. And an input that appears beside a feed gets
//! the keyboard.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use os_core::ui::FeedRow;
use os_core::{Desktop, UiNode};

use super::typing::caret_at_end;
use super::{Controller, find};
use crate::ui::layout::FeedPlace;
use crate::ui::view_state::{Caret, WidgetKey};

/// So many rows are compared at most, from some above the first one that shows.
const MOST_SEEN: usize = 2000;
const SEEN_ABOVE: usize = 500;
/// So many of the rows around the first one say whether a move is the right one.
const WITNESSES: usize = 40;

/// What a feed had when we last looked.
#[derive(Default)]
pub struct SeenFeed {
    rows: SeenRows,
    selected: Option<Chosen>,
    /// Which rows it had, in short: the first one, how many, the total, and the ones at both ends.
    extent: (usize, usize, usize, [u64; 2]),
    /// The rows that it was asked for, until it has others.
    pub asked: Option<Range<usize>>,
}

/// The chosen row, and its words when the feed has it.
#[derive(Clone, Copy, PartialEq)]
struct Chosen {
    row: usize,
    words: Option<u64>,
}

/// Where the rows went when the list changed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Moved {
    /// The new number of the first row that shows. When that one is gone, it is the next one.
    top: usize,
    /// How far the rows around it went down.
    step: isize,
}

/// The rows around those that show, as numbers that are the same for the same words.
#[derive(Default, PartialEq)]
struct SeenRows {
    first: usize,
    words: Vec<u64>,
}

/// An input in the front window, when that has a feed too.
#[derive(Clone, PartialEq)]
pub struct SeenInput {
    id: String,
    is_empty: bool,
    is_editor: bool,
}

impl Controller {
    pub(super) fn follow_feeds(&mut self, desktop: &Desktop) {
        for window in &desktop.windows {
            let id = window.id().unwrap_or_default();
            for_each_feed(window, &mut |feed| {
                self.follow_feed(WidgetKey::new(id, feed.id().unwrap_or_default()), feed);
            });
        }
        self.follow_inputs(desktop);
    }

    fn follow_feed(&mut self, key: WidgetKey, node: &UiNode) {
        let UiNode::Feed { first, rows, total, selected_index, .. } = node else { return };
        let is_known = self.view.feeds.contains_key(&key);
        let place = self.view.feeds.entry(key.clone()).or_default();
        let ends = [rows.first(), rows.last()].map(|row| row.map_or(0, words_of));
        let now = SeenFeed {
            rows: SeenRows::around(place.row, *first, rows),
            selected: selected_index.map(|row| Chosen {
                row,
                words: row.checked_sub(*first).and_then(|at| rows.get(at)).map(words_of),
            }),
            extent: (*first, rows.len(), *total, ends),
            asked: None,
        };
        let seen = self.seen_feeds.entry(key).or_default();
        let is_empty = rows.is_empty() && *total == 0;
        let moved = if is_empty { None } else { moved(&seen.rows, &now.rows, place.row) };
        let step = moved.map_or(0, |moved| moved.step);
        match moved {
            None => *place = FeedPlace::default(),
            Some(moved) if (place.row, place.above) != (0, 0) => place.row = moved.top,
            Some(_) => {}
        }
        place.show = place.show.map(|row| row.saturating_add_signed(step));
        let is_changed = seen.rows != now.rows || seen.extent != now.extent;
        if !is_known || is_news(seen.selected, now.selected, is_changed, step) {
            place.show = now.selected.map(|chosen| chosen.row).or(place.show);
        }
        let asked = seen.asked.take().filter(|_| seen.extent == now.extent);
        // The rows were compared around the old place. The next look needs those around the new one.
        let rows = SeenRows::around(place.row, *first, rows);
        *seen = SeenFeed { rows, asked, ..now };
    }

    /// A feed takes the letters of its window. So an input that appears there, such as for a search or an
    /// answer, gets the keyboard at once. Otherwise the person would have to click on it first.
    fn follow_inputs(&mut self, desktop: &Desktop) {
        // The feed can make room for a page to write on, so the window counts as long as it is in front.
        let had_feed = |window: &UiNode| {
            self.seen_inputs.as_ref().is_some_and(|(id, _)| window.id() == Some(id))
        };
        let front = find::front_window(desktop)
            .filter(|window| find::feed(window).is_some() || had_feed(window));
        let now = front.map(|window| {
            let mut inputs = Vec::new();
            add_inputs(window, &mut inputs);
            (window.id().unwrap_or_default().to_string(), inputs)
        });
        let before = std::mem::replace(&mut self.seen_inputs, now.clone());
        let (Some((window, inputs)), Some((window_before, known))) = (now, before) else { return };
        let is_busy = self.question.is_some() || self.is_in_box();
        if window != window_before || is_busy || self.focused_field(desktop).is_some() {
            return;
        }
        let is_new = |input: &&SeenInput| known.iter().all(|it| it.id != input.id);
        let new: Vec<_> = inputs.iter().filter(is_new).collect();
        let empty = new.iter().find(|input| input.is_empty && !input.is_editor);
        let editor = new.iter().find(|input| input.is_editor);
        let Some(input) = empty.or(editor).or(new.first()) else { return };
        let key = WidgetKey::new(window, &*input.id);
        self.view.caret = if input.is_editor { Caret::default() } else { caret_at_end() };
        let selects_all = find::selects_all(desktop, &key);
        self.view.focus = Some(key);
        if selects_all {
            self.offer_all();
        }
    }
}

impl SeenRows {
    fn around(row: usize, first: usize, rows: &[FeedRow]) -> Self {
        let skipped = row.saturating_sub(SEEN_ABOVE).saturating_sub(first);
        let skipped = skipped.min(rows.len().saturating_sub(MOST_SEEN));
        let words = rows.iter().skip(skipped).take(MOST_SEEN).map(words_of).collect();
        SeenRows { first: first.saturating_add(skipped), words }
    }

    fn has(&self, row: usize) -> bool {
        self.at(row).is_some()
    }

    fn at(&self, row: usize) -> Option<u64> {
        self.words.get(row.checked_sub(self.first)?).copied()
    }
}

/// Whether another row was chosen. The same one can have another number when the list changed.
fn is_news(before: Option<Chosen>, now: Option<Chosen>, is_changed: bool, step: isize) -> bool {
    let (Some(before), Some(now)) = (before, now) else { return before != now };
    let is_same = match (before.words, now.words) {
        (Some(before), Some(now)) => is_changed && before == now,
        _ => now.row == before.row.saturating_add_signed(step),
    };
    now.row != before.row && !is_same
}

/// Where the rows went when the list changed, judged by the first row that shows, or by the
/// closest one that is still there. `None` when it is another list, which starts at its top.
fn moved(before: &SeenRows, now: &SeenRows, top: usize) -> Option<Moved> {
    if before == now || before.words.is_empty() || now.words.is_empty() {
        return Some(Moved { top, step: 0 });
    }
    let mut places: HashMap<u64, Vec<usize>> = HashMap::new();
    for (at, words) in now.words.iter().enumerate() {
        places.entry(*words).or_default().push(now.first.saturating_add(at));
    }
    let end = before.first.saturating_add(before.words.len());
    let middle = top.clamp(before.first, end);
    let mut closest = (middle..end).chain((before.first..middle).rev());
    let left = closest.find_map(|row| Some((row, places.get(&before.at(row)?)?)));
    let Some((row, found)) = left else {
        return if before.has(top) && now.has(top) { None } else { Some(Moved { top, step: 0 }) };
    };
    // Several letters can have the same words. Their neighbours tell them apart.
    let around = middle.saturating_sub(WITNESSES / 2)..middle.saturating_add(WITNESSES);
    let agreeing = |step: isize| {
        let is_right = |row: &usize| {
            before.at(*row).is_some_and(|it| now.at(row.saturating_add_signed(step)) == Some(it))
        };
        around.clone().filter(is_right).count()
    };
    let steps = found.iter().map(|it| (*it as isize).saturating_sub(row as isize));
    let step = steps.max_by_key(|step| (agreeing(*step), Reverse(step.unsigned_abs())))?;
    let is_gone = row != top && before.has(top) && now.has(top.saturating_add_signed(step));
    let top = match is_gone {
        true if row < top => row.saturating_add(1),
        true => row,
        false => top,
    };
    Some(Moved { top: top.saturating_add_signed(step), step })
}

/// Without what changes about the same letter, such as its icons, its date and whether it is new.
fn words_of(row: &FeedRow) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&row.title, &row.line, &row.start).hash(&mut hasher);
    hasher.finish()
}

fn for_each_feed(node: &UiNode, look: &mut impl FnMut(&UiNode)) {
    if matches!(node, UiNode::Feed { .. }) {
        look(node);
    }
    node.children().into_iter().for_each(|child| for_each_feed(child, look));
}

fn add_inputs(node: &UiNode, found: &mut Vec<SeenInput>) {
    if let UiNode::Input { id, value, rows, .. } = node {
        found.push(SeenInput { id: id.clone(), is_empty: value.is_empty(), is_editor: *rows > 1 });
    }
    node.children().into_iter().for_each(|child| add_inputs(child, found));
}
