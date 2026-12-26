//! Draws one page that is already here, such as a letter, in a Chromium of its own that ends right after.
//! No script runs, and nothing comes from the network.

use std::path::Path;
use std::time::Instant;

use os_core::picture::Picture;
use os_core::{OsError, tr};
use serde_json::json;

use super::chromium::{Chromium, Space};
use super::pipe::{CallError, Pipe};
use super::tab::{ANSWER, LOAD, Tab};
use super::{launch, reader};

/// The height of the window. No picture is smaller, so this is the height of a line or two.
const WINDOW: u32 = 100;

/// The way out leads to a proxy that nobody can find, also for this computer itself. The protocol alone
/// is not enough: Chromium fetches a page for later (`rel=prefetch`) without asking us.
const NO_NETWORK: [&str; 3] = [
    "--proxy-server=http://nowhere.invalid:1",
    "--proxy-bypass-list=<-loopback>",
    "--host-resolver-rules=MAP * ~NOTFOUND",
];

/// The whole page, `width` pixels wide and at most `tallest` high. `None` when this computer has no
/// browser.
pub(crate) fn draw(
    program: Option<&Path>,
    html: &str,
    (width, tallest): (u32, u32),
) -> Result<Option<Picture>, OsError> {
    let mut tab = match first_that_starts(program) {
        Ok(tab) => tab,
        Err(None) => return Ok(None),
        Err(Some(error)) => return Err(error),
    };
    let window = json!({
        "width": width, "height": WINDOW, "deviceScaleFactor": 1, "mobile": false,
    });
    let offline = json!({
        "offline": true, "latency": 0,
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
    wait_until_loaded(&mut tab)?;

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

/// A program can be there and not work. When none works, this returns what is wrong with the best one.
fn first_that_starts(program: Option<&Path>) -> Result<Tab, Option<OsError>> {
    let mut problem = None;
    for program in launch::find(program) {
        let chromium = launch::start(&program, &NO_NETWORK).and_then(Chromium::new);
        match chromium.and_then(Space::new).and_then(Tab::new) {
            Ok(tab) => return Ok(tab),
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    Err(problem)
}

/// Refuses every request of the page until it has loaded. One that takes too long is drawn as it is.
fn wait_until_loaded(tab: &mut Tab) -> Result<(), OsError> {
    let deadline = Instant::now() + LOAD;
    loop {
        let event = match tab.pipe.next_event(deadline) {
            Ok(event) => event,
            Err(CallError::TimedOut) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        match event.method.as_str() {
            "Fetch.requestPaused" => refuse(&mut tab.pipe, &event.params["requestId"])?,
            "Page.loadEventFired" => return Ok(()),
            _ => tab.take(event)?,
        }
    }
}

fn refuse(pipe: &mut Pipe, request: &serde_json::Value) -> Result<(), OsError> {
    let refused = json!({ "requestId": request, "errorReason": "BlockedByClient" });
    match pipe.call("Fetch.failRequest", refused, ANSWER) {
        // The page doesn't need it anymore.
        Err(CallError::Refused(_)) | Ok(_) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
