//! What is wrong with one widget, from its box and its text.

use os_core::{ButtonKind, PictureFit, TextAlign, TextStyle, UiNode};
use os_look::Theme;

use super::{Fault, Finding, Spot, Why};
use crate::ui::draw::status_letters;
use crate::ui::font::text_width;
use crate::ui::layout::rows::CELL_MARGIN;
use crate::ui::layout::{
    Parts, Placed, RowsPart, error_padding, label_width, natural_size, text_font,
};
use crate::ui::rect::{Rect, px};

/// Nobody misses so few pixels.
const SLACK: i32 = 2;
/// The painter keeps this much free before the label of a button.
const BEFORE_LABEL: i32 = 3;
/// The painter gives the chosen option of a select a little more than the layout asks for.
const SPARE_IN_SELECT: i32 = 4;
/// A list, a chart or a side of a `SplitPane` that is narrower is of no use.
pub const THIN: i32 = 48;
/// The rows of a feed have more in them.
const THIN_FEED: i32 = 160;
/// An input that is narrower is only for a few letters, and the least that a row leaves of it.
const NARROW_INPUT: i32 = 64;
const LEAST_INPUT: i32 = 40;
/// The names of columns are in slightly smaller letters than the text that is measured here.
const SMALLER_HEADER: i32 = 4;
/// Longer words are addresses or codes, and those break anywhere.
const LONGEST_WORD: usize = 24;
/// A number with a unit is not longer than this, and its unit not longer than this.
const LONGEST_FIGURE: usize = 18;
const MOST_UNIT: usize = 3;
/// Longer texts are only quoted in part.
const QUOTED: usize = 40;

/// Adds what is wrong with a widget, without what is in it.
pub fn find_in_widget(placed: &Placed, spot: Spot, theme: &Theme, found: &mut Vec<Finding>) {
    let node = &*placed.node;
    let mut add = |who: String, fault: Fault, why: Why| found.push(Finding { who, fault, why });
    match (node, &placed.parts) {
        (UiNode::Tabs { labels, .. }, Parts::Tabs(part)) => {
            let tabs = &part.tabs;
            let needs = tabs.last().map_or(0, |tab| tab.right() - placed.rect.x);
            let why = Why::Tabs { needs, has: placed.rect.w };
            for (label, tab) in labels.iter().zip(tabs) {
                // The space after the label may be missing.
                if let Some(fault) = fault_of_place(tab.inset(SLACK), placed.clip, spot) {
                    add(format!("the tab {}", quoted(label)), fault, why_of(fault, why, spot));
                }
            }
            return;
        }
        // Only what they hold can be seen.
        (UiNode::Row { .. } | UiNode::Column { .. } | UiNode::Group { .. }, _)
        | (UiNode::Flow { .. } | UiNode::Permission { .. } | UiNode::Separator, _) => return,
        _ => {}
    }
    if let Some(fault) = fault_of_place(ink(placed, theme), placed.clip, spot) {
        return add(name(node), fault, why_of(fault, spot.wide, spot));
    }
    match (node, &placed.parts) {
        (UiNode::Radio { options, .. }, _) => {
            for option in options.iter().filter(|it| px(theme.check_w(it)) > placed.rect.w) {
                add(format!("the option {}", quoted(option)), Fault::Short, spot.wide);
            }
        }
        (UiNode::Table { headers, rows, .. }, Parts::Rows(part)) if placed.rect.w >= THIN => {
            let why = Why::Table { columns: part.columns.len(), w: placed.rect.w };
            for column in cut_columns(headers, rows, part, theme) {
                let title = headers.get(column).filter(|title| !title.is_empty());
                let title = title.map_or_else(|| (column + 1).to_string(), |it| quoted(it));
                add(format!("the column {title} of {}", name(node)), Fault::Short, why);
            }
        }
        _ => {
            if let Some(fault) = fault_of_size(placed, theme) {
                add(name(node), fault, spot.wide);
            }
        }
    }
}

/// The line at the bottom of a window has no second line.
pub fn find_in_status_line(
    placed: &Placed,
    content: &str,
    theme: &Theme,
    found: &mut Vec<Finding>,
) {
    let (margin, font) = status_letters(theme);
    let w = placed.rect.w - margin * 2;
    if text_width(font, content) > w + SLACK || content.trim_end().contains('\n') {
        let why = Why::StatusLine { w };
        found.push(Finding { who: name(&placed.node), fault: Fault::Short, why });
    }
}

/// Whether something is outside of what the person sees, or on top of something else.
fn fault_of_place(ink: Rect, clip: Rect, spot: Spot) -> Option<Fault> {
    if ink.w == 0 || ink.h == 0 {
        None
    } else if spot.bottom.is_some_and(|bottom| ink.bottom() > bottom + SLACK) {
        Some(Fault::Below)
    } else if ink.right() > clip.right() + SLACK {
        Some(Fault::CutOff)
    } else if ink.right() > spot.right + SLACK {
        Some(Fault::Over)
    } else {
        None
    }
}

fn why_of(fault: Fault, wide: Why, spot: Spot) -> Why {
    if fault == Fault::Below { spot.high } else { wide }
}

/// Where the letters of a text are, which can be less or more than its box. The box of any other
/// widget.
fn ink(placed: &Placed, theme: &Theme) -> Rect {
    let rect = placed.rect;
    let (UiNode::Text { content, style, align, .. }, Parts::Lines(lines)) =
        (&*placed.node, &placed.parts)
    else {
        return rect;
    };
    if content.trim().is_empty() {
        return Rect::default();
    }
    let (aside, above) = error_padding(*style);
    let font = text_font(theme, *style);
    let longest = lines.iter().map(|line| text_width(font, &content[line.clone()])).max();
    let w = longest.unwrap_or(0) + aside * 2;
    let h = lines.len() as i32 * px(theme.line_of(font)) + above * 2;
    let x = if *align == TextAlign::Right { rect.x.max(rect.right() - w) } else { rect.x };
    Rect::new(x, rect.y, w, h)
}

/// Whether a widget got too little width for what it shows.
fn fault_of_size(placed: &Placed, theme: &Theme) -> Option<Fault> {
    let w = placed.rect.w;
    let short = |is_short: bool| is_short.then_some(Fault::Short);
    let thin = |is_thin: bool| is_thin.then_some(Fault::Thin);
    match (&*placed.node, &placed.parts) {
        (UiNode::Button { label, .. }, _) if label.is_empty() => thin(w < px(theme.icon)),
        (node @ UiNode::Button { kind: ButtonKind::Fix, .. }, _) => {
            short(w + SLACK < natural_size(node, w, theme).w)
        }
        (UiNode::Button { label, icon, .. }, _) => {
            short(label_width(label, icon.is_some(), theme) > w - BEFORE_LABEL)
        }
        (UiNode::Checkbox { label, .. }, _) => short(px(theme.check_w(label)) > w),
        (UiNode::DateInput { .. }, _) => {
            short(w + SLACK < natural_size(&placed.node, i32::MAX, theme).w)
        }
        (UiNode::Text { content, style: TextStyle::Badge, .. }, _) => {
            short(px(theme.label_w(content)) > w + SLACK)
        }
        (UiNode::Select { options, selected_index, .. }, _) => {
            let chosen = options.get(*selected_index)?;
            short(px(theme.select_w(chosen)) - SPARE_IN_SELECT > w)
        }
        (UiNode::Text { content, .. }, Parts::Lines(lines)) if is_figure(content) => {
            (lines.len() > 1).then_some(Fault::Broken)
        }
        (UiNode::Text { content, .. }, Parts::Lines(lines)) => {
            let breaks = lines.windows(2).filter(|two| two[0].end == two[1].start);
            let mut words = breaks.map(|two| word_at(content, two[1].start));
            words.any(is_plain_word).then_some(Fault::Broken)
        }
        (UiNode::Input { value, placeholder, .. }, Parts::TextArea(area)) => {
            let text = if value.is_empty() { placeholder } else { value };
            let is_cut = text_width(area.font, text) > area.view.right() - area.x;
            thin(w <= LEAST_INPUT || (w < NARROW_INPUT && is_cut))
        }
        (UiNode::BitmapBox { w: wanted, fit: PictureFit::None, .. }, _) => {
            (w + SLACK < (*wanted).min(i32::MAX as u32) as i32).then_some(Fault::CutOff)
        }
        (UiNode::Feed { .. } | UiNode::Document { .. } | UiNode::Part { .. }, _) => {
            thin(w < THIN_FEED)
        }
        (UiNode::List { .. } | UiNode::Table { .. } | UiNode::Scroll { .. }, _)
        | (UiNode::Slider { .. } | UiNode::Chart { .. } | UiNode::Terminal { .. }, _)
        | (UiNode::ChatLog { .. }, _) => thin(w < THIN),
        _ => None,
    }
}

/// A number with its unit, such as `1 240 €`, which belongs on one line.
fn is_figure(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let letters = text.chars().filter(|letter| letter.is_alphabetic()).count();
    digits > 0
        && letters <= MOST_UNIT
        && !text.contains('\n')
        && text.chars().count() <= LONGEST_FIGURE
}

/// The word around a byte of a text.
fn word_at(text: &str, at: usize) -> &str {
    let before = text[..at].char_indices().rfind(|(_, letter)| letter.is_whitespace());
    let start = before.map_or(0, |(space, letter)| space + letter.len_utf8());
    let end = text[at..].find(char::is_whitespace).map_or(text.len(), |space| at + space);
    text.get(start..end).unwrap_or("")
}

/// Not an address, and not in a script that breaks between any two letters.
fn is_plain_word(word: &str) -> bool {
    let is_plain = |letter: char| letter < '\u{2e80}' && !"/\\_=".contains(letter);
    word.chars().count() <= LONGEST_WORD && word.chars().all(is_plain)
}

/// The columns whose name is cut, and those that are too narrow for almost any text.
fn cut_columns(
    headers: &[String],
    rows: &[Vec<String>],
    part: &RowsPart,
    theme: &Theme,
) -> Vec<usize> {
    let is_cut = |column: usize, w: i32| {
        let room = w - CELL_MARGIN * 2;
        let header = headers.get(column).map_or(0, |title| text_width(theme.body, title));
        let mut cells = rows.iter().filter_map(|row| row.get(column));
        header > room + SMALLER_HEADER
            || (w < THIN && cells.any(|cell| text_width(theme.body, cell) > room + SLACK))
    };
    let columns = part.columns.iter().enumerate();
    columns.filter(|(column, (_, w))| is_cut(*column, *w)).map(|(column, _)| column).collect()
}

/// What a widget is called in a sentence: by its label, or by its id when it has none.
fn name(node: &UiNode) -> String {
    let id = node.id().unwrap_or("");
    let (kind, name) = match node {
        UiNode::Button { label, .. } if label.is_empty() => ("button with the id", id),
        UiNode::Button { label, .. } => ("button", label.as_str()),
        UiNode::Checkbox { label, .. } => ("checkbox", label.as_str()),
        UiNode::Menu { label, .. } => ("menu", label.as_str()),
        UiNode::Link { label, .. } => ("link", label.as_str()),
        UiNode::Text { content, .. } => ("text", content.as_str()),
        UiNode::Icon { .. } => ("icon", id),
        UiNode::Input { .. } => ("input", id),
        UiNode::Slider { .. } => ("slider", id),
        UiNode::Select { .. } => ("select", id),
        UiNode::DateInput { .. } => ("date field", id),
        UiNode::Radio { .. } => ("radio", id),
        UiNode::List { .. } => ("list", id),
        UiNode::ChatLog { .. } => ("conversation", id),
        UiNode::Table { .. } => ("table", id),
        UiNode::Feed { .. } => ("feed", id),
        UiNode::Document { .. } => ("document", id),
        UiNode::Part { .. } => ("part", id),
        UiNode::Scroll { .. } => ("scroll", id),
        UiNode::Terminal { .. } => ("terminal", id),
        UiNode::Preview { .. } => ("preview", id),
        UiNode::BitmapBox { .. } => return "a picture".into(),
        UiNode::Chart { .. } => return "a chart".into(),
        UiNode::Progress { .. } => return "a progress bar".into(),
        _ => return "a widget".into(),
    };
    format!("the {kind} {}", quoted(name))
}

fn quoted(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= QUOTED {
        return format!("\"{line}\"");
    }
    let start: String = line.chars().take(QUOTED).collect();
    format!("\"{}…\"", start.trim_end())
}
