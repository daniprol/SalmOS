//! Draws one page that is already here, such as a letter, in a Chromium of its own that ends right after.
//! No script runs, and nothing comes from the network but what the caller allows.

use std::path::Path;
use std::time::Instant;

use os_core::picture::Picture;
use os_core::{OsError, tr};
use serde_json::json;

use super::pipe::{CallError, Pipe};
use super::tab::{ANSWER, LOAD, Tab};
use super::{first_that_starts, launch, reader};

/// The height of the window. No picture is smaller, so this is the height of a line or two.
const WINDOW: u32 = 100;

/// The way out leads to a proxy that nobody can find, also for this computer itself. The protocol alone
/// is not enough: Chromium fetches a page for later (`rel=prefetch`) without asking us.
const NO_NETWORK: [&str; 3] = [
    "--proxy-server=http://nowhere.invalid:1",
    "--proxy-bypass-list=<-loopback>",
    "--host-resolver-rules=MAP * ~NOTFOUND",
];

/// The whole page, `width` pixels wide and at most `tallest` high. `may_load` decides about every
/// picture in the network. Without it, there is no network. `None` when this computer has no browser.
pub(crate) fn draw(
    program: Option<&Path>,
    html: &str,
    (width, tallest): (u32, u32),
    may_load: Option<&dyn Fn(&str) -> bool>,
) -> Result<Option<Picture>, OsError> {
    let flags: &[&str] = if may_load.is_some() { &[] } else { &NO_NETWORK };
    let mut tab = match first_that_starts(&launch::find(program), flags) {
        Ok(tab) => tab,
        Err(None) => return Ok(None),
        Err(Some(error)) => return Err(error),
    };
    let window = json!({
        "width": width, "height": WINDOW, "deviceScaleFactor": 1, "mobile": false,
    });
    let offline = json!({
        "offline": may_load.is_none(), "latency": 0,
        "downloadThroughput": -1, "uploadThroughput": -1,
    });
    let frame = tab.main_frame.clone();
    for (method, params) in [
        ("Emulation.setScriptExecutionDisabled", json!({ "value": true })),
        ("Emulation.setDeviceMetricsOverride", window),
        ("Network.enable", json!({})),
        ("Network.emulateNetworkConditions", offline),
        ("Fetch.enable", json!({ "patterns": [{ "urlPattern": "*" }] })),
    ] {
        tab.pipe.call(method, params, ANSWER)?;
    }
    // The page that was there first has loaded too.
    tab.catch_up()?;
    tab.pipe.call("Page.setDocumentContent", json!({ "frameId": frame, "html": html }), ANSWER)?;
    wait_for_pictures(&mut tab, may_load)?;

    let sizes = tab.pipe.call("Page.getLayoutMetrics", json!({}), ANSWER)?;
    let height = sizes["cssContentSize"]["height"].as_f64().unwrap_or(f64::from(WINDOW));
    let height = height.ceil().clamp(1.0, f64::from(tallest));
    let shot = json!({
        "format": "png",
        "optimizeForSpeed": true,
        "captureBeyondViewport": true,
        "clip": { "x": 0, "y": 0, "width": width, "height": height, "scale": 1 },
    });
    let shot = tab.pipe.call("Page.captureScreenshot", shot, LOAD)?;
    let picture = reader::picture(shot["data"].as_str().unwrap_or_default());
    let picture = picture.ok_or_else(|| tr("There is no picture of this page"));
    picture.map(Some).map_err(|problem| OsError::Web(problem.into()))
}

/// Answers every request of the page until it has loaded. One that takes too long is drawn as it is.
fn wait_for_pictures(
    tab: &mut Tab,
    may_load: Option<&dyn Fn(&str) -> bool>,
) -> Result<(), OsError> {
    let deadline = Instant::now() + LOAD;
    loop {
        let event = match tab.pipe.next_event(deadline) {
            Ok(event) => event,
            Err(CallError::TimedOut) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        match event.method.as_str() {
            "Fetch.requestPaused" => {
                let url = event.params["request"]["url"].as_str().unwrap_or_default();
                let is_picture = event.params["resourceType"] == "Image";
                let is_allowed = is_picture && may_load.is_some_and(|may_load| may_load(url));
                answer(&mut tab.pipe, &event.params["requestId"], is_allowed)?;
            }
            "Page.loadEventFired" => return Ok(()),
            _ => tab.take(event)?,
        }
    }
}

fn answer(pipe: &mut Pipe, request: &serde_json::Value, is_allowed: bool) -> Result<(), OsError> {
    let result = if is_allowed {
        pipe.call("Fetch.continueRequest", json!({ "requestId": request }), ANSWER)
    } else {
        let refused = json!({ "requestId": request, "errorReason": "BlockedByClient" });
        pipe.call("Fetch.failRequest", refused, ANSWER)
    };
    match result {
        // The page doesn't need it anymore.
        Err(CallError::Refused(_)) | Ok(_) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
