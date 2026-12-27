//! Which letters others take the place of.

use std::ops::Range;

use similar::{Algorithm, DiffOp, capture_diff_slices};

/// Which letters others take the place of. Whole words are compared, so that a new word doesn't look like three old
/// ones.
pub fn changes(old: &[char], new: &[char]) -> Vec<(Range<usize>, Range<usize>)> {
    let trimmed = |gone: Range<usize>, come: Range<usize>| {
        let same =
            old[gone.clone()].iter().zip(&new[come.clone()]).take_while(|(a, b)| a == b).count();
        let (gone, come) = (gone.start + same..gone.end, come.start + same..come.end);
        let same = old[gone.clone()].iter().rev().zip(new[come.clone()].iter().rev());
        let same = same.take_while(|(a, b)| a == b).count();
        (gone.start..gone.end - same, come.start..come.end - same)
    };
    let (gone, come) = trimmed(0..old.len(), 0..new.len());
    if gone.is_empty() || come.is_empty() {
        return if gone.is_empty() && come.is_empty() { Vec::new() } else { vec![(gone, come)] };
    }
    let (old_words, new_words) = (words(old), words(new));
    let texts = |all: &[char], words: &[Range<usize>]| -> Vec<Vec<char>> {
        words.iter().map(|word| all[word.clone()].to_vec()).collect()
    };
    let ops =
        capture_diff_slices(Algorithm::Myers, &texts(old, &old_words), &texts(new, &new_words));
    let letters = |words: &[Range<usize>], range: Range<usize>, end: usize| {
        let at = |index: usize| words.get(index).map_or(end, |word| word.start);
        at(range.start)..at(range.end)
    };
    let changed = ops.iter().filter(|op| !matches!(op, DiffOp::Equal { .. })).map(|op| {
        let (_, gone, come) = op.as_tag_tuple();
        trimmed(letters(&old_words, gone, old.len()), letters(&new_words, come, new.len()))
    });
    let mut all: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    for (gone, come) in changed {
        // Two changes without a letter between them are one.
        match all.last_mut() {
            Some((before, with)) if before.end == gone.start => {
                (before.end, with.end) = (gone.end, come.end);
            }
            _ => all.push((gone, come)),
        }
    }
    all
}

/// Words, and each other letter alone.
fn words(text: &[char]) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    for (at, letter) in text.iter().enumerate() {
        let goes_on = at > 0 && letter.is_alphanumeric() && text[at - 1].is_alphanumeric();
        match words.last_mut().filter(|_| goes_on) {
            Some(word) => word.end = at + 1,
            None => words.push(at..at + 1),
        }
    }
    words
}
