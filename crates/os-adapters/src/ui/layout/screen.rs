//! The layout of the whole desktop: icons, windows, the taskbar, the agent box and the permission
//! question.

use os_core::{Desktop, IconName, UiNode, WindowSign, to_translate, tr};
use os_look::Theme;
use os_look::widgets::title_mark;

use super::agent_box::agent_box;
use super::content::window_height;
use super::icons::{CarriedPart, carried, dock, icon_slots, icons};
use super::notices::notices;
use super::permission::permission;
use super::place::{Inside, Placer};
use super::popup::{Popup, context_popup, popup_of};
use super::shortcut_list::{ShortcutList, shortcut_list};
use super::size::natural_size;
use super::switcher::{SwitcherPart, switcher};
use super::taskbar::{taskbar, window_of_button, work_area};
use super::tooltip::{Tooltip, chart_tip, tooltip_of};
use super::window::{WindowPart, sign_height, split_content};
use super::{Parts, Placed, Surface, add_own};
use crate::ui::agent_box::asked_about;
use crate::ui::at_work::worked_on;
use crate::ui::card::covering;
use crate::ui::icons::sign;
use crate::ui::rect::Rect;
use crate::ui::view_state::ViewState;

/// For a window that does not say how wide it is.
const WINDOW_W: i32 = 480;
/// Coordinates beyond this are mistakes, and would overflow.
const FAR: i32 = 20_000;
const TRIAL: &str = to_translate("Trial with practice files. Yours are out of reach");
/// The id of the mark in the title of an app that an agent changed, see [`Desktop::changed`].
pub const CHANGED_MARK: &str = "os.changed";
/// Between the links of a sign.
const LINK_GAP: i32 = 14;

/// Every box on the screen, from back to front in the order of the fields.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLayout<'a> {
    pub width: i32,
    pub height: i32,
    /// The space for windows.
    pub area: Rect,
    pub icons: Vec<Placed<'a>>,
    /// One list per window. The first box is the window itself.
    pub windows: Vec<Vec<Placed<'a>>>,
    /// The agent's suggestion for the front window, at its corner.
    pub suggestion: Vec<Placed<'a>>,
    /// The taskbar. The first box is the bar itself.
    pub bar: Vec<Placed<'a>>,
    /// The apps at the bottom, in themes that have a dock. The first box is its ground.
    pub dock: Vec<Placed<'a>>,
    /// What apps tell the person, in the corner.
    pub notices: Vec<Placed<'a>>,
    /// The first box is the ground of the agent box. Empty while it is closed.
    pub agent_box: Vec<Placed<'a>>,
    /// The permission question, when there is one: a window too. It blocks everything else.
    pub permission: Vec<Placed<'a>>,
    /// The icon of each window, by the id of the window.
    icon_names: Vec<(&'a str, IconName)>,
    /// One place for each icon of the desktop, there or in the dock, in their order.
    pub icon_slots: Vec<Rect>,
    pub popup: Option<Popup>,
    /// The window switcher. It is on top of everything, like the list of all shortcuts.
    pub switcher: Option<SwitcherPart>,
    pub shortcut_list: Option<ShortcutList>,
    pub tooltip: Option<Tooltip>,
    /// What the mouse carries. It can't be hit.
    pub carried: Option<CarriedPart<'a>>,
    /// The id of the window that has the keyboard.
    pub focused: Option<&'a str>,
    /// The window that a request would be about, while the person writes one.
    pub asked_about: Option<&'a str>,
    /// The windows that agents work on.
    pub worked_on: Vec<&'a str>,
}

impl<'a> ScreenLayout<'a> {
    pub fn all(&self) -> impl Iterator<Item = &Placed<'a>> {
        let windows = self.windows.iter().flatten();
        self.icons
            .iter()
            .chain(windows)
            .chain(&self.suggestion)
            .chain(&self.bar)
            .chain(&self.dock)
            .chain(&self.notices)
            .chain(&self.agent_box)
            .chain(&self.permission)
    }

    /// The icon of the app that a window belongs to.
    pub fn icon_of(&self, window: &str) -> IconName {
        let known = self.icon_names.iter().find(|(id, _)| *id == window);
        known.map_or(IconName::File, |(_, icon)| *icon)
    }

    /// Where a widget is.
    pub fn find(&self, window: &str, widget: &str) -> Option<&Placed<'a>> {
        self.all().find(|placed| placed.window == window && placed.id() == Some(widget))
    }
}

pub fn layout_desktop<'a>(
    desktop: &'a Desktop,
    theme: &Theme,
    view: &ViewState,
    width: i32,
    height: i32,
) -> ScreenLayout<'a> {
    let screen = Rect::new(0, 0, width.min(FAR), height.min(FAR));
    let area = work_area(theme, screen.w, screen.h);
    let windows = desktop.windows.iter().map(|node| {
        let mut boxes = window(node, sign_of(node, desktop), theme, view, screen, area);
        let mark = boxes.first().and_then(|frame| mark_of(frame, desktop, theme));
        boxes.extend(mark);
        boxes
    });
    let windows: Vec<_> = windows.collect();
    let question = covering(desktop);
    let is_writing = view.is_asking() && question.is_none();
    let asked_about = asked_about(desktop, view).filter(|_| is_writing);
    let slots = icon_slots(desktop.icons.len(), theme, area);
    let dock = dock(desktop, theme, view, screen);
    let icons = icons(&desktop.icons, &slots, theme, view, area);
    let slots = if slots.is_empty() { dock.slots } else { slots };
    let mut layout = ScreenLayout {
        width: screen.w,
        height: screen.h,
        area,
        icons,
        suggestion: suggestion(desktop, &windows, theme, view, area),
        windows,
        bar: taskbar(desktop, theme, view, screen),
        dock: dock.placed,
        carried: carried(desktop, &slots, theme, view, screen),
        icon_slots: slots,
        notices: notices(desktop, theme, area),
        agent_box: agent_box(desktop, theme, view, screen, area),
        permission: Vec::new(),
        icon_names: icon_names(desktop),
        popup: None,
        switcher: None,
        shortcut_list: None,
        tooltip: None,
        focused: desktop.focused.as_deref(),
        asked_about: asked_about.and_then(UiNode::id),
        worked_on: worked_on(desktop),
    };
    if let Some(question) = question {
        layout.permission = permission(question, theme, view, screen);
    } else if let Some(open) = &view.switcher {
        layout.switcher = Some(switcher(open, desktop, &layout, theme));
    } else if view.shows_shortcuts {
        layout.shortcut_list = Some(shortcut_list(&desktop.shortcuts, theme, screen));
    } else if let Some(open) = &view.open {
        layout.popup = layout
            .find(&open.window, &open.widget)
            .and_then(|owner| popup_of(owner, view, theme, screen));
    } else if let Some(menu) = &view.context {
        layout.popup = context_popup(menu, desktop, view, &layout, theme);
    } else if let Some(spot) = &view.chart {
        layout.tooltip = chart_tip(spot, &layout, theme, screen);
    } else if let Some(key) = &view.tip {
        let button = layout.find(&key.window, &key.widget);
        layout.tooltip = button.and_then(|button| tooltip_of(button, theme, screen));
    }
    layout
}

/// The taskbar knows the icons of the windows.
fn icon_names(desktop: &Desktop) -> Vec<(&str, IconName)> {
    let buttons = desktop.bar.iter().flat_map(UiNode::children);
    let names = buttons.filter_map(|button| match button {
        UiNode::Button { icon: Some(icon), .. } => Some((window_of_button(button)?, *icon)),
        _ => None,
    });
    names.collect()
}

/// Half on the frame of the front window, near its corner. While the agent box is open, it is in
/// there.
fn suggestion<'a>(
    desktop: &'a Desktop,
    windows: &[Vec<Placed<'a>>],
    theme: &Theme,
    view: &ViewState,
    area: Rect,
) -> Vec<Placed<'a>> {
    let front = desktop.focused.as_deref().filter(|_| !view.agent_box.open);
    let front = front.and_then(|id| {
        let mut both = desktop.windows.iter().zip(windows);
        both.find(|(node, _)| node.id() == Some(id))
    });
    let Some((UiNode::Window { id, children, .. }, boxes)) = front else { return Vec::new() };
    let (Some(node), Some(frame)) = (split_content(children).suggestion, boxes.first()) else {
        return Vec::new();
    };
    let size = natural_size(node, area.w, theme);
    let w = size.w.min(area.w);
    let x = (frame.rect.right() - w - 16).clamp(0, area.w - w);
    let y = (frame.rect.bottom() - size.h / 2).min(area.bottom() - size.h - 6);
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: id, clip: area, surface: Surface::Face };
    placer.place(node, Rect::new(x, y, w, size.h), inside);
    placer.placed
}

/// What the strip below a title says.
struct Sign<'a> {
    picture: &'static str,
    text: &'a str,
    links: &'a [UiNode],
}

fn sign_of<'a>(node: &UiNode, desktop: &'a Desktop) -> Option<Sign<'a>> {
    let id = node.id()?;
    if desktop.trials.iter().any(|trial| trial == id) {
        return Some(Sign { picture: "flask-conical", text: tr(TRIAL), links: &[] });
    }
    let WindowSign { icon, text, links } = desktop.signs.get(id)?;
    Some(Sign { picture: sign(*icon), text, links })
}

/// The mark in the title of an app that an agent changed. It is a button that nobody can press, because those have
/// tips.
fn mark_of<'a>(frame: &Placed<'a>, desktop: &Desktop, theme: &Theme) -> Option<Placed<'a>> {
    let tip = desktop.changed.get(frame.window)?;
    let (UiNode::Window { title, .. }, Parts::Window(part)) = (&*frame.node, &frame.parts) else {
        return None;
    };
    let mark = UiNode::icon_button(CHANGED_MARK, IconName::Agent, tip, false);
    let place = title_mark(theme, &part.boxes, title).into();
    let inside = Inside { window: frame.window, clip: part.title_bar, surface: Surface::Face };
    Some(add_own(&mark, place, inside, Parts::TitleMark))
}

fn window<'a>(
    node: &'a UiNode,
    sign: Option<Sign<'a>>,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
    area: Rect,
) -> Vec<Placed<'a>> {
    let UiNode::Window { id, .. } = node else { return Vec::new() };
    let mut placer = Placer::new(theme, view);
    let rect = window_rect(node, sign.is_some(), theme, view, area);
    let mut part = WindowPart::new(rect, false, theme);
    let inside = Inside { window: id, clip: screen, surface: Surface::Face };
    let mut links = Vec::new();
    if let Some(sign) = sign {
        part = part.with_sign(sign.picture, sign.text, theme);
        if let Some(sign_part) = &mut part.sign {
            let place = sign_part.place;
            for link in sign.links.iter().rev() {
                let size = natural_size(link, place.w, theme);
                let x = place.x + sign_part.text_w - size.w - LINK_GAP;
                sign_part.text_w = x - place.x;
                let y = place.y + (place.h - size.h) / 2;
                links.push((link, Rect::new(x, y, size.w, size.h), place));
            }
        }
    }
    placer.place_window(node, part, inside);
    for (link, rect, clip) in links {
        placer.place(link, rect, Inside { clip, ..inside });
    }
    placer.placed
}

/// Where a window is. Without a height it is as high as its content, up to the space there is.
/// The sign below the title comes on top, so that the app has the same space as after it is installed.
fn window_rect(node: &UiNode, has_sign: bool, theme: &Theme, view: &ViewState, area: Rect) -> Rect {
    let UiNode::Window { id, x, y, w, h, .. } = node else { return Rect::default() };
    let sign_h = if has_sign { sign_height(theme) } else { 0 };
    let (wanted, sign_h) = match &view.dragging {
        Some((dragged, rect)) if dragged == id => (*rect, 0),
        _ => (Rect { x: *x, y: *y, w: *w, h: *h }, sign_h),
    };
    let w = if wanted.w > 0 { wanted.w.min(FAR) } else { WINDOW_W };
    let h = if wanted.h > 0 {
        wanted.h.min(FAR)
    } else {
        window_height(node, w, theme).min((area.h - 8).max(1))
    };
    let (x, y) = (wanted.x.clamp(-FAR, FAR), wanted.y.clamp(-FAR, FAR));
    Rect::new(x, y, w, (h + sign_h).min(area.bottom() - y).max(h))
}
