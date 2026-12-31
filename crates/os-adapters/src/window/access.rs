//! The way to the screen reader of the computer: AT-SPI on Linux, UI Automation on Windows and the
//! accessibility of macOS. AccessKit speaks all of them. What it says comes from [`crate::ui::access`].
//!
//! As long as no screen reader asks, this costs nothing.

use accesskit_winit::{Adapter, WindowEvent as Asked};
use os_core::Desktop;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

use super::Wake;
use crate::ui::access::Reader;
use crate::ui::events::Assist;
use crate::ui::{ScreenLayout, ViewState};

pub struct Access {
    adapter: Adapter,
    /// `None` while nobody listens.
    reader: Option<Reader>,
}

impl Access {
    /// The window must not show yet.
    pub fn new(event_loop: &ActiveEventLoop, window: &Window, proxy: EventLoopProxy<Wake>) -> Self {
        let adapter = Adapter::with_event_loop_proxy(event_loop, window, proxy);
        Access { adapter, reader: None }
    }

    /// The computer has to hear where the window is, and whether it has the keyboard.
    pub fn follow(&mut self, window: &Window, event: &WindowEvent) {
        self.adapter.process_event(window, event);
    }

    /// A screen reader starts, ends, or does something for the person.
    pub fn hear(&mut self, asked: Asked) -> Option<Assist> {
        match asked {
            Asked::InitialTreeRequested => self.reader = Some(Reader::default()),
            Asked::AccessibilityDeactivated => self.reader = None,
            Asked::ActionRequested(request) => return self.reader.as_ref()?.assist(request),
        }
        None
    }

    pub fn is_heard(&self) -> bool {
        self.reader.is_some()
    }

    /// `scale` is how many real pixels a logical one has.
    pub fn tell(&mut self, desktop: &Desktop, layout: &ScreenLayout, view: &ViewState, scale: f32) {
        let news = self.reader.as_mut().and_then(|it| it.update(desktop, layout, view, scale));
        if let Some(news) = news {
            self.adapter.update_if_active(|| news);
        }
    }
}
