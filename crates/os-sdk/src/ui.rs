//! Short ways to make the widgets that most apps need. Every other one is a [`UiNode`] that you write out,
//! such as `UiNode::Checkbox { id: "done".into(), label: "Done".into(), checked: true, done_style: false }`.

use os_core::{ButtonKind, IconName, PictureFit, TextStyle, UiNode};

/// A window as large as its content.
pub fn window(title: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::window(title, children)
}

/// A window that asks for this size when it opens, in logical pixels.
pub fn sized_window(title: &str, (width, height): (i32, i32), children: Vec<UiNode>) -> UiNode {
    let mut window = UiNode::window(title, children);
    if let UiNode::Window { w, h, .. } = &mut window {
        (*w, *h) = (width, height);
    }
    window
}

pub fn row(children: Vec<UiNode>) -> UiNode {
    UiNode::Row { gap: None, children }
}

pub fn column(children: Vec<UiNode>) -> UiNode {
    UiNode::Column { gap: None, children }
}

pub fn group(label: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::Group { label: label.into(), children }
}

pub fn scroll(id: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::Scroll { id: id.into(), follow: false, children }
}

/// Two parts side by side. `ratio` is the share of the left one, from 0 to 1.
pub fn split(ratio: f32, left: UiNode, right: UiNode) -> UiNode {
    UiNode::SplitPane { ratio, left: Box::new(left), right: Box::new(right) }
}

pub fn text(content: impl Into<String>) -> UiNode {
    UiNode::text(content, TextStyle::Normal)
}

pub fn heading(content: impl Into<String>) -> UiNode {
    UiNode::text(content, TextStyle::Heading)
}

pub fn dim(content: impl Into<String>) -> UiNode {
    UiNode::text(content, TextStyle::Dim)
}

pub fn button(id: &str, label: &str, kind: ButtonKind) -> UiNode {
    UiNode::button(id, label, kind)
}

/// A button with only an icon. `tip` says what it does.
pub fn icon_button(id: &str, icon: IconName, tip: &str) -> UiNode {
    UiNode::icon_button(id, icon, tip, true)
}

pub fn input(id: &str, value: &str, placeholder: &str) -> UiNode {
    UiNode::input(id, value, placeholder)
}

/// Its message has the number in `value`.
pub fn slider(id: &str, value: f64, (min, max): (f64, f64), step: f64) -> UiNode {
    UiNode::Slider { id: id.into(), value, min, max, step }
}

/// Its message has the position of the chosen item in `index`.
pub fn list(id: &str, items: Vec<String>, selected_index: Option<usize>) -> UiNode {
    UiNode::List {
        depths: Vec::new(),
        id: id.into(),
        items,
        icons: Vec::new(),
        notes: Vec::new(),
        selected_index,
        selected: None,
        drops: Vec::new(),
    }
}

/// Pixels as `0xRRGGBB`, row by row. The picture gets smaller when there is no room for all of it.
pub fn picture((w, h): (u32, u32), pixels: Vec<u32>) -> UiNode {
    UiNode::BitmapBox { w, h, pixels, fit: PictureFit::Page, id: String::new() }
}
