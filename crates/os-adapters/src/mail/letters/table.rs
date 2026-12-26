//! Tables of a page. Most of them only put things into their places, and a few have data.

use os_core::mail::{LetterPart, LetterWords};

use super::flow::{Block, text_of};
use super::html::{Place, Walk};
use super::style;

/// The longest text in a cell that is shown in one line with the other cells.
const LONGEST_CELL: usize = 100;
const BETWEEN_CELLS: &str = " · ";

impl Walk<'_> {
    /// A row with short cells becomes a line. Everything else is there to put things into their places,
    /// so only its content counts.
    pub fn table(&mut self, node: usize, around: &Place) {
        let block = std::mem::take(&mut self.flow.block);
        self.flow.start(Block::Paragraph);
        let mut place = around.clone();
        place.in_item = false;
        let children = self.dom.children(node).iter();
        if let Some(title) = children.copied().find(|it| self.dom.tag(*it) == Some("caption")) {
            self.apart(title, &place).into_iter().for_each(|part| self.flow.push(part));
        }
        let mut lines: Vec<LetterWords> = Vec::new();
        for row in self.rows(node) {
            let mut cells = Vec::new();
            for cell in self.dom.children(row) {
                let style = style::read(self.dom.attribute(*cell, "style"));
                let is_hidden = style.hidden || self.hidden.has(self.dom, *cell);
                if is_hidden || self.dom.tag(*cell).is_none() {
                    continue;
                }
                let mut place = place.clone();
                place.tiny = style.tiny.unwrap_or(place.tiny);
                place.look.strong =
                    style.strong.unwrap_or(place.look.strong || self.dom.tag(*cell) == Some("th"));
                let parts = self.apart(*cell, &place);
                if !parts.is_empty() {
                    cells.push(parts);
                }
            }
            if cells.len() > 1 && cells.iter().all(|it| is_short(it)) {
                if !lines.is_empty() {
                    lines.push(LetterWords { text: "\n".into(), ..Default::default() });
                }
                join(cells, &mut lines);
                continue;
            }
            self.push_lines(&mut lines);
            cells.into_iter().flatten().for_each(|part| self.flow.push(part));
        }
        self.push_lines(&mut lines);
        self.flow.start(match block {
            Block::Item { depth, .. } => Block::Item { depth, mark: String::new() },
            block => block,
        });
    }

    fn push_lines(&mut self, lines: &mut Vec<LetterWords>) {
        if !lines.is_empty() {
            self.flow.push(LetterPart::Paragraph { words: std::mem::take(lines) });
        }
    }

    /// The rows of a table that can be seen.
    fn rows(&self, table: usize) -> Vec<usize> {
        let mut rows = Vec::new();
        for child in self.dom.children(table) {
            let style = style::read(self.dom.attribute(*child, "style"));
            if style.hidden || self.hidden.has(self.dom, *child) {
                continue;
            }
            match self.dom.tag(*child) {
                Some("tr") => rows.push(*child),
                Some("thead" | "tbody" | "tfoot") => {
                    let inner = self.dom.children(*child).iter();
                    rows.extend(inner.filter(|it| {
                        let style = style::read(self.dom.attribute(**it, "style"));
                        self.dom.tag(**it) == Some("tr")
                            && !style.hidden
                            && !self.hidden.has(self.dom, **it)
                    }));
                }
                _ => {}
            }
        }
        rows
    }
}

fn is_short(parts: &[LetterPart]) -> bool {
    let [LetterPart::Paragraph { words }] = parts else { return false };
    let text = text_of(words);
    !text.contains('\n') && text.chars().count() <= LONGEST_CELL
}

/// The words of a row, with points between its cells.
fn join(cells: Vec<Vec<LetterPart>>, line: &mut Vec<LetterWords>) {
    for (count, cell) in cells.into_iter().enumerate() {
        if count > 0 {
            line.push(LetterWords { text: BETWEEN_CELLS.into(), ..Default::default() });
        }
        for part in cell {
            if let LetterPart::Paragraph { words } = part {
                line.extend(words);
            }
        }
    }
}
