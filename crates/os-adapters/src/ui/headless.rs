//! The renderer without a screen. It keeps the last desktop and shows it as an outline, as
//! characters, as JSON or as a picture.

use std::path::Path;
use std::time::Duration;

use os_core::{Desktop, Display, GIVING_ROW, Held, Message, OsError, Renderer};

#[cfg(not(target_family = "wasm"))]
use super::access::{Heard, describe, spoken};
use super::ascii::ascii;
use super::draw::{Sheet, paint};
use super::events::find::placed;
use super::events::{Controller, Input};
use super::hit::{Hit, hit};
use super::layout::{Parts, ScreenLayout, layout_desktop};
use super::outline::{outline, with_visible_rows};
use super::themes::Themes;
use super::view_state::WidgetKey;

/// Longer than a double click, and long enough to read a question.
const BETWEEN_INPUTS: Duration = Duration::from_millis(500);

pub struct HeadlessRenderer {
    pub themes: Themes,
    /// The person at this screen: the keyboard, the mouse, and what they change here.
    pub controller: Controller,
    /// The time for the controller. It goes on with each input and with [`Self::pass`], so that a
    /// script always gives the same pictures.
    now_ms: u64,
    display: Display,
    desktop: Desktop,
}

impl HeadlessRenderer {
    pub fn new(themes: Themes, display: Display) -> Self {
        let (controller, desktop) = (Controller::default(), Desktop::default());
        HeadlessRenderer { themes, controller, now_ms: 0, display, desktop }
    }

    /// Another screen, or another scale on the same one.
    pub fn show_on(&mut self, display: Display) {
        self.display = display;
    }

    /// The desktop in logical pixels.
    fn layout<'a>(&self, desktop: &'a Desktop) -> ScreenLayout<'a> {
        let (w, h) = self.display.room();
        layout_desktop(desktop, &self.themes.of(desktop), &self.controller.view, w, h)
    }

    /// Time goes by.
    pub fn pass(&mut self, time: Duration) {
        self.now_ms += time.as_millis() as u64;
    }

    /// The person does something. Returns the messages to send.
    pub fn input(&mut self, input: Input) -> Vec<Message> {
        self.pass(BETWEEN_INPUTS);
        self.quick_input(input)
    }

    /// The same without a pause before it, for the second half of a double click.
    pub fn quick_input(&mut self, input: Input) -> Vec<Message> {
        let desktop = self.controller.follow(&self.desktop, self.now_ms);
        let layout = self.layout(&desktop);
        self.controller.handle(input, &desktop, &layout, self.now_ms)
    }

    /// The person holds files from another program over this place.
    pub fn hold_files(&mut self, files: Vec<Held>, (x, y): (i32, i32)) {
        let desktop = self.controller.follow(&self.desktop, self.now_ms);
        let layout = self.layout(&desktop);
        self.controller.hold_files(files, Some((x, y)), &desktop, &layout);
    }

    /// The middle of a widget on the screen. The agent box and the Ask button are in the window
    /// `desktop`.
    pub fn place_of(&self, window: &str, widget: &str) -> Option<(i32, i32)> {
        let layout = self.layout(&self.desktop);
        // Where nothing else can be pressed, because the middle of a row can be a button.
        if widget.starts_with(GIVING_ROW) {
            let row = placed(&layout, &WidgetKey::new(window, widget))?;
            let rect = row.rect.intersect(row.clip);
            let y = rect.y + rect.h / 2;
            let is_free = |x: &i32| matches!(hit(&layout, *x, y), Some(Hit::Given(_)));
            return (rect.x..rect.right()).find(is_free).map(|x| (x, y));
        }
        let shown = layout.find(window, widget)?;
        let rect = shown.rect.intersect(shown.clip);
        (rect.w > 0 && rect.h > 0).then_some((rect.x + rect.w / 2, rect.y + rect.h / 2))
    }

    /// The middle of a row of a list, table or feed, or of a tab or option. A row that doesn't show is
    /// scrolled into view.
    pub fn place_of_entry(&mut self, window: &str, widget: &str, n: usize) -> Option<(i32, i32)> {
        for _ in 0..2 {
            let layout = self.layout(&self.desktop);
            let shown = layout.find(window, widget)?;
            let rect = match &shown.parts {
                Parts::Rows(part) => {
                    let row = part.rows.iter().find(|(index, _)| *index == n);
                    let row_h = part.rows.first()?.1.h;
                    match row.filter(|(_, row)| row.bottom() <= part.view.bottom() + 1) {
                        Some((_, row)) if row.y >= part.view.y => *row,
                        _ => {
                            let key = WidgetKey::new(window, widget);
                            let offset = i32::try_from(n).ok()?.checked_mul(row_h)?;
                            self.controller.view.scroll.insert(key, offset);
                            continue;
                        }
                    }
                }
                Parts::Feed(part) => {
                    let line = part.lines.iter().find(|line| line.index == n);
                    match line.map(|line| line.words) {
                        Some(row) if row.y >= part.view.y && row.bottom() <= part.view.bottom() => {
                            row
                        }
                        _ if n < part.total => {
                            let key = WidgetKey::new(window, widget);
                            let place = self.controller.view.feeds.entry(key).or_default();
                            place.show = Some(n);
                            continue;
                        }
                        _ => return None,
                    }
                }
                Parts::Options(options) => *options.get(n)?,
                Parts::Tabs(part) => *part.tabs.get(n)?,
                _ => return None,
            };
            let rect = rect.intersect(shown.clip);
            let middle = (rect.x + rect.w / 2, rect.y + rect.h / 2);
            return (rect.w > 0 && rect.h > 0).then_some(middle);
        }
        None
    }

    /// The last desktop that was rendered.
    pub fn desktop(&self) -> &Desktop {
        &self.desktop
    }

    /// An indented outline of all widgets, with their ids and state. A feed has the rows that show.
    pub fn tree(&self) -> String {
        let layout = self.layout(&self.desktop);
        outline(&with_visible_rows(&self.desktop, &layout))
    }

    /// What a screen reader gets, as an outline.
    #[cfg(not(target_family = "wasm"))]
    pub fn spoken(&self) -> String {
        let (view, heard) = (&self.controller.view, Heard::default());
        let told = describe(&self.desktop, &self.layout(&self.desktop), view, &heard, 1.0);
        spoken(&told)
    }

    /// The screen drawn with characters.
    pub fn ascii(&self) -> String {
        ascii(&self.layout(&self.desktop))
    }

    pub fn json(&self) -> Result<String, OsError> {
        Ok(serde_json::to_string_pretty(&self.desktop)?)
    }

    /// A PNG picture with `sharpness` pixels for each pixel of the screen.
    pub fn png(&self, sharpness: f32) -> Result<Vec<u8>, OsError> {
        let (w, h) = self.display.room();
        let mut sheet = Sheet::new(w, h, self.display.factor() * sharpness);
        paint(&self.desktop, &self.themes, &self.controller.view, &mut sheet);
        sheet.to_png()
    }

    pub fn screenshot(&self, path: &Path, sharpness: f32) -> Result<(), OsError> {
        std::fs::write(path, self.png(sharpness)?)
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
