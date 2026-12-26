//! Finds where the older letters start that an answer has below its own text, in all languages of SalmOS.
//! Some programs mark them, but others only write a line such as `On Monday Ana wrote:`.

use os_core::mail::{LetterPart, LetterWords};

use super::clean::clean;
use super::flow::text_of;
use super::quote_words::{FORWARDED, has_date, has_header, has_start, is_original_mark, is_title};

/// Puts everything of older letters into [`LetterPart::Quote`]s, with the line that says whose they are.
/// In a letter that passes another one on, that one is no older letter but the reason for it.
pub fn arrange(parts: Vec<LetterPart>, is_forward: bool) -> Vec<LetterPart> {
    let mut parts = arrange_all(parts, is_forward, 0);
    let is_own = |it: &LetterPart| !matches!(it, LetterPart::Quote { .. } | LetterPart::Line);
    if !parts.iter().any(is_own) {
        // A page can have a quote around everything only for its looks.
        parts = parts.into_iter().flat_map(open_unnamed).collect();
    }
    parts
}

fn arrange_all(parts: Vec<LetterPart>, is_forward: bool, depth: usize) -> Vec<LetterPart> {
    let mut done: Vec<LetterPart> = Vec::new();
    let mut waiting = parts.into_iter().peekable();
    let mut may_open = is_forward;
    while let Some(part) = waiting.next() {
        if let LetterPart::Quote { parts } = part {
            let (before, title) = take_title(&mut done);
            done = before;
            let passes_on = is_marked_forward(title.as_ref())
                || is_marked_forward(parts.first())
                || is_marked_forward(done.last());
            let inner = match parts.as_slice() {
                // Programs put a mark around the title and another one around the letter.
                [LetterPart::Quote { .. }] => open(parts),
                _ => parts,
            };
            let opens = passes_on || std::mem::take(&mut may_open) && depth == 0;
            let mut inner = arrange_all(inner, opens, depth + 1);
            if let Some(title) = title {
                inner.insert(0, title);
            }
            if opens {
                done.extend(inner);
            } else {
                done.push(LetterPart::Quote { parts: open_titled(inner) });
            }
            continue;
        }
        let (own, older) = split_at_older(part, waiting.peek());
        done.extend(own);
        let Some(title) = older else { continue };
        if matches!(waiting.peek(), Some(LetterPart::Quote { .. })) {
            done.push(title);
            continue;
        }
        let passes_on = is_forward && std::mem::take(&mut may_open)
            || is_marked_forward(done.last())
            || is_marked_forward(Some(&title));
        while done.last() == Some(&LetterPart::Line) {
            done.pop();
        }
        if passes_on || depth > 20 {
            done.push(title);
            continue;
        }
        let mut inner = vec![title];
        inner.extend(arrange_all(waiting.collect(), false, depth + 1));
        done.push(LetterPart::Quote { parts: inner });
        break;
    }
    done
}

/// Takes the line `On Monday Ana wrote:` off the end of what came before a quote.
fn take_title(done: &mut Vec<LetterPart>) -> (Vec<LetterPart>, Option<LetterPart>) {
    let mut before = std::mem::take(done);
    while before.last() == Some(&LetterPart::Line) {
        before.pop();
    }
    let Some(LetterPart::Paragraph { words }) = before.last_mut() else { return (before, None) };
    let text = text_of(words);
    // The line can be broken in two or three.
    let starts = text.rmatch_indices('\n').map(|(at, _)| at + 1).chain([0]).take(3);
    let titles: Vec<usize> = starts.filter(|it| is_title(&text[*it..])).collect();
    let is_whole = |it: &&usize| has_start(&text[**it..].to_lowercase());
    let Some(start) = titles.iter().find(is_whole).or(titles.first()).copied() else {
        return (before, None);
    };
    let title = LetterPart::Paragraph { words: words_from(words, start) };
    if words.is_empty() {
        before.pop();
    }
    (before, Some(title))
}

/// Cuts words at a byte of their text, and returns those after it.
fn words_from(words: &mut Vec<LetterWords>, start: usize) -> Vec<LetterWords> {
    let mut after = Vec::new();
    let mut place = 0;
    for piece in std::mem::take(words) {
        let cut = start.saturating_sub(place).min(piece.text.len());
        place += piece.text.len();
        let (left, right) = piece.text.split_at(piece.text.floor_char_boundary(cut));
        if !left.is_empty() {
            words.push(LetterWords { text: left.into(), ..piece.clone() });
        }
        if !right.is_empty() {
            after.push(LetterWords { text: right.into(), ..piece.clone() });
        }
    }
    if let Some(last) = words.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    words.retain(|it| !it.text.is_empty());
    after
}

/// Finds the start of an older letter that nothing marks. Returns what comes before it, and its first
/// lines.
fn split_at_older(
    part: LetterPart,
    next: Option<&LetterPart>,
) -> (Option<LetterPart>, Option<LetterPart>) {
    let LetterPart::Paragraph { mut words } = part else { return (Some(part), None) };
    let text = text_of(&words);
    let starts = [0].into_iter().chain(text.match_indices('\n').map(|(at, _)| at + 1));
    let is_start = |at: &usize| {
        let rest = &text[*at..];
        has_header(rest) || is_original_mark(rest) && (rest.contains('\n') || next.is_some())
    };
    let title = |at: &usize| {
        let rest = &text[*at..];
        let line = rest.lines().next().unwrap_or_default();
        let is_sure = |it: &str| is_title(it) && (it.contains('@') || has_date(it));
        is_sure(line) && line.len() < rest.len() || next.is_some() && is_sure(rest)
    };
    let start = starts.clone().take(200).find(is_start).or_else(|| starts.take(200).find(title));
    let Some(start) = start else { return (Some(LetterPart::Paragraph { words }), None) };
    let older = LetterPart::Paragraph { words: words_from(&mut words, start) };
    ((!words.is_empty()).then_some(LetterPart::Paragraph { words }), Some(older))
}

fn is_marked_forward(part: Option<&LetterPart>) -> bool {
    let Some(LetterPart::Paragraph { words }) = part else { return false };
    let text = clean(&text_of(words)).to_lowercase();
    text.lines().any(|line| line.len() < 120 && FORWARDED.iter().any(|it| line.contains(it)))
}

fn open(parts: Vec<LetterPart>) -> Vec<LetterPart> {
    let inside = |part| match part {
        LetterPart::Quote { parts } => parts,
        other => vec![other],
    };
    parts.into_iter().flat_map(inside).collect()
}

/// `[title, quote]` is one older letter, not an older one in it. So is a quote alone.
fn open_titled(mut parts: Vec<LetterPart>) -> Vec<LetterPart> {
    if matches!(parts.as_slice(), [LetterPart::Quote { .. }]) {
        return open(parts);
    }
    if parts.len() == 2
        && matches!(&parts[0], LetterPart::Paragraph { words } if is_title(&text_of(words)))
        && let Some(LetterPart::Quote { parts: inner }) =
            parts.pop_if(|it| matches!(it, LetterPart::Quote { .. }))
    {
        parts.extend(inner);
    }
    parts
}

fn open_unnamed(part: LetterPart) -> Vec<LetterPart> {
    let is_named = |parts: &[LetterPart]| {
        let Some(LetterPart::Paragraph { words }) = parts.first() else { return false };
        let text = text_of(words);
        is_title(&text) || has_header(&text) || is_original_mark(&text)
    };
    match part {
        LetterPart::Quote { parts } if !is_named(&parts) => parts,
        other => vec![other],
    }
}
