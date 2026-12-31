//! What an agent did to a view: things that are new, that are different, and that are gone.
//!
//! An agent also goes to other pages and opens other entries. Then all on the screen is different, although nothing
//! changed. So what shows is only new when the model of the app says it more often than before, see [`Model`].

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use os_core::{MarkKind, UiNode, tr};
use similar::DiffTag;

use super::model::Model;
use super::pieces::{likeness, pieces};
use super::things::{Thing, at};

/// More new rows than this are marked in groups.
const MOST_ALONE: usize = 60;
/// Each pair of lines is compared word by word.
const MOST_PAIRS: usize = 40_000;
/// Rows that share less are not the same one.
const ALIKE: f32 = 0.4;

/// Something that an agent did, as it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub kind: MarkKind,
    /// The thing that is marked. When something is gone, it is the one after that, or the one before with `is_after`.
    pub thing: Thing,
    pub is_after: bool,
    /// How many rows from there on.
    pub count: usize,
    /// How many containers around it are new too.
    pub up: usize,
    /// Letters or columns.
    pub part: Option<(usize, usize)>,
}

/// The view is the one after the change.
pub fn differences(old: &[Thing], new: &[Thing], view: &UiNode, model: &Model) -> Vec<Difference> {
    let changes = changes(old, new);
    let is_moved = moved(&changes, old, new);
    let mut found = Vec::new();
    let mut fresh = BTreeSet::new();
    for (was, is) in &changes {
        let left_old: Vec<usize> = was.clone().filter(|it| !is_moved.0.contains(it)).collect();
        let left_new: Vec<usize> = is.clone().filter(|it| !is_moved.1.contains(it)).collect();
        let pairs = pairs(old, new, (&left_old, &left_new));
        for (i, j) in &pairs {
            found.extend(in_thing(&old[*i], &new[*j], model));
        }
        let (paired_old, paired_new): (BTreeSet<usize>, BTreeSet<usize>) =
            pairs.into_iter().unzip();
        let is_fresh = |it: &usize| !paired_new.contains(it) && model.is_new(&new[*it]);
        fresh.extend(left_new.into_iter().filter(is_fresh));
        let is_gone = |it: &usize| !paired_old.contains(it) && model.is_gone(&old[*it]);
        let gone = left_old.into_iter().filter(is_gone);
        for block in blocks(gone, |last, next| old[last].widget == old[next].widget) {
            found.extend(gone_block(&old[block], new, is));
        }
    }
    // The same thing with another tick.
    for (before, after) in same(old, new, &changes) {
        if before.is_on != after.is_on {
            let old =
                if before.is_on { tr("It was ticked") } else { tr("It was not ticked") }.into();
            found.push(whole(MarkKind::Changed { old }, after));
        }
    }
    found.extend(new_things(new, &fresh, view));
    let place = |it: &Difference| (it.thing.path.clone(), it.thing.row, it.is_after, it.part);
    found.sort_by_key(place);
    found
}

fn whole(kind: MarkKind, thing: &Thing) -> Difference {
    Difference { kind, thing: thing.clone(), is_after: false, count: 1, up: 0, part: None }
}

/// Which part of the old list became which one of the new list.
fn changes(old: &[Thing], new: &[Thing]) -> Vec<(Range<usize>, Range<usize>)> {
    let keys = |things: &[Thing]| things.iter().map(key).collect::<Vec<u64>>();
    let (old, new) = (keys(old), keys(new));
    let ops = similar::capture_diff_slices(similar::Algorithm::Myers, &old, &new);
    let mut changes: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    for op in ops.iter().filter(|op| op.tag() != DiffTag::Equal) {
        let (was, is) = (op.old_range(), op.new_range());
        match changes.last_mut().filter(|it| (it.0.end, it.1.end) == (was.start, is.start)) {
            Some(last) => (last.0.end, last.1.end) = (was.end, is.end),
            None => changes.push((was, is)),
        }
    }
    changes
}

fn key(thing: &Thing) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    (&thing.widget, &thing.cells).hash(&mut hasher);
    hasher.finish()
}

/// What is outside of the changes, with its twin.
fn same<'t>(
    old: &'t [Thing],
    new: &'t [Thing],
    changes: &[(Range<usize>, Range<usize>)],
) -> Vec<(&'t Thing, &'t Thing)> {
    let mut same = Vec::new();
    let mut from = (0, 0);
    let end = (old.len()..old.len(), new.len()..new.len());
    for (was, is) in changes.iter().chain([&end]) {
        same.extend(old[from.0..was.start].iter().zip(&new[from.1..is.start]));
        from = (was.end, is.end);
    }
    same
}

/// What went away at one place and came at another one, such as after sorting.
fn moved(
    changes: &[(Range<usize>, Range<usize>)],
    old: &[Thing],
    new: &[Thing],
) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let mut left: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for index in changes.iter().flat_map(|(was, _)| was.clone()) {
        left.entry(key(&old[index])).or_default().push(index);
    }
    let mut moved = (BTreeSet::new(), BTreeSet::new());
    for index in changes.iter().flat_map(|(_, is)| is.clone()) {
        if let Some(twin) = left.get_mut(&key(&new[index])).and_then(Vec::pop) {
            moved.0.insert(twin);
            moved.1.insert(index);
        }
    }
    moved
}

/// The old and the new version of the same thing, by their places in the two lists.
fn pairs(old: &[Thing], new: &[Thing], among: (&[usize], &[usize])) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut from = 0;
    // A long list that is all different is another list.
    if among.0.len().saturating_mul(among.1.len()) > MOST_PAIRS {
        return pairs;
    }
    for j in among.1 {
        let like = |at: usize| (at, alike(&old[among.0[at]], &new[*j]));
        let all = (from..among.0.len()).map(like).filter(|(_, like)| *like >= ALIKE);
        // Of two that are as good, the first.
        let best = all.fold(None, |best: Option<(usize, f32)>, it| match best {
            Some(best) if best.1 >= it.1 => Some(best),
            _ => Some(it),
        });
        if let Some((at, _)) = best {
            pairs.push((among.0[at], *j));
            from = at + 1;
        }
    }
    pairs
}

/// From 0, for another thing, to 1.
fn alike(old: &Thing, new: &Thing) -> f32 {
    if old.widget != new.widget {
        return 0.0;
    }
    if new.is_field {
        return 1.0;
    }
    if new.cells.len() > 1 && old.cells.len() == new.cells.len() {
        let same = new.cells.iter().zip(&old.cells).filter(|(a, b)| a == b).count();
        return same as f32 / new.cells.len() as f32;
    }
    likeness(&old.text(), &new.text())
}

/// What changed in one thing that is still there.
fn in_thing(before: &Thing, after: &Thing, model: &Model) -> Vec<Difference> {
    if after.cells.len() > 1 && before.cells.len() == after.cells.len() {
        let cells = before.cells.iter().zip(&after.cells).enumerate();
        let changed = cells.filter(|(_, (old, new))| old != new);
        return changed.map(|(at, (old, new))| in_cell(after, at, old, new)).collect();
    }
    let (old, new) = (before.text(), after.text());
    if only_counts(&old, &new) || !model.is_new(after) && !model.is_gone(before) {
        return Vec::new();
    }
    let part = |piece: super::pieces::Piece| {
        let kind = match (piece.old, piece.part.0 == piece.part.1) {
            (old, true) => MarkKind::Gone { old },
            (old, false) if old.is_empty() => MarkKind::New,
            (old, false) => MarkKind::Changed { old },
        };
        Difference { part: Some(piece.part), ..whole(kind, after) }
    };
    match pieces(&old, &new).filter(|_| after.cells.len() == 1) {
        Some(pieces) => pieces.into_iter().map(part).collect(),
        None => vec![whole(MarkKind::Changed { old }, after)],
    }
}

/// The mark of a cell that has another text now.
fn in_cell(row: &Thing, at: usize, old: &str, new: &str) -> Difference {
    let kind = cell_kind(old, new);
    Difference { part: Some((at, at + 1)), ..whole(kind, row) }
}

pub fn cell_kind(old: &str, new: &str) -> MarkKind {
    match (old.trim().is_empty(), new.trim().is_empty()) {
        (true, _) => MarkKind::New,
        (false, true) => MarkKind::Gone { old: old.into() },
        (false, false) => MarkKind::Changed { old: old.into() },
    }
}

/// `2 of 5 done` and `3 of 6 done`: such a line follows from something else, which has a mark.
fn only_counts(old: &str, new: &str) -> bool {
    let is_amount = |text: &str| text.contains(['€', '$', '£', '¥', '%', '.', ',', '/', '-', ':']);
    let words = |text: &str| {
        let words = text.split(|it: char| !it.is_alphabetic()).filter(|word| !word.is_empty());
        words.map(String::from).collect::<Vec<String>>()
    };
    !is_amount(new) && !words(new).is_empty() && words(old) == words(new)
}

/// Things that are gone together have one mark.
fn blocks(
    indexes: impl Iterator<Item = usize>,
    is_one: impl Fn(usize, usize) -> bool,
) -> Vec<Range<usize>> {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    for index in indexes {
        match blocks.last_mut().filter(|it| it.end == index && is_one(index - 1, index)) {
            Some(last) => last.end = index + 1,
            None => blocks.push(index..index + 1),
        }
    }
    blocks
}

/// It has its place beside what is still there: the thing after it, or else the one before it.
fn gone_block(gone: &[Thing], new: &[Thing], place: &Range<usize>) -> Option<Difference> {
    let lines: Vec<String> = gone.iter().map(Thing::text).collect();
    let kind = MarkKind::Gone { old: lines.join("\n") };
    let widget = &gone.first()?.widget;
    let next = new.get(place.end);
    let last = place.end.checked_sub(1).and_then(|last| new.get(last));
    let beside = |thing: Option<&Thing>| thing.filter(|it| it.widget == *widget).cloned();
    let (thing, is_after) = match (beside(next), beside(last)) {
        (Some(next), _) => (next, false),
        (None, Some(last)) => (last, true),
        (None, None) => next.map(|it| (it.clone(), false)).or(last.map(|it| (it.clone(), true)))?,
    };
    Some(Difference { kind, thing, is_after, count: 0, up: 0, part: None })
}

/// A mark for each new thing, or for the row around it when all in it is new.
fn new_things(new: &[Thing], fresh: &BTreeSet<usize>, view: &UiNode) -> Vec<Difference> {
    let mut found: Vec<Difference> = Vec::new();
    let is_long = fresh.len() > MOST_ALONE;
    for block in blocks(fresh.iter().copied(), |last, next| {
        is_long && new[last].row.is_some() && new[last].path == new[next].path
    }) {
        let thing = &new[block.start];
        let up = levels_up(thing, new, fresh, view);
        let around = |it: &Difference| {
            it.thing.path[..it.thing.path.len() - it.up] == thing.path[..thing.path.len() - up]
        };
        if up > 0 && found.iter().any(around) {
            continue;
        }
        found.push(Difference { count: block.len(), up, ..whole(MarkKind::New, thing) });
    }
    found
}

fn levels_up(thing: &Thing, new: &[Thing], fresh: &BTreeSet<usize>, view: &UiNode) -> usize {
    if thing.row.is_some() {
        return 0;
    }
    let holds_one = |length: usize| {
        let around = &thing.path[..length];
        let is_box = matches!(
            at(view, around),
            Some(UiNode::Row { .. } | UiNode::Flow { .. } | UiNode::Group { .. })
        );
        let mut inside = new.iter().enumerate().filter(|(_, it)| it.path.starts_with(around));
        is_box && inside.all(|(index, _)| fresh.contains(&index))
    };
    let length = (0..thing.path.len()).find(|length| holds_one(*length));
    length.map_or(0, |length| thing.path.len() - length)
}

/// For tests and for whoever wants to say it in a line.
#[cfg(test)]
pub fn told(difference: &Difference) -> String {
    let text = difference.thing.text();
    let part = difference.part.map(|(from, to)| {
        if difference.thing.cells.len() > 1 {
            return difference.thing.cells[from].clone();
        }
        text.chars().skip(from).take(to - from).collect()
    });
    let text = part.unwrap_or(text);
    match &difference.kind {
        MarkKind::New => format!("+{text}"),
        MarkKind::Changed { old } => format!("{old}>{text}"),
        MarkKind::Gone { old } => format!("-{old}"),
        MarkKind::Note { words } => format!("*{words}"),
    }
}

#[cfg(test)]
#[path = "comparing_tests.rs"]
mod tests;
