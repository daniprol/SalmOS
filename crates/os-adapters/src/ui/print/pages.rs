//! Which rows of a document go on which page. A title stays with the text below it, and no page has only the
//! first or the last row of a longer paragraph.

use os_core::{DocumentLook, LineKind, Seen};
use os_look::Theme;

use crate::ui::layout::document::{DocumentRow, Paper};
use crate::ui::rect::px;

/// Rows that stay together.
struct Block {
    rows: Vec<DocumentRow>,
    /// The empty space above the first row, which the top of a page doesn't have.
    above: i32,
    h: i32,
    /// Nothing but an empty line.
    is_empty: bool,
}

/// The rows of each page, with their places on it from the corner of the text.
pub fn pages(seen: &Seen, theme: &Theme, w: i32, h: i32) -> Vec<Vec<DocumentRow>> {
    let (total, look) = (seen.total, DocumentLook::Page);
    let paper = Paper { seen, look, theme, total, written: None, wrap_w: Some(w), pad: 0 };
    let mut pages: Vec<Vec<DocumentRow>> = vec![Vec::new()];
    let mut y = 0;
    for block in blocks(&paper, seen) {
        let is_at_top = pages.last().is_some_and(Vec::is_empty);
        if !is_at_top && y + block.h > h {
            // An empty line needs no page of its own.
            if block.is_empty {
                continue;
            }
            pages.push(Vec::new());
            y = 0;
        }
        let is_at_top = y == 0;
        if is_at_top && block.is_empty && pages.len() > 1 {
            continue;
        }
        let mut top = y - if is_at_top { block.above } else { 0 };
        y = top + block.h;
        for mut row in block.rows {
            // Only when a block is higher than a page.
            if top + row.rect.bottom() > h && row.rect.y > 0 {
                pages.push(Vec::new());
                top = -row.rect.y;
                y = top + block.h;
            }
            row.rect.y += top;
            row.rect.w = (w - row.rect.x).max(0);
            pages.last_mut().into_iter().for_each(|page| page.push(row.clone()));
        }
    }
    pages
}

fn blocks(paper: &Paper, seen: &Seen) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    // Whether the last block is waiting for the text below a title.
    let mut is_open = false;
    for line in 0..seen.total {
        let (rows, _) = paper.rows(line);
        let is_empty = seen.lines[line].text.trim().is_empty();
        let count = rows.len();
        let mut end = 0;
        for (at, mut row) in rows.into_iter().enumerate() {
            let bottom = row.rect.bottom();
            // The second row stays with the first one, and the last one with the one before it.
            let stays = at > 0 && (at == 1 || at + 1 == count) || at == 0 && is_open;
            match blocks.last_mut().filter(|_| stays) {
                Some(block) => {
                    row.rect.y += block.h - end;
                    block.h += bottom - end;
                    block.rows.push(row);
                }
                None => {
                    row.rect.y -= end;
                    let (above, h) = (row.rect.y, bottom - end);
                    blocks.push(Block { rows: vec![row], above, h, is_empty });
                }
            }
            end = bottom;
        }
        let is_title = matches!(seen.kind(line), LineKind::Heading(_));
        is_open = is_title || is_open && is_empty;
    }
    blocks
}

/// The distance between two lines, for things that are drawn beside a row.
pub fn beside(row: &DocumentRow) -> i32 {
    px(row.font.size)
}

#[cfg(test)]
mod tests {
    use os_core::Line;

    use super::*;

    const W: i32 = 600;

    fn seen(lines: &[(&str, LineKind)]) -> Seen {
        Seen {
            total: lines.len(),
            lines: lines.iter().map(|(text, _)| Line::from(*text)).collect(),
            kinds: lines.iter().map(|(_, kind)| *kind).collect(),
            ..Seen::default()
        }
    }

    /// The lines on each page.
    fn lines(seen: &Seen, h: i32) -> Vec<Vec<usize>> {
        let pages = pages(seen, &super::super::theme(), W, h);
        for page in &pages {
            assert!(page.iter().all(|row| row.rect.y >= 0 && row.rect.bottom() <= h), "{h}");
        }
        pages.iter().map(|page| page.iter().map(|row| row.line).collect()).collect()
    }

    #[test]
    fn a_title_is_never_the_last_row_of_a_page() {
        let mut all = vec![("text", LineKind::Plain); 12];
        all[6] = ("A title", LineKind::Heading(2));
        all[7] = ("", LineKind::Plain);
        let seen = seen(&all);
        for h in 80..400 {
            let pages = lines(&seen, h);
            let has_title = pages.iter().find(|page| page.contains(&6)).unwrap();
            assert!(has_title.contains(&8), "{h}: {pages:?}");
            assert!(pages.concat().is_sorted());
        }
    }

    #[test]
    fn no_page_has_a_single_row_of_a_paragraph() {
        let long = "many words that go on and on ".repeat(20);
        let seen = seen(&[("text", LineKind::Plain), (&long, LineKind::Plain)]);
        for h in 90..400 {
            for page in lines(&seen, h) {
                assert_ne!(page.iter().filter(|line| **line == 1).count(), 1, "{h}");
            }
        }
    }

    #[test]
    fn nothing_is_lost_when_a_page_is_too_small_for_a_block() {
        let seen = seen(&[("A title", LineKind::Heading(1)); 9]);
        assert_eq!(lines(&seen, 100).concat(), (0..9).collect::<Vec<_>>());
        assert_eq!(lines(&Seen::default(), 100), [[0usize; 0]]);
    }
}
