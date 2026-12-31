//! Turns the mouse and the keyboard into messages. It needs no display.
//!
//! ```text
//! Desktop ──► follow ──► what this person sees ──► layout ──► handle(input) ──► Vec<Message>
//!                                                                │
//!                                                                └──► ViewState (hover, caret...)
//! ```
//!
//! Call [`Controller::follow`] with the latest desktop before each layout, and use the desktop
//! that it returns.
//!
//! - [`mouse`]: clicks and drags.
//! - [`windows`]: moving and resizing windows.
//! - [`key`]: the keys and their names.
//! - [`context`]: the menu after a right click.
//! - [`keys`]: where a key goes, menus and the permission question.
//! - [`shortcuts`]: what each shortcut does.
//! - [`switching`]: the window switcher.
//! - [`recording`]: new keys for a shortcut.
//! - [`focus`]: which widget has the keyboard, and what the keys do to it.
//! - [`previews`]: the arrow keys on a page of themes.
//! - [`tips`]: the label of a button that the mouse rests on.
//! - [`outlining`]: when the outlines around what an agent changed come and go.
//! - [`stray`]: keys that are not aimed at a widget.
//! - [`scrolling`]: the wheel and scroll bars.
//! - [`selecting`]: several rows of a list.
//! - [`carrying`]: dragging rows and icons.
//! - [`holding`]: files from the computer around SalmOS.
//! - [`item_keys`]: the keys of a menu that is closed.
//! - [`feed`]: the mouse and the keys on a feed, such as a mailbox.
//! - [`document`]: the mouse and the keys in a document.
//! - [`staying`]: a feed that changes while the person reads it.
//! - [`sliding`]: the mouse and the keys on a slider.
//! - [`dividing`]: the line between two sides of a window.
//! - [`calendar`]: the days below a date field.
//! - [`typing`]: keys for inputs and the agent box, and the text that is not in the desktop yet.
//! - [`terminal`]: what only a terminal does.
//! - [`chat_log`]: what only a conversation does.
//! - [`program`]: keys for a program that runs in a terminal.
//! - [`touching`]: the mouse and the keys on the picture of a web page.
//! - [`assisting`]: what a person does with a screen reader.
//! - [`asking`]: the agent box.
//! - [`answering`]: the questions in the agent box.
//! - [`choosing`]: the mode of the conversation.
//! - [`finding`]: the results of a search in the agent box.
//! - [`text`]: the text editing itself.
//! - [`follow`]: keeps up with a desktop that changes under our hands.

mod answering;
mod asking;
mod assisting;
mod calendar;
mod carrying;
mod chat_log;
mod choosing;
mod context;
mod copying;
mod dividing;
mod document;
mod feed;
pub(in crate::ui) mod find;
mod finding;
mod focus;
mod follow;
pub mod handing;
mod holding;
mod item_keys;
mod key;
mod keys;
mod making;
mod marking;
mod mouse;
mod news;
mod outlining;
mod pressing;
mod previews;
mod program;
mod recording;
mod releasing;
mod scrolling;
mod secret;
mod selecting;
mod shortcuts;
mod sliding;
mod staying;
mod stray;
mod suggesting;
mod switching;
mod terminal;
#[cfg(test)]
mod tests;
mod text;
mod tips;
mod touching;
mod typing;
mod windows;

use std::collections::HashMap;

use os_core::{Actor, Desktop, Interaction, Message};
use serde_json::Value;

use super::layout::ScreenLayout;
use super::view_state::{DESKTOP, ViewState, WidgetKey};
use answering::ShownCard;
pub use assisting::{Assist, Goal};
use carrying::MovedIcon;
use document::following::{Known, TypedLines};
use document::pasting::CopiedCells;
use document::rich::CopiedLines;
use finding::Finder;
use follow::{Dropped, Question};
use handing::CopiedRows;
pub use key::{Key, Mods, press};
use mouse::{Click, Press};
use news::Conversation;
use outlining::Outlining;
use selecting::Chosen;
use sliding::Slid;
use staying::{SeenFeed, SeenInput};
use tips::Rest;
use typing::Typed;

/// The `window_id` of messages from the taskbar.
const BAR_ID: &str = "os_bar";
/// How long our own view of something wins over the desktop's, while we wait for a host far away
/// to agree.
const PATIENCE_MS: u64 = 1000;

/// Something that the person did. Positions are logical pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseDown {
        x: i32,
        y: i32,
        mods: Mods,
    },
    MouseUp {
        x: i32,
        y: i32,
    },
    /// The right button went down, or another way to ask for a menu.
    RightClick {
        x: i32,
        y: i32,
    },
    /// The mouse left the screen.
    MouseLeave,
    /// The wheel turned while the mouse stayed where it was. Positive is down.
    Wheel {
        dy: i32,
    },
    Key {
        key: Key,
        mods: Mods,
    },
    /// Other keys are held down now, such as Ctrl.
    Mods(Mods),
    /// Typed characters, after the keyboard layout. A space is text too.
    Text(String),
    /// What an input method shows before it is sure. Empty when it is done.
    Composing(String),
    /// Something that came from a screen reader.
    Assist(Assist),
    /// The person did nothing, but the desktop looks different now. A page may have to know its size.
    News,
}

impl Input {
    /// For whoever chose Paste in a menu: see [`Controller::takes_paste`].
    pub fn paste() -> Input {
        Input::Key { key: Key::Char('v'), mods: Mods { ctrl: true, ..Mods::default() } }
    }
}

/// One person at one screen.
#[derive(Default)]
pub struct Controller {
    pub view: ViewState,
    /// Whose desktop we looked at last, see [`Desktop::device`].
    device: String,
    mouse: (i32, i32),
    /// Set while the mouse button is down.
    press: Option<Press>,
    last_click: Option<Click>,
    /// Where a dragged window was let go, until the desktop shows it there.
    dropped: Option<Dropped>,
    /// Where a slider was let go, until the desktop has the new value.
    slid: Option<Slid>,
    typed: Option<Typed>,
    /// The input with the focus, and its text when we last looked.
    followed: Option<(WidgetKey, String)>,
    chosen: Option<Chosen>,
    moved_icon: Option<MovedIcon>,
    /// The input for a key that has the focus, and what was typed there.
    secret: Option<(WidgetKey, String)>,
    /// All of the text with the focus is selected, and the person didn't do that. So the next click
    /// there is like the first one.
    offers_all: bool,
    /// The button that the mouse is on, if it has a tip.
    rest: Option<Rest>,
    outlining: Outlining,
    /// The mark of an agent that the person looked at last, by its id.
    seen_mark: Option<u64>,
    /// The windows that this person minimized, and when. They will come back, so their scroll
    /// positions are kept.
    minimized: HashMap<String, u64>,
    /// The windows that the shortcut for the desktop minimized, back to front.
    put_away: Vec<String>,
    /// What the person holds down while they choose in the window switcher.
    hold: Mods,
    talk: Conversation,
    finder: Finder,
    /// The draft that undo took out of the agent box.
    cleared_draft: Option<String>,
    /// Shared by all inputs of this screen. A window keeps it the same as the clipboard of the
    /// computer.
    pub clipboard: String,
    /// The cells of a table that are in it, for as long as it stays the same.
    copied_cells: Option<CopiedCells>,
    copied_lines: Option<CopiedLines>,
    /// Rows of a list or cells of a table in it, for a paste in another window.
    copied_rows: Option<CopiedRows>,
    /// The person chose Paste in a menu. See [`Controller::takes_paste`].
    wants_paste: bool,
    /// The column that the up and down keys try to stay in.
    column_x: Option<i32>,
    /// The front window when we last looked.
    front: Option<String>,
    /// The input there whose text is usually replaced, if it has one.
    offered: Option<String>,
    /// The question that covers the desktop.
    question: Option<Question>,
    /// The question in the agent box, while it shows.
    card: Option<ShownCard>,
    /// The ids of those that were in the agent box at the last look.
    known_questions: Vec<String>,
    /// The size of a terminal that its program knows.
    told_size: Option<(WidgetKey, (u16, u16))>,
    /// The same for the picture of a page, in pixels.
    told_page_size: Option<(WidgetKey, (i32, i32))>,
    seen_feeds: HashMap<WidgetKey, SeenFeed>,
    known_documents: HashMap<WidgetKey, Known>,
    typed_lines: Option<TypedLines>,
    /// The person took a change back, or did it again. The caret goes where that happens.
    goes_to_change: bool,
    /// The front window and its inputs, when it has a feed.
    seen_inputs: Option<(String, Vec<SeenInput>)>,
}

/// What the person sees while they do something.
#[derive(Clone, Copy)]
struct Scene<'s> {
    desktop: &'s Desktop,
    layout: &'s ScreenLayout<'s>,
    now_ms: u64,
}

impl<'s> Scene<'s> {
    /// The id of the front window.
    fn front(self) -> Option<&'s str> {
        self.desktop.focused.as_deref()
    }
}

impl Controller {
    /// Handles one input and returns the messages to send, in order. `desktop` and `layout` are
    /// what the person sees now. `now_ms` can count from any moment.
    pub fn handle(
        &mut self,
        input: Input,
        desktop: &Desktop,
        layout: &ScreenLayout,
        now_ms: u64,
    ) -> Vec<Message> {
        let scene = Scene { desktop, layout, now_ms };
        self.remember_scroll(scene);
        self.remember_feeds(scene);
        self.remember_documents(scene);
        if !matches!(
            input,
            Input::Key { key: Key::Up | Key::Down, .. } | Input::MouseMove { .. } | Input::News
        ) {
            self.column_x = None;
        }
        if !matches!(input, Input::MouseMove { .. } | Input::MouseUp { .. } | Input::News) {
            self.hide_tip();
        }
        self.leave_what_is_gone(scene);
        self.end_outlines(&input, scene);
        let mut messages = match input {
            Input::MouseMove { x, y } => {
                let messages = self.mouse_move(x, y, scene);
                self.rest_on_button(scene);
                messages
            }
            Input::MouseDown { x, y, mods } => self.mouse_down(x, y, mods, scene),
            Input::MouseUp { x, y } => self.mouse_up(x, y, scene),
            Input::RightClick { x, y } => self.right_click(x, y, scene),
            Input::MouseLeave => {
                (self.view.hovered, self.view.hovered_line) = (None, None);
                (self.view.hovered_cross, self.view.chart) = (None, None);
                self.rest = None;
                self.view.near.clear();
                Vec::new()
            }
            Input::Wheel { dy } => self.wheel(dy, scene).into_iter().collect(),
            Input::Key { key, mods } => self.key(key, mods, scene),
            Input::Mods(mods) => self.hold_keys(mods),
            Input::Text(text) => self.text(&text, scene),
            Input::Composing(text) => {
                self.view.composing = text;
                Vec::new()
            }
            Input::Assist(assist) => self.assist(assist, scene),
            Input::News => Vec::new(),
        };
        messages.extend(self.tell_size(scene));
        messages.extend(self.tell_page_size(scene));
        messages.extend(self.ask_for_rows(scene));
        messages.extend(self.leave_cell(scene));
        messages.extend(self.tell_about_documents(scene));
        messages
    }

    /// True once after the person chose Paste in a menu. Then the clipboard has to be brought up to date,
    /// and [`Input::paste`] handled.
    pub fn takes_paste(&mut self) -> bool {
        std::mem::take(&mut self.wants_paste)
    }

    /// Where the mouse was last seen.
    pub fn mouse(&self) -> (i32, i32) {
        self.mouse
    }

    /// True while the screen shows something that the desktop does not say yet. It ends by
    /// itself after a moment, so the screen has to be drawn again then.
    pub fn is_waiting(&self) -> bool {
        self.typed.is_some()
            || self.typed_lines.is_some()
            || self.dropped.is_some()
            || self.slid.is_some()
            || self.is_choosing()
            || self.moved_icon.is_some()
            || self.tip_due_ms().is_some()
            || self.talk.is_moving()
    }

    fn focus_on(&mut self, key: WidgetKey) {
        self.view.focus = Some(key);
        self.view.caret = typing::caret_at_end();
    }

    fn close_popup(&mut self) {
        self.view.open = None;
        (self.view.popup_item, self.view.day) = (None, None);
        self.view.typed_day.clear();
        self.view.context = None;
    }
}

/// What a person does to a widget, as a message to the app that it belongs to.
fn message(desktop: &Desktop, key: &WidgetKey, interaction: Interaction) -> Message {
    let window_id = if !key.window.is_empty() {
        &key.window
    } else if desktop.icons.iter().any(|icon| icon.id() == Some(&key.widget)) {
        DESKTOP
    } else {
        BAR_ID
    };
    interaction.into_message(Actor::Human, window_id, &key.widget)
}

/// A message to the OS itself.
fn os_message(window_id: &str, msg_type: &str, payload: Value) -> Message {
    Message::new(Actor::Human, window_id, msg_type, payload)
}
