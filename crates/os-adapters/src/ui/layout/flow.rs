//! Text with links in it, and any other widgets, one after the other like the words on a page.
//! Texts and links break between words. Everything else moves to the next line as a whole.

use std::ops::Range;

use os_core::{TextStyle, Theme, UiNode};

use super::size::{Size, line_height, natural_size, text_look};
use crate::ui::font::{Face, text_length, wrap};
use crate::ui::rect::{Rect, centered};

/// A part of a widget that is on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub rect: Rect,
    /// The bytes of its text. Empty for widgets that are not text.
    pub range: Range<usize>,
}

/// Where everything in a `Flow` is, counted from its top left corner.
#[derive(Debug, Default)]
pub struct Flowed {
    /// The fragments of each child. A text without letters has none.
    pub pieces: Vec<Vec<Fragment>>,
    pub width: i32,
    pub height: i32,
}

/// The text of a widget that breaks between words. An error has a box around it, so it stays
/// together.
fn words_of(node: &UiNode) -> Option<(&str, TextStyle)> {
    match node {
        UiNode::Text { style: TextStyle::Error, .. } => None,
        UiNode::Text { content, style } => Some((content, *style)),
        UiNode::Link { label, style, .. } => Some((label, *style)),
        _ => None,
    }
}

pub fn is_words(node: &UiNode) -> bool {
    words_of(node).is_some()
}

pub fn flow(children: &[UiNode], width: i32, theme: &Theme) -> Flowed {
    let (line_h, gap) = (line_height(theme), i32::from(theme.gap));
    let mut pen = Pen { width: width.max(1), below: line_h - 9, ..Pen::default() };
    for (index, child) in children.iter().enumerate() {
        pen.flowed.pieces.push(Vec::new());
        match words_of(child) {
            Some((text, style)) => pen.write(index, text, text_look(theme, style), line_h),
            None => pen.put_box(index, natural_size(child, width, theme), gap),
        }
    }
    pen.end_line();
    // Like a `Text`: without the space below the letters of the last line.
    pen.flowed.height = pen.y - if pen.last_is_text { pen.below } else { gap };
    pen.flowed
}

/// Writes from left to right and from top to bottom.
#[derive(Default)]
struct Pen {
    width: i32,
    /// The space below the letters of a line.
    below: i32,
    x: f32,
    y: i32,
    /// The child and the fragment of everything on the current line.
    line: Vec<(usize, usize)>,
    /// The height of the current line.
    line_h: i32,
    last_is_text: bool,
    flowed: Flowed,
}

impl Pen {
    fn write(&mut self, child: usize, text: &str, (face, scale): (Face, i32), line_h: i32) {
        let line_h = line_h * scale;
        let length = |text: &str| text_length(face, text) * scale as f32;
        let mut start = 0;
        for word in text.split_inclusive([' ', '\n']) {
            let letters = word.trim_end_matches([' ', '\n']);
            let is_first = start == 0 && self.x > 0.0;
            // The comma after a link stays on the line of the link.
            let is_mark =
                is_first && letters.len() <= 2 && !letters.contains(char::is_alphanumeric);
            if self.x + length(letters) > self.width as f32 && self.x > 0.0 && !is_mark {
                self.end_line();
            }
            // Only a word that is too long for a whole line has more than one piece.
            for piece in wrap(face, letters, self.width / scale) {
                if piece.start > 0 {
                    self.end_line();
                }
                let range = start + piece.start..start + piece.end;
                self.put(child, range, length(&letters[piece]), line_h);
            }
            if word.ends_with('\n') {
                self.end_line();
            } else if word.len() > letters.len() && self.x > 0.0 {
                self.put(child, start + letters.len()..start + word.len(), length(" "), line_h);
            }
            start += word.len();
        }
    }

    /// Adds letters. Those that follow on the same line make the fragment before them longer.
    fn put(&mut self, child: usize, range: Range<usize>, length: f32, line_h: i32) {
        let pieces = &mut self.flowed.pieces[child];
        let is_going_on = self.line.last().is_some_and(|(last, _)| *last == child);
        self.line_h = self.line_h.max(line_h);
        self.last_is_text = true;
        if let (true, Some(piece)) = (is_going_on, pieces.last_mut()) {
            self.x += length;
            piece.range.end = range.end;
            piece.rect.w = self.x.ceil() as i32 - piece.rect.x;
        } else if !range.is_empty() {
            let x = self.x.ceil();
            self.x = x + length;
            let rect = Rect::new(x as i32, self.y, length.ceil() as i32, line_h);
            self.line.push((child, pieces.len()));
            pieces.push(Fragment { rect, range });
        }
    }

    fn put_box(&mut self, child: usize, size: Size, gap: i32) {
        let w = size.w.min(self.width);
        if self.x > 0.0 && self.x.ceil() as i32 + w > self.width {
            self.end_line();
        }
        let x = self.x.ceil() as i32;
        self.line.push((child, 0));
        self.flowed.pieces[child]
            .push(Fragment { rect: Rect::new(x, self.y, w, size.h), range: 0..0 });
        self.x = (x + w) as f32;
        self.flowed.width = self.flowed.width.max(x + w);
        self.x += gap as f32;
        self.line_h = self.line_h.max(size.h + gap);
        self.last_is_text = false;
    }

    /// Goes to the next line. What is less high than the line is in the middle of it.
    fn end_line(&mut self) {
        let heights: Vec<i32> = self
            .line
            .iter()
            .map(|(child, piece)| {
                let Fragment { rect, range } = &self.flowed.pieces[*child][*piece];
                if range.is_empty() { rect.h } else { rect.h - self.below }
            })
            .collect();
        let highest = heights.iter().copied().max().unwrap_or(0);
        for ((child, piece), height) in std::mem::take(&mut self.line).into_iter().zip(heights) {
            let rect = &mut self.flowed.pieces[child][piece].rect;
            rect.y += centered(highest, height);
            self.flowed.width = self.flowed.width.max(rect.right());
        }
        self.y += self.line_h;
        (self.x, self.line_h) = (0.0, 0);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::ui::tests::theme;

    /// The texts of all fragments, line by line.
    fn lines(nodes: serde_json::Value, width: i32) -> Vec<String> {
        let nodes: Vec<UiNode> = serde_json::from_value(nodes).unwrap();
        let mut fragments = Vec::new();
        for (node, pieces) in nodes.iter().zip(flow(&nodes, width, &theme("win95")).pieces) {
            let text = words_of(node).map_or("[]", |(text, _)| text);
            for Fragment { rect, range } in pieces {
                assert!(rect.x >= 0 && rect.x <= width, "{rect:?}");
                let text = if range.is_empty() { text } else { &text[range] };
                fragments.push((rect.y, rect.x, text.to_string()));
            }
        }
        fragments.sort();
        let same_line = |a: &(i32, i32, String), b: &(i32, i32, String)| a.0 == b.0;
        let joined = |line: &[(i32, i32, String)]| line.iter().map(|it| it.2.as_str()).collect();
        fragments.chunk_by(same_line).map(joined).collect()
    }

    fn mono(content: &str) -> serde_json::Value {
        json!({ "type": "text", "content": content, "style": "mono" })
    }

    fn link(label: &str) -> serde_json::Value {
        json!({ "type": "link", "id": "x", "label": label, "style": "mono" })
    }

    #[test]
    fn words_and_links_go_on_in_the_next_line() {
        let nodes = json!([mono("See "), link("the long docs"), mono(", and more")]);
        assert_eq!(lines(nodes.clone(), 600), ["See the long docs, and more"]);
        assert_eq!(lines(nodes.clone(), 8 * 6), ["See the ", "long ", "docs, ", "and more"]);
        // The comma stays with its link, although there is no room for it.
        assert_eq!(lines(json!([link("docs"), mono(", x")]), 4 * 6), ["docs, ", "x"]);
        assert_eq!(lines(json!([mono("a\nb"), mono("")]), 600), ["a", "b"]);
        assert_eq!(lines(json!([mono("abcdefgh i")]), 3 * 6), ["abc", "def", "gh ", "i"]);
    }

    #[test]
    fn other_widgets_move_as_a_whole() {
        let button = json!({ "type": "button", "id": "b", "label": "OK" });
        let buttons: Vec<UiNode> = serde_json::from_value(json!([button, button, button])).unwrap();
        let flowed = flow(&buttons, 100, &theme("win95"));
        let place = |index: usize| (flowed.pieces[index][0].rect.x, flowed.pieces[index][0].rect.y);
        assert_eq!(place(0), (0, 0));
        assert!(place(1).0 > 38 && place(1).1 == 0);
        assert!(place(2).0 == 0 && place(2).1 > 0);
        assert_eq!(flowed.height, flowed.pieces[2][0].rect.bottom());
    }

    #[test]
    fn a_flow_of_text_is_as_high_as_a_text() {
        for id in ["win95", "aurora"] {
            let theme = theme(id);
            let text = "Some words that need more than one line";
            let node = UiNode::Text { content: text.into(), style: TextStyle::Normal };
            let expected = natural_size(&node, 90, &theme).h;
            assert_eq!(flow(&[node], 90, &theme).height, expected, "{id}");
        }
    }
}
