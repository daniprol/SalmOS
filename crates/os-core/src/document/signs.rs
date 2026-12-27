//! Writes the signs of Markdown around words, such as `**` for bold.
//!
//! It reads which letters have which style, changes that, and writes all signs of the line again. So a style can begin
//! in the middle of another one, or end there, and every sign still has its partner.

use super::MarkLook;
use super::markdown::{read_line, start_of};

/// What a letter can be, in the order in which signs are written. Code is inside of all others, because no sign
/// counts in it.
const LOOKS: [MarkLook; 4] = [MarkLook::Bold, MarkLook::Italic, MarkLook::Struck, MarkLook::Code];

/// One for each of [`LOOKS`].
type Looks = [bool; 4];

struct Letter {
    letter: char,
    looks: Looks,
    /// It is a sign for one of [`LOOKS`], and is written anew.
    is_style: bool,
    /// Any other sign, such as the address of a link.
    is_sign: bool,
}

fn sign_of(look: MarkLook) -> &'static str {
    match look {
        MarkLook::Bold => "**",
        MarkLook::Struck => "~~",
        MarkLook::Code => "`",
        _ => "*",
    }
}

fn read(text: &str) -> Vec<Letter> {
    let (_, marks) = read_line(text);
    let styles: Vec<_> = marks.iter().filter(|mark| LOOKS.contains(&mark.look)).collect();
    let mut letters: Vec<Letter> = text
        .chars()
        .map(|letter| Letter { letter, looks: [false; 4], is_style: false, is_sign: false })
        .collect();
    for mark in &styles {
        for letter in &mut letters[mark.from..mark.to] {
            letter.looks[place_of(mark.look)] = true;
        }
    }
    for sign in marks.iter().filter(|mark| mark.look == MarkLook::Sign) {
        // The start of a line and the address of a link touch words with a style too.
        let is_style = letters[sign.from..sign.to].iter().all(|it| "*_~`".contains(it.letter))
            && styles.iter().any(|it| it.from == sign.to || it.to == sign.from);
        for letter in &mut letters[sign.from..sign.to] {
            (letter.is_style, letter.is_sign) = (is_style, !is_style);
        }
    }
    letters
}

fn place_of(look: MarkLook) -> usize {
    LOOKS.iter().position(|it| *it == look).unwrap_or(0)
}

/// Whether all words between two letters have a style, or without any, whether those would that somebody writes there.
pub fn has(text: &str, from: usize, to: usize, look: MarkLook) -> bool {
    let (letters, look) = (read(text), place_of(look));
    let from = if from < to { from.max(start_in_letters(text)).min(to) } else { from };
    if from >= to {
        // Behind the last bold letter and before the sign, the next one is bold too.
        let before = from.checked_sub(1).and_then(|at| letters.get(at));
        return before.is_some_and(|it| it.looks[look])
            || letters.get(from).is_some_and(|it| it.looks[look])
            || is_between_signs(text, from, LOOKS[look]);
    }
    let mut words = letters[from..to].iter().filter(|it| is_word_part(it)).peekable();
    words.peek().is_some() && words.all(|it| it.looks[look])
}

fn is_word_part(letter: &Letter) -> bool {
    !letter.is_style && !letter.is_sign && !letter.letter.is_whitespace()
}

/// The word around a place, but not when the place is at one of its ends.
pub fn in_word(text: &str, at: usize) -> Option<(usize, usize)> {
    let letters: Vec<char> = text.chars().collect();
    let is_word = |at: usize| letters.get(at).is_some_and(|it| it.is_alphanumeric());
    if at == 0 || !is_word(at - 1) || !is_word(at) {
        return None;
    }
    let from = (0..at).rev().find(|at| !is_word(*at)).map_or(0, |at| at + 1);
    let to = (at..letters.len()).find(|at| !is_word(*at)).unwrap_or(letters.len());
    Some((from, to))
}

/// The text with a style on or off between two letters, and where each letter is then.
pub fn styled(
    text: &str,
    (from, to): (usize, usize),
    look: MarkLook,
    on: bool,
) -> (String, impl Fn(usize) -> usize) {
    let mut letters = read(text);
    let from = from.max(start_in_letters(text)).min(to);
    let at = place_of(look);
    let (mut start, mut end) = (from, to);
    if on {
        // One pair of signs is enough for this and the words beside it.
        let has = |letter: Option<&Letter>| letter.is_some_and(|it| it.looks[at]);
        let is_gap =
            |letter: &Letter| letter.is_style || letter.letter.is_whitespace() && !letter.looks[at];
        let before = letters[..from].iter().rposition(|it| !is_gap(it));
        if let Some(before) = before.filter(|before| has(letters.get(*before))) {
            start = before;
        }
        let after = letters[to..].iter().position(|it| !is_gap(it));
        if let Some(after) = after.filter(|after| has(letters.get(to + after))) {
            end = to + after;
        }
    }
    for letter in &mut letters[start..end] {
        letter.looks[at] = on;
    }
    tidy(&mut letters);
    let wanted: Vec<Looks> = words_of(&letters);
    // Two signs with stars beside each other can mean something else. Then `_` is clearer.
    let ways = ["*", "_"].map(|italic| write(&letters, italic));
    let is_right = |(text, _): &&(String, Vec<usize>)| words_of(&read(text)) == wanted;
    let best = ways.iter().find(is_right).unwrap_or(&ways[0]).clone();
    let (text, places) = best;
    let end = text.chars().count();
    (text, move |letter: usize| places.get(letter).copied().unwrap_or(end))
}

/// Where the words of a line begin, after signs such as those of a list.
fn start_in_letters(text: &str) -> usize {
    text[..start_of(text).1].chars().count()
}

fn words_of(letters: &[Letter]) -> Vec<Looks> {
    letters.iter().filter(|it| is_word_part(it)).map(|it| it.looks).collect()
}

/// Makes the styles so that signs can say them: a sign never touches a space on its inner side, and a link has the
/// signs of others all inside or all outside of it.
fn tidy(letters: &mut [Letter]) {
    let mut link: Option<usize> = None;
    for at in 0..letters.len() {
        if !letters[at].is_sign {
            continue;
        }
        match letters[at].letter {
            '[' if link.is_none() => link = Some(at),
            ']' if link.is_some() => {
                let start = link.take().unwrap_or(at);
                let names = &letters[start + 1..at];
                let mut all = [true; 4];
                for name in names.iter().filter(|it| is_word_part(it)) {
                    all = std::array::from_fn(|look| all[look] && name.looks[look]);
                }
                let end = (at..letters.len()).find(|at| !letters[*at].is_sign);
                for index in [start].into_iter().chain(at..end.unwrap_or(letters.len())) {
                    letters[index].looks = all;
                }
            }
            // It belongs to the sign after it.
            '\\' => letters[at].looks = letters.get(at + 1).map_or([false; 4], |next| next.looks),
            _ => {}
        }
    }
    for look in 0..LOOKS.len() {
        let order: Vec<usize> = (0..letters.len()).filter(|at| !letters[*at].is_style).collect();
        for order in [order.clone(), order.into_iter().rev().collect()] {
            let mut is_inside = false;
            for at in order {
                let letter = &mut letters[at];
                if !is_inside && letter.letter.is_whitespace() {
                    letter.looks[look] = false;
                }
                is_inside = letter.looks[look];
            }
        }
    }
}

/// The text with all its signs, and where each of the old letters is in it.
fn write(letters: &[Letter], italic: &str) -> (String, Vec<usize>) {
    let sign = |look: usize| if look == 1 { italic } else { sign_of(LOOKS[look]) };
    let is_code = |look: &usize| LOOKS[*look] == MarkLook::Code;
    let mut line = Written::default();
    let mut open: Vec<usize> = Vec::new();
    for (at, letter) in letters.iter().enumerate() {
        if letter.is_style {
            line.places.push(line.letters.len());
            continue;
        }
        let mut first = open.iter().position(|look| !letter.looks[*look]).unwrap_or(open.len());
        let is_new = |look: &usize| letter.looks[*look] && !open.contains(look);
        // No other sign counts in code, so it is closed and opened again.
        if (0..LOOKS.len()).any(|look| is_new(&look)) && open.last().is_some_and(is_code) {
            first = first.min(open.len() - 1);
        }
        open.drain(first..).rev().for_each(|look| line.close(sign(look)));
        // A sign that begins something never stands before a space.
        if !letter.letter.is_whitespace() {
            let ends = |look: &usize| {
                let rest = letters[at..].iter().filter(|it| !it.is_style);
                rest.take_while(|it| it.looks[*look]).count()
            };
            let new = (0..LOOKS.len()).filter(|look| letter.looks[*look] && !open.contains(look));
            let mut new: Vec<usize> = new.collect();
            // What ends last begins first, and code is always inside.
            new.sort_by_key(|look| (is_code(look), std::cmp::Reverse(ends(look))));
            new.iter().for_each(|look| line.letters.extend(sign(*look).chars()));
            open.extend(new);
        }
        line.places.push(line.letters.len());
        line.letters.push(letter.letter);
    }
    open.into_iter().rev().for_each(|look| line.close(sign(look)));
    (line.letters.into_iter().collect(), line.places)
}

#[derive(Default)]
struct Written {
    letters: Vec<char>,
    places: Vec<usize>,
}

impl Written {
    /// Writes a sign that ends something, before the spaces at the end.
    fn close(&mut self, sign: &str) {
        let spaces = self.letters.iter().rev().take_while(|it| it.is_whitespace()).count();
        let at = self.letters.len() - spaces;
        self.letters.splice(at..at, sign.chars());
        for place in self.places.iter_mut().rev().take_while(|place| **place >= at) {
            *place += sign.chars().count();
        }
    }
}

/// Such as in `**|**`, where nobody has written anything yet.
fn is_between_signs(text: &str, at: usize, look: MarkLook) -> bool {
    let letters: Vec<char> = text.chars().collect();
    let sign: Vec<char> = sign_of(look).chars().collect();
    let count = |letters: &mut dyn Iterator<Item = &char>| {
        letters.take_while(|letter| **letter == sign[0]).count()
    };
    let (before, after) = letters.split_at(at.min(letters.len()));
    let (before, after) = (count(&mut before.iter().rev()), count(&mut after.iter()));
    // `***|***` is both, and `**|**` only bold.
    let is_there = |count: usize| match look {
        MarkLook::Bold => count == 2 || count == 3,
        MarkLook::Italic => count == 1 || count == 3,
        _ => count == sign.len(),
    };
    before == after && is_there(before)
}

/// Without a selection a style is for the words that come next, or no longer for them: the new text and the place of the
/// caret.
pub fn at_caret(text: &str, at: usize, look: MarkLook) -> (String, usize) {
    let letters: Vec<char> = text.chars().collect();
    let at = at.min(letters.len());
    let sign: Vec<char> = sign_of(look).chars().collect();
    let width = sign.len();
    let (before, after) = letters.split_at(at);
    if is_between_signs(text, at, look) {
        let text = before[..at - width].iter().chain(&after[width..]).collect();
        return (text, at - width);
    }
    if at > 0 && after.starts_with(&sign) && has(text, at, at, look) {
        // They have written the words, and go on without the style.
        return (text.into(), at + width);
    }
    let text = before.iter().chain(&sign).chain(&sign).chain(after).collect();
    (text, at + width)
}
