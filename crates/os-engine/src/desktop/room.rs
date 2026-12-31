//! About how much room a new window needs. Agents guess the size of their apps, and often too small.
//!
//! The engine doesn't know the theme, so these numbers fit the roomiest one. The real sizes are the
//! business of the layout.

use os_core::{ChartKind, PictureFit, TextStyle, UiNode};

/// The space between widgets, and between them and the edge of the window.
const GAP: i32 = 12;
const EDGE: i32 = 18;
const TITLE: i32 = 48;
const LINE: i32 = 23;
const CONTROL: i32 = 36;
const LETTER: i32 = 8;
/// The width of a letter in a heading.
const LARGE_LETTER: i32 = 12;
/// A list or a page scrolls. With less than this nobody can read it.
const LEAST_PAGE: i32 = 96;
/// Larger than any screen. Agents can send any number, and sums of these stay small enough.
const MOST: i32 = 4000;

/// The least width and height that show all of a window.
pub fn room_for(view: &UiNode) -> (i32, i32) {
    let UiNode::Window { w, children, flush: false, .. } = view else { return (0, 0) };
    let content_w = children.iter().map(width).max().unwrap_or(0);
    let w = (*w).max(content_w + EDGE * 2);
    (w, TITLE + EDGE * 2 + stack(children, w - EDGE * 2, GAP))
}

/// Whether something in the window takes all the height that it gets.
pub fn is_tall(node: &UiNode) -> bool {
    match node {
        UiNode::List { .. }
        | UiNode::Table { .. }
        | UiNode::Steps { .. }
        | UiNode::Feed { .. }
        | UiNode::Document { .. }
        | UiNode::Part { .. }
        | UiNode::Scroll { .. }
        | UiNode::Terminal { .. }
        | UiNode::ChatLog { .. }
        | UiNode::BitmapBox { fit: PictureFit::Page, .. }
        | UiNode::SplitPane { .. } => true,
        UiNode::Input { rows, .. } => *rows > 1,
        _ => node.children().into_iter().any(is_tall),
    }
}

fn space(gap: Option<u16>) -> i32 {
    gap.map_or(GAP, |gap| i32::from(gap).min(MOST))
}

/// Without texts that can go on in a second line.
fn width(node: &UiNode) -> i32 {
    let letters = |text: &str| text.chars().count() as i32 * LETTER;
    let widest = |children: &[UiNode]| children.iter().map(width).max().unwrap_or(0);
    let width = match node {
        UiNode::Row { gap, children, .. } => {
            let gaps = (children.len() as i32 - 1).max(0) * space(*gap);
            children.iter().map(width).sum::<i32>() + gaps
        }
        UiNode::Column { children, .. } => widest(children),
        UiNode::Group { children, .. } => widest(children) + EDGE * 2,
        UiNode::Tabs { labels, children, .. } => {
            let labels = labels.iter().map(|label| letters(label) + EDGE).sum();
            widest(children).max(labels)
        }
        UiNode::Grid { cols, least, gap, children } => {
            let cols = usize::from(*cols).min(children.len()) as i32;
            cols * (widest(children).max(i32::from(least.unwrap_or(0))) + space(*gap))
        }
        UiNode::Button { label, icon, .. } if icon.is_some() => letters(label) + CONTROL + GAP,
        UiNode::Button { label, .. } => (letters(label) + CONTROL).max(CONTROL * 2),
        UiNode::Checkbox { label, .. } => letters(label) + CONTROL,
        UiNode::Radio { options, .. } | UiNode::Select { options, .. } => {
            options.iter().map(|option| letters(option)).max().unwrap_or(0) + CONTROL
        }
        UiNode::DateInput { .. } => LETTER * 11 + CONTROL,
        UiNode::Text { content, style: TextStyle::Heading, .. } => {
            let longest_word = content.split_whitespace().map(|word| word.chars().count()).max();
            longest_word.unwrap_or(0) as i32 * LARGE_LETTER
        }
        UiNode::Text { content, .. } => letters(content).min(LETTER * 10),
        UiNode::Input { .. } | UiNode::Slider { .. } | UiNode::Progress { .. } => 120,
        UiNode::Chart { .. } => 160,
        UiNode::Diff { .. } => 320,
        UiNode::BitmapBox { w, fit: PictureFit::None, .. } => (*w).min(MOST as u32) as i32,
        UiNode::Icon { .. } => 80,
        UiNode::Preview { .. } => 130,
        _ => 0,
    };
    width.min(MOST)
}

fn height(node: &UiNode, room: i32) -> i32 {
    let height = match node {
        UiNode::Row { children, .. } => {
            // The texts in a row share what the other widgets leave.
            children.iter().map(|child| height(child, room)).max().unwrap_or(0)
        }
        UiNode::Column { gap, children } => stack(children, room, space(*gap)),
        UiNode::Group { label, children } => {
            let title = if label.is_empty() { 0 } else { LINE };
            title + GAP * 2 + stack(children, room - EDGE * 2, GAP)
        }
        UiNode::Tabs { children, .. } => CONTROL + GAP + stack(children, room - EDGE, GAP),
        UiNode::Grid { cols, gap, children, .. } => {
            let cols = usize::from(*cols).max(1);
            let gap = space(*gap);
            let cell_w = room / cols as i32 - gap;
            let row = |cells: &[UiNode]| {
                cells.iter().map(|cell| height(cell, cell_w)).max().unwrap_or(0) + gap
            };
            children.chunks(cols).map(row).sum::<i32>() - gap
        }
        UiNode::Text { content, style, .. } => {
            let (letter, line) = match style {
                TextStyle::Heading => (LARGE_LETTER, 36),
                _ => (LETTER, LINE),
            };
            let lines =
                |part: &str| (part.chars().count() as i32 * letter + room - 1) / room.max(1);
            content.lines().map(|part| lines(part).max(1) * line).sum::<i32>().max(line)
        }
        UiNode::Flow { children } => {
            let all = children.iter().map(|child| width(child) + GAP).sum::<i32>();
            (all / room.max(1) + 1) * CONTROL
        }
        UiNode::Radio { options, .. } => options.len() as i32 * 28,
        UiNode::BitmapBox { h, fit: PictureFit::None, .. } => (*h).min(MOST as u32) as i32,
        UiNode::Icon { .. } => 72,
        UiNode::Preview { .. } => 100,
        UiNode::Progress { .. } => GAP,
        UiNode::Chart { kind, labels, .. } => {
            let plot = if *kind == ChartKind::Bars { 112 } else { 48 };
            plot + if labels.is_empty() { 0 } else { LINE }
        }
        UiNode::Diff { lines } => (lines.len().min(MOST as usize) as i32).saturating_mul(LINE),
        UiNode::Separator => 1,
        UiNode::Input { rows, .. } if *rows > 1 => LEAST_PAGE,
        _ if is_tall(node) => LEAST_PAGE,
        _ => CONTROL,
    };
    height.min(MOST)
}

fn stack(children: &[UiNode], room: i32, gap: i32) -> i32 {
    let gaps = (children.len() as i32 - 1).max(0) * gap;
    children.iter().map(|child| height(child, room)).sum::<i32>() + gaps
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_window_that_is_too_small_gets_the_room_for_its_content() {
        let view = |children| {
            let view = json!({ "type": "window", "title": "Tip", "w": 220, "children": children });
            serde_json::from_value::<UiNode>(view).unwrap()
        };
        let text = |words: &str| json!({ "type": "text", "content": words });
        let (w, one_line) = room_for(&view(json!([text("ten")])));
        assert_eq!((w, one_line), (220, TITLE + EDGE * 2 + LINE));
        let (_, three_lines) = room_for(&view(json!([text(&"word ".repeat(12))])));
        assert_eq!(three_lines - one_line, LINE * 2);

        let button = json!({ "type": "button", "id": "b", "label": "Start again" });
        let (w, _) =
            room_for(&view(json!([{ "type": "row", "children": [button, button, button] }])));
        assert_eq!(w, 3 * (11 * LETTER + CONTROL) + 2 * GAP + 2 * EDGE);
    }
    #[test]
    fn numbers_that_no_app_needs_do_no_harm() {
        let picture = json!({ "type": "bitmap_box", "w": u32::MAX, "h": u32::MAX, "pixels": [] });
        let cells = vec![picture; 50];
        let children = json!([
            { "type": "grid", "cols": u16::MAX, "gap": u16::MAX, "children": cells },
            { "type": "grid", "cols": 0, "gap": u16::MAX, "children": cells },
            { "type": "row", "gap": u16::MAX, "children": cells },
            { "type": "column", "gap": u16::MAX, "children": cells }
        ]);
        let view = json!({ "type": "window", "title": "", "w": i32::MAX, "children": children });
        let (w, h) = room_for(&serde_json::from_value(view).unwrap());
        assert!(w > 0 && h > 0);
    }
}
