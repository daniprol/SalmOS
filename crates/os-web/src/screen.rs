//! The desktop of one visitor: takes what they do, and has a new picture whenever something changed.
//! It does what `local.rs` in `os-bin` and `window` in `os-adapters` do for the real window.

use std::fs;
use std::path::PathBuf;

use os_adapters::ui::events::{Controller, Input};
use os_adapters::ui::{Hit, Sheet, Themes, hit, layout_desktop, paint, work_area};
use os_core::{Desktop, Display, Message, OsError, Rect};
use os_engine::lua::wall_clock;
use os_engine::runtime::{Runtime, now_ms};

use crate::scenes::Scene;
use crate::start::start;
use crate::typist::Typist;

/// How often the OS looks at its timers.
const TICK_MS: u64 = 250;
/// How long the recorded agent seems to think. The real one needed about a minute.
const THINK_MS: u64 = 1800;
pub struct Screen {
    folder: PathBuf,
    /// Every new desktop gets a folder of its own.
    number: u32,
    pub themes: Themes,
    pub runtime: Runtime,
    pub controller: Controller,
    typist: Typist,
    desktop: Desktop,
    /// The version of the desktop that is on the screen.
    shown: Option<u64>,
    sheet: Sheet,
    /// Of the part of the page for SalmOS. The visitor can choose another scale in the settings.
    display: Display,
    is_stale: bool,
    next_tick_ms: u64,
    /// The time of the last call of `pass`.
    passed_ms: u64,
    minute: u64,
}

impl Screen {
    pub fn new(folder: PathBuf) -> Result<Self, OsError> {
        let themes = Themes::built_in();
        let display = Display::default();
        let runtime = start(&folder.join("0"), &themes, None, display.room())?;
        Ok(Screen {
            folder,
            number: 0,
            themes,
            runtime,
            controller: Controller::default(),
            typist: Typist::default(),
            desktop: Desktop::default(),
            shown: None,
            sheet: Sheet::new(1, 1, 1.0),
            display,
            is_stale: true,
            next_tick_ms: 0,
            passed_ms: 0,
            minute: 0,
        })
    }

    /// Starts again with a new desktop, for an example or with the welcome note. `now_ms` can count from
    /// any moment, here and in the other functions.
    pub fn restart(&mut self, scene: Option<&Scene>, now_ms: u64) -> Result<(), OsError> {
        // Whatever is left there only takes up memory.
        let _ = fs::remove_dir_all(self.folder.join(self.number.to_string()));
        self.number += 1;
        let folder = self.folder.join(self.number.to_string());
        // The new desktop has settings of its own.
        let Display { pixels, suited, .. } = self.display;
        self.show_on(Display::new(pixels, pixels, suited, None));
        self.runtime = start(&folder, &self.themes, scene, self.display.room())?;
        let today = self.controller.view.today;
        let clock = std::mem::take(&mut self.controller.view.clock);
        self.controller = Controller::default();
        (self.controller.view.clock, self.controller.view.today) = (clock, today);
        self.typist = scene.map(|scene| Typist::new(scene, now_ms)).unwrap_or_default();
        (self.shown, self.next_tick_ms) = (None, 0);
        self.look();
        Ok(())
    }

    /// The desktop has this many real pixels now. `scale` suits the screen of the visitor.
    pub fn resize(&mut self, pixels: (u32, u32), scale: f32) -> Result<(), OsError> {
        let suited = (scale.clamp(1.0, 3.0) * 100.0).round() as u16;
        self.show_on(Display::new(pixels, pixels, suited, self.runtime.scale()));
        // The first size comes before the visitor saw anything, and the welcome note goes to its middle.
        if self.shown.is_none() {
            return self.restart(None, 0);
        }
        self.look();
        Ok(())
    }

    fn show_on(&mut self, display: Display) {
        let (w, h) = display.room();
        self.sheet = Sheet::new(w, h, display.factor());
        self.display = display;
        self.is_stale = true;
    }

    /// The number of real pixels.
    pub fn pixels(&self) -> (u32, u32) {
        self.display.pixels
    }

    /// Real pixels as logical ones.
    pub fn logical(&self, pixels: i32) -> i32 {
        (pixels as f32 / self.display.factor()).floor() as i32
    }

    /// The visitor does something. Whoever can't wait for the typist gets the rest of the request at once.
    pub fn input(&mut self, input: Input, now_ms: u64) {
        let only_looks = matches!(input, Input::MouseMove { .. } | Input::MouseLeave);
        if !only_looks && !self.typist.is_done() {
            while let Some(input) = self.typist.next(u64::MAX) {
                self.handle(input, now_ms);
            }
            return;
        }
        self.handle(input, now_ms);
    }

    /// Text from the clipboard of the computer.
    pub fn paste(&mut self, text: String, now_ms: u64) {
        self.controller.clipboard = text;
        self.input(Input::paste(), now_ms);
    }

    /// Lets time go by: the typist, the timers of apps, and the work of the agent.
    pub fn pass(&mut self, now_ms: u64) {
        while let Some(input) = self.typist.next(now_ms) {
            self.handle(input, now_ms);
        }
        let is_new = |due: u64| self.passed_ms < due && due <= now_ms;
        self.is_stale |= self.controller.tip_due_ms().is_some_and(is_new);
        self.is_stale |= self.controller.outline_due_ms().is_some_and(|due| due <= now_ms);
        self.is_stale |= self.look_at_clock();
        self.passed_ms = now_ms;
        if now_ms < self.next_tick_ms {
            return;
        }
        self.next_tick_ms = now_ms + TICK_MS;
        self.is_stale |= self.controller.is_waiting();
        self.runtime.tick();
        self.look();
    }

    /// The new picture, or `None` when the old one is still right.
    pub fn draw(&mut self, now_ms: u64) -> Option<&Sheet> {
        if !std::mem::take(&mut self.is_stale) {
            return None;
        }
        let desktop = self.controller.follow(&self.desktop, now_ms);
        paint(&desktop, &self.themes, &self.controller.view, &mut self.sheet);
        Some(&self.sheet)
    }

    /// The name of the mouse pointer in CSS.
    pub fn pointer(&self) -> &'static str {
        let theme = self.themes.of(&self.desktop);
        let (w, h) = self.display.room();
        let layout = layout_desktop(&self.desktop, &theme, &self.controller.view, w, h);
        let (x, y) = self.controller.mouse();
        match hit(&layout, x, y) {
            Some(Hit::Input { .. } | Hit::Terminal { .. }) => "text",
            Some(Hit::ResizeCorner { .. }) => "nwse-resize",
            _ => "default",
        }
    }

    fn handle(&mut self, input: Input, now_ms: u64) {
        // Typing can change a text without changing anything in the view.
        let is_typing = matches!(input, Input::Key { .. } | Input::Text(_));
        let before = self.controller.view.clone();
        let desktop = self.controller.follow(&self.desktop, now_ms);
        let theme = self.themes.of(&desktop);
        let (w, h) = self.display.room();
        let layout = layout_desktop(&desktop, &theme, &self.controller.view, w, h);
        let messages = self.controller.handle(input, &desktop, &layout, now_ms);
        self.is_stale |= is_typing || self.controller.view != before;
        for message in messages {
            if message.msg_type == "os.ask" {
                self.next_tick_ms = now_ms + THINK_MS;
            }
            self.dispatch(message);
        }
        if let Some(words) = self.controller.new_search() {
            self.runtime.search(&words);
        }
        self.look();
    }

    /// A message that makes no sense at this moment does nothing. Real problems are shown on the window.
    fn dispatch(&mut self, message: Message) {
        let window_id = message.window_id.clone();
        match self.runtime.dispatch(message) {
            Ok(()) | Err(OsError::Invalid(_) | OsError::UnknownWindow(_)) => {}
            Err(error) => {
                let is_window = self.runtime.app(&window_id).is_some();
                let front = self.runtime.desktop().focused.unwrap_or_default();
                let place = if is_window { window_id } else { front };
                self.runtime.set_error(&place, Some(error.to_string()));
            }
        }
    }

    /// Takes over what changed in the OS.
    pub fn look(&mut self) {
        let Display { pixels, suited, .. } = self.display;
        let display = Display::new(pixels, pixels, suited, self.runtime.scale());
        if display != self.display {
            self.show_on(display);
        }
        self.runtime.set_display(display);
        let theme = self.themes.in_sizes(self.runtime.theme(), self.runtime.sizes());
        let (w, h) = display.room();
        let area = work_area(&theme, w, h);
        self.runtime.set_area(Rect { x: area.x, y: area.y, w: area.w, h: area.h });
        if self.shown != Some(self.runtime.version()) {
            self.shown = Some(self.runtime.version());
            self.desktop = self.runtime.desktop();
            self.is_stale = true;
        }
        if let Some(found) = self.runtime.new_found() {
            self.controller.show_found(found, &self.desktop);
            self.is_stale = true;
        }
    }

    /// Returns whether the clock in the taskbar has to change.
    fn look_at_clock(&mut self) -> bool {
        let now = now_ms();
        if now / 60_000 == self.minute {
            return false;
        }
        self.minute = now / 60_000;
        (self.controller.view.clock, self.controller.view.today) = wall_clock(now);
        true
    }
}
