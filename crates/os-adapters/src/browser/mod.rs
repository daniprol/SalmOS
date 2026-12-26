//! Web pages as data. A real Chromium that nobody sees loads them and runs their code. What it
//! would tell a screen reader about a page becomes an [`os_core::Page`].
//!
//! - [`chromium`]: the one that all windows share.
//! - [`launch`]: finds and starts Chromium.
//! - [`install`]: how to get one where there is none.
//! - `bridge`: how it gets its pipes on Windows.
//! - [`pipe`]: talks to it with the Chrome DevTools Protocol.
//! - [`tab`]: carries out one action.
//! - [`visit`]: goes from one page to another.
//! - [`settle`]: waits until the page has loaded and is still.
//! - [`view`]: reads the section of the page that the window shows, or takes a picture.
//! - [`reader`]: turns the accessibility tree into the parts of a page.
//! - [`forms`]: fills in fields and clicks.
//! - [`touch`]: the mouse and the keys on the picture of a page.
//!
//! All windows share one Chromium, which starts with the first page and ends with the last one. Its
//! profile is deleted then. Each window has cookies of its own, so windows share no logins, and
//! each page has a process of its own, so one that crashes takes no other with it.

#[cfg(windows)]
mod bridge;
mod chromium;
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

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use os_core::{Browsed, Browser, OsError, PageAction, tr};

#[cfg(windows)]
pub use bridge::{BRIDGE, run as run_bridge};
use chromium::Chromium;
use tab::Tab;

/// The tab of one window. It is empty until the first page and after a crash.
#[derive(Default)]
struct Slot {
    tab: Mutex<Option<Tab>>,
    /// How many actions wait for the tab.
    waiting: Arc<AtomicUsize>,
}

/// The browser for all windows. Nothing starts before the first page is opened. Without a
/// `program`, it looks for a Chromium or Chrome that is installed.
pub fn connect(program: Option<PathBuf>) -> Browser {
    let slots: Mutex<HashMap<String, Arc<Slot>>> = Mutex::default();
    let running: Mutex<Weak<Chromium>> = Mutex::default();
    Arc::new(move |window_id, action| {
        if *action == PageAction::Close {
            let slot = lock(&slots).remove(window_id);
            // The others don't wait for the end of the page.
            drop(slot);
            return Ok(Browsed::Nothing);
        }
        let slot = lock(&slots).entry(window_id.into()).or_default().clone();
        slot.waiting.fetch_add(1, Ordering::Relaxed);
        let mut place = lock(&slot.tab);
        slot.waiting.fetch_sub(1, Ordering::Relaxed);
        let mut tab = match place.take() {
            Some(tab) => tab,
            None if matches!(action, PageAction::Open { .. }) => {
                match new_tab(&mut lock(&running), program.as_deref()) {
                    Ok(mut tab) => {
                        tab.waiting = slot.waiting.clone();
                        tab
                    }
                    Err(Some(error)) if program.is_some() => return Err(error),
                    Err(error) => {
                        let problem = error.map(|it| it.to_string()).unwrap_or_default();
                        return Ok(Browsed::NoBrowser { problem, install: install::command() });
                    }
                }
            }
            None => return Err(OsError::Web(tr("This page is closed. Open it again").into())),
        };
        let result = tab.act(action);
        if tab.is_alive() {
            *place = Some(tab);
        }
        result
    })
}

/// A page in the Chromium that is running, or in a new one.
fn new_tab(running: &mut Weak<Chromium>, program: Option<&Path>) -> Result<Tab, Option<OsError>> {
    // When it has just ended, or got stuck, the next one does the work.
    if let Some(tab) = running.upgrade().and_then(|chromium| Tab::new(chromium).ok()) {
        return Ok(tab);
    }
    let tab = first_that_starts(&launch::find(program))?;
    *running = Arc::downgrade(&tab.chromium);
    Ok(tab)
}

/// A program can be there and not work, for example when it only says how to install the real one.
/// When none works, this returns what is wrong with the best one, if there is one.
fn first_that_starts(programs: &[PathBuf]) -> Result<Tab, Option<OsError>> {
    let mut problem = None;
    for program in programs {
        match launch::start(program).and_then(Chromium::new).and_then(Tab::new) {
            Ok(tab) => return Ok(tab),
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    Err(problem)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
