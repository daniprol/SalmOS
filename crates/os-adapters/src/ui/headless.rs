//! The renderer without a screen. It keeps the last desktop and shows it as an outline, as
//! characters, as JSON or as a picture.

use std::path::Path;

use os_core::{Desktop, OsError, Renderer};

use super::ascii::ascii;
use super::canvas::Canvas;
use super::canvas::previews::Previews;
use super::draw::paint;
use super::layout::layout_desktop;
use super::outline::outline;
use super::themes::Themes;
use super::view_state::ViewState;

pub struct HeadlessRenderer {
    pub themes: Themes,
    /// Open menus, focus and scrolling, for callers that want to show them.
    pub view: ViewState,
    width: i32,
    height: i32,
    desktop: Desktop,
}

impl HeadlessRenderer {
    /// A screen of `width` by `height` logical pixels.
    pub fn new(themes: Themes, width: i32, height: i32) -> Self {
        let (view, desktop) = (ViewState::default(), Desktop::default());
        HeadlessRenderer { themes, view, width, height, desktop }
    }

    /// The last desktop that was rendered.
    pub fn desktop(&self) -> &Desktop {
        &self.desktop
    }

    /// An indented outline of all widgets, with their ids and state.
    pub fn tree(&self) -> String {
        outline(&self.desktop)
    }

    /// The screen drawn with characters.
    pub fn ascii(&self) -> String {
        let theme = self.themes.find(&self.desktop.theme);
        ascii(&layout_desktop(&self.desktop, theme, &self.view, self.width, self.height))
    }

    pub fn json(&self) -> Result<String, OsError> {
        Ok(serde_json::to_string_pretty(&self.desktop)?)
    }

    /// A PNG picture, drawn with `scale` screen pixels per logical pixel.
    pub fn png(&self, scale: u32) -> Result<Vec<u8>, OsError> {
        let mut canvas = Canvas::with_scale(self.width, self.height, scale);
        canvas.previews = Previews::new(self.themes.all());
        paint(&self.desktop, self.themes.find(&self.desktop.theme), &self.view, &mut canvas);
        canvas.to_png()
    }

    pub fn screenshot(&self, path: &Path, scale: u32) -> Result<(), OsError> {
        std::fs::write(path, self.png(scale)?)
            .map_err(|error| OsError::File(format!("{}: {error}", path.display())))
    }
}

impl Renderer for HeadlessRenderer {
    fn render(&mut self, desktop: &Desktop) -> Result<(), OsError> {
        self.desktop = desktop.clone();
        Ok(())
    }
}
