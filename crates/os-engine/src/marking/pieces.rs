//! What is different in one line, word by word: the price that is gone, and not the whole paragraph.

use similar::{ChangeTag, TextDiff};

/// Longer lines are compared as a whole.
const LONGEST: usize = 20_000;
/// With more changes than this, the line is another one.
const MOST: usize = 6;
/// Lines that share less than this are not the same one.
const ALIKE: f32 = 0.4;

/// Something in a line that took the place of something else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// From which letter of the new line to before which one. Empty when something is only gone.
    pub part: (usize, usize),
    pub old: String,
}

/// How alike two lines are, from 0 to 1.
pub fn likeness(old: &str, new: &str) -> f32 {
    if old == new {
        return 1.0;
    }
    if old.len() + new.len() > LONGEST {
        return 0.0;
    }
    TextDiff::from_words(old, new).ratio()
}

pub fn are_alike(old: &str, new: &str) -> bool {
    likeness(old, new) >= ALIKE
}

/// The changes in a line. `None` when it is better to say that all of it is another one.
pub fn pieces(old: &str, new: &str) -> Option<Vec<Piece>> {
    if !are_alike(old, new) {
        return None;
    }
    let diff = TextDiff::from_words(old, new);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut at = 0;
    // What is the same since the last change, while it is not enough to be more than chance.
    let mut between: Option<String> = None;
    for change in diff.iter_all_changes() {
        let words = change.value();
        let count = words.chars().count();
        if change.tag() == ChangeTag::Equal {
            at += count;
            between = match between {
                Some(so_far) if is_little(&format!("{so_far}{words}")) => Some(so_far + words),
                _ => None,
            };
            continue;
        }
        let (is_new, end) = (change.tag() == ChangeTag::Insert, at);
        match (pieces.last_mut(), between.take()) {
            (Some(last), Some(same))
                if !is_word(&same) || !has_digit(&last.old) && !has_digit(words) =>
            {
                last.old.push_str(&same);
                last.part.1 = end;
            }
            _ => pieces.push(Piece { part: (at, at), old: String::new() }),
        }
        if let Some(last) = pieces.last_mut() {
            if is_new {
                at += count;
                last.part.1 = at;
            } else {
                last.old.push_str(words);
            }
        }
        between = Some(String::new());
    }
    for piece in &mut pieces {
        leave_same_ends(piece, new);
        trim(piece, new);
    }
    pieces.retain(|piece| !piece.old.is_empty() || piece.part.0 < piece.part.1);
    (pieces.len() <= MOST).then_some(pieces)
}

/// A space, a comma, or one short word such as `can`, which is in another sentence too.
fn is_little(same: &str) -> bool {
    let words =
        same.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty());
    let words: Vec<&str> = words.collect();
    words.len() <= 1 && words.iter().all(|word| word.chars().count() <= 3 && !has_digit(word))
}

fn is_word(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

/// Each amount is a change of its own.
fn has_digit(text: &str) -> bool {
    text.contains(|letter: char| letter.is_ascii_digit())
}

/// `days.` and `days in March.`: only ` in March` is new. Numbers stay whole.
fn leave_same_ends(piece: &mut Piece, new: &str) {
    let is: Vec<char> = new.chars().skip(piece.part.0).take(piece.part.1 - piece.part.0).collect();
    let was: Vec<char> = piece.old.chars().collect();
    if is.is_empty() || was.iter().any(char::is_ascii_digit) {
        return;
    }
    let ends_word =
        |letters: &[char], at: usize| letters.get(at).is_none_or(|it| !it.is_alphanumeric());
    let same = was.iter().zip(&is).take_while(|(a, b)| a == b).count();
    let start = (0..=same).rev().find(|at| ends_word(&was, *at) && ends_word(&is, *at));
    let start = start.unwrap_or(0);
    let left = (was.len() - start).min(is.len() - start);
    let tail = was.iter().rev().zip(is.iter().rev()).take(left);
    let end = tail.take_while(|(a, b)| a == b && !a.is_alphanumeric()).count();
    piece.old = was[start..was.len() - end].iter().collect();
    piece.part = (piece.part.0 + start, piece.part.1 - end);
}

/// How many letters around a place tell where it is.
const AROUND: usize = 12;

/// Where a part of a line is after somebody changed something else in that line. `None` when it was about this part.
pub fn find_again(line: &str, (from, to): (usize, usize), now: &str) -> Option<(usize, usize)> {
    if line == now {
        return Some((from, to));
    }
    let letters: Vec<char> = line.chars().collect();
    let words = |from: usize, to: usize| -> Vec<char> {
        letters.get(from..to.min(letters.len())).unwrap_or_default().to_vec()
    };
    let now: Vec<char> = now.chars().collect();
    let find = |wanted: &[char]| {
        let is_it = |at: &usize| now[*at..].starts_with(wanted);
        let places = (0..now.len()).filter(is_it);
        places.min_by_key(|at| at.abs_diff(from)).filter(|_| !wanted.is_empty())
    };
    if from < to {
        return find(&words(from, to)).map(|at| (at, at + to - from));
    }
    let before = words(from.saturating_sub(AROUND), from);
    let place = find(&before).map(|at| at + before.len());
    place.or_else(|| find(&words(from, from + AROUND))).map(|at| (at, at))
}

/// Spaces at its ends are no part of what somebody sees as new.
fn trim(piece: &mut Piece, new: &str) {
    let letters: Vec<char> =
        new.chars().skip(piece.part.0).take(piece.part.1 - piece.part.0).collect();
    let before = letters.iter().take_while(|it| it.is_whitespace()).count();
    if before == letters.len() {
        piece.part.1 = piece.part.0;
    } else {
        let after = letters.iter().rev().take_while(|it| it.is_whitespace()).count();
        piece.part = (piece.part.0 + before, piece.part.1 - after);
    }
    piece.old = piece.old.trim().into();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(old: &str, new: &str) -> Option<Vec<(String, String)>> {
        let words = |(from, to): (usize, usize)| new.chars().skip(from).take(to - from).collect();
        let pieces = pieces(old, new)?;
        Some(pieces.into_iter().map(|it| (it.old, words(it.part))).collect())
    }

    fn pair(old: &str, new: &str) -> (String, String) {
        (old.into(), new.into())
    }

    #[test]
    fn only_the_words_that_changed_are_a_piece() {
        let old = "Built in at eye level (left of the fridge). We get it from Halter with 22% off.";
        let gone = told(old, "Built in at eye level (left of the fridge).").unwrap();
        assert_eq!(gone, [pair("We get it from Halter with 22% off.", "")]);
        let new =
            told("The meeting is on Monday at nine", "The meeting is on Tuesday morning at nine");
        assert_eq!(new.unwrap(), [pair("Monday", "Tuesday morning")]);
        let two = told("one two three four five", "one TWO three four FIVE").unwrap();
        assert_eq!(two, [pair("two", "TWO"), pair("five", "FIVE")]);
    }

    #[test]
    fn another_line_has_no_pieces() {
        assert_eq!(told("Call the bank", "Buy milk and bread"), None);
    }

    #[test]
    fn a_part_is_found_after_a_change_beside_it() {
        let line = "Three days in March. 1,900 euros. Bye";
        let now = "Four days in March. 1,900 euros. Bye";
        assert_eq!(find_again(line, (21, 26), now), Some((20, 25)));
        assert_eq!(find_again(line, (20, 20), now), Some((19, 19)));
        assert_eq!(find_again(line, (21, 26), "Four days in March. 2,000 euros. Bye"), None);
    }
}
