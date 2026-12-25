//! This computer's desktop in a window, shared with others when `--server` is given.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use os_adapters::net::People;
use os_adapters::ui::Themes;
use os_adapters::window::{DesktopWindow, News, UiEvent, WindowOptions};
use os_core::{Message, OsError};
use os_engine::lua::wall_clock;
use os_engine::runtime::Runtime;

use crate::options::Options;
use crate::people::show_people;
use crate::sharing::Sharing;
use crate::{brains, start};

pub fn run(options: &Options) -> Result<(), OsError> {
    let themes = start::load_themes(options)?;
    // Only the stdio brain listens to these answers, and it needs --headless.
    let (_, answers) = std::sync::mpsc::channel();
    let brain = brains::connect(options, answers)?;
    let sharing = options.server.as_deref().map(Sharing::start).transpose()?;
    let window = new_window(options, "SalmOS".into())?;
    let _lock = start::lock_data(options)?;
    let runtime = start::start_runtime(options, &themes, brain)?;

    let files_changed = Arc::new(AtomicBool::new(false));
    let _watcher = start::watch_files(options, files_changed.clone(), window.waker());
    let (size, all) = (start::DESKTOP_SIZE, themes.clone());
    let mut computer = Computer { runtime, themes: all, size, sharing, shown: None, files_changed };
    computer.runtime.on_wake(window.waker());
    if let Some(sharing) = &computer.sharing {
        println!("{}", sharing.invitation());
        sharing.on_wake(window.waker());
    }
    window.run(themes, move |event| computer.step(event))
}

/// A window that is as large as the screen suggests.
pub fn new_window(options: &Options, title: String) -> Result<DesktopWindow, OsError> {
    let (width, height) = start::DESKTOP_SIZE;
    let (width, height, scale) = (width as u32, height as u32, options.scale);
    let clock = || wall_clock(start::now_ms());
    DesktopWindow::new(WindowOptions { title, width, height, scale, clock }).map_err(|error| {
        OsError::Screen(format!("can't open a window. Without a screen, use --headless. {error}"))
    })
}

/// The OS behind the window.
struct Computer {
    runtime: Runtime,
    themes: Themes,
    /// Of the window, in logical pixels.
    size: (i32, i32),
    sharing: Option<Sharing>,
    /// The version of the desktop that is on the screen, and the remote people there.
    shown: Option<(u64, People)>,
    /// Another program changed something in the workspace.
    files_changed: Arc<AtomicBool>,
}

impl Computer {
    /// Makes one event happen. Returns what changed.
    fn step(&mut self, event: UiEvent) -> Result<News, OsError> {
        match event {
            UiEvent::Resized { w, h } => self.size = (w, h),
            UiEvent::Message(message) => self.dispatch(message),
            UiEvent::Search(words) => self.runtime.search(&words),
            UiEvent::Tick => {
                if self.files_changed.swap(false, Ordering::Relaxed) {
                    self.runtime.files_changed();
                }
                self.runtime.tick();
            }
        }
        start::fit_to_screen(&mut self.runtime, &self.themes, self.size);
        if let Some(sharing) = &mut self.sharing {
            sharing.news().iter().for_each(|line| println!("{line}"));
            let messages = sharing.received();
            messages.into_iter().for_each(|message| self.dispatch(message));
        }
        let people = self.sharing.as_ref().map(|it| it.people().clone()).unwrap_or_default();
        let now = Some((self.runtime.version(), people));
        let found = self.runtime.new_found();
        if self.shown == now {
            return Ok(News { desktop: None, found });
        }
        self.shown = now;
        let mut desktop = self.runtime.desktop();
        if let Some(sharing) = &mut self.sharing {
            sharing.publish(&desktop)?;
            show_people(&mut desktop, sharing.people());
        }
        Ok(News { desktop: Some(desktop), found })
    }

    /// A message that makes no sense at this moment, such as an undo with an empty history, does
    /// nothing. Real problems are shown on the window.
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
}
