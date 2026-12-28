//! Where the comments are in the text: a sign before their words, one behind them, and one for the note itself. Each
//! answer has the same three signs beside those of its comment.

use std::collections::{BTreeSet, HashMap, HashSet};

use os_core::document::Comment;
use os_office::Unreadable;
use os_office::xml::{Kind, Pieces, find_all, replace};

use crate::comments::Comments;
use crate::paragraph::{Item, Paragraph, Role, Run};
use crate::props::{OF_LETTERS, Props, attribute_of};
use crate::styles::Looks;

const START: &str = "commentRangeStart";
const END: &str = "commentRangeEnd";
const NOTE: &str = "commentReference";

/// The signs of one note in a paragraph, by the letters before them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Signs {
    start: Option<usize>,
    end: Option<usize>,
    note: Option<usize>,
}

/// Follows the comments while a text is read from its start.
#[derive(Debug, Default)]
pub struct Places {
    /// The notes that have a place, and only one.
    known: HashSet<u32>,
    /// Those that began in a paragraph above.
    open: HashSet<u32>,
}

/// How often each note is in the text.
pub fn references(body: &str) -> Result<HashMap<u32, usize>, Unreadable> {
    let mut counts = HashMap::new();
    for it in find_all(body, NOTE)? {
        if let Some(id) = attribute_of(&it.tag, "id").and_then(|id| id.parse().ok()) {
            *counts.entry(id).or_default() += 1;
        }
    }
    Ok(counts)
}

impl Places {
    pub fn new(body: &str) -> Result<Self, Unreadable> {
        let known = references(body)?.into_iter().filter(|(_, count)| *count == 1);
        Ok(Places { known: known.map(|(id, _)| id).collect(), open: HashSet::new() })
    }

    /// The comments that end in a paragraph.
    pub fn read(&mut self, paragraph: &Paragraph, comments: &Comments) -> Vec<Comment> {
        let mut found = Vec::new();
        for (id, signs) in signs_in(paragraph) {
            let is_open = self.open.contains(&id);
            if let Some(note) = signs.note.filter(|_| self.known.contains(&id)) {
                let to = signs.end.unwrap_or(note);
                let from = signs.start.or(is_open.then_some(0)).unwrap_or(to);
                found.extend(comments.at(id, from.min(to), to));
            }
            self.follow(id, signs.start.is_some(), signs.end.is_some());
        }
        found
    }

    fn follow(&mut self, id: u32, starts: bool, ends: bool) {
        if ends {
            self.open.remove(&id);
        } else if starts {
            self.open.insert(id);
        }
    }

    /// A sign can be between two paragraphs too.
    pub fn pass(&mut self, between: &str) -> Result<(), Unreadable> {
        if !between.contains("commentRange") {
            return Ok(());
        }
        let mut pieces = Pieces::new(between);
        while let Some(piece) = pieces.read()? {
            let name = piece.name();
            if !matches!(piece.kind, Kind::Open(_) | Kind::Empty(_))
                || ![START, END].contains(&name)
            {
                continue;
            }
            let ends = name == END;
            let tag = pieces.element(&piece)?.tag;
            if let Some(id) = attribute_of(&tag, "id").and_then(|id| id.parse().ok()) {
                self.follow(id, !ends, ends);
            }
        }
        Ok(())
    }
}

/// Which note a sign is for, and which of the three it is.
fn sign_of(item: &Item) -> Option<(u32, &'static str)> {
    let Item::Hidden { role, run, .. } = item else { return None };
    let (Role::Start(name) | Role::End(name)) = role else { return None };
    let id = name.strip_prefix("commentRange ")?.parse().ok()?;
    Some((
        id,
        match role {
            Role::Start(_) => START,
            _ if run.is_some() => NOTE,
            _ => END,
        },
    ))
}

/// In the order in which they come.
fn signs_in(paragraph: &Paragraph) -> Vec<(u32, Signs)> {
    let mut all: Vec<(u32, Signs)> = Vec::new();
    let mut letters = 0;
    for item in &paragraph.items {
        letters += usize::from(item.letter().is_some());
        let Some((id, name)) = sign_of(item) else { continue };
        let at = all.iter().position(|(it, _)| *it == id).unwrap_or_else(|| {
            all.push((id, Signs::default()));
            all.len() - 1
        });
        let signs = &mut all[at].1;
        *match name {
            START => &mut signs.start,
            END => &mut signs.end,
            _ => &mut signs.note,
        } = Some(letters);
    }
    all
}

impl Paragraph {
    /// Puts the signs of these comments where they belong. Those that are right already stay as they are.
    pub fn put_comments(&mut self, comments: &[Comment], prefix: &str) {
        for comment in comments {
            let signs = signs_in(self);
            let of = |id: u32| signs.iter().find(|(it, _)| *it == id).map(|(_, signs)| *signs);
            let is_right = |signs: Signs| {
                let starts = signs.start.is_none_or(|start| start == comment.from);
                signs.note.is_some() && starts && signs.end.or(signs.note) == Some(comment.to)
            };
            let had: Vec<(u32, Option<Signs>)> =
                comment.notes.iter().map(|note| (note.id, of(note.id))).collect();
            if had.iter().all(|(_, signs)| signs.is_some_and(is_right)) {
                continue;
            }
            self.items.retain(|item| {
                sign_of(item).is_none_or(|(id, _)| had.iter().all(|(it, _)| *it != id))
            });
            self.add_signs(comment, &had, prefix);
        }
    }

    fn add_signs(&mut self, comment: &Comment, had: &[(u32, Option<Signs>)], prefix: &str) {
        let is_range = comment.from < comment.to;
        let range = |name: &str, id: u32| Item::Hidden {
            raw: format!(r#"<{prefix}{name} {prefix}id="{id}"/>"#),
            run: None,
            role: match name {
                START => Role::Start(format!("commentRange {id}")),
                _ => Role::End(format!("commentRange {id}")),
            },
        };
        // The words of a comment can begin in another paragraph, and end behind this one.
        let has = |signs: &Option<Signs>, sign: fn(&Signs) -> Option<usize>| {
            signs.as_ref().filter(|it| it.note.is_some()).map_or(is_range, |it| sign(it).is_some())
        };
        let starts = had.iter().filter(|(_, signs)| has(signs, |it| it.start));
        let starts: Vec<Item> = starts.map(|(id, _)| range(START, *id)).collect();
        let mut ends = Vec::new();
        for (id, signs) in had {
            if has(signs, |it| it.end) {
                ends.push(range(END, *id));
            }
            self.runs.push(Run {
                open: format!("<{prefix}r>"),
                props: Props::new(OF_LETTERS),
                looks: Looks::default(),
            });
            ends.push(Item::Hidden {
                raw: format!(r#"<{prefix}{NOTE} {prefix}id="{id}"/>"#),
                run: Some(self.runs.len() - 1),
                role: Role::End(format!("commentRange {id}")),
            });
        }
        let place = self.behind_letters(comment.to);
        self.items.splice(place..place, ends);
        let place = match self.behind_letters(comment.from + 1) {
            0 => 0,
            behind if is_range => behind - 1,
            _ => place,
        };
        self.items.splice(place..place, starts);
    }

    /// The place right behind so many letters.
    fn behind_letters(&self, count: usize) -> usize {
        let mut letters = self.items.iter().enumerate().filter(|(_, item)| item.letter().is_some());
        match count.checked_sub(1) {
            Some(last) => letters.nth(last).map_or(self.items.len(), |(at, _)| at + 1),
            None => 0,
        }
    }
}

/// The text without the signs of some notes.
pub fn without(body: &str, gone: &BTreeSet<u32>) -> Result<String, Unreadable> {
    if gone.is_empty() {
        return Ok(body.into());
    }
    let is_gone =
        |id: Option<&str>| id.and_then(|id| id.parse().ok()).is_some_and(|id| gone.contains(&id));
    // A run with nothing else in it goes away as a whole.
    let mut text = replace(body, "r", |run| {
        let mut pieces = Pieces::new(run.inner);
        let mut is_all = false;
        while let Some(piece) = pieces.read()? {
            if !matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
                continue;
            }
            let part = pieces.element(&piece)?;
            match piece.name() {
                "rPr" => {}
                NOTE if is_gone(attribute_of(&part.tag, "id")) => is_all = true,
                _ => return Ok::<_, Unreadable>(None),
            }
        }
        Ok(is_all.then(String::new))
    })?;
    for name in [NOTE, START, END] {
        text = replace(&text, name, |it| {
            Ok::<_, Unreadable>(is_gone(attribute_of(&it.tag, "id")).then(String::new))
        })?;
    }
    Ok(text)
}
