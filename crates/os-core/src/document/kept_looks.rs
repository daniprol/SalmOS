//! The looks of a line after somebody wrote it anew without them, as an agent does, who only knows its words. A word that is still there
//! keeps its look, and one that takes the place of another gets the look of that one.

use super::Mark;
use super::typing::moved;

/// When there are more pairs of words than this, two lines are compared by their beginnings and ends only.
const MOST_PAIRS: usize = 1_000_000;

/// A word, or a letter between words, and where it is in its line.
struct Word<'t> {
    text: &'t str,
    from: usize,
    to: usize,
}

pub(super) fn kept_looks(marks: &[Mark], old: &str, new: &str) -> Vec<Mark> {
    if marks.is_empty() {
        return Vec::new();
    }
    let (before, now) = (words(old), words(new));
    let Some(same) = same_words(&before, &now) else { return moved(marks, old, new) };
    let mut looks: Vec<Mark> = Vec::new();
    for mark in marks {
        let has_look = |at: usize| mark.from <= before[at].from && before[at].to <= mark.to;
        let mut add = |from: usize, to: usize| {
            let last = looks.iter_mut().find(|it| it.look == mark.look && it.to == from);
            match last {
                _ if from >= to => {}
                Some(last) => last.to = to,
                None => looks.push(Mark { from, to, ..*mark }),
            }
        };
        // Where the last word that is in both lines ends, in each of them.
        let (mut old_end, mut new_end) = (0, 0);
        for (at, there) in same.iter().copied().chain([(before.len(), now.len())]) {
            for (nth, word) in now[new_end..there].iter().enumerate() {
                let has_look = match old_end + nth {
                    // Nothing was here, so it belongs to what is around it.
                    _ if old_end == at => {
                        at > 0 && at < before.len() && has_look(at - 1) && has_look(at)
                    }
                    replaced => has_look(replaced.min(at - 1)),
                };
                if has_look {
                    add(word.from, word.to);
                }
            }
            if let (Some(was), Some(word)) = (before.get(at), now.get(there)) {
                // Only a part of a word can be bold.
                let (from, to) =
                    (mark.from.clamp(was.from, was.to), mark.to.clamp(was.from, was.to));
                add(word.from + from - was.from, word.from + to - was.from);
            }
            (old_end, new_end) = (at + 1, there + 1);
        }
    }
    looks
}

fn words(line: &str) -> Vec<Word<'_>> {
    let mut words: Vec<Word> = Vec::new();
    let mut is_open = false;
    for (letter, (start, sign)) in line.char_indices().enumerate() {
        let end = start + sign.len_utf8();
        match words.last_mut().filter(|_| is_open && sign.is_alphanumeric()) {
            Some(word) => {
                word.text = &line[start - word.text.len()..end];
                word.to = letter + 1;
            }
            None => words.push(Word { text: &line[start..end], from: letter, to: letter + 1 }),
        }
        is_open = sign.is_alphanumeric();
    }
    words
}

/// The places of the words that are in both lines in the same order: those at both ends, and between them as many as
/// possible. `None` when that is too much work.
fn same_words(old: &[Word], new: &[Word]) -> Option<Vec<(usize, usize)>> {
    let is_same = |(old, new): &(&Word, &Word)| old.text == new.text;
    let start = old.iter().zip(new).take_while(is_same).count();
    let ends = old[start..].iter().rev().zip(new[start..].iter().rev());
    let end = ends.take_while(is_same).count();
    let (old_end, new_end) = (old.len() - end, new.len() - end);
    let (between_old, between_new) = (&old[start..old_end], &new[start..new_end]);
    if between_old.len() * between_new.len() > MOST_PAIRS {
        return None;
    }
    let between = most_in_both(between_old, between_new).into_iter();
    let same = (0..start).map(|at| (at, at));
    let same = same.chain(between.map(|(at, there)| (start + at, start + there)));
    Some(same.chain((0..end).map(|at| (old_end + at, new_end + at))).collect())
}

fn most_in_both(old: &[Word], new: &[Word]) -> Vec<(usize, usize)> {
    let width = new.len() + 1;
    // How many there are from here to the ends.
    let mut counts = vec![0_u32; (old.len() + 1) * width];
    for at in (0..old.len()).rev() {
        for there in (0..new.len()).rev() {
            counts[at * width + there] = match old[at].text == new[there].text {
                true => counts[(at + 1) * width + there + 1] + 1,
                false => counts[(at + 1) * width + there].max(counts[at * width + there + 1]),
            };
        }
    }
    let (mut at, mut there) = (0, 0);
    let mut same = Vec::new();
    while at < old.len() && there < new.len() {
        if old[at].text == new[there].text {
            same.push((at, there));
            (at, there) = (at + 1, there + 1);
        } else if counts[(at + 1) * width + there] >= counts[at * width + there + 1] {
            at += 1;
        } else {
            there += 1;
        }
    }
    same
}

#[cfg(test)]
mod tests {
    use super::super::MarkLook;
    use super::*;

    /// The bold part is between stars.
    fn after(old: &str, new: &str) -> String {
        let parts: Vec<&str> = old.split('*').collect();
        let (from, to) = (parts[0].chars().count(), parts[..2].concat().chars().count());
        let mark = Mark { from, to, look: MarkLook::Bold };
        let mut letters: Vec<String> = new.chars().map(String::from).collect();
        letters.push(String::new());
        for mark in kept_looks(&[mark], &parts.concat(), new) {
            letters[mark.from].insert(0, '*');
            letters[mark.to].insert(0, '*');
        }
        letters.concat()
    }

    #[test]
    fn words_keep_their_looks_when_others_change() {
        let old = "We had *61,300 visitors* in April and May. June comes later.";
        let new = "We had 95,500 visitors in April, May and June.";
        assert_eq!(after(old, new), "We had *95,500 visitors* in April, May and June.");
        assert_eq!(
            after("for *[NAME]* (tenant)", "for Ana López (tenant)"),
            "for *Ana López* (tenant)"
        );
        assert_eq!(after("un*bold*ed", "very unbolded"), "very un*bold*ed");
        assert_eq!(after("a *b* c", "a very b c"), "a very *b* c");
        assert_eq!(after("*a c* d", "a b c d"), "*a b c* d");
        assert_eq!(after("a *b*", "a"), "a");
    }
}
