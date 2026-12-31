//! The real window on the screen, for the desktop of this computer and for somebody else's.
//!
//! It knows nothing about the OS behind it. It tells one function, `step`, what happened, and
//! draws the desktop and the search results that the function returns:
//!
//! ```text
//! mouse, keyboard ──► Controller ──► UiEvent::Message ─┐
//! new window size ─────────────────► UiEvent::Resized ─┼──► step ──► News ──► draw
//! words in the agent box ───────────► UiEvent::Search ──┤
//! dropped or pasted files ──────────► UiEvent::Files ───┤
//! timer, waker ────────────────────► UiEvent::Tick ────┘
//! ```
//!
//! - [`screen`]: the open window, and what it does with each event.
//! - [`input`]: from winit's events to our [`Input`].
//! - [`access`]: what a screen reader hears and does.
//! - [`clipboard`]: copy and paste with other programs.
//! - `identity`: the icon and the name of the window for the computer around it.
//! - [`dropping`]: files that the person drags here from another program.
//! - [`pointer`]: where the mouse is meanwhile.
//! - [`notify`]: tells the computer what an app says while SalmOS is not in front.
//! - [`pace`]: when to draw, and when to tick.
//! - [`pixels`]: how large a pixel is, and copying the picture to the screen.

mod access;
mod clipboard;
mod dropping;
mod identity;
mod input;
mod notify;
mod pace;
mod pixels;
mod pointer;
mod screen;

use std::time::Duration;

use os_core::{Date, Desktop, Display, Found, Handed, Message, OsError, Target};
use winit::event_loop::EventLoop;

use crate::ui::Themes;
pub use clipboard::Clipboard;
use screen::Screen;

pub struct WindowOptions {
    pub title: String,
    /// The least size of the desktop in logical pixels. The window opens on most of the screen,
    /// so it is larger there, and only smaller when the screen is.
    pub width: u32,
    pub height: u32,
    /// The time for the taskbar, such as `18:42`, and the day for calendars. Asked once a minute.
    pub clock: fn() -> (String, Option<Date>),
    /// Whether files can get in here. Not when the desktop is on another computer.
    pub takes_files: bool,
}

/// What the window tells the OS behind it.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// The desktop has this many pixels or another scale now. Always the first event.
    Resized(Display),
    /// The person did something.
    Message(Message),
    /// They dropped files here, or pasted them.
    Files { target: Target, files: Vec<Handed> },
    /// The person looks for something with the agent box. Without words, it was only opened.
    Search(String),
    /// Some time went by, or somebody called the waker.
    Tick,
}

/// What the window has to show after an event.
#[derive(Debug, Default)]
pub struct News {
    /// The desktop, when it changed.
    pub desktop: Option<Desktop>,
    /// What the last search found, when there is more of it.
    pub found: Option<Vec<Found>>,
    /// The files that the person gave to the agent box. They are in the workspace now.
    pub for_agent: Option<Vec<String>>,
    /// How large the person wants everything, in percent. `None` for what suits the screen.
    pub scale: Option<u16>,
    /// How long until the next [`UiEvent::Tick`], when it is needed soon.
    pub next_tick: Option<Duration>,
}

/// Wakes the window from any thread, for example when a background job is done or a packet
/// arrived. The same type as [`crate::net::Wake`].
pub type Waker = Box<dyn Fn() + Send + Sync>;

/// What wakes the event loop.
#[derive(Debug)]
pub enum Wake {
    /// See [`Waker`].
    Tick,
    /// From a screen reader.
    Asked(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for Wake {
    fn from(event: accesskit_winit::Event) -> Wake {
        Wake::Asked(event)
    }
}

/// A window that is about to open.
pub struct DesktopWindow {
    options: WindowOptions,
    event_loop: EventLoop<Wake>,
    clipboard: Clipboard,
}

impl DesktopWindow {
    /// Connects to the screen. Fails when there is none. Call it on the main thread, and only
    /// once in a program.
    pub fn new(options: WindowOptions) -> Result<Self, OsError> {
        let event_loop = EventLoop::with_user_event().build().map_err(screen_error)?;
        Ok(DesktopWindow { options, event_loop, clipboard: Clipboard::connect() })
    }

    pub fn waker(&self) -> Waker {
        let proxy = self.event_loop.create_proxy();
        Box::new(move || {
            // It fails when the window is closed, and then there is nothing to wake.
            let _ = proxy.send_event(Wake::Tick);
        })
    }

    pub fn clipboard(&self) -> Clipboard {
        self.clipboard.clone()
    }

    /// Shows the window until the person closes it. `step` returns what changed.
    /// An error from `step` closes the window. `scale` is how large the person wanted everything the last
    /// time, see [`News`].
    pub fn run(
        self,
        themes: Themes,
        scale: Option<u16>,
        step: impl FnMut(UiEvent) -> Result<News, OsError>,
    ) -> Result<(), OsError> {
        let proxy = self.event_loop.create_proxy();
        let mut screen = Screen::new(self.options, themes, self.clipboard, proxy, step);
        screen.wanted = scale;
        self.event_loop.run_app(&mut screen).map_err(screen_error)?;
        // What ends after this can take some seconds, such as sending the last letter.
        screen.close();
        screen.result
    }
}

fn screen_error(error: impl std::fmt::Display) -> OsError {
    OsError::Screen(error.to_string())
}
