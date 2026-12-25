//! Boxes in, pixels out.
//!
//! - [`shapes`]: raised and sunken boxes, scroll bars.
//! - [`window`]: frames and title bars.
//! - [`containers`], [`content`], [`buttons`], [`inputs`], [`slider`], [`rows`], [`words`],
//!   [`terminal`]: one small function per widget.
//! - [`preview`]: a small desktop in another theme.
//! - [`smooth`]: what Smooth themes draw differently.
//! - [`taskbar`], [`agent_box`]: what only the OS shows.
//! - [`overlay`]: what is drawn on top: popups and the permission question.

mod agent_box;
mod buttons;
mod containers;
mod content;
mod inputs;
mod overlay;
mod preview;
mod rows;
mod shapes;
mod slider;
mod smooth;
mod taskbar;
mod terminal;
mod window;
mod words;

pub use content::progress_share;
use os_core::theme::Color;
use os_core::{Desktop, Theme, UiNode};

use super::agent_box::{ASK, WIDGET, WINDOW};
use super::canvas::Canvas;
use super::layout::{
    ALLOW, ALWAYS, DENY, Parts, Placed, ScreenLayout, Surface, is_window_button, layout_desktop,
};
use super::themes::is_smooth;
use super::view_state::{DESKTOP, ViewState, WidgetKey};

/// Draws a desktop from scratch, filling the whole canvas.
pub fn paint(desktop: &Desktop, theme: &Theme, view: &ViewState, canvas: &mut Canvas) {
    let layout = layout_desktop(desktop, theme, view, canvas.width, canvas.height);
    paint_layout(&layout, theme, view, canvas);
}

/// Like [`paint`], for callers that also need the layout.
pub fn paint_layout(layout: &ScreenLayout, theme: &Theme, view: &ViewState, canvas: &mut Canvas) {
    let screen = canvas.bounds();
    canvas.begin(theme);
    draw_all(canvas, theme, view, &layout.icons, false);
    for boxes in &layout.windows {
        let Some(frame) = boxes.first() else { continue };
        if matches!(&*frame.node, UiNode::Window { modal: true, .. }) {
            canvas.set_clip(screen);
            canvas.dim(screen);
        }
        draw_all(canvas, theme, view, boxes, layout.focused == Some(frame.window));
        window::agent_marks(canvas, theme, layout, frame);
    }
    if let Some(suggestion) = layout.suggestion.first() {
        canvas.set_clip(suggestion.clip);
        agent_box::suggestion_ground(canvas, theme, suggestion.rect);
        draw_all(canvas, theme, view, &layout.suggestion, false);
    }
    draw_all(canvas, theme, view, &layout.bar, false);
    draw_all(canvas, &Theme { glass: 100, ..theme.clone() }, view, &layout.agent_box, false);
    if !layout.permission.is_empty() {
        canvas.set_clip(screen);
        canvas.dim(screen);
        // Nothing shows through the question.
        let theme = &Theme { glass: 100, ..theme.clone() };
        // The hazard band replaces the separator.
        let is_drawn = |placed: &&Placed| !matches!(&*placed.node, UiNode::Separator);
        let boxes = layout.permission.iter().filter(is_drawn);
        draw_all(canvas, theme, &with_answer_focused(view, layout), boxes, true);
        overlay::hazard_band(canvas, theme, &layout.permission);
    }
    canvas.set_clip(screen);
    if let Some(popup) = &layout.popup {
        overlay::popup(canvas, theme, popup);
    }
    if let Some(tooltip) = &layout.tooltip {
        overlay::tooltip(canvas, theme, tooltip);
    }
}

/// While a question is open, the keyboard is on one of its answers: on Deny, until the person
/// moves it.
fn with_answer_focused(view: &ViewState, layout: &ScreenLayout) -> ViewState {
    let question = layout.permission.first().map_or("", |frame| frame.window);
    let mut view = view.clone();
    if !view.is_focused(question, ALLOW) && !view.is_focused(question, ALWAYS) {
        view.focus = Some(WidgetKey::new(question, DENY));
    }
    view
}

fn draw_all<'l, 'a: 'l>(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    boxes: impl IntoIterator<Item = &'l Placed<'a>>,
    active: bool,
) {
    for placed in boxes {
        canvas.set_clip(placed.clip);
        if canvas.clip().w == 0 {
            continue;
        }
        draw_widget(canvas, theme, view, placed, active);
        if let (Some(id), Some(pointed)) = (placed.id(), &view.pointed)
            && pointed.is(placed.window, id)
        {
            let around = placed.rect.inset(-2);
            if is_smooth(theme) {
                canvas.dashed_ring(around, smooth::field_radius(theme), 1.5, theme.colors.agent);
            } else {
                canvas.dotted(around, theme.colors.agent);
            }
        }
    }
}

fn draw_widget(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    active: bool,
) {
    match &*placed.node {
        UiNode::Window { .. } => window::window(canvas, theme, view, placed, active),
        UiNode::Row { .. } if placed.window.is_empty() => taskbar::ground(canvas, theme, placed),
        UiNode::Row { .. } => containers::menu_bar(canvas, theme, placed),
        UiNode::SplitPane { .. } => containers::split_pane(canvas, theme, placed),
        UiNode::Group { label, .. } => containers::group(canvas, theme, placed, label),
        UiNode::Scroll { .. } => containers::scroll(canvas, theme, placed),
        UiNode::Tabs { labels, selected_index, .. } => {
            containers::tabs(canvas, theme, view, placed, labels, *selected_index);
        }

        UiNode::Text { content, style, .. } => match &placed.parts {
            Parts::Fragments(pieces) => {
                words::text(canvas, theme, placed, pieces, content, *style);
            }
            _ => content::text(canvas, theme, placed, content, *style),
        },
        UiNode::Link { label, style, .. } => {
            words::link(canvas, theme, view, placed, label, *style);
        }
        UiNode::Icon { name, label, .. } => {
            content::icon(canvas, theme, view, placed, *name, label);
        }
        UiNode::Progress { value, max } => {
            content::progress(canvas, theme, placed.rect, *value, *max);
        }
        UiNode::Separator => content::separator(canvas, theme, placed.rect),
        UiNode::BitmapBox { w, pixels, .. } => {
            content::bitmap(canvas, theme, placed.rect, *w, pixels);
        }

        UiNode::Button { id, .. } => match id.as_str() {
            ASK if placed.window == DESKTOP => taskbar::ask_button(canvas, theme, view, placed),
            WINDOW | WIDGET if placed.window == DESKTOP => {
                agent_box::chip(canvas, theme, view, placed);
            }
            _ if placed.window.is_empty() && is_window_button(&placed.node) => {
                taskbar::window_button(canvas, theme, view, placed);
            }
            _ => buttons::button(canvas, theme, view, placed),
        },
        UiNode::Input { placeholder, .. } => {
            inputs::input(canvas, theme, view, placed, placeholder);
        }
        UiNode::Checkbox { label, checked, .. } => {
            buttons::checkbox(canvas, theme, view, placed, label, *checked);
        }
        UiNode::Radio { options, selected_index, .. } => {
            buttons::radio(canvas, theme, view, placed, options, *selected_index);
        }
        UiNode::Select { options, selected_index, .. } => {
            let chosen = options.get(*selected_index).map_or("", String::as_str);
            inputs::select(canvas, theme, view, placed, chosen);
        }
        UiNode::Slider { .. } => slider::slider(canvas, theme, view, placed),
        UiNode::Menu { label, .. } => inputs::menu(canvas, theme, view, placed, label),
        UiNode::List { items, selected_index, .. } => {
            rows::list(canvas, theme, view, placed, items, *selected_index);
        }
        UiNode::Table { headers, rows, selected_index, .. } => {
            rows::table(canvas, theme, view, placed, headers, rows, *selected_index);
        }
        UiNode::Column { .. } => agent_box::ground(canvas, theme, view, placed),
        UiNode::Terminal { .. } => terminal::terminal(canvas, theme, view, placed),
        UiNode::Preview { .. } => preview::preview(canvas, theme, view, placed),
        UiNode::Grid { .. } | UiNode::Flow { .. } | UiNode::Permission { .. } => {}
    }
}

fn is_focused(view: &ViewState, placed: &Placed) -> bool {
    placed.id().is_some_and(|id| view.is_focused(placed.window, id))
}

fn is_hovered(view: &ViewState, placed: &Placed) -> bool {
    placed.id().is_some_and(|id| view.is_hovered(placed.window, id))
}

fn is_pressed(view: &ViewState, placed: &Placed) -> bool {
    placed.id().is_some_and(|id| view.is_pressed(placed.window, id))
}

/// The color of plain text on a surface.
fn ink(theme: &Theme, surface: Surface) -> Color {
    match surface {
        Surface::Desktop => theme.colors.desktop_text,
        Surface::Face => theme.colors.text,
        Surface::MenuBar => theme.colors.menu_text,
        Surface::Field => theme.colors.field_text,
    }
}
