//! Whether a new file says what it should: the last thing that happens before anybody gets it.

use os_core::Line;
use os_core::document::Comment;
use os_core::document::objects::Object;
use os_office::Unreadable;
use os_office::xml::find_all;

use crate::changing::{can_be_written, looks_of};
use crate::props::attribute_of;
use crate::word::Word;
use crate::{Refused, rows};

/// Whether a line says the same as the one in the file.
pub fn is_same(old: &Line, new: &Line) -> bool {
    old.kind == new.kind
        && old.align == new.align
        && (new.list.is_usual() || (old.list.id, old.list.level) == (new.list.id, new.list.level))
        && has_same_letters(old, new)
}

/// The same without what the paragraph is. Pictures have no looks that somebody could change.
pub fn has_same_letters(old: &Line, new: &Line) -> bool {
    let written = |line: &Line| {
        let is_written =
            |(letter, _): &(char, _)| can_be_written(*letter) || rows::is_sign(*letter);
        looks_of(line).into_iter().filter(is_written).collect::<Vec<_>>()
    };
    let has_same_comments = old.comments == new.comments;
    let (old, new) = (written(old), written(new));
    let is_same = |((old, old_looks), (new, new_looks)): (&(char, _), &(char, _))| {
        old == new && (old_looks == new_looks || Object::of(*old).is_some() || rows::is_sign(*old))
    };
    has_same_comments && old.len() == new.len() && old.iter().zip(&new).all(is_same)
}

/// Whether every field that begins in a text also ends there.
pub fn has_whole_fields(xml: &str) -> Result<bool, Unreadable> {
    let mut open = 0;
    for sign in find_all(xml, "fldChar")? {
        match attribute_of(&sign.tag, "fldCharType") {
            Some("begin") => open += 1,
            Some("end") if open == 0 => return Ok(false),
            Some("end") => open -= 1,
            _ => {}
        }
    }
    Ok(open == 0)
}

/// Reads the new file and compares it with what should be in it.
pub fn check(bytes: &[u8], wanted: &[Line]) -> Result<(), Refused> {
    let written = Word::open(bytes)?.lines()?;
    if written.len() != wanted.len() {
        let counts = format!("{} lines instead of {}", written.len(), wanted.len());
        return Err(Refused::Lost(counts));
    }
    for (index, (written, wanted)) in written.iter().zip(wanted).enumerate() {
        // Pictures have other letters when one of them is gone.
        let named = |line: &Line| {
            let name = |letter: char| match Object::of(letter) {
                Some(object) => object.letter(0).unwrap_or(letter),
                None => letter,
            };
            // The words of a comment can begin in a line above, and then all in this one belongs to it.
            let mut comments: Vec<Comment> =
                line.comments.iter().map(|it| Comment { from: 0, ..it.clone() }).collect();
            comments.sort_by_key(Comment::id);
            Line { text: line.text.chars().map(name).collect(), comments, ..line.clone() }
        };
        if !is_same(&named(written), &named(wanted)) {
            return Err(Refused::Lost(format!(
                "the line {index} is {written:?} instead of {wanted:?}"
            )));
        }
    }
    Ok(())
}
