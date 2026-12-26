//! Goes from one page to another, and says where the tab is.

use std::time::Duration;

use os_core::{OsError, tr};
use serde_json::{Value, json};

use super::pipe::CallError;
use super::tab::{ANSWER, Tab, text};

/// How long a website may take to start answering.
pub const FIRST_BYTE: Duration = Duration::from_secs(20);

/// The page of Chromium about a problem has its code somewhere in the text.
const CODE: &str = "document.body.innerText.match(/ERR_[A-Z_]+/)?.[0]";

impl Tab {
    pub fn open(&mut self, url: &str) -> Result<(), OsError> {
        check_web(url)?;
        self.loading = true;
        match self.pipe.call("Page.navigate", json!({ "url": url }), FIRST_BYTE) {
            Ok(result) if result["isDownload"] == true => Err(no_downloads()),
            Ok(result) => match result["errorText"].as_str() {
                // Nothing came, so the old page is still there. After every other problem there is
                // a page that says so.
                Some(code @ "net::ERR_ABORTED") => Err(OsError::Web(in_words(code))),
                _ => {
                    // Without a new visit it was only another place on the same page.
                    self.loading &= result["loaderId"].is_string();
                    Ok(())
                }
            },
            Err(CallError::TimedOut) => {
                self.pipe.call("Page.stopLoading", json!({}), ANSWER)?;
                Err(OsError::Web(in_words("net::ERR_TIMED_OUT")))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Closes a window that the page has opened, because a new tab of ours takes its place.
    pub fn close_new_window(&mut self) -> Result<(), OsError> {
        self.catch_up()?;
        let Some(url) = self.new_window.take() else { return Ok(()) };
        let targets = self.pipe.call("Target.getTargets", json!({}), ANSWER)?;
        let targets = targets["targetInfos"].as_array().into_iter().flatten();
        let ours = targets.filter(|it| it["browserContextId"] == self.space.id.as_str());
        for target in ours.filter(|it| it["type"] == "page" && it["attached"] == false) {
            let close = json!({ "targetId": target["targetId"] });
            // It may have closed itself already.
            let _ = self.pipe.call("Target.closeTarget", close, ANSWER);
        }
        check_web(&url)?;
        self.next_window = Some(url);
        Ok(())
    }

    /// Goes so many pages back or forward.
    pub fn travel(&mut self, steps: i64) -> Result<(), OsError> {
        let history = self.pipe.call("Page.getNavigationHistory", json!({}), ANSWER)?;
        let index = history["currentIndex"].as_i64().unwrap_or(0) + steps;
        let entry = usize::try_from(index).ok().map(|index| &history["entries"][index]["id"]);
        let Some(id) = entry.and_then(Value::as_i64) else {
            return Err(OsError::Web(tr("There is no other page in this direction").into()));
        };
        self.pipe.call("Page.navigateToHistoryEntry", json!({ "entryId": id }), ANSWER)?;
        Ok(())
    }

    /// A click for another page than the one in the window does nothing.
    pub fn check_visit(&mut self, visit: &str) -> Result<(), OsError> {
        if self.visit.to_string() == visit && self.current_place()?.0 == self.place.0 {
            return Ok(());
        }
        Err(OsError::Web(tr("The page has changed since you saw it. Reload it").into()))
    }

    /// The document that is there now, and its address without the part after `#`.
    pub fn current_place(&mut self) -> Result<(String, String), OsError> {
        let frames = self.pipe.call("Page.getFrameTree", json!({}), ANSWER)?;
        let frame = &frames["frameTree"]["frame"];
        let url = frame.get("unreachableUrl").unwrap_or(&frame["url"]);
        Ok((text(&frame["loaderId"]), text(url)))
    }

    /// The whole address of the page, for another browser. Only of a website, because every other
    /// address could start a program.
    pub fn address(&mut self) -> Result<String, OsError> {
        let history = self.pipe.call("Page.getNavigationHistory", json!({}), ANSWER)?;
        let index = history["currentIndex"].as_u64().unwrap_or(0) as usize;
        let address = text(&history["entries"][index]["url"]);
        check_web(&address)?;
        Ok(address)
    }

    /// Why there is no page at this address, when Chromium shows its own page about that.
    pub fn problem(&mut self) -> Result<Option<String>, OsError> {
        let frames = self.pipe.call("Page.getFrameTree", json!({}), ANSWER)?;
        if !frames["frameTree"]["frame"]["unreachableUrl"].is_string() {
            return Ok(None);
        }
        let code = json!({ "expression": CODE, "returnByValue": true });
        let answer = self.pipe.call("Runtime.evaluate", code, ANSWER)?;
        Ok(Some(in_words(answer["result"]["value"].as_str().unwrap_or("ERR_FAILED"))))
    }
}

pub fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn check_web(url: &str) -> Result<(), OsError> {
    let problem = || OsError::Web(tr("Only http and https addresses can be opened").into());
    if is_web(url) { Ok(()) } else { Err(problem()) }
}

/// The website of an address.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

pub fn no_downloads() -> OsError {
    OsError::Web(tr("This is a file to download. SalmOS only opens pages").into())
}

/// The codes of Chromium in words, such as `net::ERR_NAME_NOT_RESOLVED`.
fn in_words(code: &str) -> String {
    let code = code.trim_start_matches("net::");
    let reason = match code {
        "ERR_NAME_NOT_RESOLVED" => tr("There is no website with this address"),
        "ERR_INTERNET_DISCONNECTED" => tr("There is no connection to the internet"),
        "ERR_CONNECTION_REFUSED" | "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" => {
            tr("The website does not accept the connection")
        }
        "ERR_TIMED_OUT" | "ERR_CONNECTION_TIMED_OUT" => tr("The website does not answer"),
        "ERR_TUNNEL_CONNECTION_FAILED" | "ERR_PROXY_CONNECTION_FAILED" => {
            tr("The proxy of this network does not let this website through")
        }
        code if code.starts_with("ERR_CERT") || code.starts_with("ERR_SSL") => {
            tr("The connection to this website is not safe")
        }
        _ => tr("The page could not be loaded"),
    };
    format!("{reason} ({code})")
}
