//! Lua's pattern matching, on plain bytes. It is a port of the matcher in Lua 5.4's `lstrlib.c`
//! and behaves the same in every detail, but it counts its steps: a pattern such as
//! `.-.-.-.-b` can need years, and the original can't be interrupted.
//!
//! A position (`at`) is an index into the text, and `item` is an index into the pattern. Like
//! the original, the matcher sees a zero byte when it looks beyond the end of either.

use super::byte_class::{in_class, in_set};
use crate::lua::meter::{Meter, TooLong};

const MAX_CAPTURES: usize = 32;
/// How deeply the matcher may call itself, so that it can't use up the stack.
const MAX_DEPTH: usize = 200;
/// Looking at this many bytes of a set or a capture in one go counts as one step.
const BYTES_PER_STEP: usize = 8;

#[derive(Debug, PartialEq)]
pub enum PatternError {
    /// What is wrong with the pattern, in the words that Lua uses.
    Invalid(String),
    TooLong(TooLong),
}

impl From<TooLong> for PatternError {
    fn from(too_long: TooLong) -> PatternError {
        PatternError::TooLong(too_long)
    }
}

fn invalid<T>(problem: impl Into<String>) -> Result<T, PatternError> {
    Err(PatternError::Invalid(problem.into()))
}

/// What a pair of brackets in the pattern has found.
#[derive(Debug, PartialEq)]
pub enum Captured<'a> {
    Text(&'a [u8]),
    /// From `()`. It counts from 1.
    Position(usize),
}

#[derive(Clone, Copy)]
struct Capture {
    start: usize,
    length: CaptureLength,
}

#[derive(Clone, Copy)]
enum CaptureLength {
    /// The closing bracket was not reached yet.
    Open,
    Position,
    Bytes(usize),
}

/// The end of a match, or `None` where the pattern doesn't match.
type End = Result<Option<usize>, PatternError>;

pub struct Matcher<'a> {
    text: &'a [u8],
    /// Without the `^` in front, which is the caller's business.
    pattern: &'a [u8],
    meter: &'a Meter,
    captures: Vec<Capture>,
    /// The start and the end of the last match.
    matched: (usize, usize),
    depth: usize,
}

impl<'a> Matcher<'a> {
    pub fn new(text: &'a [u8], pattern: &'a [u8], meter: &'a Meter) -> Matcher<'a> {
        Matcher { text, pattern, meter, captures: Vec::new(), matched: (0, 0), depth: 0 }
    }

    /// The end of the match that starts exactly at `start`.
    pub fn match_at(&mut self, start: usize) -> End {
        self.captures.clear();
        self.depth = 0;
        let end = self.follow(start, 0)?;
        self.matched = (start, end.unwrap_or(start));
        Ok(end)
    }

    pub fn capture_count(&self) -> usize {
        self.captures.len()
    }

    /// A capture of the last match, counting from 0. In a pattern without captures, number 0 is
    /// the whole match.
    pub fn capture(&self, number: usize) -> Result<Captured<'a>, PatternError> {
        match self.captures.get(number) {
            None if number == 0 => Ok(Captured::Text(self.whole_match())),
            None => invalid(format!("invalid capture index %{}", number + 1)),
            Some(capture) => match capture.length {
                CaptureLength::Open => invalid("unfinished capture"),
                CaptureLength::Position => Ok(Captured::Position(capture.start + 1)),
                CaptureLength::Bytes(length) => {
                    Ok(Captured::Text(&self.text[capture.start..capture.start + length]))
                }
            },
        }
    }

    pub fn whole_match(&self) -> &'a [u8] {
        &self.text[self.matched.0..self.matched.1]
    }

    /// Matches the pattern from `item` on. It calls itself wherever the search may have to come
    /// back and try something else.
    fn follow(&mut self, at: usize, item: usize) -> End {
        if self.depth == MAX_DEPTH {
            return invalid("pattern too complex");
        }
        self.depth += 1;
        let end = self.follow_items(at, item)?;
        self.depth -= 1;
        Ok(end)
    }

    fn follow_items(&mut self, mut at: usize, mut item: usize) -> End {
        loop {
            self.meter.spend(1)?;
            let Some(&first) = self.pattern.get(item) else { return Ok(Some(at)) };
            match (first, byte(self.pattern, item + 1)) {
                (b'(', b')') => return self.open_capture(at, item + 2, CaptureLength::Position),
                (b'(', _) => return self.open_capture(at, item + 1, CaptureLength::Open),
                (b')', _) => return self.close_capture(at, item + 1),
                (b'$', _) if item + 1 == self.pattern.len() => {
                    return Ok((at == self.text.len()).then_some(at));
                }
                (b'%', b'b') => {
                    let Some(end) = self.balanced(at, item + 2)? else { return Ok(None) };
                    (at, item) = (end, item + 4);
                }
                (b'%', b'f') => {
                    let set = item + 2;
                    if byte(self.pattern, set) != b'[' {
                        return invalid("missing '[' after '%f' in pattern");
                    }
                    let set_end = self.single_end(set)?;
                    if !self.is_frontier(at, &self.pattern[set..set_end])? {
                        return Ok(None);
                    }
                    item = set_end;
                }
                (b'%', digit @ b'0'..=b'9') => {
                    let Some(end) = self.same_as_capture(at, digit)? else { return Ok(None) };
                    (at, item) = (end, item + 2);
                }
                _ => {
                    let single_end = self.single_end(item)?;
                    let single = &self.pattern[item..single_end];
                    let suffix = byte(self.pattern, single_end);
                    let matches = self.matches_single(at, single)?;
                    match suffix {
                        b'*' | b'?' | b'-' if !matches => item = single_end + 1,
                        _ if !matches => return Ok(None),
                        b'?' => {
                            if let Some(end) = self.follow(at + 1, single_end + 1)? {
                                return Ok(Some(end));
                            }
                            item = single_end + 1;
                        }
                        b'*' => return self.longest(at, single, single_end + 1),
                        b'+' => return self.longest(at + 1, single, single_end + 1),
                        b'-' => return self.shortest(at, single, single_end + 1),
                        _ => (at, item) = (at + 1, single_end),
                    }
                }
            }
        }
    }

    /// The end of the part of the pattern that stands for one byte: `a`, `.`, `%d` or `[a-z]`.
    fn single_end(&self, item: usize) -> Result<usize, PatternError> {
        let pattern = self.pattern;
        match pattern[item] {
            b'%' if item + 1 == pattern.len() => invalid("malformed pattern (ends with '%')"),
            b'%' => Ok(item + 2),
            b'[' => {
                let mut next = item + 1;
                if byte(pattern, next) == b'^' {
                    next += 1;
                }
                // The first byte always belongs to the set, so `[]]` contains a bracket.
                loop {
                    match pattern.get(next) {
                        None => return invalid("malformed pattern (missing ']')"),
                        Some(b'%') if next + 1 < pattern.len() => next += 2,
                        Some(_) => next += 1,
                    }
                    if byte(pattern, next) == b']' {
                        return Ok(next + 1);
                    }
                }
            }
            _ => Ok(item + 1),
        }
    }

    fn matches_single(&self, at: usize, single: &[u8]) -> Result<bool, PatternError> {
        self.meter.spend(1 + single.len() / BYTES_PER_STEP)?;
        Ok(self.text.get(at).is_some_and(|&found| match single[0] {
            b'.' => true,
            b'%' => in_class(found, single[1]),
            b'[' => in_set(found, single),
            literal => literal == found,
        }))
    }

    /// `*` and `+`: takes as many bytes as possible, then gives them back one by one until the
    /// rest of the pattern matches.
    fn longest(&mut self, start: usize, single: &[u8], rest: usize) -> End {
        let mut at = start;
        while self.matches_single(at, single)? {
            at += 1;
        }
        loop {
            if let Some(end) = self.follow(at, rest)? {
                return Ok(Some(end));
            }
            if at == start {
                return Ok(None);
            }
            at -= 1;
        }
    }

    /// `-`: takes one more byte only when the rest of the pattern doesn't match yet.
    fn shortest(&mut self, mut at: usize, single: &[u8], rest: usize) -> End {
        loop {
            if let Some(end) = self.follow(at, rest)? {
                return Ok(Some(end));
            }
            if !self.matches_single(at, single)? {
                return Ok(None);
            }
            at += 1;
        }
    }

    fn open_capture(&mut self, at: usize, rest: usize, length: CaptureLength) -> End {
        if self.captures.len() == MAX_CAPTURES {
            return invalid("too many captures");
        }
        self.captures.push(Capture { start: at, length });
        let end = self.follow(at, rest)?;
        if end.is_none() {
            self.captures.pop();
        }
        Ok(end)
    }

    fn close_capture(&mut self, at: usize, rest: usize) -> End {
        let is_open = |capture: &Capture| matches!(capture.length, CaptureLength::Open);
        let Some(number) = self.captures.iter().rposition(is_open) else {
            return invalid("invalid pattern capture");
        };
        self.captures[number].length = CaptureLength::Bytes(at - self.captures[number].start);
        let end = self.follow(at, rest)?;
        if end.is_none() {
            self.captures[number].length = CaptureLength::Open;
        }
        Ok(end)
    }

    /// `%b()`: from an opening byte to the closing byte that belongs to it.
    fn balanced(&self, at: usize, brackets: usize) -> End {
        let Some(&[open, close]) = self.pattern.get(brackets..brackets + 2) else {
            return invalid("malformed pattern (missing arguments to '%b')");
        };
        if self.text.get(at) != Some(&open) {
            return Ok(None);
        }
        let mut depth = 1;
        for (next, &found) in self.text.iter().enumerate().skip(at + 1) {
            self.meter.spend(1)?;
            if found == close {
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(next + 1));
                }
            } else if found == open {
                depth += 1;
            }
        }
        Ok(None)
    }

    /// `%f[set]`: whether the set begins here, which means that the byte before is not in it.
    fn is_frontier(&self, at: usize, set: &[u8]) -> Result<bool, PatternError> {
        self.meter.spend(1 + set.len() / BYTES_PER_STEP)?;
        let before = if at == 0 { 0 } else { self.text[at - 1] };
        Ok(!in_set(before, set) && in_set(byte(self.text, at), set))
    }

    /// `%1`: the same text as an earlier capture.
    fn same_as_capture(&self, at: usize, digit: u8) -> End {
        let capture =
            (digit as usize).checked_sub(b'1' as usize).and_then(|n| self.captures.get(n));
        let earlier = match capture {
            Some(&Capture { start, length: CaptureLength::Bytes(length) }) => {
                &self.text[start..start + length]
            }
            // The original compares the length with -2 as an unsigned number: it never matches.
            Some(Capture { length: CaptureLength::Position, .. }) => return Ok(None),
            _ => return invalid(format!("invalid capture index %{}", digit as char)),
        };
        self.meter.spend(earlier.len() / BYTES_PER_STEP)?;
        Ok(self.text[at..].starts_with(earlier).then_some(at + earlier.len()))
    }
}

fn byte(bytes: &[u8], index: usize) -> u8 {
    bytes.get(index).copied().unwrap_or(0)
}
