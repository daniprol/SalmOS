//! The real window on the screen, for the desktop of this computer and for somebody else's.
//!
//! It knows nothing about the OS behind it. It tells one function, `step`, what happened, and
//! draws the desktop that the function returns:
//!
//! ```text
//! mouse, keyboard ──► Controller ──► UiEvent::Message ─┐
//! new window size ─────────────────► UiEvent::Resized ─┼──► step ──► Some(Desktop) ──► draw
//! timer, waker ────────────────────► UiEvent::Tick ────┘
//! ```
//!
//! - [`screen`]: the open window, and what it does with each event.
//! - [`input`]: from winit's events to our [`Input`].
//! - [`clipboard`]: copy and paste with other programs.
//! - [`pixels`]: how large a pixel is, and copying the picture to the screen.

mod clipboard;
mod input;
mod pixels;
mod screen;

use os_core::{Desktop, Message, OsError};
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
    /// How many real pixels wide a logical pixel is. `None` chooses what suits the screen.
    pub scale: Option<u32>,
    /// The time for the taskbar, such as `18:42`. Asked once a minute.
    pub clock: fn() -> String,
}

/// What the window tells the OS behind it.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// The desktop has this many logical pixels now. Always the first event.
    Resized { w: i32, h: i32 },
    /// The person did something.
    Message(Message),
    /// Some time went by, or somebody called the waker.
    Tick,
}

/// Wakes the window from any thread, for example when a background job is done or a packet
/// arrived. The same type as [`crate::net::Wake`].
pub type Waker = Box<dyn Fn() + Send + Sync>;

/// A window that is about to open.
pub struct DesktopWindow {
    options: WindowOptions,
    event_loop: EventLoop<()>,
    clipboard: Clipboard,
}

impl DesktopWindow {
    /// Connects to the screen. Fails when there is none. Call it on the main thread, and only
    /// once in a program.
    pub fn new(options: WindowOptions) -> Result<Self, OsError> {
        let event_loop = EventLoop::new().map_err(screen_error)?;
        Ok(DesktopWindow { options, event_loop, clipboard: Clipboard::connect() })
    }

    pub fn waker(&self) -> Waker {
        let proxy = self.event_loop.create_proxy();
        Box::new(move || {
            // It fails when the window is closed, and then there is nothing to wake.
            let _ = proxy.send_event(());
        })
    }

    pub fn clipboard(&self) -> Clipboard {
        self.clipboard.clone()
    }

    /// Shows the window until the person closes it. `step` returns the desktop when it changed.
    /// An error from `step` closes the window.
    pub fn run(
        self,
        themes: Themes,
        step: impl FnMut(UiEvent) -> Result<Option<Desktop>, OsError>,
    ) -> Result<(), OsError> {
        let mut screen = Screen::new(self.options, themes, self.clipboard, step);
        self.event_loop.run_app(&mut screen).map_err(screen_error)?;
        screen.result
    }
}

fn screen_error(error: impl std::fmt::Display) -> OsError {
    OsError::Screen(error.to_string())
}
