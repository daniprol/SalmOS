//! The smaller widgets as characters: notices, tabs, bars, buttons and options.

use os_core::{ButtonKind, IconName};

use super::{Grid, columns_of, middle};
use crate::ui::draw::progress_share;
use crate::ui::icons::icon_name;
use crate::ui::layout::{NoticePart, Placed, TabsPart, numbers_of};
use crate::ui::rect::Rect;

/// The app, the title and the words of a notice, in a box.
pub(super) fn draw_notice(grid: &mut Grid, rect: Rect, part: &NoticePart) {
    grid.fill(rect, ' ');
    grid.frame(rect, '-');
    for (line, words) in [&part.app, &part.title].into_iter().chain(&part.text) {
        grid.text(line.x, middle(*line), words);
    }
}

/// The chosen tab is in brackets. An `x` closes one.
pub(super) fn draw_tabs(grid: &mut Grid, part: &TabsPart, labels: &[String], selected: usize) {
    for cross in &part.crosses {
        grid.text(cross.x, middle(*cross), "x");
    }
    for (index, (tab, label)) in part.tabs.iter().zip(labels).enumerate() {
        let label = if index == selected { format!("[{label}]") } else { format!(" {label} ") };
        grid.text(tab.x, middle(*tab), &label);
    }
}

/// `[###.....]`
pub(super) fn draw_progress(grid: &mut Grid, rect: Rect, value: f32, max: f32) {
    let cells = (columns_of(rect).count() as i32 - 2).max(0) as f32;
    let done = (cells * progress_share(value, max)).round() as usize;
    grid.field(rect, '[', &"#".repeat(done), '.', ']');
}

/// One bar for each column, as high as its share. Of several series only the first one fits.
pub(super) fn draw_chart(grid: &mut Grid, placed: &Placed) {
    let rect = placed.rect;
    let columns = columns_of(rect).count();
    let shares = numbers_of(&placed.node).map(|chart| chart.shares(columns)).unwrap_or_default();
    let shares = shares.into_iter().next().unwrap_or_default();
    let heights = "▁▂▃▄▅▆▇█".chars().collect::<Vec<_>>();
    let bar = |share: &f32| heights[(share * 7.0).round() as usize];
    grid.text(rect.x, middle(rect), &shares.iter().map(bar).collect::<String>());
}

/// `|===O-----|`
pub(super) fn draw_slider(grid: &mut Grid, rect: Rect, share: f32) {
    let cells = (columns_of(rect).count() as i32 - 3).max(0) as f32;
    let before = "=".repeat((cells * share).round() as usize);
    grid.field(rect, '|', &format!("{before}O"), '-', '|');
}

/// The first two letters of the icon's name, in parentheses when it can't be pressed.
pub(super) fn draw_icon_button(grid: &mut Grid, rect: Rect, icon: IconName, disabled: bool) {
    let name: String = icon_name(icon).chars().take(2).collect();
    let name = if disabled { format!("({name})") } else { format!("[{name}]") };
    grid.text(rect.x, middle(rect), &name);
}

/// `[Save]`, `(Save)` when it can't be pressed, and `<Save Tab>` for a suggestion.
pub(super) fn draw_button(
    grid: &mut Grid,
    rect: Rect,
    label: &str,
    kind: ButtonKind,
    disabled: bool,
) {
    let label = match (kind, disabled) {
        (ButtonKind::Fix, _) => label.to_string(),
        (ButtonKind::Ghost, _) => format!("<{label} Tab>"),
        (_, true) => format!("({label})"),
        (_, false) => format!("[{label}]"),
    };
    grid.text(rect.x, middle(rect), &label);
}

/// `(o)` for the chosen option.
pub(super) fn draw_radio(
    grid: &mut Grid,
    x: i32,
    boxes: &[Rect],
    options: &[String],
    selected: usize,
) {
    for (index, (option, label)) in boxes.iter().zip(options).enumerate() {
        let mark = if index == selected { 'o' } else { ' ' };
        grid.text(x, middle(*option), &format!("({mark}) {label}"));
    }
}
