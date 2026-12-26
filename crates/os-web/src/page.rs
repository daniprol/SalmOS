//! The way between SalmOS and the page around it: three files in a folder that exists only in the memory
//! of the page. This needs no `unsafe`, and it works the same in a test.
//!
//! - `events`: what the visitor did since the last look, one JSON object per line. The page writes it.
//! - `picture`: the desktop, four bytes for each pixel: red, green, blue, alpha.
//! - `news`: a JSON object for the page. When it is there, `picture` is ready too.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use os_adapters::ui::events::{Input, Mods, press};
use os_core::OsError;
use serde::Deserialize;
use serde_json::json;

use crate::scenes;
use crate::screen::Screen;

/// What the page tells us. Everything is in real pixels.
#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Event {
    /// The page has room for a desktop of this size. `scale` suits the screen.
    Size {
        w: u32,
        h: u32,
        scale: f32,
    },
    Move {
        x: i32,
        y: i32,
    },
    Down {
        x: i32,
        y: i32,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
    },
    RightClick {
        x: i32,
        y: i32,
    },
    Up {
        x: i32,
        y: i32,
    },
    Leave,
    Wheel {
        dy: i32,
    },
    /// Keys with the names that the settings use, such as `ctrl+k`.
    Keys {
        keys: String,
    },
    Text {
        text: String,
    },
    /// Without a text when the browser doesn't give it to us. Then it is what was copied in SalmOS.
    Paste {
        text: Option<String>,
    },
    /// Start again with this example, or with the welcome note.
    Scene {
        id: Option<String>,
    },
    /// The browser began or ended full screen.
    FullScreen {
        on: bool,
    },
}

pub struct Page {
    folder: PathBuf,
    pub screen: Screen,
    started: Instant,
    /// What the visitor copied last, as far as the page knows.
    copied: String,
    pointer: &'static str,
}

impl Page {
    pub fn open(folder: &Path) -> Result<Self, OsError> {
        fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
        Ok(Page {
            folder: folder.into(),
            screen: Screen::new(folder.join("desktops"))?,
            started: Instant::now(),
            copied: String::new(),
            pointer: "default",
        })
    }

    /// Does everything that is to do now. The browser calls it for every frame.
    pub fn turn(&mut self) -> Result<(), OsError> {
        let now_ms = self.started.elapsed().as_millis() as u64;
        let path = self.folder.join("events");
        let events = fs::read_to_string(&path).unwrap_or_default();
        if !events.is_empty() {
            fs::remove_file(&path).map_err(|error| failed(&path, &error))?;
        }
        for line in events.lines() {
            self.handle(serde_json::from_str(line)?, now_ms)?;
        }
        self.screen.pass(now_ms);
        let pointer = if events.is_empty() { self.pointer } else { self.screen.pointer() };
        let has_copied = self.screen.controller.clipboard != self.copied;
        if has_copied {
            self.copied = self.screen.controller.clipboard.clone();
        }
        let full = self.screen.controller.view.full_screen;
        // Only the browser can read the clipboard of the computer. It answers with `Paste`.
        let wants_paste = self.screen.controller.takes_paste();
        let pixels = self.screen.pixels();
        let Some(sheet) = self.screen.draw(now_ms) else {
            if pointer != self.pointer || wants_paste {
                self.pointer = pointer;
                let news = json!({ "pointer": pointer, "paste": wants_paste });
                return self.write("news", news.to_string().as_bytes());
            }
            return Ok(());
        };
        let row = sheet.row();
        let mut news = json!({
            "w": row,
            "pixels": pixels,
            "h": sheet.pixels().len() / 4 / row.max(1),
            "pointer": pointer,
            "full_screen": full,
            "paste": wants_paste,
            "scenes": scenes::titles(),
        });
        if has_copied {
            news["copied"] = self.copied.as_str().into();
        }
        write(&self.folder.join("picture"), sheet.pixels())?;
        self.pointer = pointer;
        self.write("news", news.to_string().as_bytes())
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), OsError> {
        write(&self.folder.join(name), bytes)
    }

    fn handle(&mut self, event: Event, now_ms: u64) -> Result<(), OsError> {
        let at = |x, y| (self.screen.logical(x), self.screen.logical(y));
        let input = match event {
            Event::Size { w, h, scale } => return self.screen.resize((w, h), scale),
            Event::Scene { id } => {
                let scene = id.as_deref().and_then(scenes::find);
                return self.screen.restart(scene, now_ms);
            }
            Event::Paste { text } => {
                let text = text.unwrap_or_else(|| self.screen.controller.clipboard.clone());
                self.copied.clone_from(&text);
                self.screen.paste(text, now_ms);
                return Ok(());
            }
            Event::FullScreen { on } => {
                self.screen.controller.view.full_screen = on;
                return Ok(());
            }
            Event::Move { x, y } => {
                let (x, y) = at(x, y);
                Input::MouseMove { x, y }
            }
            Event::Down { x, y, ctrl, shift, alt } => {
                let (x, y) = at(x, y);
                Input::MouseDown { x, y, mods: Mods { ctrl, shift, alt, ..Mods::default() } }
            }
            Event::RightClick { x, y } => {
                let (x, y) = at(x, y);
                Input::RightClick { x, y }
            }
            Event::Up { x, y } => {
                let (x, y) = at(x, y);
                Input::MouseUp { x, y }
            }
            Event::Leave => Input::MouseLeave,
            Event::Wheel { dy } => Input::Wheel { dy: self.screen.logical(dy) },
            Event::Text { text } => Input::Text(text),
            // A browser has names for keys that SalmOS doesn't know, and they do nothing.
            Event::Keys { keys } => match keys.parse().ok().and_then(|keys| press(&keys)) {
                Some(input) => input,
                None => return Ok(()),
            },
        };
        self.screen.input(input, now_ms);
        Ok(())
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), OsError> {
    fs::write(path, bytes).map_err(|error| failed(path, &error))
}

fn failed(path: &Path, error: &std::io::Error) -> OsError {
    OsError::File(format!("{}: {error}", path.display()))
}
