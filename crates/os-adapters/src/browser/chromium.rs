//! The one Chromium that all windows share. Each window gets a space of its own for its pages, so
//! windows share no cookies and no logins.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use os_core::{OsError, tr, tr_with};
use serde_json::{Value, json};

use super::launch::Process;
use super::pipe::{CallError, Pipe};
use super::tab::text;

/// How long Chromium may take to start. The first time after Windows has started needs almost 10
/// seconds.
pub const START: Duration = Duration::from_secs(40);

/// It ends when nobody has a page of it anymore.
pub struct Chromium {
    /// For everything that is not about one page.
    pipe: Mutex<Pipe>,
    /// After the pipe, because Chromium ends when that is closed. A test has no process.
    _process: Option<Process>,
}

impl Chromium {
    pub fn new((process, mut pipe): (Process, Pipe)) -> Result<Arc<Self>, OsError> {
        pipe.call("Browser.getVersion", json!({}), START).map_err(|error| match error {
            CallError::Closed => {
                let reason = process.last_words();
                OsError::Web(tr_with("The browser did not start: {reason}", &[("reason", &reason)]))
            }
            CallError::TimedOut => OsError::Web(tr("The browser takes too long to start").into()),
            error => error.into(),
        })?;
        Ok(Arc::new(Chromium { pipe: Mutex::new(pipe), _process: Some(process) }))
    }

    #[cfg(test)]
    pub fn connected(pipe: Pipe) -> Arc<Self> {
        Arc::new(Chromium { pipe: Mutex::new(pipe), _process: None })
    }

    /// Calls a method that is not about one page.
    fn call(&self, method: &str, params: Value) -> Result<Value, CallError> {
        self.pipe.lock().unwrap_or_else(PoisonError::into_inner).call(method, params, START)
    }

    /// The same when nobody needs the result. When Chromium has ended, nobody needs anything.
    fn tell(&self, method: &str, params: Value) {
        let _ = self.pipe.lock().unwrap_or_else(PoisonError::into_inner).tell(method, params);
    }
}

/// The cookies of one window, and the pages that use them. When the last page is gone, Chromium
/// forgets all that they stored.
pub struct Space {
    pub chromium: Arc<Chromium>,
    /// The name of Chromium for it.
    pub id: String,
    visits: AtomicU64,
}

impl Space {
    pub fn new(chromium: Arc<Chromium>) -> Result<Arc<Self>, OsError> {
        let space = chromium.call("Target.createBrowserContext", json!({}))?;
        Ok(Arc::new(Space {
            chromium,
            id: text(&space["browserContextId"]),
            visits: AtomicU64::new(0),
        }))
    }

    /// Opens an empty page. Returns the pipe for it, and its name.
    pub fn new_page(&self) -> Result<(Pipe, String), CallError> {
        let page = json!({ "url": "about:blank", "browserContextId": self.id });
        let page = text(&self.chromium.call("Target.createTarget", page)?["targetId"]);
        let attach = json!({ "targetId": page, "flatten": true });
        let attached = self.chromium.call("Target.attachToTarget", attach)?;
        let pipe = self.chromium.pipe.lock().unwrap_or_else(PoisonError::into_inner);
        Ok((pipe.of_page(text(&attached["sessionId"])), page))
    }

    /// The number of the next visit of a page. No two tabs have the same, so a click that was meant
    /// for one of them does nothing in another.
    pub fn next_visit(&self) -> u64 {
        self.visits.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn close_page(&self, page: &str) {
        self.chromium.tell("Target.closeTarget", json!({ "targetId": page }));
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        let space = json!({ "browserContextId": self.id });
        self.chromium.tell("Target.disposeBrowserContext", space);
    }
}
