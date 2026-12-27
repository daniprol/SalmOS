//! Styles for words and lines. A key, a button and an agent all ask for them in the same way, and get a step.
//!
//! Here the file says it with signs, like Markdown. [`super::signs`] writes those around words. [`super::rich`] is for
//! files without signs.

use serde::{Deserialize, Serialize};

use super::markdown::{read_line, start_of};
use super::signs::{self, in_word, styled};
use super::{Align, Line, LineKind, MarkLook, Selection, Spot, Step};

/// What selected words or lines should look like. When all of them do already, it takes that away again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Style {
    /// For the words, such as bold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<MarkLook>,
    /// For whole lines, such as a title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<LineKind>,
    /// The side of the page that whole lines are on. Only for files that have a place for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// Without it, it is for what the person has selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Selection>,
}

/// The style of what is selected, or of what comes next at the caret. So a button can show that it is on.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StyleHere {
    /// That of the line with the caret.
    pub kind: LineKind,
    pub looks: Vec<MarkLook>,
    /// Only in a file that has a place for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
}

/// Lines of a page, and what each of them is.
#[derive(Debug, Clone, Copy)]
pub struct Page<'l> {
    pub lines: &'l [Line],
    /// One for each of `lines`, when the file says it with signs. Otherwise the lines say it, and this is empty.
    pub kinds: &'l [LineKind],
    /// The place of the first of them in the document.
    pub first: usize,
}

/// The selected part of a line: its place, the line, its kind, and the letters from and to.
pub(super) type Part<'l> = (usize, &'l Line, LineKind, usize, usize);

impl Page<'_> {
    /// Whether the lines say themselves what they look like.
    fn is_rich(&self) -> bool {
        self.kinds.is_empty()
    }

    fn at(&self, line: usize) -> Option<(&Line, LineKind)> {
        let index = line.checked_sub(self.first)?;
        let line = self.lines.get(index)?;
        let kind = if self.is_rich() { line.kind } else { *self.kinds.get(index)? };
        Some((line, kind))
    }

    /// `None` when not all of these lines are here.
    fn parts(&self, selection: Selection) -> Option<Vec<Part<'_>>> {
        let (from, to) = selection.ends();
        let parts = (from.line..=to.line).map(|index| {
            let (line, kind) = self.at(index)?;
            let end = line.letters();
            let start = if index == from.line { from.letter.min(end) } else { 0 };
            let end = if index == to.line { to.letter.min(end) } else { end };
            Some((index, line, kind, start, end))
        });
        parts.collect()
    }

    /// The step that gives a style to what is selected, and what is selected afterwards. Sometimes only the caret
    /// moves. `None` when not all of these lines are here.
    pub fn style(&self, selection: Selection, style: &Style) -> Option<(Option<Step>, Selection)> {
        let selection = style.at.unwrap_or(selection);
        let parts = self.parts(selection)?;
        let mut new: Vec<Line> = parts.iter().map(|(_, line, ..)| (*line).clone()).collect();
        let mut after = selection;
        match style.look.filter(MarkLook::is_style) {
            Some(look) if self.is_rich() => {
                self.style_rich_words(selection, look, &parts, &mut new);
            }
            Some(look) => self.style_words(selection, look, &parts, &mut new, &mut after),
            None => {}
        }
        match style.kind {
            Some(kind) if self.is_rich() => Self::style_rich_lines(kind, &mut new),
            Some(kind) => self.style_lines(kind, &parts, &mut new, &mut after),
            None => {}
        }
        if let Some(align) = style.align.filter(|_| self.is_rich()) {
            Self::align_lines(align, &mut new);
        }
        let old: Vec<Line> = parts.into_iter().map(|(_, line, ..)| line.clone()).collect();
        let at = selection.ends().0.line;
        Some(((old != new).then_some(Step::Lines { at, old, new }), after))
    }

    fn style_words(
        &self,
        selection: Selection,
        look: MarkLook,
        parts: &[Part],
        new: &mut [Line],
        after: &mut Selection,
    ) {
        if let (true, [(_, line, kind, letter, _)]) = (selection.is_empty(), parts) {
            if *kind == LineKind::Code {
                return;
            }
            let caret = |letter| Selection::caret(Spot { letter, ..selection.to });
            let (text, letter) = match in_word(&line.text, *letter) {
                Some((from, to)) => {
                    let on = !signs::has(&line.text, from, to, look);
                    let (text, moved) = styled(&line.text, (from, to), look, on);
                    (text, moved(*letter))
                }
                None => signs::at_caret(&line.text, *letter, look),
            };
            (new[0].text, *after) = (text, caret(letter));
            return;
        }
        let is_text = |kind: LineKind, from: usize, to: usize| kind != LineKind::Code && from < to;
        let texts = parts.iter().filter(|(.., kind, from, to)| is_text(*kind, *from, *to));
        let on =
            !texts.clone().all(|(_, line, _, from, to)| signs::has(&line.text, *from, *to, look));
        for ((index, line, kind, from, to), new) in parts.iter().zip(new) {
            if !is_text(*kind, *from, *to) {
                continue;
            }
            let (text, moved) = styled(&line.text, (*from, *to), look, on);
            // Signs stay outside of what is selected.
            let ends = [&mut after.from, &mut after.to];
            for spot in ends.into_iter().filter(|spot| spot.line == *index) {
                let is_end = spot.letter >= *to;
                spot.letter = match is_end {
                    true => moved(to - 1) + 1,
                    false => moved(spot.letter),
                };
            }
            new.text = text;
        }
    }

    fn style_lines(&self, kind: LineKind, parts: &[Part], new: &mut [Line], after: &mut Selection) {
        let several = parts.len() > 1;
        // Empty lines between paragraphs stay empty.
        let counts = |line: &Line, was: LineKind| {
            was != LineKind::Code && !(several && line.text.trim().is_empty())
        };
        let mut all = parts.iter().filter(|(_, line, was, ..)| counts(line, *was));
        let kind = if all.all(|(_, _, was, ..)| *was == kind) { LineKind::Plain } else { kind };
        let above = parts.first().and_then(|(index, ..)| self.at(index.checked_sub(1)?));
        let mut number = above.map_or(1, |(line, _)| number_of(&line.text).map_or(1, |it| it + 1));
        for ((index, _, was, ..), new) in parts.iter().zip(new) {
            if !counts(new, *was) {
                continue;
            }
            let (_, words, _) = start_of(&new.text);
            let spaces = new.text.len() - new.text.trim_start().len();
            // A line below another one of a list stays there.
            let is_list = |kind| matches!(kind, LineKind::Bullet | LineKind::Numbered);
            let inset = if is_list(kind) && is_list(*was) { &new.text[..spaces] } else { "" };
            let sign = match kind {
                LineKind::Heading(level) => "#".repeat(level.clamp(1, 6).into()) + " ",
                LineKind::Bullet => "- ".into(),
                LineKind::Numbered => format!("{number}. "),
                LineKind::Quote => "> ".into(),
                // The others are no part of a text with signs.
                _ => String::new(),
            };
            number += 1;
            let start = if *was == LineKind::Plain { spaces } else { words };
            let gone = new.text[..start].chars().count();
            let come = inset.chars().count() + sign.chars().count();
            for spot in [&mut after.from, &mut after.to] {
                if spot.line == *index {
                    spot.letter = spot.letter.saturating_sub(gone) + come;
                }
            }
            new.text = format!("{inset}{sign}{}", &new.text[start..]);
        }
    }

    /// The style of what is selected. At most so many lines count.
    pub fn style_here(&self, selection: Selection) -> StyleHere {
        const MOST_LINES: usize = 100;
        let line = self.at(selection.to.line);
        let kind = line.map(|(_, kind)| kind).unwrap_or_default();
        let (from, to) = selection.ends();
        let last = to.line.min(from.line + MOST_LINES);
        let part = Selection {
            from,
            to: if last < to.line { Spot { line: last, letter: 0 } } else { to },
        };
        let parts = self.parts(part).unwrap_or_default();
        if self.is_rich() {
            let looks = self.rich_looks(selection, &parts);
            return StyleHere { kind, looks, align: line.map(|(line, _)| line.align) };
        }
        let looks = [MarkLook::Bold, MarkLook::Italic, MarkLook::Struck, MarkLook::Code];
        let is_on = |look: &MarkLook| {
            let mut texts = parts.iter().filter(|(_, _, kind, from, to)| {
                *kind != LineKind::Code && (selection.is_empty() || from < to)
            });
            let has = |(_, line, _, from, to): &(usize, &Line, LineKind, usize, usize)| {
                signs::has(&line.text, *from, *to, *look)
            };
            texts.clone().next().is_some() && texts.all(has)
        };
        StyleHere { kind, looks: looks.into_iter().filter(is_on).collect(), align: None }
    }
}

/// The number that a line of a list begins with.
fn number_of(text: &str) -> Option<u32> {
    let is_numbered = read_line(text).0 == LineKind::Numbered;
    text.trim_start().split('.').next().filter(|_| is_numbered)?.parse().ok()
}
