//! Web pages. The browser itself is an adapter, and slow, so it works on a background thread.

use os_core::{Browsed, OsError, PageAction};
use serde_json::json;

use super::{Outcome, Request};
use crate::runtime::Runtime;

impl Runtime {
    pub(super) fn browse(&mut self, request: Request, action: PageAction) {
        let Some(browser) = self.browser.clone() else {
            let error = OsError::Web("this SalmOS has no browser".into());
            return self.finish(request, Err(error));
        };
        let window_id = request.window_id.clone();
        self.run_in_background(request, move || browser(&window_id, &action).map(outcome));
    }

    /// A window with a page was closed. Without this, the page would go on, with its music.
    pub(crate) fn close_page(&mut self, window_id: &str) {
        if let Some(browser) = &self.browser {
            // There is no window that could show a problem.
            let _ = browser(window_id, &PageAction::Close);
        }
    }
}

fn outcome(browsed: Browsed) -> Outcome {
    let (msg_type, payload) = match browsed {
        Browsed::Page(page) => ("page_loaded", json!({ "page": page })),
        Browsed::Picture(picture) => ("page_picture", json!({ "picture": picture })),
        Browsed::Nothing => ("", json!({})),
    };
    Outcome { msg_type, payload, ..Outcome::default() }
}
