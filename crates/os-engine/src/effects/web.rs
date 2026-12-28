//! Web pages, and packages from the web. What reads them is an adapter, and slow, so it works on a
//! background thread.

use os_core::{Browsed, OsError, PageAction, tr};
use serde_json::json;

use super::{Outcome, Request};
use crate::harness::pages::page_of_run;
use crate::runtime::Runtime;

/// The answer to [`os_core::Command::ReadPackage`].
pub(crate) const PACKAGE_READ: &str = "package_read";
/// All of the text of a page.
pub(super) const PAGE_LOADED: &str = "page_loaded";
pub(super) const PAGE_PICTURE: &str = "page_picture";

impl Runtime {
    pub(super) fn browse(&mut self, request: Request, mut action: PageAction) {
        let Some(browser) = self.browser.clone() else {
            let error = OsError::Web(tr("this SalmOS has no browser").into());
            return self.finish(request, Err(error));
        };
        // A page can make a click on any link do something, such as buy. Nobody is asked about links,
        // so everybody but the person only gets to the address.
        if let PageAction::Follow { click, .. } = &mut action {
            *click = request.acting_as().is_owner();
        }
        // An agent can read a page without a window.
        let window_id = match request.ticket.and(request.run()) {
            Some(run) => page_of_run(run),
            None => request.window_id.clone(),
        };
        if let (true, Some(hand)) = (action.is_about_tabs(), self.hands.get_mut(&window_id)) {
            hand.forget();
        }
        let scale = self.display.scale;
        self.run_in_background(request, move || browser(&window_id, &action, scale).map(outcome));
    }

    pub(super) fn read_package(&mut self, request: Request, address: String) {
        let Some(read) = self.package_reader.clone() else {
            let error =
                OsError::Web(tr("this SalmOS can't open links. Import a file instead").into());
            return self.finish(request, Err(error));
        };
        self.look_for_checks();
        self.run_in_background(request, move || {
            let (package, source) = read(&address)?;
            let payload = json!({ "address": address, "package": package, "source": source });
            Ok(Outcome { msg_type: PACKAGE_READ, payload, ..Outcome::default() })
        });
    }

    /// A window with a page was closed, or an agent has read enough. Without this, the page would go on, with its music.
    pub(crate) fn close_page(&mut self, window_id: &str) {
        self.hands.remove(window_id);
        if let Some(browser) = &self.browser {
            // There is no window that could show a problem.
            let _ = browser(window_id, &PageAction::Close, self.display.scale);
        }
    }
}

fn outcome(browsed: Browsed) -> Outcome {
    let (msg_type, payload) = match browsed {
        Browsed::Page(page) => (PAGE_LOADED, json!({ "page": page })),
        Browsed::Picture(look) => (PAGE_PICTURE, json!(look)),
        Browsed::NoBrowser { problem, install } => {
            ("no_browser", json!({ "problem": problem, "install": install }))
        }
        Browsed::Nothing => ("", json!({})),
    };
    Outcome { msg_type, payload, ..Outcome::default() }
}
