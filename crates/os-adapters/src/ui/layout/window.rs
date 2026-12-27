//! The parts of a window: its frame, its title bar and buttons, and the space for its content.

use os_core::UiNode;
use os_look::Theme;
use os_look::widgets::{Act, WindowBoxes, window_boxes};

use super::scroll::ScrollArea;
use super::size::{is_menu_bar, natural_size};
use crate::ui::agent_box::ACCEPT_SUGGESTION;
use crate::ui::rect::{Rect, px};

const GRIP: i32 = 12;
/// What can be clicked of a title button is a little more than what is drawn.
const AROUND_BUTTON: i32 = 3;
/// Between the error of a window and its lower edge.
pub const BELOW_ERROR: i32 = 10;
const DISMISS_ERROR: &str = "os.dismiss_error";

/// The height of the sign below a title.
pub fn sign_height(theme: &Theme) -> i32 {
    px(theme.tall(28.0))
}

/// The strip below the title, see [`os_core::WindowSign`].
#[derive(Debug, Clone, PartialEq)]
pub struct SignPart {
    pub place: Rect,
    pub picture: &'static str,
    pub text: String,
    /// The width that its buttons leave.
    pub text_w: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowPart {
    pub frame: Rect,
    /// Drag here to move the window.
    pub title_bar: Rect,
    /// What a button does, and where it can be clicked.
    pub buttons: Vec<(Act, Rect)>,
    pub content: Rect,
    /// Such as for an app that the person only tries. It is not a widget, so that no app can leave
    /// it out or cover it.
    pub sign: Option<SignPart>,
    /// Drag here to change the size.
    pub grip: Rect,
    /// Set when the content is too tall for the window.
    pub scroll: Option<ScrollArea>,
    /// The same boxes for drawing.
    pub boxes: WindowBoxes,
}

impl WindowPart {
    /// `plain` windows have no buttons.
    pub fn new(frame: Rect, plain: bool, theme: &Theme) -> Self {
        let boxes = window_boxes(theme, frame.into(), plain);
        let title_bar = Rect::from(boxes.title);
        let target = |button: os_look::Rect| {
            let button = Rect::from(button);
            let wide = Rect::new(
                button.x - AROUND_BUTTON,
                title_bar.y,
                button.w + AROUND_BUTTON * 2,
                title_bar.h,
            );
            // Buttons that touch keep their edges.
            if boxes.buttons.windows(2).any(|two| (two[0].1.x - two[1].1.right()).abs() < 5.0) {
                Rect { x: button.x - 1, w: button.w + 2, ..wide }
            } else {
                wide
            }
        };
        WindowPart {
            frame,
            title_bar,
            buttons: boxes.buttons.iter().map(|(act, button)| (*act, target(*button))).collect(),
            content: boxes.content.into(),
            sign: None,
            grip: Rect::new(frame.right() - GRIP + 2, frame.bottom() - GRIP + 2, GRIP, GRIP),
            scroll: None,
            boxes,
        }
    }

    /// Makes room for the sign above the content.
    pub fn with_sign(mut self, picture: &'static str, text: &str, theme: &Theme) -> Self {
        let h = sign_height(theme).min(self.content.h);
        let place = Rect { h, ..self.content };
        self.sign = Some(SignPart { place, picture, text: text.into(), text_w: place.w });
        self.content = Rect { y: self.content.y + h, h: self.content.h - h, ..self.content };
        self
    }

    /// The sign and the content.
    pub fn below_title(&self) -> Rect {
        let sign_h = self.sign.as_ref().map_or(0, |sign| sign.place.h);
        Rect { y: self.content.y - sign_h, h: self.content.h + sign_h, ..self.content }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.frame.contains(x, y)
    }
}

/// The parts of a window's content that have a place of their own.
pub struct WindowContent<'a> {
    pub menu_bar: Option<&'a UiNode>,
    pub children: &'a [UiNode],
    /// What went wrong. The OS puts it below the content.
    pub error: Option<&'a UiNode>,
    /// It hangs at the corner of the window.
    pub suggestion: Option<&'a UiNode>,
}

pub fn split_content(mut children: &[UiNode]) -> WindowContent<'_> {
    let (mut menu_bar, mut error, mut suggestion) = (None, None, None);
    if let [first, rest @ ..] = children
        && is_menu_bar(first)
    {
        (menu_bar, children) = (Some(first), rest);
    }
    if let [rest @ .., last] = children
        && last.id() == Some(ACCEPT_SUGGESTION)
    {
        (suggestion, children) = (Some(last), rest);
    }
    if let [rest @ .., last] = children
        && is_error_line(last)
    {
        (error, children) = (Some(last), rest);
    }
    WindowContent { menu_bar, children, error, suggestion }
}

/// The row that the OS adds when something went wrong.
fn is_error_line(node: &UiNode) -> bool {
    let children = node.children();
    children.last().is_some_and(|last| last.id() == Some(DISMISS_ERROR))
}

/// The height of the error below the content, with the space around it. 0 without one.
pub fn error_height(error: Option<&UiNode>, width: i32, theme: &Theme) -> i32 {
    let text_w = width - error_inset(theme) * 2;
    error.map_or(0, |error| natural_size(error, text_w, theme).h + BELOW_ERROR)
}

/// The space on both sides of the error.
pub fn error_inset(theme: &Theme) -> i32 {
    px(theme.pad).max(8)
}
