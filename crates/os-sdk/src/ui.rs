//! Short ways to make the widgets that most apps need. Every other one is a [`UiNode`] that you write out,
//! such as `UiNode::Checkbox { id: "done".into(), label: "Done".into(), checked: true, done_style: false }`.

use os_core::{
    ButtonKind, ChartKind, IconName, PictureFit, Series, TextAlign, TextStyle, Tone, UiNode,
};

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
    UiNode::Row { gives: Default::default(), gap: None, children }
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
    UiNode::SplitPane { ratio, left: Box::new(left), right: Box::new(right), id: String::new() }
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

/// A text in the color of what it means.
pub fn toned(content: impl Into<String>, tone: Tone) -> UiNode {
    styled(content, TextStyle::Normal, tone)
}

/// A word in a small box, such as how far an order is.
pub fn badge(content: impl Into<String>, tone: Tone) -> UiNode {
    styled(content, TextStyle::Badge, tone)
}

fn styled(content: impl Into<String>, style: TextStyle, tone: Tone) -> UiNode {
    UiNode::Text { content: content.into(), style, align: TextAlign::Left, tone }
}

/// A number with its name. `tone` colors the note, or the value when the note is empty.
pub fn stat_card(label: &str, value: &str, note: &str, tone: Tone) -> UiNode {
    let value_tone = if note.is_empty() { tone } else { Tone::Neutral };
    let mut lines = vec![dim(label), styled(value, TextStyle::Heading, value_tone)];
    if !note.is_empty() {
        let style = if tone.is_neutral() { TextStyle::Dim } else { TextStyle::Normal };
        lines.push(styled(note, style, tone));
    }
    group("", vec![UiNode::Column { gap: Some(2), children: lines }])
}

/// The name above a control, and what is wrong with it below, or nothing.
pub fn form_field(label: &str, control: UiNode, problem: &str) -> UiNode {
    let mut lines = vec![UiNode::text(label, TextStyle::Strong), control];
    if !problem.is_empty() {
        lines.push(toned(problem, Tone::Bad));
    }
    UiNode::Column { gap: Some(4), children: lines }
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

/// A field for a day with a calendar. `value` is empty or such as `2027-03-01`, and so is the one in its message.
pub fn date_input(id: &str, value: &str) -> UiNode {
    UiNode::DateInput {
        id: id.into(),
        value: value.into(),
        placeholder: String::new(),
        min: None,
        max: None,
    }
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
        gives: Vec::new(),
        tones: Vec::new(),
    }
}

/// Pixels as `0xRRGGBB`, row by row. The picture gets smaller when there is no room for all of it.
pub fn picture((w, h): (u32, u32), pixels: Vec<u32>) -> UiNode {
    UiNode::BitmapBox { w, h, pixels, fit: PictureFit::Page, id: String::new() }
}

/// One or several rows of numbers. With an id, a click sends the `index` of the bar or point, and of its `series`.
pub fn chart(id: &str, kind: ChartKind, series: Vec<Series>, labels: Vec<String>) -> UiNode {
    UiNode::Chart {
        id: id.into(),
        kind,
        values: Vec::new(),
        series,
        labels,
        max: None,
        limit: None,
        tone: Tone::Neutral,
        h: None,
    }
}
