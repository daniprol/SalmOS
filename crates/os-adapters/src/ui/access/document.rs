//! An open document as a text. The lines that SalmOS has at hand are all there, also those that don't show, so
//! that a voice can read on. In a long file these are the ones around the screen.

use accesskit::{Action, NodeId, Role};
use os_core::document::Line;
use os_core::document::objects::Object;
use os_core::{DocumentLook, Seen, Spot, UiNode, tr, tr_with};

use super::Goal;
use super::letters::Run;
use super::writer::{Claim, Writer, named};
use crate::ui::hit::{DocumentSide, Hit};
use crate::ui::layout::{DocumentPart, DocumentRow, Placed};
use crate::ui::view_state::WidgetKey;

/// Stands for a picture, or something else that is no text.
const NO_TEXT: char = '\u{fffc}';

impl Writer<'_> {
    pub fn document(&mut self, id: NodeId, key: WidgetKey, placed: &Placed, part: &DocumentPart) {
        let UiNode::Document { path, seen, .. } = &*placed.node else { return };
        let empty = Seen::default();
        let seen = seen.as_deref().unwrap_or(&empty);
        let name = path.rsplit('/').next().unwrap_or_default();
        if !seen.problem.is_empty() {
            let words = format!("{name}: {}", seen.problem);
            self.add(id, named(Role::Label, words, placed.rect));
            return;
        }
        if part.look == DocumentLook::Table {
            return self.sheet(id, key, name, placed, part);
        }
        let mut node = named(Role::MultilineTextInput, name, placed.rect.intersect(placed.clip));
        node.add_action(Action::SetTextSelection);
        node.add_action(Action::ReplaceSelectedText);
        if seen.lines.len() < seen.total {
            let line = part.selection.to.line + 1;
            let words = [("line", &line as &dyn std::fmt::Display), ("total", &seen.total)];
            node.set_description(tr_with("Line {line} of {total}", &words));
        }
        let mut runs = Vec::new();
        for (at, line) in seen.lines.iter().enumerate() {
            let number = seen.first + at;
            let is_last = number + 1 >= seen.total;
            let before = runs.len();
            let whole = whole_line(line, number);
            let rows = part.rows.iter().filter(|row| row.line == number);
            let shown: Vec<Run> = rows.clone().filter_map(|row| run_of(row, part)).collect();
            let letters: String = shown.iter().map(|run| &*run.text).collect();
            if letters == whole.text && !shown.is_empty() {
                runs.extend(shown);
            } else {
                // A page hides its signs as long as the keyboard is in another line. The voice always has all of
                // them: if the text became another one with each step, it would say nothing about the step.
                let rects = rows.map(|row| row.words().intersect(part.view)).filter(|it| it.h > 0);
                let place = rects.reduce(|all, rect| all.union(rect));
                runs.push(Run { place: place.map(|rect| (rect, Vec::new())), ..whole });
            }
            if let Some(run) = runs[before..].last_mut().filter(|_| !is_last) {
                let end = line.text.chars().count();
                run.text.push('\n');
                run.letters.push(end + 1);
                if let Some((_, starts)) = &mut run.place {
                    starts.extend(starts.last().copied());
                }
            }
        }
        let selection = (part.selection.from, part.selection.to);
        self.write_letters(&mut node, &key, runs, Some(selection));
        self.claim_document(&key, id);
        let click = Hit::Document { key, at: part.selection.to, side: DocumentSide::Inside };
        self.add_goal(id, node, Goal::Click(click));
    }

    pub fn claim_document(&mut self, key: &WidgetKey, id: NodeId) {
        let is_front = self.desktop.focused.as_deref() == Some(&key.window);
        if self.view.focus.is_none() && is_front {
            self.claim(Claim::Usual, id);
        }
        self.claim_if_focused(key, id);
    }
}

fn run_of(row: &DocumentRow, part: &DocumentPart) -> Option<Run> {
    let all = row.letters.as_ref()?;
    let row_start = all.x_at(row.range.start);
    let (mut text, mut letters, mut starts) = (String::new(), Vec::new(), Vec::new());
    for (at, letter) in all.text[row.range.clone()].char_indices() {
        let at = row.range.start + at;
        text.push(letter);
        letters.push(all.letter_at(at));
        starts.push(all.x_at(at) - row_start);
    }
    letters.push(all.letter_at(row.range.end));
    starts.push(all.x_at(row.range.end) - row_start);
    let is_shown = row.rect.bottom() > part.view.y && row.rect.y < part.view.bottom();
    let place = is_shown.then_some((row.words(), starts));
    Some(Run { text, line: row.line, letters, place })
}

/// A line as it is in the file.
fn whole_line(line: &Line, number: usize) -> Run {
    let shown = |letter: char| match letter {
        '\t' => ' ',
        _ if Object::with_number(letter).is_some() => NO_TEXT,
        _ if letter.is_control() => ' ',
        _ => letter,
    };
    Run::new(&line.text.chars().map(shown).collect::<String>(), number, 0)
}

/// Where the keyboard is in a table, such as `B3`.
pub fn cell_name(spot: Spot, number: usize) -> String {
    format!("{}{number}", os_core::document::column_name(spot.letter))
}

/// What an empty cell says.
pub fn empty() -> &'static str {
    tr("cell|empty")
}
