//! The desktop for people who can't see it: what a screen reader gets to know, and what it can do.
//!
//! ```text
//! Desktop + ScreenLayout + ViewState ──► Told (names, roles, places, the keyboard) ──► screen reader
//!                 Controller::assist ◄── Assist ◄── what the person does with it ◄───────┘
//! ```
//!
//! Everything comes from the widgets of a window, so no app has to do anything for it. Colors, icons and
//! places say something to those who see them. Here the same is in words.
//!
//! - [`writer`]: collects the nodes, and gives each its number.
//! - [`names`]: words for what others see.
//! - [`windows`]: the windows, and the way through their widgets.
//! - [`widget`]: one widget.
//! - [`rows`]: lists, tables, feeds, tabs and choices.
//! - [`letters`]: texts that can be read and written letter by letter.
//! - [`document`], [`sheet`]: open documents.
//! - [`marking`]: what an agent did, at its place.
//! - [`over`]: what is on top of the windows, such as menus, questions and the agent box.
//! - [`news`]: what is said although the keyboard is somewhere else.
//! - [`spoken`]: the same as an outline, for whoever makes an app.
//! - [`update`]: what the screen reader gets, and what the person does with it.

mod document;
mod letters;
mod marking;
mod names;
mod news;
mod over;
mod rows;
mod sheet;
mod spoken;
#[cfg(test)]
mod tests;
mod update;
mod widget;
mod windows;
mod writer;

use std::collections::HashMap;

use accesskit::{Affine, Live, Node, NodeId, Role};
use os_core::{Desktop, tr};

pub use news::Heard;
pub use spoken::spoken;
pub use update::Reader;

use super::events::Goal;
use super::layout::ScreenLayout;
use super::rect::Rect;
use super::view_state::ViewState;
use writer::Writer;

/// The number of the whole screen.
pub const ROOT: NodeId = NodeId(0);

/// What the screen reader gets.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub nodes: Vec<(NodeId, Node)>,
    /// What the keyboard is on.
    pub focus: NodeId,
    pub goals: HashMap<NodeId, Goal>,
}

/// Describes the screen. `scale` is how many real pixels a logical one has.
pub fn describe(
    desktop: &Desktop,
    layout: &ScreenLayout,
    view: &ViewState,
    heard: &Heard,
    scale: f32,
) -> Told {
    let mut writer = Writer::new(desktop, layout, view);
    // In the order in which they are drawn, because a finger on the screen means the last one there.
    let (icons, bar) = writer.bar_and_icons();
    let mut children = icons;
    children.extend(writer.windows());
    children.extend(bar);
    children.extend(writer.notices());
    children.extend(writer.agent_box());
    children.extend(writer.on_top());
    children.extend(writer.question());
    children.extend(words_to_say(heard, &mut writer));

    let mut screen = Node::new(Role::Window);
    screen.set_label("SalmOS");
    screen.set_bounds(bounds(Rect::new(0, 0, layout.width, layout.height)));
    screen.set_transform(Affine::scale(f64::from(scale)));
    screen.set_children(children);
    writer.finish(screen)
}

/// Not on the screen, only for the ears. Its number changes each time, so that the same words can be said
/// twice.
fn words_to_say(heard: &Heard, writer: &mut Writer) -> Option<NodeId> {
    let words = heard.words()?;
    let mut node = Node::new(Role::Label);
    node.set_value(words);
    node.set_description(tr("News"));
    node.set_live(if heard.is_urgent() { Live::Assertive } else { Live::Polite });
    let id = writer.id(("news", heard.turn()));
    Some(writer.add(id, node))
}

fn bounds(rect: Rect) -> accesskit::Rect {
    let [x, y] = [rect.x, rect.y].map(f64::from);
    accesskit::Rect::new(x, y, f64::from(rect.right()), f64::from(rect.bottom()))
}
