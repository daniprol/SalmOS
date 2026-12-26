//! Web pages as data. A real Chromium that nobody sees loads them and runs their code. What it
//! would tell a screen reader about a page becomes an [`os_core::Page`].
//!
//! - [`launch`]: finds and starts Chromium.
//! - `bridge`: how it gets its pipes on Windows.
//! - [`pipe`]: talks to it with the Chrome DevTools Protocol.
//! - [`tab`]: carries out one action.
//! - [`settle`]: waits until the page has loaded and is still.
//! - [`view`]: reads the section of the page that the window shows, or takes a picture.
//! - [`reader`]: turns the accessibility tree into the parts of a page.
//! - [`forms`]: fills in fields and clicks.
//!
//! Every window has a Chromium of its own, with an empty profile that is deleted at the end. So
//! windows share no logins, and a page that crashes takes nothing else with it.

#[cfg(windows)]
mod bridge;
mod forms;
mod launch;
mod pipe;
mod reader;
#[cfg(test)]
mod real_tests;
mod settle;
mod tab;
#[cfg(test)]
mod tests;
mod view;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use os_core::{Browsed, Browser, OsError, PageAction};

#[cfg(windows)]
pub use bridge::{BRIDGE, run as run_bridge};
use tab::Tab;

/// The tab of one window. It is empty until the first page and after a crash.
type Slot = Arc<Mutex<Option<Tab>>>;

/// The browser for all windows. Nothing starts before the first page is opened. Without a
/// `program`, it looks for a Chromium or Chrome that is installed.
pub fn connect(program: Option<PathBuf>) -> Browser {
    let slots: Mutex<HashMap<String, Slot>> = Mutex::default();
    Arc::new(move |window_id, action| {
        if *action == PageAction::Close {
            lock(&slots).remove(window_id);
            return Ok(Browsed::Nothing);
        }
        let slot = lock(&slots).entry(window_id.into()).or_default().clone();
        let mut slot = lock(&slot);
        let mut tab = match slot.take() {
            Some(tab) => tab,
            None if matches!(action, PageAction::Open { .. }) => {
                Tab::new(launch::start(&launch::find(program.as_deref())?)?)?
            }
            None => return Err(OsError::Web("This page is closed. Open it again".into())),
        };
        let result = tab.act(action);
        if tab.is_alive() {
            *slot = Some(tab);
        }
        result
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
