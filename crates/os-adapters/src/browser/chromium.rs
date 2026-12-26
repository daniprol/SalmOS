//! The one Chromium that all windows share. Each window gets a page in a space of its own, so they
//! share no cookies and no logins.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use os_core::{OsError, tr, tr_with};
use serde_json::json;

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

/// An empty page of its own for a window.
pub struct NewPage {
    pub pipe: Pipe,
    /// The space with the cookies of this page, and with the windows that it opens.
    pub space: String,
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

    pub fn new_page(&self) -> Result<NewPage, CallError> {
        let mut pipe = self.pipe.lock().unwrap_or_else(PoisonError::into_inner);
        let space = pipe.call("Target.createBrowserContext", json!({}), START)?;
        let space = text(&space["browserContextId"]);
        let page = json!({ "url": "about:blank", "browserContextId": space });
        let page = pipe.call("Target.createTarget", page, START)?;
        let attach = json!({ "targetId": page["targetId"], "flatten": true });
        let attached = pipe.call("Target.attachToTarget", attach, START)?;
        Ok(NewPage { pipe: pipe.of_page(text(&attached["sessionId"])), space })
    }

    /// Closes a page and forgets all that it stored.
    pub fn close(&self, space: &str) {
        let mut pipe = self.pipe.lock().unwrap_or_else(PoisonError::into_inner);
        // When Chromium has ended, the page is gone anyway.
        let _ = pipe.tell("Target.disposeBrowserContext", json!({ "browserContextId": space }));
    }
}
