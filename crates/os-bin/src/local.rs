//! This computer's desktop in a window, shared with others when the person wants it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;

use os_adapters::net::People;
use os_adapters::ui::Themes;
use os_adapters::window::{Clipboard, DesktopWindow, News, UiEvent, WindowOptions};
use os_core::{Display, Message, OsError};
use os_engine::lua::wall_clock;
use os_engine::runtime::{Runtime, now_ms};

use crate::devices::Devices;
use crate::options::Options;
use crate::people::show_people;
use crate::sharing::{NEARBY, Sharing};
use crate::{brains, start};

pub fn run(options: &Options) -> Result<(), OsError> {
    let themes = start::load_themes(options)?;
    // Only the stdio brain listens to these answers, and it needs --headless.
    let (_, answers) = std::sync::mpsc::channel();
    let agent = brains::connect(options, answers)?;
    let window = new_window("SalmOS".into())?;
    let _lock = start::lock_data(options)?;
    let mut runtime = start::start_runtime(options, &themes, agent)?;
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::from(window.waker());
    let devices = start::open_devices(options, &mut runtime, wake.clone())?;
    let sharing = Sharing::new(options.server.as_deref(), devices.identity(), NEARBY, wake)?;

    let files_changed = Arc::new(AtomicBool::new(false));
    start::watch_files(options, files_changed.clone(), window.waker());
    let (clipboard, copied) = (window.clipboard(), None);
    let mut computer = Computer {
        runtime,
        themes: themes.clone(),
        display: Display::default(),
        clipboard,
        copied,
        sharing,
        devices,
        shown: None,
        files_changed,
    };
    computer.runtime.on_wake(window.waker());
    if let Some(invitation) = computer.sharing.invite_all(&mut computer.runtime, &computer.devices)
    {
        println!("{invitation}");
    }
    let scale = computer.runtime.scale();
    window.run(themes, scale, move |event| computer.step(event))
}

/// A window that is as large as the screen suggests.
pub fn new_window(title: String) -> Result<DesktopWindow, OsError> {
    let (width, height) = start::DESKTOP_SIZE;
    let clock = || wall_clock(now_ms());
    DesktopWindow::new(WindowOptions { title, width, height, clock }).map_err(|error| {
        OsError::Screen(format!("can't open a window. Without a screen, use --headless. {error}"))
    })
}

/// The OS behind the window.
struct Computer {
    runtime: Runtime,
    themes: Themes,
    /// How large the window is, and everything in it.
    display: Display,
    clipboard: Clipboard,
    /// What is copied in any program. `None` while the person doesn't want us to look.
    copied: Option<Receiver<String>>,
    sharing: Sharing,
    devices: Devices,
    /// The version of the desktop that is on the screen and of those on other devices, and the remote people there.
    shown: Option<(u64, u64, Display, People)>,
    /// Another program changed something in the workspace.
    files_changed: Arc<AtomicBool>,
}

impl Computer {
    /// Makes one event happen. Returns what changed.
    fn step(&mut self, event: UiEvent) -> Result<News, OsError> {
        match event {
            UiEvent::Resized(display) => self.display = display,
            UiEvent::Message(message) => {
                if let Some(message) = self.devices.send(message) {
                    self.dispatch(message);
                }
            }
            // Nobody finds files on another computer from here.
            UiEvent::Search(_) if self.devices.is_away() => {}
            UiEvent::Search(words) => self.runtime.search(&words),
            UiEvent::Tick => {
                if self.files_changed.swap(false, Ordering::Relaxed) {
                    self.runtime.files_changed();
                }
                self.runtime.tick();
            }
        }
        start::fit_to_screen(&mut self.runtime, &self.themes, self.display);
        self.sharing.news().iter().for_each(|line| println!("{line}"));
        let messages = self.sharing.received();
        messages.into_iter().for_each(|message| self.dispatch(message));
        self.devices.step(&mut self.runtime, &mut self.sharing)?;
        self.sharing.follow(&mut self.runtime, &self.devices);
        // The link of a new invitation is there only now.
        self.look_at_clipboard()?;
        let people = self.sharing.people().clone();
        let now = Some((self.runtime.version(), self.devices.version(), self.display, people));
        let (found, scale) = (self.runtime.new_found(), self.runtime.scale());
        if self.shown == now {
            return Ok(News { desktop: None, found, scale });
        }
        self.shown = now;
        self.sharing.publish(&mut self.runtime)?;
        let mut desktop = self.runtime.desktop();
        show_people(&mut desktop, self.sharing.people());
        let desktop = self.devices.shown(desktop, &self.runtime, &self.themes, self.display);
        Ok(News { desktop: Some(desktop), found, scale })
    }

    /// Follows the setting, tells the OS what the person copied, and copies what they copied with a button.
    fn look_at_clipboard(&mut self) -> Result<(), OsError> {
        if let Some(text) = self.runtime.text_to_copy() {
            self.clipboard.write(text);
        }
        match (self.runtime.watches_clipboard(), &self.copied) {
            (true, None) => self.copied = Some(self.clipboard.watch()),
            (false, Some(_)) => {
                self.clipboard.rest();
                self.copied = None;
            }
            _ => {}
        }
        let latest = self.copied.as_ref().and_then(|copied| copied.try_iter().last());
        latest.map_or(Ok(()), |text| self.runtime.copied(&text))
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
