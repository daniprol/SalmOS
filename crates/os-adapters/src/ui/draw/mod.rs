//! Boxes in, pixels out.
//!
//! - [`shapes`]: raised and sunken boxes, scroll bars.
//! - [`window`]: frames and title bars.
//! - [`containers`], [`content`], [`controls`], [`rows`]: one small function per widget.
//! - [`overlay`]: what is drawn on top: popups and the permission question.

mod containers;
mod content;
mod controls;
mod overlay;
mod rows;
mod shapes;
mod window;

pub use content::progress_share;
use os_core::theme::Color;
use os_core::theme::WallpaperKind;
use os_core::{Desktop, Theme, UiNode};

use super::canvas::Canvas;
use super::layout::{ALLOW, DENY, Placed, ScreenLayout, Surface, layout_desktop};
use super::view_state::{ViewState, WidgetKey};

/// Draws a desktop from scratch, filling the whole canvas.
pub fn paint(desktop: &Desktop, theme: &Theme, view: &ViewState, canvas: &mut Canvas) {
    let layout = layout_desktop(desktop, theme, view, canvas.width, canvas.height);
    paint_layout(&layout, theme, view, canvas);
}

/// Like [`paint`], for callers that also need the layout.
pub fn paint_layout(layout: &ScreenLayout, theme: &Theme, view: &ViewState, canvas: &mut Canvas) {
    let screen = canvas.bounds();
    canvas.set_clip(screen);
    if theme.wallpaper.kind == WallpaperKind::Dither {
        canvas.dither(screen, theme.colors.desktop, theme.colors.desktop_alt);
    } else {
        canvas.rect(screen, theme.colors.desktop);
    }
    draw_all(canvas, theme, view, &layout.icons, false);
    for boxes in &layout.windows {
        let Some(frame) = boxes.first() else { continue };
        if matches!(&*frame.node, UiNode::Window { modal: true, .. }) {
            canvas.set_clip(screen);
            canvas.dim(screen);
        }
        draw_all(canvas, theme, view, boxes, layout.focused == Some(frame.window));
    }
    draw_all(canvas, theme, view, &layout.bar, false);
    if !layout.permission.is_empty() {
        canvas.set_clip(screen);
        canvas.dim(screen);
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
}

/// While a question is open, the keyboard is on one of its answers: on Deny, until the person
/// moves it.
fn with_answer_focused(view: &ViewState, layout: &ScreenLayout) -> ViewState {
    let question = layout.permission.first().map_or("", |frame| frame.window);
    let mut view = view.clone();
    if !view.is_focused(question, ALLOW) {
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
            canvas.dotted(placed.rect.inset(-2), theme.colors.agent);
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
        UiNode::Window { .. } => window::window(canvas, theme, placed, active),
        UiNode::Row { .. } => containers::menu_bar(canvas, theme, placed),
        UiNode::SplitPane { .. } => containers::split_pane(canvas, theme, placed),
        UiNode::Group { label, .. } => containers::group(canvas, theme, placed, label),
        UiNode::Scroll { .. } => containers::scroll(canvas, theme, placed),
        UiNode::Tabs { labels, selected_index, .. } => {
            containers::tabs(canvas, theme, view, placed, labels, *selected_index);
        }

        UiNode::Text { content, style } => content::text(canvas, theme, placed, content, *style),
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

        UiNode::Button { label, kind, disabled, .. } => {
            controls::button(canvas, theme, view, placed, label, *kind, *disabled);
        }
        UiNode::Input { placeholder, .. } => controls::input(canvas, theme, placed, placeholder),
        UiNode::MagicBar { hint, busy, .. } => {
            controls::magic_bar(canvas, theme, placed, hint, *busy);
        }
        UiNode::Checkbox { label, checked, .. } => {
            controls::checkbox(canvas, theme, view, placed, label, *checked);
        }
        UiNode::Radio { options, selected_index, .. } => {
            controls::radio(canvas, theme, view, placed, options, *selected_index);
        }
        UiNode::Select { options, selected_index, .. } => {
            let chosen = options.get(*selected_index).map_or("", String::as_str);
            controls::select(canvas, theme, view, placed, chosen);
        }
        UiNode::Menu { label, .. } => controls::menu(canvas, theme, view, placed, label),
        UiNode::List { items, selected_index, .. } => {
            rows::list(canvas, theme, view, placed, items, *selected_index);
        }
        UiNode::Table { headers, rows, selected_index, .. } => {
            rows::table(canvas, theme, view, placed, headers, rows, *selected_index);
        }
        UiNode::Column { .. } | UiNode::Permission { .. } => {}
    }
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
