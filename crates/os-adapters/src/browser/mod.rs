//! Web pages as data. A real Chromium that nobody sees loads them and runs their code. What it
//! would tell a screen reader about a page becomes an [`os_core::Page`].
//!
//! - [`chromium`]: the one that all windows share.
//! - [`launch`]: finds and starts Chromium.
//! - [`install`]: how to get one where there is none.
//! - `bridge`: how it gets its pipes on Windows.
//! - [`pipe`]: talks to it with the Chrome DevTools Protocol.
//! - [`window`]: the tabs of a window.
//! - [`tab`]: carries out one action.
//! - [`visit`]: goes from one page to another.
//! - [`settle`]: waits until the page has loaded and is still.
//! - [`view`]: reads the section of the page that the window shows, or takes a picture.
//! - [`reader`]: turns the accessibility tree into the parts of a page.
//! - [`forms`]: fills in fields and clicks.
//! - [`touch`]: the mouse and the keys on the picture of a page.
//! - [`draw`]: a picture of a page that is already here, such as a letter.
//!
//! All windows share one Chromium, which starts with the first page and ends with the last one. Its
//! profile is deleted then. Each window has cookies of its own, so windows share no logins, and
//! each page has a process of its own, so one that crashes takes no other with it.

#[cfg(windows)]
mod bridge;
mod chromium;
mod draw;
mod forms;
mod install;
mod launch;
mod pipe;
mod reader;
#[cfg(test)]
mod real_tests;
mod settle;
mod tab;
#[cfg(test)]
mod tests;
mod touch;
mod view;
mod visit;
mod window;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use os_core::{Browsed, Browser, OsError, PageAction};

#[cfg(windows)]
pub use bridge::{BRIDGE, run as run_bridge};
use chromium::{Chromium, Space};
pub(crate) use draw::draw;
pub(crate) use launch::PROFILE;
use tab::Tab;
use window::Window;

/// The browser for all windows. Nothing starts before the first page is opened. Without a
/// `program`, it looks for a Chromium or Chrome that is installed.
pub fn connect(program: Option<PathBuf>) -> Browser {
    let windows: Mutex<HashMap<String, Arc<Window>>> = Mutex::default();
    let engine = Engine { program, running: Mutex::default() };
    Arc::new(move |window_id, action, scale| {
        if *action == PageAction::Close {
            let window = lock(&windows).remove(window_id);
            // The others don't wait for the end of the pages.
            drop(window);
            return Ok(Browsed::Nothing);
        }
        let window = lock(&windows).entry(window_id.into()).or_default().clone();
        window.act(&engine, action, scale)
    })
}

/// Starts Chromium when somebody needs it.
struct Engine {
    /// The one that the person chose.
    program: Option<PathBuf>,
    running: Mutex<Weak<Chromium>>,
}

impl Engine {
    /// An empty page with the cookies of a window, if that has some already. Without a Chromium, the
    /// error says what is wrong with the best one, if there is one. A new Chromium gets the `scale`.
    fn new_tab(&self, space: Option<Arc<Space>>, scale: u16) -> Result<Tab, Option<OsError>> {
        if let Some(tab) = space.and_then(|space| Tab::new(space).ok()) {
            return Ok(tab);
        }
        // When it has just ended, or got stuck, the next one does the work.
        let mut running = lock(&self.running);
        let tab_in = |chromium| Space::new(chromium).and_then(Tab::new);
        if let Some(tab) = running.upgrade().and_then(|chromium| tab_in(chromium).ok()) {
            return Ok(tab);
        }
        // A program can be there and not work, for example when it only says how to install the real
        // one.
        let mut problem = None;
        let scale = launch::scale(scale);
        for program in launch::find(self.program.as_deref()) {
            match launch::start(&program, &[&scale]).and_then(Chromium::new).and_then(tab_in) {
                Ok(tab) => {
                    *running = Arc::downgrade(&tab.space.chromium);
                    return Ok(tab);
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        Err(problem)
    }

    /// What the window shows without a Chromium.
    fn no_browser(&self, problem: Option<OsError>) -> Result<Browsed, OsError> {
        match problem {
            Some(error) if self.program.is_some() => Err(error),
            problem => {
                let problem = problem.map(|it| it.to_string()).unwrap_or_default();
                Ok(Browsed::NoBrowser { problem, install: install::command() })
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
