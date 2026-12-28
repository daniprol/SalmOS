//! A document: its lines with their colors, the numbers beside them, the selection and the caret.

use os_core::{DocumentLook, LineKind, MarkLook, PictureInText, Seen, UiNode};
use os_look::Theme;
use os_look::canvas::rect;
use os_look::skin::Rgba;
use os_look::widgets::{Change, Token};

use super::Painter;
use crate::ui::font::text_width;
use crate::ui::layout::document::{Letters, after_number};
use crate::ui::layout::{DocumentPart, DocumentRow, Placed, Surface};
use crate::ui::rect::{Rect, px};

/// Between a number and the text.
const AFTER_NUMBER: i32 = 14;
/// The edge of a picture that is selected.
const SELECTED: i32 = 3;

impl Painter<'_> {
    pub(super) fn document(&mut self, placed: &Placed, part: &DocumentPart) {
        let UiNode::Document { seen: Some(seen), .. } = &*placed.node else { return };
        let theme = self.ui.theme;
        let is_focused = self.is_focused(placed);
        if !matches!(placed.surface, Surface::Page | Surface::Side) {
            self.ui.canvas.skin(placed.rect.into(), &theme.list);
            if is_focused && !theme.is_classic() {
                self.ui.focus(placed.rect.into(), theme.list.radius[0]);
            }
        }
        if !seen.problem.is_empty() {
            let line = Rect::new(part.numbers.x, part.view.y, placed.rect.w, part.row_h * 3);
            let line = line.inset(px(theme.gap));
            self.ui.canvas.label_cut(line.into(), &seen.problem, theme.body, theme.dim, 0.0);
            return;
        }
        if let Some(sheet) = &part.sheet {
            self.sheet(part, sheet);
            if let Some(scroll) = &part.scroll {
                self.scrollbar(scroll);
            }
            return;
        }
        self.grounds_and_numbers(part, seen, is_focused);
        self.letters_and_selection(part, seen);
        if let Some(scroll) = &part.scroll {
            self.scrollbar(scroll);
        }
    }

    /// Behind each row: red for lines that are gone, green for new ones, and the line of the caret
    /// in code. Then the numbers of the lines.
    fn grounds_and_numbers(&mut self, part: &DocumentPart, seen: &Seen, is_focused: bool) {
        let theme = self.ui.theme;
        let around = part.numbers.union(part.view);
        self.ui.canvas.clip(around.into(), [0.0; 4]);
        let whole = |row: &DocumentRow| Rect::new(around.x, row.rect.y, around.w, row.rect.h);
        for row in &part.gone {
            self.ui.canvas.rect(whole(row).into(), theme.change_colors(Change::Removed).0);
        }
        let is_new = |line| seen.changes.iter().any(|it| (it.at..it.at + it.count).contains(&line));
        for row in &part.rows {
            let is_here =
                is_focused && part.selection.is_empty() && row.line == part.selection.to.line;
            if is_new(row.line) {
                self.ui.canvas.rect(whole(row).into(), theme.change_colors(Change::Added).0);
            } else if is_here && part.look == DocumentLook::Code {
                self.ui.canvas.rect(whole(row).into(), theme.line_ground());
            }
            if row.range.start == 0 && part.numbers.w > 0 {
                let number = Rect::new(
                    part.numbers.x,
                    row.rect.y,
                    part.numbers.w - AFTER_NUMBER,
                    row.rect.h,
                );
                let ink = if row.line == part.selection.to.line { theme.text } else { theme.dim };
                let words = (row.line + 1).to_string();
                self.ui.canvas.label(number.into(), &words, theme.mono, ink, 1.0);
            }
        }
        self.ui.canvas.unclip();
    }

    /// The letters and pictures of the rows, what is selected of them, and the caret.
    fn letters_and_selection(&mut self, part: &DocumentPart, seen: &Seen) {
        let theme = self.ui.theme;
        self.ui.canvas.clip(part.view.into(), [0.0; 4]);
        for row in &part.gone {
            let letters = row.letters.iter();
            letters.for_each(|it| self.letters_of(row, it, Some(theme.dim), part.view));
        }
        for row in &part.rows {
            for (at, place) in row.pictures() {
                self.picture_of(&seen.pictures, at, place);
            }
            let Some(letters) = &row.letters else {
                self.missing_line(row);
                continue;
            };
            if part.look == DocumentLook::Page {
                self.beside_line(part, row, seen.kind(row.line));
                self.number_of(row, seen.number(row.line));
            }
            self.letters_of(row, letters, None, part.view);
            if let Some(selected) = part.selected_in(row) {
                self.selected_letters(row, letters, selected, seen, part.view);
            }
        }
        if let Some(caret) = part.caret {
            self.caret_at(caret);
        }
        self.ui.canvas.unclip();
    }

    /// The letters again, but only where they are selected, so that none of them moves.
    fn selected_letters(
        &mut self,
        row: &DocumentRow,
        letters: &Letters,
        selected: Rect,
        seen: &Seen,
        view: Rect,
    ) {
        let marked = self.ui.theme.marked();
        let ground =
            rect(selected.x as f32, selected.y as f32, selected.w as f32, selected.h as f32);
        self.ui.canvas.clip(ground, [0.0; 4]);
        self.ui.canvas.skin(ground, &marked);
        self.letters_of(row, letters, Some(marked.ink), view);
        for (at, place) in row.pictures() {
            // It stays to be seen, with an edge around it.
            self.ui.canvas.clip(place.inset(SELECTED).into(), [0.0; 4]);
            self.picture_of(&seen.pictures, at, place);
            self.ui.canvas.unclip();
        }
        self.ui.canvas.unclip();
    }

    /// `ink` is that of all letters, for those that are selected.
    fn letters_of(&mut self, row: &DocumentRow, letters: &Letters, ink: Option<Rgba>, view: Rect) {
        let start = letters.x_at(row.range.start);
        for run in &letters.runs {
            let range = run.range.start.max(row.range.start)..run.range.end.min(row.range.end);
            if range.start >= range.end || run.picture.is_some() {
                continue;
            }
            let x = row.rect.x as f32 + letters.x_at(range.start) - start;
            let w = letters.x_at(range.end) - letters.x_at(range.start);
            if x > view.right() as f32 || x + w < view.x as f32 {
                continue;
            }
            let words = row.words();
            let place = rect(x, words.y as f32, w, words.h as f32);
            let theme = self.ui.theme;
            let has = |look| run.looks.contains(&look);
            if has(MarkLook::Commented) && ink.is_none() {
                self.ui.canvas.rect(place, theme.commented_ground());
            }
            if has(MarkLook::Found) && ink.is_none() {
                self.ui.canvas.rect(place, theme.found_ground());
            }
            let color = ink.unwrap_or_else(|| ink_of(self.ui.theme, &run.looks));
            self.ui.canvas.label(place, &letters.text[range], run.font, color, 0.0);
            if has(MarkLook::Underlined) || has(MarkLook::Link) {
                self.ui.under_letters(place, color);
            }
            if has(MarkLook::Struck) {
                self.ui.through_letters(place, color);
            }
            if has(MarkLook::Problem) {
                self.ui.dots_under_letters(place, theme.warn);
            }
        }
    }

    fn picture_of(&mut self, pictures: &[PictureInText], at: usize, place: Rect) {
        if let Some(picture) = pictures.get(at) {
            self.photo_in_text(picture, place);
        }
    }

    /// The number of a line in a list, before its first row, and the edges of a cell.
    fn number_of(&mut self, row: &DocumentRow, number: &str) {
        let theme = self.ui.theme;
        if row.range.start == 0 && !number.is_empty() {
            let w = text_width(row.font, number) + 1;
            let x = row.rect.x - after_number(row.font) - w;
            let place = Rect { x, w, ..row.words() };
            self.ui.canvas.label(place.into(), number, row.font, theme.text, 0.0);
        }
        // The rows of a cell all have the same edges.
        for edge in row.cell.into_iter().flat_map(edges) {
            self.ui.canvas.rect(edge.into(), theme.line);
        }
    }

    /// What a page has before the lines of a list or a quote, and behind code.
    fn beside_line(&mut self, part: &DocumentPart, row: &DocumentRow, kind: LineKind) {
        let theme = self.ui.theme;
        let place = row.words();
        let runs = row.letters.iter().flat_map(|letters| &letters.runs);
        let shows_sign = runs.flat_map(|run| &run.looks).any(|look| *look == MarkLook::Sign);
        match kind {
            // Where the person writes, the sign of the file is there.
            LineKind::Bullet if row.range.start == 0 && !shows_sign => {
                let size = (row.font.size * 0.36).round();
                let spaces = row.letters.as_ref().map_or(0.0, |letters| {
                    letters.x_at(letters.text.len() - letters.text.trim_start_matches(' ').len())
                });
                let (x, y) =
                    (place.x as f32 + spaces - row.font.size, (place.y + place.h / 2) as f32);
                self.ui.canvas.skin(
                    rect(x, y - size / 2.0, size, size),
                    &os_look::skin::skin(theme.text, theme.text).round(size / 2.0),
                );
            }
            LineKind::Quote => {
                let place = row.rect;
                let x = (place.x - px(row.font.size)) as f32;
                self.ui.canvas.rect(rect(x, place.y as f32, 3.0, place.h as f32), theme.line);
            }
            LineKind::Code => {
                let place = row.rect;
                let left = place.x - px(row.font.size);
                let ground = Rect::new(left, place.y, part.view.right() - left, place.h);
                self.ui.canvas.rect(ground.into(), theme.quiet_ground());
            }
            _ => {}
        }
    }

    /// A bar where the text will be.
    pub(super) fn missing_line(&mut self, row: &DocumentRow) {
        let w = (120 + row.line * 53 % 260) as i32;
        let h = row.rect.h / 3;
        let bar = Rect::new(row.rect.x, row.rect.y + row.rect.h / 3, w.min(row.rect.w), h);
        self.ui.feed_bar(bar.into());
    }
}

/// The four sides of a cell. Those of the next one are at the same place.
pub fn edges(cell: Rect) -> [Rect; 4] {
    let Rect { x, y, w, h } = cell;
    [
        Rect::new(x, y, w + 1, 1),
        Rect::new(x, y + h, w + 1, 1),
        Rect::new(x, y, 1, h),
        Rect::new(x + w, y, 1, h),
    ]
}

/// The color of letters with these looks.
pub fn ink_of(theme: &Theme, looks: &[MarkLook]) -> Rgba {
    let ink = |look: &MarkLook| match look {
        MarkLook::Keyword => Some(theme.token_ink(Token::Keyword)),
        MarkLook::Type => Some(theme.token_ink(Token::Type)),
        MarkLook::Function => Some(theme.token_ink(Token::Function)),
        MarkLook::Words => Some(theme.token_ink(Token::Words)),
        MarkLook::Number => Some(theme.token_ink(Token::Number)),
        MarkLook::Name => Some(theme.token_ink(Token::Name)),
        MarkLook::Comment | MarkLook::Sign => Some(theme.dim),
        MarkLook::Link => Some(theme.link),
        _ => None,
    };
    looks.iter().find_map(ink).unwrap_or(theme.text)
}
