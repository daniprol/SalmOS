//! `--film`: a picture of the screen each time that it changes, to make a video of a session. The
//! name of each is the time in milliseconds since the start, such as `00001250.png`.

use std::path::PathBuf;
use std::time::Instant;

use os_adapters::ui::{HeadlessRenderer, ViewState};
use os_core::{OsError, Renderer};
use os_engine::runtime::Runtime;

pub struct Film {
    folder: PathBuf,
    scale: u32,
    start: Instant,
    /// The version of the desktop in the last picture, and what this screen added.
    shown: (u64, ViewState),
}

impl Film {
    pub fn new(folder: PathBuf, scale: u32) -> Result<Self, OsError> {
        std::fs::create_dir_all(&folder)
            .map_err(|error| OsError::File(format!("{}: {error}", folder.display())))?;
        Ok(Film { folder, scale, start: Instant::now(), shown: Default::default() })
    }

    /// Takes a picture if the desktop is not the same as in the last one.
    pub fn look(
        &mut self,
        runtime: &mut Runtime,
        renderer: &mut HeadlessRenderer,
    ) -> Result<(), OsError> {
        renderer.render(&runtime.desktop())?;
        if self.shown.0 == runtime.version() && self.shown.1 == renderer.controller.view {
            return Ok(());
        }
        self.shown = (runtime.version(), renderer.controller.view.clone());
        let time = self.start.elapsed().as_millis();
        renderer.screenshot(&self.folder.join(format!("{time:08}.png")), self.scale)
    }
}
