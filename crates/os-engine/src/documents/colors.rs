//! The colors of code. It reads the text once from left to right, with a table of what is special in each
//! language, see [`super::languages`].
//!
//! It doesn't understand the code like a compiler does, and it doesn't have to: comments, texts, numbers,
//! keywords, types and functions are what the eye looks for. In exchange it is fast enough for every key,
//! works for a part of a file, has no code from elsewhere that would read the files of strangers, and a
//! language is a few lines in a table.

use std::ops::Range;

use os_core::document::markdown::read_line;
use os_core::{Line, LineKind, Mark, MarkLook};

use super::languages::{Block, FENCE, Language, Shape};

/// Longer lines are data in one piece, which nobody reads.
const LONGEST_LINE: usize = 5000;

pub struct Colors {
    language: Option<&'static Language>,
    /// For each line until now, the block that is open where it begins.
    starts: Vec<Open>,
}

type Open = Option<&'static Block>;

impl Colors {
    pub fn for_file(path: &str) -> Self {
        Colors { language: Language::of_file(path), starts: vec![None] }
    }

    /// The lines from this one on are different now.
    pub fn forget_from(&mut self, line: usize) {
        self.starts.truncate(line + 1);
    }

    pub fn of_lines(&mut self, lines: &[Line], range: Range<usize>) -> Vec<Vec<Mark>> {
        let Some(language) = self.language else { return Vec::new() };
        let mut colors = Vec::with_capacity(range.len());
        for index in range {
            let open = self.open_at(language, lines, index);
            let (marks, end) = Reader::new(language, &lines[index].text, open).read_all();
            if self.starts.len() == index + 1 {
                self.starts.push(end);
            }
            colors.push(marks);
        }
        colors
    }

    /// What the lines are on a page, and the looks of their words. `None` for a file without signs for it.
    pub fn of_page(
        &mut self,
        lines: &[Line],
        range: Range<usize>,
    ) -> Option<(Vec<LineKind>, Vec<Vec<Mark>>)> {
        let language = self.language.filter(|language| language.shape == Shape::Markdown)?;
        let read = |index: usize| {
            let text = &lines[index].text;
            let whole = |look| vec![Mark { from: 0, to: text.chars().count(), look }];
            let is_fence = text.trim_start().starts_with(FENCE);
            match self.open_at(language, lines, index) {
                _ if text.len() > LONGEST_LINE => (LineKind::Plain, Vec::new()),
                Some(block) if block.start != FENCE => (LineKind::Plain, whole(block.look)),
                _ if is_fence => (LineKind::Code, whole(MarkLook::Sign)),
                Some(_) => (LineKind::Code, Vec::new()),
                None => read_line(text),
            }
        };
        Some(range.map(read).unzip())
    }

    /// The block that is open where a line begins.
    fn open_at(&mut self, language: &'static Language, lines: &[Line], index: usize) -> Open {
        while self.starts.len() <= index {
            let line = &lines[self.starts.len() - 1];
            let open = self.starts.last().copied().flatten();
            self.starts.push(Reader::new(language, &line.text, open).read_all().1);
        }
        self.starts[index]
    }
}

/// Reads one line.
struct Reader<'t> {
    language: &'static Language,
    text: &'t str,
    /// How far it is, in bytes and in letters.
    at: usize,
    letter: usize,
    open: Open,
    marks: Vec<Mark>,
}

impl<'t> Reader<'t> {
    fn new(language: &'static Language, text: &'t str, open: Open) -> Self {
        Reader { language, text, at: 0, letter: 0, open, marks: Vec::new() }
    }

    fn read_all(mut self) -> (Vec<Mark>, Open) {
        if self.text.len() > LONGEST_LINE {
            return (Vec::new(), self.open);
        }
        if let Some(block) = self.open {
            self.block(block, 0);
        } else if self.language.shape == Shape::Markdown {
            self.start_of_markdown();
        }
        while self.at < self.text.len() {
            self.next();
        }
        (self.marks, self.open)
    }

    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    /// Goes on by so many bytes. They get a look, or stay as they are.
    fn take(&mut self, bytes: usize, look: Option<MarkLook>) {
        let taken = &self.rest()[..bytes];
        let (from, to) = (self.letter, self.letter + taken.chars().count());
        if let Some(look) = look.filter(|_| from < to) {
            self.marks.push(Mark { from, to, look });
        }
        (self.at, self.letter) = (self.at + bytes, to);
    }

    /// Goes to the end of a block. `start` is how long its beginning is.
    fn block(&mut self, block: &'static Block, start: usize) {
        let end = self.rest()[start..].find(block.end).map(|at| start + at + block.end.len());
        self.open = if end.is_none() { Some(block) } else { None };
        self.take(end.unwrap_or(self.rest().len()), Some(block.look));
    }

    fn next(&mut self) {
        let rest = self.rest();
        let language = self.language;
        if let Some(block) = language.blocks.iter().find(|block| rest.starts_with(block.start)) {
            return self.block(block, block.start.len());
        }
        if language.comments.iter().any(|sign| rest.starts_with(sign)) && self.begins_comment() {
            return self.take(rest.len(), Some(MarkLook::Comment));
        }
        let Some(letter) = rest.chars().next() else { return };
        match language.shape {
            Shape::Markdown => self.markdown(letter),
            Shape::Markup => self.markup(letter),
            _ if language.quotes.contains(letter) => self.quoted(letter),
            _ if letter.is_ascii_digit() => {
                let is_number = |it: char| it.is_ascii_alphanumeric() || it == '_' || it == '.';
                let mut end = length(rest, is_number);
                // `0..5` is two numbers.
                end = rest[..end].find("..").unwrap_or(end);
                self.take(end.max(1), Some(MarkLook::Number));
            }
            _ if is_word(letter) || "#@!.".contains(letter) => self.word(letter),
            _ => self.take(letter.len_utf8(), None),
        }
    }

    /// `#` in the middle of a word is no comment, such as in `a#b` in a shell or a color.
    fn begins_comment(&self) -> bool {
        let before = self.text[..self.at].chars().next_back();
        !self.rest().starts_with(['#', ';']) || before.is_none_or(char::is_whitespace)
    }

    fn quoted(&mut self, quote: char) {
        let rest = self.rest();
        // In Rust `'a` is a name, and in a sentence `don't` is a word.
        if quote == '\'' && self.language.shape == Shape::Code {
            let is_lifetime = self.language.files == "rs" && {
                let mut letters = rest.chars().skip(1);
                letters.next() != Some('\\') && letters.next() != Some('\'')
            };
            if is_lifetime {
                let end = 1 + length(&rest[1..], is_word);
                return self.take(end, Some(MarkLook::Name));
            }
        }
        let mut end = rest.len();
        let mut is_escaped = false;
        for (at, letter) in rest.char_indices().skip(1) {
            if letter == quote && !is_escaped {
                end = at + letter.len_utf8();
                break;
            }
            is_escaped = letter == '\\' && !is_escaped;
        }
        let is_name = self.language.shape == Shape::Data && says_what_follows(&rest[end..]);
        self.take(end, Some(if is_name { MarkLook::Name } else { MarkLook::Words }));
    }

    fn word(&mut self, first: char) {
        let rest = self.rest();
        let is_data = self.language.shape == Shape::Data;
        let start = first.len_utf8();
        let end = start + length(&rest[start..], |it| is_word(it) || is_data && it == '-');
        let word = &rest[..end];
        let after = rest[end..].chars().next();
        let look = if self.language.is_keyword(word) {
            Some(MarkLook::Keyword)
        } else if !is_word(first) {
            // Only the sign, because the word after it can be anything.
            return self.take(start, None);
        } else if is_data {
            let is_first = self.text[..self.at].trim_start_matches([' ', '\t', '-']).is_empty();
            (is_first && says_what_follows(&rest[end..])).then_some(MarkLook::Name)
        } else if after == Some('(') || rest[end..].starts_with("!(") {
            Some(MarkLook::Function)
        } else if first.is_uppercase() && word.chars().any(char::is_lowercase) {
            Some(MarkLook::Type)
        } else {
            None
        };
        self.take(end, look);
    }

    fn markup(&mut self, letter: char) {
        let rest = self.rest();
        let before = &self.text[..self.at];
        let is_in_tag = before.rfind('<') > before.rfind('>');
        if letter == '<' {
            let start = 1 + usize::from(rest[1..].starts_with(['/', '!', '?']));
            let end = start + length(&rest[start..], |it| is_word(it) || "-:".contains(it));
            self.take(end, Some(MarkLook::Keyword));
        } else if is_in_tag && self.language.quotes.contains(letter) {
            self.quoted(letter);
        } else if is_in_tag && is_word(letter) {
            let end = length(rest, |it| is_word(it) || "-:@.".contains(it));
            self.take(end, Some(MarkLook::Name));
        } else if letter == '>' {
            self.take(1, Some(MarkLook::Keyword));
        } else {
            self.take(letter.len_utf8(), None);
        }
    }

    /// The signs at the start of a line that say what it is.
    fn start_of_markdown(&mut self) {
        let text = self.text;
        let inset = length(text, |it| it == ' ');
        let line = &text[inset..];
        let signs = length(line, |it| it == '#');
        if (1..=6).contains(&signs) && line[signs..].starts_with(' ') {
            return self.take(text.len(), Some(MarkLook::Keyword));
        }
        let number = length(line, |it| it.is_ascii_digit());
        let sign = if number > 0 && line[number..].starts_with(". ") {
            number + 1
        } else {
            usize::from(["- ", "* ", "+ ", "> "].iter().any(|it| line.starts_with(it)))
        };
        self.take(inset, None);
        self.take(sign, Some(MarkLook::Number));
    }

    fn markdown(&mut self, letter: char) {
        let rest = self.rest();
        let between = |sign: &str| {
            let inner = rest.strip_prefix(sign)?;
            let end = inner.find(sign).filter(|end| *end > 0)?;
            (!inner.starts_with(' ')).then_some(end + sign.len() * 2)
        };
        let found = match letter {
            '`' => between("`").map(|end| (end, MarkLook::Words)),
            '*' => between("**").map(|end| (end, MarkLook::Bold)).or_else(|| {
                let single = between("*").filter(|_| !rest.starts_with("**"));
                single.map(|end| (end, MarkLook::Italic))
            }),
            '~' => between("~~").map(|end| (end, MarkLook::Struck)),
            '[' => {
                let middle = rest.find("](").filter(|_| !rest.starts_with("[]"));
                let end = middle.and_then(|at| Some(at + rest[at..].find(')')? + 1));
                end.map(|end| (end, MarkLook::Link))
            }
            _ => None,
        };
        match found {
            Some((end, look)) => self.take(end, Some(look)),
            None => self.take(letter.len_utf8(), None),
        }
    }
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// How many bytes at the start are letters like this.
fn length(text: &str, is_it: impl Fn(char) -> bool) -> usize {
    text.find(|letter| !is_it(letter)).unwrap_or(text.len())
}

/// Whether a `:` or `=` comes next.
fn says_what_follows(rest: &str) -> bool {
    rest.trim_start().starts_with([':', '='])
}

#[cfg(test)]
mod tests {
    use os_core::document::lines_of;

    use super::*;

    /// The colored parts of a text, as `text look`.
    fn colored(path: &str, text: &str) -> Vec<String> {
        let lines = lines_of(text);
        let colors = Colors::for_file(path).of_lines(&lines, 0..lines.len());
        let mut parts = Vec::new();
        for (line, marks) in lines.iter().zip(colors) {
            for Mark { from, to, look } in marks {
                let part: String = line.text.chars().skip(from).take(to - from).collect();
                parts.push(format!("{part} {look:?}"));
            }
        }
        parts
    }

    #[test]
    fn code_has_colors() {
        let rust = "pub fn größe<'a>(x: &'a str) -> Vec<u8> { // it's\n  let c = 'x'; print!(\"a\\\"b\", 0..10)";
        assert_eq!(
            colored("a.rs", rust),
            [
                "pub Keyword",
                "fn Keyword",
                "'a Name",
                "'a Name",
                "str Keyword",
                "Vec Type",
                "u8 Keyword",
                "// it's Comment",
                "let Keyword",
                "'x' Words",
                "print Function",
                "\"a\\\"b\" Words",
                "0 Number",
                "10 Number",
            ]
        );
        assert_eq!(
            colored("Dockerfile", "FROM rust:1 # base"),
            ["FROM Keyword", "1 Number", "# base Comment"]
        );
        assert_eq!(colored("a.sql", "select 1"), ["select Keyword", "1 Number"]);
        assert_eq!(colored("notes.txt", "let x = 1"), [""; 0]);
    }

    #[test]
    fn a_comment_goes_on_in_the_next_lines_until_it_ends() {
        let text = "a /* one\ntwo\nthree */ if";
        let lines = lines_of(text);
        let mut colors = Colors::for_file("a.c");
        // Only the last line, as when somebody scrolls there.
        let marks = colors.of_lines(&lines, 2..3);
        assert_eq!(marks[0][0], Mark { from: 0, to: 8, look: MarkLook::Comment });
        assert_eq!(marks[0][1].look, MarkLook::Keyword);
        // Somebody closes it above.
        let lines = lines_of("a /* one */\ntwo\nthree */ if");
        colors.forget_from(0);
        assert_eq!(colors.of_lines(&lines, 1..2), [vec![]]);
    }

    #[test]
    fn data_and_pages_have_colors() {
        assert_eq!(
            colored("a.json", r#"{"a": "b", "n": -1.5, "x": true}"#),
            ["\"a\" Name", "\"b\" Words", "\"n\" Name", "1.5 Number", "\"x\" Name", "true Keyword"]
        );
        assert_eq!(
            colored("a.toml", "my-name = 'x' # y"),
            ["my-name Name", "'x' Words", "# y Comment"]
        );
        assert_eq!(
            colored("a.html", "<a href=\"b\">it's x</a>"),
            ["<a Keyword", "href Name", "\"b\" Words", "> Keyword", "</a Keyword", "> Keyword"]
        );
        assert_eq!(
            colored("a.md", "# Top\n- **b** and *i* [l](u) 2 * 3 * 4\n```\nlet\n```\nx"),
            [
                "# Top Keyword",
                "- Number",
                "**b** Bold",
                "*i* Italic",
                "[l](u) Link",
                "``` Words",
                "let Words",
                "``` Words"
            ]
        );
    }

    #[test]
    fn a_page_knows_what_is_code() {
        let lines = lines_of("# a\n```rust\n# b\n```\n<!-- c\n# d -->\n- e");
        let (kinds, marks) = Colors::for_file("a.md").of_page(&lines, 0..lines.len()).unwrap();
        let (title, code, plain) = (LineKind::Heading(1), LineKind::Code, LineKind::Plain);
        assert_eq!(kinds, [title, code, code, code, plain, plain, LineKind::Bullet]);
        assert_eq!((marks[1][0].look, marks[2].len()), (MarkLook::Sign, 0));
        assert_eq!(marks[5][0].look, MarkLook::Comment);
        assert!(Colors::for_file("a.txt").of_page(&lines, 0..1).is_none());
    }

    #[test]
    fn no_text_breaks_it() {
        let parts =
            ["\"", "'", "\\", "/*", "*/", "é", "<", "`", "**", "[", "](", "#", "0..", " ", "a"];
        for path in ["a.rs", "a.py", "a.json", "a.html", "a.md", "a.css", "a.sh"] {
            for one in parts {
                for two in parts {
                    for three in parts {
                        colored(path, &format!("{one}{two}{three}\n{two}{one}"));
                    }
                }
            }
        }
    }
}
