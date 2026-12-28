//! What some keys do on a page whose file has signs, like Markdown: styles, and lists that go on by themselves.

use os_core::document::Page;
use os_core::{MarkLook, Seen, Selection, Spot, Step, Style};

use super::editing::{Done, Editing};

/// One Tab moves a line of a list so far in.
const LIST_INDENT: &str = "  ";

impl Editing<'_> {
    /// Whether signs in the text say how it looks.
    pub fn has_signs(&self) -> bool {
        !self.seen.kinds.is_empty()
    }

    /// Gives the selected words a style, or takes it away.
    pub fn style(&self, look: MarkLook) -> Done {
        let Seen { lines, kinds, first, .. } = self.seen;
        let style = Style { look: Some(look), ..Style::default() };
        match (Page { lines, kinds, first: *first }).style(self.selection, &style) {
            Some((Some(step), selection)) => Done::Changed(step, selection),
            Some((None, selection)) => Done::Moved(selection),
            None => Done::Moved(self.selection),
        }
    }

    fn replace(&self, selection: Selection, text: &str, after: Selection) -> Done {
        match (Editing { selection, ..*self }).put(text) {
            Done::Changed(step, _) => Done::Changed(step, after),
            other => other,
        }
    }

    /// Enter in a list starts the next line of it, and in an empty line it ends the list. `None` elsewhere.
    pub fn enter_in_list(&self) -> Option<Done> {
        let at = self.selection.to;
        let text = &self.seen.line(at.line).filter(|_| self.has_signs())?.text;
        let start = list_start(text)?;
        let letters = start.chars().count();
        if !self.selection.is_empty() || at.letter < letters {
            return None;
        }
        if text.len() == start.len() {
            let line = Selection { from: Spot { letter: 0, ..at }, to: at };
            return Some(self.replace(line, "", Selection::caret(line.from)));
        }
        Some(self.put(&format!("\n{}", next_start(start))))
    }

    /// Tab moves whole lines of a list in or out. `None` elsewhere.
    pub fn tab_in_list(&self, back: bool) -> Option<Done> {
        let at = self.selection.to;
        let old = self.seen.line(at.line).filter(|_| self.has_signs() && self.is_in_line())?;
        list_start(&old.text)?;
        let by = LIST_INDENT.len();
        let spaces = old.text.len() - old.text.trim_start_matches(' ').len();
        let text = if back {
            old.text[spaces.min(by)..].to_string()
        } else {
            format!("{LIST_INDENT}{}", old.text)
        };
        let moved = |spot: Spot| {
            if back {
                Spot { letter: spot.letter.saturating_sub(spaces.min(by)), ..spot }
            } else {
                Spot { letter: spot.letter + by, ..spot }
            }
        };
        let selection =
            Selection { from: moved(self.selection.from), to: moved(self.selection.to) };
        let new = vec![os_core::Line { text, ..old.clone() }];
        Some(Done::Changed(Step::Lines { at: at.line, old: vec![old.clone()], new }, selection))
    }

    fn is_in_line(&self) -> bool {
        self.selection.from.line == self.selection.to.line
    }
}

/// What a line of a list or a quote begins with, such as `  - ` or `3. `.
fn list_start(text: &str) -> Option<&str> {
    let line = text.trim_start_matches(' ');
    let inset = text.len() - line.len();
    let digits = line.len() - line.trim_start_matches(|it: char| it.is_ascii_digit()).len();
    let sign = match ["- ", "* ", "+ ", "> "].iter().any(|sign| line.starts_with(sign)) {
        true => 2,
        false if digits > 0 && line[digits..].starts_with(". ") => digits + 2,
        false => return None,
    };
    let task = &line[sign..];
    let box_w = if ["[ ] ", "[x] "].iter().any(|it| task.starts_with(it)) { 4 } else { 0 };
    text.get(..inset + sign + box_w)
}

/// The start of the next line: one number more, and a task that isn't done.
fn next_start(start: &str) -> String {
    let start = start.replace("[x]", "[ ]");
    let digits: String = start.chars().filter(char::is_ascii_digit).collect();
    match digits.parse::<u32>() {
        Ok(number) => start.replace(&digits, &number.saturating_add(1).to_string()),
        Err(_) => start,
    }
}

#[cfg(test)]
mod tests {
    use os_core::document::{lines_of, text_of};
    use os_core::{DocumentLook, LineKind};

    use super::*;

    /// Does something in a text where `[` and `|` are the selection, and shows it the same way.
    fn after(text: &str, does: impl Fn(&Editing) -> Option<Done>) -> String {
        let plain = text.replace(['[', '|'], "");
        let spot = |sign: char| {
            let before = text.split(sign).next().filter(|it| it.len() < text.len())?;
            let before = before.replace(['[', '|'], "");
            let line = before.matches('\n').count();
            let letter = before.rsplit('\n').next()?.chars().count();
            Some(Spot { line, letter })
        };
        let to = spot('|').unwrap();
        let selection = Selection { from: spot('[').unwrap_or(to), to };
        let mut lines = lines_of(&plain);
        let kinds = vec![LineKind::Plain; lines.len()];
        let seen = Seen { lines: lines.clone(), total: lines.len(), kinds, ..Seen::default() };
        let done = does(&Editing::new(&seen, DocumentLook::Page, selection));
        let selection = match done {
            None => return "nothing".into(),
            Some(Done::Changed(step, selection)) => {
                step.apply(&mut lines).unwrap();
                selection
            }
            Some(Done::Moved(selection)) => selection,
            Some(Done::Beyond(_)) => panic!("all lines are here"),
        };
        let signs = [(selection.to, '|'), (selection.from, '[')];
        for (spot, sign) in &signs[..if selection.is_empty() { 1 } else { 2 }] {
            let mut text: Vec<char> = lines[spot.line].text.chars().collect();
            text.insert(spot.letter, *sign);
            lines[spot.line].text = text.into_iter().collect();
        }
        text_of(&lines)
    }

    #[test]
    fn a_list_goes_on_until_an_empty_line() {
        let enter = |text| after(text, |it| it.enter_in_list());
        assert_eq!(enter("- a|"), "- a\n- |");
        assert_eq!(enter("- a\n- |"), "- a\n|");
        assert_eq!(enter("  9. a|b"), "  9. a\n  10. |b");
        assert_eq!(next_start("- [x] "), "- [ ] ");
        assert_eq!(enter("a|"), "nothing");
        assert_eq!(enter("|- a"), "nothing");
    }

    #[test]
    fn tab_moves_a_line_of_a_list() {
        let tab = |text, back| after(text, |it| it.tab_in_list(back));
        assert_eq!(tab("- a|", false), "  - a|");
        assert_eq!(tab("  - a|", true), "- a|");
        assert_eq!(tab("- a|", true), "- a|");
        assert_eq!(tab("a|", false), "nothing");
    }
}
