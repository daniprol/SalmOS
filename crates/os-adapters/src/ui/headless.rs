//! The renderer without a screen. It keeps the last desktop and shows it as an outline, as
//! characters, as JSON or as a picture.

use std::path::Path;
use std::time::Duration;

use os_core::{Desktop, Message, OsError, Renderer};

use super::ascii::ascii;
use super::draw::{Sheet, paint};
use super::events::{Controller, Input};
use super::layout::layout_desktop;
use super::outline::{outline, with_visible_rows};
use super::themes::Themes;

/// Longer than a double click, and long enough to read a question.
const BETWEEN_INPUTS: Duration = Duration::from_millis(500);

pub struct HeadlessRenderer {
    pub themes: Themes,
    /// The person at this screen: the keyboard, the mouse, and what they change here.
    pub controller: Controller,
    /// The time for the controller. It goes on with each input and with [`Self::pass`], so that a
    /// script always gives the same pictures.
    now_ms: u64,
    width: i32,
    height: i32,
    desktop: Desktop,
}

impl HeadlessRenderer {
    /// A screen of `width` by `height` logical pixels.
    pub fn new(themes: Themes, width: i32, height: i32) -> Self {
        let (controller, desktop) = (Controller::default(), Desktop::default());
        HeadlessRenderer { themes, controller, now_ms: 0, width, height, desktop }
    }

    /// Time goes by.
    pub fn pass(&mut self, time: Duration) {
        self.now_ms += time.as_millis() as u64;
    }

    /// The person does something. Returns the messages to send.
    pub fn input(&mut self, input: Input) -> Vec<Message> {
        self.pass(BETWEEN_INPUTS);
        let desktop = self.controller.follow(&self.desktop, self.now_ms);
        let theme = &*self.themes.find(&desktop.theme);
        let view = self.controller.view.clone();
        let layout = layout_desktop(&desktop, theme, &view, self.width, self.height);
        self.controller.handle(input, &desktop, &layout, self.now_ms)
    }

    /// The middle of a widget on the screen. The agent box and the Ask button are in the window
    /// `desktop`.
    pub fn place_of(&self, window: &str, widget: &str) -> Option<(i32, i32)> {
        let theme = &*self.themes.find(&self.desktop.theme);
        let view = &self.controller.view;
        let layout = layout_desktop(&self.desktop, theme, view, self.width, self.height);
        let shown = layout.find(window, widget)?;
        let rect = shown.rect.intersect(shown.clip);
        (rect.w > 0 && rect.h > 0).then_some((rect.x + rect.w / 2, rect.y + rect.h / 2))
    }

    /// The last desktop that was rendered.
    pub fn desktop(&self) -> &Desktop {
        &self.desktop
    }

    /// An indented outline of all widgets, with their ids and state. A feed has the rows that show.
    pub fn tree(&self) -> String {
        let theme = &*self.themes.find(&self.desktop.theme);
        let view = &self.controller.view;
        let layout = layout_desktop(&self.desktop, theme, view, self.width, self.height);
        outline(&with_visible_rows(&self.desktop, &layout))
    }

    /// The screen drawn with characters.
    pub fn ascii(&self) -> String {
        let theme = &*self.themes.find(&self.desktop.theme);
        ascii(&layout_desktop(&self.desktop, theme, &self.controller.view, self.width, self.height))
    }

    pub fn json(&self) -> Result<String, OsError> {
        Ok(serde_json::to_string_pretty(&self.desktop)?)
    }

    /// A PNG picture, drawn with `scale` screen pixels per logical pixel.
    pub fn png(&self, scale: u32) -> Result<Vec<u8>, OsError> {
        let mut sheet = Sheet::new(self.width, self.height, scale);
        paint(&self.desktop, &self.themes, &self.controller.view, &mut sheet);
        sheet.to_png()
    }

    pub fn screenshot(&self, path: &Path, scale: u32) -> Result<(), OsError> {
        std::fs::write(path, self.png(scale)?)
            .map_err(|error| OsError::File(format!("{}: {error}", path.display())))
    }
}

impl Renderer for HeadlessRenderer {
    fn render(&mut self, desktop: &Desktop) -> Result<(), OsError> {
        self.controller.follow(desktop, self.now_ms);
        self.desktop = desktop.clone();
        Ok(())
    }
}
