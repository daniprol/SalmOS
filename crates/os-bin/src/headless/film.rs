//! `--film`: a picture of the screen each time that it changes, to make a video of a session. The
//! name of each is the time in milliseconds since the start, such as `00001250.png`.

use std::path::PathBuf;
use std::time::Instant;

use os_adapters::ui::{HeadlessRenderer, ViewState};
use os_core::{Desktop, OsError, Renderer};

pub struct Film {
    folder: PathBuf,
    scale: f32,
    start: Instant,
    /// The desktop in the last picture, and what this screen added.
    shown: (Desktop, ViewState),
}

impl Film {
    pub fn new(folder: PathBuf, scale: f32) -> Result<Self, OsError> {
        std::fs::create_dir_all(&folder)
            .map_err(|error| OsError::File(format!("{}: {error}", folder.display())))?;
        Ok(Film { folder, scale, start: Instant::now(), shown: Default::default() })
    }

    /// Takes a picture if the desktop is not the same as in the last one.
    pub fn look(
        &mut self,
        desktop: &Desktop,
        renderer: &mut HeadlessRenderer,
    ) -> Result<(), OsError> {
        renderer.render(desktop)?;
        if self.shown.0 == *desktop && self.shown.1 == renderer.controller.view {
            return Ok(());
        }
        self.shown = (desktop.clone(), renderer.controller.view.clone());
        let time = self.start.elapsed().as_millis();
        renderer.screenshot(&self.folder.join(format!("{time:08}.png")), self.scale)
    }
}
