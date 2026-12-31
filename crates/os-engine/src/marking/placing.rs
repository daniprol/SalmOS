//! Where the marks of a window are now. Each one is looked for again whenever the screen is drawn, so it is never beside
//! something that it isn't about.

use std::collections::BTreeMap;

use os_core::document::cells::cells_of;
use os_core::document::sheets::sheet_named;
use os_core::{
    AgentMark, DocumentLook, Line, MarkKind, MarkPlace, UiNode, WindowMarks, to_translate, tr,
    tr_with,
};

use super::comparing::Difference;
use super::pieces::{are_alike, find_again};
use super::things::{Thing, things_in};
use super::windows::times_there;
use super::{About, LineDifference, WindowMark};
use crate::documents::plain;
use crate::runtime::Runtime;

impl Runtime {
    pub(crate) fn all_marks(&self) -> BTreeMap<String, WindowMarks> {
        if self.marking.in_windows.is_empty() && self.marking.in_files.is_empty() {
            return BTreeMap::new();
        }
        let windows = self.windows.iter().filter(|window| window.trial.is_none());
        let marks = windows.map(|window| (window.id.clone(), self.marks_in(&window.id)));
        marks.filter(|(_, marks)| !marks.marks.is_empty()).collect()
    }

    /// The marks in a window and in its parts, which are other apps.
    pub(super) fn marks_in(&self, window: &str) -> WindowMarks {
        let Some(app) = self.app(window) else { return WindowMarks::default() };
        let view = app.view();
        let mut marks = Vec::new();
        self.add_marks(window, &view, &[], &mut marks);
        for (path, id) in parts_in(&view, Vec::new()) {
            let part = format!("{window}/{id}");
            if let Some(app) = self.app(&part) {
                self.add_marks(&part, &app.view(), &path, &mut marks);
            }
        }
        marks.sort_by(|a, b| {
            let place = |it: &AgentMark| (it.place.path.clone(), it.place.rows, it.place.part);
            place(a).cmp(&place(b))
        });
        WindowMarks { words: words_for(&marks), marks }
    }

    fn add_marks(&self, window: &str, view: &UiNode, around: &[usize], marks: &mut Vec<AgentMark>) {
        let keeper = self.main_of(window).unwrap_or_else(|| window.into());
        if let Some(mine) = self.marking.in_windows.get(&keeper).filter(|it| !it.is_empty()) {
            let things = things_in(view);
            for mark in mine {
                if let Some(mut place) = place_in_view(mark, &things) {
                    place.path.splice(0..0, around.iter().copied());
                    marks.push(self.shown_mark(window, &mark.about, &mark.difference.kind, place));
                }
            }
        }
        if self.marking.in_files.is_empty() {
            return;
        }
        for (path, node) in documents_in(view, Vec::new()) {
            let UiNode::Document { path: file, look, sheet, .. } = node else { continue };
            let file = plain(&self.whole_path(window, file));
            let Some(mine) = self.marking.in_files.get(&file) else { continue };
            let Some(lines) = self.documents.open_lines(&file) else { continue };
            let is_table = *look == DocumentLook::Table;
            let sheet = is_table
                .then(|| sheet_named(lines, Some(sheet)).or_else(|| sheet_named(lines, None)))
                .flatten()
                .map_or(0..lines.len(), |sheet| sheet.rows);
            for mark in mine {
                let Some((at, count, part)) = place_in_lines(&mark.difference, lines) else {
                    continue;
                };
                if at < sheet.start || at > sheet.end || at == sheet.end && count > 0 {
                    continue;
                }
                let part = part.filter(|_| is_table == mark.difference.cells.is_some());
                let path = around.iter().chain(&path).copied().collect();
                let place = MarkPlace { path, rows: Some((at - sheet.start, count)), part };
                marks.push(self.shown_mark(window, &mark.about, &mark.difference.kind, place));
            }
        }
    }

    fn shown_mark(&self, window: &str, it: &About, kind: &MarkKind, place: MarkPlace) -> AgentMark {
        AgentMark {
            id: it.id,
            place,
            kind: kind.clone(),
            doubt: it.doubt.clone(),
            source: it.source.clone(),
            can_put_back: !matches!(kind, MarkKind::Note { .. })
                && self.can_put_back(window, it.id),
        }
    }

    /// The files of all documents in a window.
    pub(super) fn paths_shown(&self, window: &str) -> Vec<String> {
        let Some(app) = self.app(window) else { return Vec::new() };
        let view = app.view();
        let all = documents_in(&view, Vec::new()).into_iter();
        let path = |node: &UiNode| match node {
            UiNode::Document { path, .. } => Some(plain(&self.whole_path(window, path))),
            _ => None,
        };
        all.filter_map(|(_, node)| path(node)).collect()
    }
}

fn parts_in(view: &UiNode, way: Vec<usize>) -> Vec<(Vec<usize>, String)> {
    if let UiNode::Part { id, .. } = view {
        return vec![(way, id.clone())];
    }
    let inside = |(at, child)| parts_in(child, [&way[..], &[at]].concat());
    view.children().into_iter().enumerate().flat_map(inside).collect()
}

fn documents_in(view: &UiNode, way: Vec<usize>) -> Vec<(Vec<usize>, &UiNode)> {
    if matches!(view, UiNode::Document { .. }) {
        return vec![(way, view)];
    }
    let inside = |(at, child)| documents_in(child, [&way[..], &[at]].concat());
    view.children().into_iter().enumerate().flat_map(inside).collect()
}

/// `None` when the view doesn't show it any more.
fn place_in_view(mark: &WindowMark, things: &[Thing]) -> Option<MarkPlace> {
    let Difference { kind, thing: wanted, is_after, count, up, part } = &mark.difference;
    if times_there(kind, things) > mark.left {
        return None;
    }
    // The same place comes first, and then the nearest one.
    let far = |it: &&Thing| {
        (it.path != wanted.path, it.row.unwrap_or(0).abs_diff(wanted.row.unwrap_or(0)))
    };
    let same = things.iter().filter(|it| it.is_like(wanted)).min_by_key(far);
    let (thing, part) = match same {
        Some(same) => (same, *part),
        // Something else changed in the same row or line.
        None => {
            let part = (*part)?;
            let still = |it: &Thing| part_in(wanted, it, part);
            let near = things.iter().filter(|it| still(it).is_some()).min_by_key(far)?;
            (near, still(near))
        }
    };
    let is_gone = *count == 0;
    let rows = match thing.row {
        Some(row) if is_gone => Some((row + usize::from(*is_after), 0)),
        Some(row) => Some((row, *count)),
        // Before all of it, or after it.
        None if is_gone && part.is_none() => Some((usize::from(*is_after), 0)),
        None => None,
    };
    let path = thing.path[..thing.path.len().saturating_sub(*up)].to_vec();
    Some(MarkPlace { path, rows, part })
}

/// Where a part of a thing is in the same thing after another change.
fn part_in(was: &Thing, is: &Thing, part: (usize, usize)) -> Option<(usize, usize)> {
    if was.widget != is.widget || was.cells.len() != is.cells.len() {
        return None;
    }
    if was.cells.len() > 1 {
        let same = was.cells.iter().zip(&is.cells).filter(|(a, b)| a == b).count();
        let is_there = was.cells.get(part.0) == is.cells.get(part.0);
        return (is_there && same * 2 >= was.cells.len()).then_some(part);
    }
    let (was, is) = (was.text(), is.text());
    are_alike(&was, &is).then(|| find_again(&was, part, &is)).flatten()
}

/// The first line, how many, and which part of a single one.
type InLines = (usize, usize, Option<(usize, usize)>);

pub(super) fn place_in_lines(it: &LineDifference, lines: &[Line]) -> Option<InLines> {
    let is_same = |one: &[Line], other: &[Line]| {
        one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.text == other.text)
    };
    let Some(first) = it.new.first() else {
        let (at, count) = (place_of_gone(it, lines)?, it.old.len());
        let is_back = at >= count && is_same(&lines[at - count..at], &it.old)
            || lines.get(at..at + count).is_some_and(|there| is_same(there, &it.old));
        return (!is_back).then_some((at, 0, None));
    };
    let same = (0..lines.len()).filter(|at| lines[*at].text == first.text);
    if let Some(at) = same.min_by_key(|at| at.abs_diff(it.at)) {
        let there = lines[at..].iter().zip(&it.new);
        let count = there.take_while(|(is, new)| is.text == new.text).count();
        return Some((at, count, it.part));
    }
    let (part, now) = (it.part?, lines.get(it.at)?);
    if let Some(sign) = it.cells {
        let (was, is) = (cells_of(&first.text, sign), cells_of(&now.text, sign));
        let same = was.iter().zip(&is).filter(|(a, b)| a == b).count();
        let is_there = was.get(part.0) == is.get(part.0) && same * 2 >= was.len();
        return is_there.then_some((it.at, 1, Some(part)));
    }
    let part = are_alike(&first.text, &now.text).then(|| find_again(&first.text, part, &now.text));
    let is_back = matches!(&it.kind, MarkKind::Gone { old } if now.text.contains(old.trim()));
    part.flatten().filter(|_| !is_back).map(|part| (it.at, 1, Some(part)))
}

/// Between the same two lines as when they went away, or beside one of them.
fn place_of_gone(it: &LineDifference, lines: &[Line]) -> Option<usize> {
    let [before, after] = &it.around;
    if before.is_none() && after.is_none() {
        return Some(it.at.min(lines.len()));
    }
    let far = |at: usize| {
        let there = [at.checked_sub(1).and_then(|at| lines.get(at)), lines.get(at)];
        let is_same = |known: &Option<String>, line: Option<&Line>| {
            known.as_deref() == line.map(|line| line.text.as_str())
        };
        let same = [is_same(before, there[0]), is_same(after, there[1])];
        // An empty line is in many places.
        let has_words =
            |text: &Option<String>| text.as_ref().is_some_and(|it| !it.trim().is_empty());
        let says = same[0] && has_words(before) || same[1] && has_words(after);
        (same[0] || same[1]).then_some((same != [true, true], !says, at.abs_diff(it.at)))
    };
    let places = (0..=lines.len()).filter_map(|at| Some((far(at)?, at)));
    places.min().map(|(_, at)| at)
}

/// What the title says, such as `3 new` and `2 to look at`.
fn words_for(marks: &[AgentMark]) -> Vec<String> {
    let rows = |mark: &AgentMark| mark.place.rows.map_or(1, |(_, count)| count.max(1));
    let count = |is_it: fn(&AgentMark) -> bool| {
        marks.iter().filter(|mark| is_it(mark)).map(rows).sum::<usize>()
    };
    let say = |count: usize, one: &'static str, many: &'static str| match count {
        0 => None,
        1 => Some(tr(one).to_string()),
        _ => Some(tr_with(many, &[("count", &count)])),
    };
    let new = count(|it| it.doubt.is_none() && it.kind == MarkKind::New);
    let changed = count(|it| it.doubt.is_none() && matches!(it.kind, MarkKind::Changed { .. }));
    let gone = count(|it| it.doubt.is_none() && matches!(it.kind, MarkKind::Gone { .. }));
    let notes = count(|it| it.doubt.is_none() && matches!(it.kind, MarkKind::Note { .. }));
    let doubts = count(|it| it.doubt.is_some());
    let words = [
        say(new, to_translate("parts|1 new"), to_translate("parts|{count} new")),
        say(changed, to_translate("parts|1 changed"), to_translate("parts|{count} changed")),
        say(gone, to_translate("parts|1 removed"), to_translate("parts|{count} removed")),
        say(notes, to_translate("parts|1 note"), to_translate("parts|{count} notes")),
        say(doubts, to_translate("parts|1 to look at"), to_translate("parts|{count} to look at")),
    ];
    words.into_iter().flatten().collect()
}
