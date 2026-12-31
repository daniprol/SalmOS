//! What is under the mouse. It looks only at the boxes from the layout, so it always agrees
//! with what is drawn.

use os_core::{ButtonKind, GIVING_ROW, Spot, UiNode};
use os_look::widgets::Act;

use super::agent_box::ANSWER;
use super::draw::picture_place;
use super::events::find::selected_rows;
use super::layout::{
    ALLOW, ALWAYS, DENY, DocumentPart, FeedSpot, MarkBox, Parts, Placed, ScreenLayout, ScrollArea,
    WindowPart, numbers_of,
};
use super::rect::Rect;
use super::view_state::{ChartSpot, DESKTOP, ViewState, WINDOW_BODY, WidgetKey};

/// Which part of a document the mouse is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentSide {
    Inside,
    /// The number of a line, which selects the whole line.
    Numbers,
    /// The name of a column.
    Heads,
    /// The right edge of this column, which makes it wider.
    Edge(usize),
    /// The corner of the selected cells, which goes on with them in others.
    Handle,
}

impl DocumentSide {
    fn at(part: &DocumentPart, x: i32, y: i32) -> Self {
        if part.numbers.contains(x, y) {
            return DocumentSide::Numbers;
        }
        let Some(sheet) = &part.sheet else { return DocumentSide::Inside };
        if sheet.heads.contains(x, y) {
            return sheet.edge_at(x).map_or(DocumentSide::Heads, DocumentSide::Edge);
        }
        let is_handle = part.view.contains(x, y)
            && part.handle().is_some_and(|handle| handle.inset(-2).contains(x, y));
        if is_handle { DocumentSide::Handle } else { DocumentSide::Inside }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    /// An answer to the permission question.
    Answer(&'static str),
    /// A window in the window switcher.
    Tile(usize),
    /// An item of the open menu or select.
    PopupItem {
        owner: WidgetKey,
        index: usize,
    },
    TitleButton {
        window: String,
        action: Act,
    },
    TitleBar {
        window: String,
    },
    /// The bottom right corner, for changing the size.
    ResizeCorner {
        window: String,
    },
    /// A button, a link or a preview of a theme.
    Button(WidgetKey),
    Icon(WidgetKey),
    /// The closed menu or select.
    Opener(WidgetKey),
    Checkbox {
        key: WidgetKey,
        checked: bool,
    },
    /// A row of a list or table, a radio option, or a tab.
    Item {
        key: WidgetKey,
        index: usize,
    },
    /// The cross of a tab.
    Cross {
        key: WidgetKey,
        index: usize,
    },
    /// A bar or a point of a chart, and which one of its series.
    Chart {
        /// `None` when no app listens.
        key: Option<WidgetKey>,
        spot: ChartSpot,
        series: usize,
    },
    /// The line between the two sides of a `SplitPane`.
    Line(WidgetKey),
    /// Below or above the rows of a list or table in which several can be selected.
    BesideRows(WidgetKey),
    /// A row of a feed.
    FeedRow {
        key: WidgetKey,
        index: usize,
        spot: FeedSpot,
    },
    Slider(WidgetKey),
    /// A `Row` that has something for other windows, beside its buttons.
    Given(WidgetKey),
    /// An input, and the caret position closest to the mouse.
    Input {
        key: WidgetKey,
        position: usize,
    },
    /// A terminal, and the place in its text that is closest to the mouse.
    Terminal {
        key: WidgetKey,
        at: usize,
    },
    /// A conversation, and the place in its text that is closest to the mouse.
    ChatLog {
        key: WidgetKey,
        at: usize,
    },
    /// A document, and the place in it that is closest to the mouse.
    Document {
        key: WidgetKey,
        at: Spot,
        side: DocumentSide,
    },
    /// The picture of a web page, and the pixel of it that is under the mouse.
    Picture {
        key: WidgetKey,
        at: (i32, i32),
    },
    ScrollBar {
        key: WidgetKey,
        part: BarPart,
    },
    /// Any other place on a window.
    Window {
        window: String,
    },
    /// Behind a dialog, or a place that does nothing.
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarPart {
    ArrowUp,
    ArrowDown,
    AboveThumb,
    BelowThumb,
    Thumb,
}

/// What a click at this point means. `None` on the empty desktop.
pub fn hit(layout: &ScreenLayout, x: i32, y: i32) -> Option<Hit> {
    if let Some(switcher) = &layout.switcher {
        let tile = switcher.tiles.iter().position(|tile| tile.rect.contains(x, y));
        return Some(tile.map_or(Hit::Blocked, Hit::Tile));
    }
    if layout.shortcut_list.is_some() {
        return Some(Hit::Blocked);
    }
    if let Some(popup) = &layout.popup
        && popup.rect.contains(x, y)
    {
        let item = popup.items.iter().position(|item| item.rect.contains(x, y));
        return Some(match item {
            Some(index) if popup.items[index].can_choose() => {
                Hit::PopupItem { owner: popup.owner.clone(), index }
            }
            _ => Hit::Blocked,
        });
    }
    let layer = layer_at(layout, x, y)?;
    let found = layer.iter().rev().filter(|placed| shows_at(placed, x, y));
    if !layout.permission.is_empty() {
        return Some(
            found.filter_map(|placed| answer(placed, x, y)).next().unwrap_or(Hit::Blocked),
        );
    }
    let Some((frame, part)) = window_of(layer) else {
        let in_box = matches!(layer.first(), Some(Placed { parts: Parts::AgentBox(_), .. }));
        let widget = found.filter_map(|placed| hit_widget(placed, x, y)).next();
        return widget.or(in_box.then_some(Hit::Blocked));
    };
    let window = frame.window.to_string();
    if !part.contains(x, y) && !part.grip.contains(x, y) {
        return Some(Hit::Blocked);
    }
    if let Some((action, _)) = part.buttons.iter().find(|(_, target)| target.contains(x, y)) {
        return Some(Hit::TitleButton { window, action: *action });
    }
    if part.title_bar.contains(x, y) {
        return Some(Hit::TitleBar { window });
    }
    if part.grip.contains(x, y) {
        return Some(Hit::ResizeCorner { window });
    }
    // It is narrow, so it comes before what is at both sides.
    if let Some(line) = layer.iter().rev().find_map(|placed| line_at(placed, x, y)) {
        return Some(line);
    }
    Some(
        found
            .filter_map(|placed| hit_widget(placed, x, y).or_else(|| given_row(frame, placed)))
            .next()
            .unwrap_or(Hit::Window { window }),
    )
}

/// Remembers what is under the mouse, so that it is highlighted. `hit` is the answer of [`hit`]
/// for the mouse.
pub fn hover(view: &mut ViewState, layout: &ScreenLayout, hit: Option<&Hit>) {
    view.hovered = match hit {
        Some(Hit::Button(key) | Hit::Icon(key) | Hit::Opener(key) | Hit::Slider(key)) => {
            Some(key.clone())
        }
        Some(
            Hit::Checkbox { key, .. }
            | Hit::Item { key, .. }
            | Hit::Cross { key, .. }
            | Hit::BesideRows(key)
            | Hit::FeedRow { key, .. }
            | Hit::Input { key, .. }
            | Hit::Terminal { key, .. }
            | Hit::ChatLog { key, .. }
            | Hit::Document { key, .. },
        ) => Some(key.clone()),
        Some(Hit::Answer(answer)) => {
            layout.permission.first().map(|frame| WidgetKey::new(frame.window, *answer))
        }
        _ => None,
    };
    view.hovered_item = match hit {
        Some(
            Hit::Item { index, .. } | Hit::PopupItem { index, .. } | Hit::FeedRow { index, .. },
        ) => Some(*index),
        _ => None,
    };
    view.hovered_cross = match hit {
        Some(Hit::Cross { index, .. }) => Some(*index),
        _ => None,
    };
    view.hovered_line = match hit {
        Some(Hit::Line(key)) => Some(key.clone()),
        _ => None,
    };
    view.chart = match hit {
        Some(Hit::Chart { spot, .. }) => Some(*spot),
        _ => None,
    };
    view.hovered_spot = match hit {
        Some(Hit::FeedRow { spot, .. }) => Some(*spot),
        _ => None,
    };
    view.hovered_title = match hit {
        Some(Hit::TitleButton { window, action }) => Some((window.clone(), *action)),
        _ => None,
    };
}

/// The quiet buttons in the rows under the mouse.
pub fn quiet_at(layout: &ScreenLayout, x: i32, y: i32) -> Vec<WidgetKey> {
    let rows = layer_at(layout, x, y)
        .unwrap_or_default()
        .iter()
        .filter(|placed| shows_at(placed, x, y) && matches!(&*placed.node, UiNode::Row { .. }));
    let buttons = rows.flat_map(|row| {
        let quiet = row.node.children().into_iter().filter_map(|child| match child {
            UiNode::Button { id, kind: ButtonKind::Quiet, .. } => Some(id.clone()),
            _ => None,
        });
        quiet.map(|id| WidgetKey::new(row.window, id)).collect::<Vec<_>>()
    });
    buttons.collect()
}

/// The innermost part under the mouse that the wheel can scroll.
pub fn scroll_at<'l>(
    layout: &'l ScreenLayout,
    x: i32,
    y: i32,
) -> Option<(WidgetKey, &'l ScrollArea)> {
    layer_at(layout, x, y)?.iter().rev().filter(|placed| shows_at(placed, x, y)).find_map(
        |placed| {
            let area = placed.scroll_area()?;
            (area.max > 0 && area.view.contains(x, y)).then(|| (scroll_key(placed), area))
        },
    )
}

/// The mark of an agent under the mouse. One with a doubt comes before the one around it.
pub fn mark_at<'l, 'a>(layout: &'l ScreenLayout<'a>, x: i32, y: i32) -> Option<&'l MarkBox<'a>> {
    let (frame, _) = window_of(layer_at(layout, x, y)?)?;
    layout.marks.iter().rev().find(|mark| mark.window == frame.window && mark.has(x, y))
}

/// The innermost widget with an id under the mouse, for pointing the agent at it.
pub fn widget_at(layout: &ScreenLayout, x: i32, y: i32) -> Option<WidgetKey> {
    let mut widgets = layer_at(layout, x, y)?.iter().rev().filter(|placed| shows_at(placed, x, y));
    widgets.find(|placed| placed.id().is_some()).map(key)
}

/// The boxes that the mouse can reach here: those of the front window, unless the permission
/// question or a dialog is in the way.
fn layer_at<'l, 'a>(layout: &'l ScreenLayout<'a>, x: i32, y: i32) -> Option<&'l [Placed<'a>]> {
    if !layout.permission.is_empty() {
        return Some(&layout.permission);
    }
    if layout.agent_box.first().is_some_and(|ground| ground.rect.contains(x, y)) {
        return Some(&layout.agent_box);
    }
    if layout.notices.iter().any(|notice| notice.rect.contains(x, y)) {
        return Some(&layout.notices);
    }
    if layout.bar.first().is_some_and(|bar| bar.rect.contains(x, y)) {
        return Some(&layout.bar);
    }
    if layout.dock.first().is_some_and(|dock| dock.rect.contains(x, y)) {
        return Some(&layout.dock);
    }
    let window = layout.windows.iter().rev().find(|window| {
        window_of(window).is_some_and(|(frame, part)| {
            let is_modal = matches!(&*frame.node, UiNode::Window { modal: true, .. });
            is_modal || part.contains(x, y) || part.grip.contains(x, y)
        })
    });
    let icon = || layout.icons.iter().any(|icon| icon.rect.contains(x, y)).then_some(&layout.icons);
    window.or_else(icon).map(Vec::as_slice)
}

fn window_of<'l, 'a>(layer: &'l [Placed<'a>]) -> Option<(&'l Placed<'a>, &'l WindowPart)> {
    let frame = layer.first()?;
    match &frame.parts {
        Parts::Window(part) => Some((frame, part)),
        _ => None,
    }
}

fn shows_at(placed: &Placed, x: i32, y: i32) -> bool {
    placed.rect.contains(x, y) && placed.clip.contains(x, y)
}

fn key(placed: &Placed) -> WidgetKey {
    WidgetKey::new(placed.window, placed.id().unwrap_or_default())
}

fn scroll_key(placed: &Placed) -> WidgetKey {
    match placed.parts {
        Parts::Window(_) => WidgetKey::new(placed.window, WINDOW_BODY),
        Parts::AgentBox(_) => WidgetKey::new(DESKTOP, ANSWER),
        _ => key(placed),
    }
}

fn answer(placed: &Placed, x: i32, y: i32) -> Option<Hit> {
    match hit_widget(placed, x, y)? {
        Hit::Button(key) => {
            [DENY, ALLOW, ALWAYS].into_iter().find(|it| key.widget == *it).map(Hit::Answer)
        }
        bar @ Hit::ScrollBar { .. } => Some(bar),
        _ => None,
    }
}

/// A place on the screen as a pixel of the picture that is at `place`.
pub fn pixel_at(placed: &Placed, place: Rect, x: i32, y: i32) -> Option<(i32, i32)> {
    let UiNode::BitmapBox { w, .. } = *placed.node else { return None };
    let zoom = f64::from(w) / f64::from(place.w);
    let pixel = |at: i32| (f64::from(at) * zoom) as i32;
    Some((pixel(x - place.x), pixel(y - place.y)))
}

fn hit_widget(placed: &Placed, x: i32, y: i32) -> Option<Hit> {
    let on_bar = placed.scroll_area().filter(|area| area.max > 0 && area.bar.contains(x, y));
    if let Some(area) = on_bar {
        return Some(Hit::ScrollBar { key: scroll_key(placed), part: bar_part(area, y) });
    }
    let item = |index| Hit::Item { key: key(placed), index };
    match (&*placed.node, &placed.parts) {
        (UiNode::Link { .. }, Parts::Fragments(pieces)) => {
            let is_on = pieces.iter().any(|piece| piece.rect.contains(x, y));
            is_on.then(|| Hit::Button(key(placed)))
        }
        (UiNode::Button { disabled: false, .. }, _) => Some(Hit::Button(key(placed))),
        (UiNode::Icon { .. }, _) => Some(Hit::Icon(key(placed))),
        (UiNode::Preview { .. }, _) => Some(Hit::Button(key(placed))),
        (UiNode::Menu { .. } | UiNode::Select { .. } | UiNode::DateInput { .. }, _) => {
            Some(Hit::Opener(key(placed)))
        }
        (UiNode::Chart { id, .. }, Parts::Chart(plot)) => {
            let chart = numbers_of(&placed.node)?;
            let (index, series) = chart.at((*plot).into(), x as f32, y as f32)?;
            let spot = ChartSpot { chart: placed.rect, index, at: (x, y) };
            Some(Hit::Chart { key: (!id.is_empty()).then(|| key(placed)), spot, series })
        }
        (_, Parts::Tabs(part)) => {
            let on = |boxes: &[Rect]| boxes.iter().position(|it| it.contains(x, y));
            let cross = on(&part.crosses).map(|index| Hit::Cross { key: key(placed), index });
            cross.or_else(|| on(&part.tabs).map(item))
        }
        (UiNode::Checkbox { checked, .. }, _) => {
            Some(Hit::Checkbox { key: key(placed), checked: *checked })
        }
        (UiNode::Slider { .. }, _) => Some(Hit::Slider(key(placed))),
        (UiNode::BitmapBox { id, .. }, _) if !id.is_empty() => {
            let place = picture_place(placed).filter(|place| place.contains(x, y))?;
            Some(Hit::Picture { key: key(placed), at: pixel_at(placed, place, x, y)? })
        }
        (_, Parts::TextArea(text)) => {
            Some(Hit::Input { key: key(placed), position: text.position_at(x, y) })
        }
        (_, Parts::Terminal(part)) => {
            Some(Hit::Terminal { key: key(placed), at: part.position_at(x, y) })
        }
        (_, Parts::ChatLog(part)) => {
            Some(Hit::ChatLog { key: key(placed), at: part.position_at(x, y) })
        }
        (_, Parts::Document(part)) => Some(Hit::Document {
            key: key(placed),
            at: part.spot_at(x, y),
            side: DocumentSide::at(part, x, y),
        }),
        (_, Parts::Rows(part)) if part.view.contains(x, y) => {
            let row = part.rows.iter().find(|(_, row)| row.contains(x, y));
            row.map(|(index, _)| item(*index)).or_else(|| beside_rows(placed))
        }
        (_, Parts::Rows(part)) if !part.header.contains(x, y) => beside_rows(placed),
        (_, Parts::Feed(part)) => {
            part.at(x, y).map(|(index, spot)| Hit::FeedRow { key: key(placed), index, spot })
        }
        (_, Parts::Options(options)) => {
            options.iter().position(|option| option.contains(x, y)).map(item)
        }
        _ => None,
    }
}

fn given_row(frame: &Placed, placed: &Placed) -> Option<Hit> {
    if !matches!(&*placed.node, UiNode::Row { gives, .. } if !gives.is_empty()) {
        return None;
    }
    let rows = frame.node.giving_rows();
    let number = rows.iter().position(|row| std::ptr::eq(*row, &*placed.node))?;
    Some(Hit::Given(WidgetKey::new(placed.window, format!("{GIVING_ROW}{number}"))))
}

fn line_at(placed: &Placed, x: i32, y: i32) -> Option<Hit> {
    let Parts::Split(part) = &placed.parts else { return None };
    let is_on = placed.clip.contains(x, y) && part.is_on_line(x, y);
    is_on.then(|| Hit::Line(WidgetKey::new(placed.window, &*part.name)))
}

fn beside_rows(placed: &Placed) -> Option<Hit> {
    selected_rows(&placed.node).map(|_| Hit::BesideRows(key(placed)))
}

fn bar_part(area: &ScrollArea, y: i32) -> BarPart {
    if y < area.run.y {
        BarPart::ArrowUp
    } else if y >= area.run.bottom() {
        BarPart::ArrowDown
    } else if y < area.thumb.y {
        BarPart::AboveThumb
    } else if y >= area.thumb.bottom() {
        BarPart::BelowThumb
    } else {
        BarPart::Thumb
    }
}
