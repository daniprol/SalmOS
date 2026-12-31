//! How large a widget wants to be, before it gets a place.

use std::ops::Range;

use os_core::ui::PART;
use os_core::{ButtonKind, ChartKind, Date, PictureFit, Series, TextStyle, Tone, UiNode};
use os_look::Theme;
use os_look::theme::ToneLook;
use os_look::widgets::{Chart, ChartRow, tab_boxes, tab_cross};

use super::content::window_height;
use super::diff::DiffPart;
use super::fit::{heights, row_sizes, split_widths, total};
use super::flow::flow;
use super::grid::{grid_cell, grid_cols};
use super::key_caps::{keys_button_size, keys_on_button};
use super::preview::preview_size;
use super::rows::{all_rows_height, list_edge, radio_pitch};
use super::slider::slider_height;
use super::text_area::Lettering;
use crate::ui::font::{Font, text_width, wrap};
use crate::ui::rect::{Rect, px};

/// Pictures and gaps larger than this are mistakes.
const MAX_PICTURE: u32 = 4096;
const MAX_GAP: u16 = 256;
const MAX_CHART: u16 = 800;
/// Before and after the label of a plain button.
pub const PLAIN_MARGIN: i32 = 8;
/// Around the words of an error.
const ERROR_MARGIN: (i32, i32) = (12, 7);
/// The picture of an `Icon` without a name.
const LOGO: f32 = 48.0;
/// The least height of a log, and of a terminal.
const SCROLL_H: i32 = 96;
const TERMINAL_H: i32 = 160;
/// A height with room for everything, to measure frames.
const ANY_H: i32 = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

/// True for a `Row` that starts with a `Menu`.
pub fn is_menu_bar(node: &UiNode) -> bool {
    matches!(node, UiNode::Row { children, .. }
        if matches!(children.first(), Some(UiNode::Menu { .. })))
}

/// True for widgets that take the full width. The others keep their natural width.
pub fn is_wide(node: &UiNode) -> bool {
    match node {
        UiNode::Row { children, .. } | UiNode::Column { children, .. } => {
            is_menu_bar(node) || children.iter().any(is_wide)
        }
        UiNode::Link { .. }
        | UiNode::Button { .. }
        | UiNode::Checkbox { .. }
        | UiNode::Radio { .. }
        | UiNode::Select { .. }
        | UiNode::DateInput { .. }
        | UiNode::Text { style: TextStyle::Badge, .. }
        | UiNode::Menu { .. }
        | UiNode::Icon { .. }
        | UiNode::BitmapBox { fit: PictureFit::None, .. }
        | UiNode::Preview { .. }
        | UiNode::Permission { .. } => false,
        _ => true,
    }
}

/// True for widgets that use up spare height, or give some up when space is short.
pub fn is_tall(node: &UiNode) -> bool {
    match node {
        // Without an id it is only for reading, such as a few facts, and stays as high as its rows.
        UiNode::List { id, .. } => !id.is_empty(),
        UiNode::Table { .. }
        | UiNode::Steps { .. }
        | UiNode::Feed { .. }
        | UiNode::Document { .. }
        | UiNode::Part { .. }
        | UiNode::Scroll { .. }
        | UiNode::SplitPane { .. }
        | UiNode::BitmapBox { fit: PictureFit::Page, .. }
        | UiNode::Terminal { .. }
        | UiNode::ChatLog { .. } => true,
        UiNode::Input { rows, .. } => *rows > 1,
        UiNode::Row { children, .. }
        | UiNode::Column { children, .. }
        | UiNode::Tabs { children, .. } => children.iter().any(is_tall),
        // A frame is as high as what is in it, but a document has no height of its own.
        UiNode::Group { children, .. } => {
            children.iter().any(|it| matches!(it, UiNode::Document { .. }) || is_part(it))
        }
        // A keypad grows with its window. Pictures keep their size.
        UiNode::Grid { children, .. } => {
            children.iter().any(|child| is_tall(child) || matches!(child, UiNode::Button { .. }))
        }
        _ => false,
    }
}

/// True for a part of another app, before and after the OS put its widgets there. Then some of
/// them have ids that say so.
fn is_part(node: &UiNode) -> bool {
    match node {
        UiNode::Part { .. } => true,
        UiNode::Column { children, .. } | UiNode::Row { children, .. } => {
            children.iter().any(is_part)
        }
        _ => node.id().is_some_and(|id| id.starts_with(PART)),
    }
}

/// The bar with the menus of a window.
pub fn bar_height(theme: &Theme) -> i32 {
    px(theme.control_h.max(theme.tall(24.0)))
}

/// The height of one row in a list or table. Never 0, so that it can divide.
pub fn row_height(theme: &Theme) -> i32 {
    px(theme.row_h).max(1)
}

pub fn gap_or_default(gap: Option<u16>, theme: &Theme) -> i32 {
    gap.map_or(px(theme.gap), |gap| px(theme.space(f32::from(gap.min(MAX_GAP)))))
}

pub fn text_font(theme: &Theme, style: TextStyle) -> Font {
    match style {
        TextStyle::Heading => theme.heading,
        TextStyle::Strong => theme.strong,
        TextStyle::Mono => theme.mono,
        TextStyle::Badge => theme.label_font(),
        TextStyle::Normal | TextStyle::Dim | TextStyle::Error => theme.body,
    }
}

/// The height of one line of text. Never 0 either.
pub fn line_height(theme: &Theme, style: TextStyle) -> i32 {
    px(theme.line_of(text_font(theme, style))).max(1)
}

/// The words of an error are in a box. The others have nothing around them.
pub fn error_padding(style: TextStyle) -> (i32, i32) {
    if style == TextStyle::Error { ERROR_MARGIN } else { (0, 0) }
}

pub fn text_lines(theme: &Theme, content: &str, style: TextStyle, width: i32) -> Vec<Range<usize>> {
    wrap(text_font(theme, style), content, width - error_padding(style).0 * 2)
}

/// How a theme shows what is good, what needs a look, and what is wrong. `None` for everything else.
pub fn tone_look(tone: Tone, theme: &Theme) -> Option<ToneLook> {
    match tone {
        Tone::Neutral => None,
        Tone::Good => Some(theme.tones.good),
        Tone::Warning => Some(theme.tones.warning),
        Tone::Bad => Some(theme.tones.bad),
    }
}

/// The numbers of a `Chart`, without its colors. `None` for other widgets.
pub fn numbers_of(node: &UiNode) -> Option<Chart<'_>> {
    let UiNode::Chart { kind, values, series, labels, max, limit, .. } = node else { return None };
    let mut rows = Vec::new();
    for Series { label, values, .. } in series {
        rows.push(ChartRow { label, values, tone: None });
    }
    if rows.is_empty() {
        rows.push(ChartRow { label: "", values, tone: None });
    }
    let has_bars = *kind == ChartKind::Bars;
    Some(Chart { has_bars, rows, labels, max: *max, limit: *limit, h: None })
}

/// What the look needs to know about a `Chart`.
pub fn chart_of<'a>(node: &'a UiNode, theme: &Theme) -> Option<Chart<'a>> {
    let UiNode::Chart { series, tone, h, .. } = node else { return None };
    let mut chart = numbers_of(node)?;
    let tones = series.iter().map(|it| it.tone).chain(series.is_empty().then_some(*tone));
    for (row, tone) in chart.rows.iter_mut().zip(tones) {
        row.tone = tone_look(tone, theme);
    }
    // As high as a page at most.
    chart.h = h.map(|h| theme.space(f32::from(h.min(MAX_CHART))));
    Some(chart)
}

/// The room inside of a `Group`.
pub fn group_inside(group: Rect, label: &str, theme: &Theme) -> Rect {
    theme.group_inside(group.into(), label).into()
}

/// The labels of tabs, and the cross on each one that can be closed.
#[derive(Debug, Clone, PartialEq)]
pub struct TabsPart {
    pub tabs: Vec<Rect>,
    pub crosses: Vec<Rect>,
}

/// The labels of tabs, and the room for their page.
pub fn tab_parts(tabs: Rect, labels: &[String], closable: bool, theme: &Theme) -> (TabsPart, Rect) {
    let (boxes, page) = tab_boxes(theme, tabs.into(), labels, closable);
    let crosses = boxes.iter().filter(|_| closable).map(|tab| tab_cross(theme, *tab).into());
    let part = TabsPart {
        crosses: crosses.collect(),
        tabs: boxes.iter().map(|tab| (*tab).into()).collect(),
    };
    (part, page.into())
}

/// The width of a page when the tabs have `width`, and the height that is not for the page. Tabs
/// without a page are only a strip.
pub fn tab_page_space(children: &[UiNode], width: i32, theme: &Theme) -> (i32, i32) {
    let (part, page) = tab_parts(Rect::new(0, 0, width, ANY_H), &["A".into()], false, theme);
    match part.tabs.first() {
        // Below them is as much space as above.
        Some(tab) if children.is_empty() => (page.w, tab.bottom() + tab.y),
        _ => (page.w, ANY_H - page.h),
    }
}

fn widest(font: Font, texts: &[String]) -> i32 {
    texts.iter().map(|text| text_width(font, text)).max().unwrap_or(0)
}

/// The size of a widget when `width` pixels are available.
pub fn natural_size(node: &UiNode, width: i32, theme: &Theme) -> Size {
    let control_h = px(theme.control_h);
    let full_width = |h| Size { w: width, h };
    let stacked = |children, width| total(&heights(children, width, theme), px(theme.gap));
    match node {
        UiNode::Text { content, style: TextStyle::Badge, .. } => {
            Size { w: px(theme.label_w(content)).min(width), h: px(theme.label_h()) }
        }
        UiNode::Text { content, style, .. } => {
            let lines = text_lines(theme, content, *style, width).len() as i32;
            full_width(lines * line_height(theme, *style) + error_padding(*style).1 * 2)
        }
        UiNode::Flow { children } => full_width(flow(children, width, theme).height),
        UiNode::Link { .. } => {
            let flowed = flow(std::slice::from_ref(node), width, theme);
            Size { w: flowed.width, h: flowed.height }
        }
        UiNode::Button { label, icon, kind, .. } => {
            if let Some(keys) = keys_on_button(node) {
                return keys_button_size(&keys, label, theme);
            }
            button_size(label, icon.is_some(), *kind, theme)
        }
        UiNode::Input { rows, plain, style, .. } if *rows > 1 || *plain => {
            let look = Lettering::of_input(theme, *style, *plain);
            full_width(look.height(i32::from(*rows).max(1)))
        }
        UiNode::Input { .. } => full_width(control_h),
        UiNode::Checkbox { label, .. } => Size {
            w: px(theme.check_w(label)) + 1,
            h: px(theme.check).max(line_height(theme, TextStyle::Normal)),
        },
        UiNode::Radio { options, .. } => {
            let widths = options.iter().map(|option| px(theme.check_w(option)) + 1);
            let line_h = px(theme.check).max(line_height(theme, TextStyle::Normal));
            let pitch = radio_pitch(theme);
            let h = (options.len() as i32 * pitch - (pitch - line_h)).max(0);
            Size { w: widths.max().unwrap_or(0), h }
        }
        UiNode::List { .. } | UiNode::Table { .. } | UiNode::Steps { .. } => {
            full_width(all_rows_height(node, list_edge(theme), row_height(theme), theme))
        }
        UiNode::Slider { .. } => full_width(slider_height(theme)),
        UiNode::Progress { .. } => full_width(px(theme.progress_h())),
        UiNode::BitmapBox { w, h, fit: PictureFit::Width, .. } => {
            let h = i64::from(*h) * i64::from(width) / i64::from(*w).max(1);
            full_width(h.min(i64::from(MAX_PICTURE)) as i32)
        }
        UiNode::BitmapBox { h, fit: PictureFit::Page, .. } => {
            full_width((*h).min(MAX_PICTURE) as i32)
        }
        UiNode::Chart { .. } => {
            full_width(chart_of(node, theme).map_or(0, |chart| px(chart.height(theme))))
        }
        UiNode::Diff { lines } => full_width(DiffPart::new(lines, width, theme).height()),
        UiNode::BitmapBox { w, h, .. } => {
            Size { w: (*w).min(MAX_PICTURE) as i32 + 2, h: (*h).min(MAX_PICTURE) as i32 + 2 }
        }
        UiNode::Menu { label, .. } => {
            Size { w: text_width(theme.body, label) + 20, h: bar_height(theme) }
        }
        UiNode::Select { options, .. } => {
            let longest = options.iter().map(|option| px(theme.select_w(option)));
            Size { w: longest.max().unwrap_or(0).max(64), h: control_h }
        }
        UiNode::DateInput { placeholder, .. } => {
            let widest = px(theme.date_w(&date_words(LONG_DAY))).max(px(theme.date_w(placeholder)));
            Size { w: widest.min(width), h: control_h }
        }
        UiNode::Tabs { children, .. } => {
            let (page_w, around) = tab_page_space(children, width, theme);
            full_width(around + stacked(children, page_w))
        }
        UiNode::Group { label, children } => {
            let inside = group_inside(Rect::new(0, 0, width, ANY_H), label, theme);
            full_width(ANY_H - inside.h + stacked(children, inside.w))
        }
        UiNode::Scroll { .. } | UiNode::ChatLog { .. } => full_width(SCROLL_H),
        UiNode::Icon { label, .. } if label.is_empty() => {
            let side = px(theme.icon_size(LOGO));
            Size { w: side, h: side }
        }
        UiNode::Icon { label, .. } => {
            let w = widest(theme.body, std::slice::from_ref(label)) + 12;
            let (least, h) = theme.desk_icon_size();
            Size { w: w.clamp(px(least), px(least).max(160)), h: px(h) }
        }
        UiNode::Window { h, .. } => {
            full_width(if *h > 0 { *h } else { window_height(node, width, theme) })
        }
        UiNode::Separator => full_width(px(theme.line_w()).max(2)),
        UiNode::Terminal { .. }
        | UiNode::Feed { .. }
        | UiNode::Document { .. }
        | UiNode::Part { .. } => full_width(TERMINAL_H),
        UiNode::Preview { label, .. } => preview_size(label, width, theme),
        UiNode::Grid { cols, least, gap, children } => {
            let gap = gap_or_default(*gap, theme);
            let cols = grid_cols((*cols, children.len()), *least, width, gap, theme);
            let (cell_w, cell_h) = grid_cell(children, cols, width, gap, theme);
            let rows = children.len().div_ceil(cols as usize);
            Size { w: cell_w * cols + gap * (cols - 1), h: total(&vec![cell_h; rows], gap) }
        }
        UiNode::SplitPane { ratio, left, right, .. } => {
            let (left_w, right_w) = split_widths(width, *ratio, theme);
            let left_h = natural_size(left, left_w, theme).h;
            full_width(left_h.max(natural_size(right, right_w, theme).h))
        }
        UiNode::Column { gap, children } => {
            let sizes = children.iter().map(|child| natural_size(child, width, theme));
            let (widths, heights): (Vec<_>, Vec<_>) = sizes.map(|size| (size.w, size.h)).unzip();
            let w = if is_wide(node) { width } else { widths.into_iter().max().unwrap_or(0) };
            Size { w, h: total(&heights, gap_or_default(*gap, theme)) }
        }
        UiNode::Row { gap, children, .. } => {
            let gap = gap_or_default(*gap, theme);
            let sizes = row_sizes(children, width, gap, theme);
            let widths: Vec<_> = sizes.iter().map(|size| size.w).collect();
            let w = if is_wide(node) { width } else { total(&widths, gap) };
            Size { w, h: sizes.iter().map(|size| size.h).max().unwrap_or(0) }
        }
        UiNode::Permission { .. } => Size { w: 0, h: 0 },
    }
}

/// A day with a long name, to know how much room any other one needs.
const LONG_DAY: &str = "2028-09-28";

/// A day as the person reads it. Words that are no day stay as they are.
pub fn date_words(value: &str) -> String {
    Date::read(value).map_or_else(|| value.into(), Date::short_name)
}

/// The width of what is on a button: its picture and its whole label.
pub fn label_width(label: &str, has_icon: bool, theme: &Theme) -> i32 {
    let icon_w = if has_icon { theme.icon + 6.0 } else { 0.0 };
    text_width(theme.control, &theme.caps(label)) + px(icon_w)
}

fn button_size(label: &str, has_icon: bool, kind: ButtonKind, theme: &Theme) -> Size {
    let control_h = px(theme.control_h);
    let label_w = label_width(label, has_icon, theme);
    match kind {
        ButtonKind::Fix => Size { w: px(theme.fix_w(label)), h: px(theme.fix_h()) },
        _ if label.is_empty() && has_icon => {
            let side = px(theme.tool_size());
            Size { w: side, h: side }
        }
        ButtonKind::Plain => Size { w: label_w + PLAIN_MARGIN * 2, h: control_h },
        _ => Size { w: px(theme.button_w(label, has_icon)), h: control_h },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_another_app_makes_its_frame_tall() {
        let group = |children| UiNode::Group { label: "Letters".into(), children };
        let row = |id: &str| UiNode::Row {
            gives: Default::default(),
            gap: None,
            children: vec![UiNode::button(id, "Open", ButtonKind::Normal)],
        };
        let column = |id: &str| UiNode::Column { gap: None, children: vec![row(id)] };
        assert!(is_tall(&group(vec![column("os.part:call/letters:part_open")])));
        let table = UiNode::Row {
            gives: Default::default(),
            gap: None,
            children: vec![column("os.part:a/errors:show")],
        };
        assert!(is_tall(&group(vec![UiNode::text("Errors", TextStyle::Strong), table])));
        assert!(!is_tall(&group(vec![column("open")])));
    }
}
