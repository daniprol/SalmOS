//! One page in Chromium, and what can be done with it.

use std::time::{Duration, Instant};

use os_core::page::PageTool;
use os_core::{Browsed, OsError, PageAction};
use serde_json::{Value, json};

use super::launch::Process;
use super::pipe::{CallError, Pipe};

/// How long Chromium may take for something that needs no network.
pub const ANSWER: Duration = Duration::from_secs(10);
/// How long it may take to start. The first time after Windows has started needs almost 10 seconds.
const START: Duration = Duration::from_secs(40);
/// How long a website may take to start answering, and then to send the page.
const FIRST_BYTE: Duration = Duration::from_secs(20);
pub const LOAD: Duration = Duration::from_secs(12);

/// The size of the invisible window. It is as narrow as the window in SalmOS, so that pages
/// arrange themselves for it, and a picture of the page can be read.
pub const WIDTH: u32 = 440;
pub const HEIGHT: u32 = 640;

pub struct Tab {
    pub pipe: Pipe,
    /// After the pipe, because Chromium ends when that is closed.
    process: Option<Process>,
    pub main_frame: String,
    /// A page is on its way.
    pub loading: bool,
    /// The page still fetches things.
    pub busy: bool,
    pub downloads: bool,
    pub alive: bool,
    /// Counts the pages, so that a click for an earlier one does nothing.
    pub visit: u64,
    /// The document and the address of this visit. Some sites change only the address when
    /// another page comes.
    pub place: (String, String),
    /// The section that the window shows.
    pub section: usize,
    pub tools: Vec<PageTool>,
}

impl Tab {
    pub fn new((process, pipe): (Process, Pipe)) -> Result<Self, OsError> {
        let mut tab = Tab::connected(pipe);
        tab.process = Some(process);
        tab.prepare().map_err(|error| match (error, &tab.process) {
            (CallError::Closed, Some(process)) => {
                let reason = process.last_words();
                OsError::Web(format!("The browser did not start: {reason}"))
            }
            (CallError::TimedOut, _) => OsError::Web("The browser takes too long to start".into()),
            (error, _) => error.into(),
        })?;
        Ok(tab)
    }

    pub fn connected(pipe: Pipe) -> Self {
        Tab {
            pipe,
            process: None,
            main_frame: String::new(),
            loading: false,
            busy: false,
            downloads: false,
            alive: true,
            visit: 0,
            place: Default::default(),
            section: 0,
            tools: Vec::new(),
        }
    }

    /// Attaches to the first page and turns on what we need to know about it.
    pub fn prepare(&mut self) -> Result<(), CallError> {
        let no_downloads = json!({ "behavior": "deny", "eventsEnabled": true });
        self.pipe.call("Browser.setDownloadBehavior", no_downloads, START)?;
        let targets = self.pipe.call("Target.getTargets", json!({}), START)?;
        let targets = targets["targetInfos"].as_array().cloned().unwrap_or_default();
        let page = targets.into_iter().find(|target| target["type"] == "page").unwrap_or_default();
        let attach = json!({ "targetId": page["targetId"], "flatten": true });
        let attached = self.pipe.call("Target.attachToTarget", attach, START)?;
        self.pipe.session = attached["sessionId"].as_str().map(String::from);
        let size = json!({
            "width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 1, "mobile": false,
        });
        for (method, params) in [
            ("Page.enable", json!({})),
            ("Page.setLifecycleEventsEnabled", json!({ "enabled": true })),
            ("Accessibility.enable", json!({})),
            ("Emulation.setDeviceMetricsOverride", size),
        ] {
            self.pipe.call(method, params, START)?;
        }
        // An older Chromium has no tools of websites. Everything else works.
        let _ = self.pipe.call("WebMCP.enable", json!({}), START);
        let frames = self.pipe.call("Page.getFrameTree", json!({}), START)?;
        self.main_frame = text(&frames["frameTree"]["frame"]["id"]);
        Ok(())
    }

    /// False after a crash. The next page needs a new tab.
    pub fn is_alive(&self) -> bool {
        self.alive
    }

    pub fn act(&mut self, action: &PageAction) -> Result<Browsed, OsError> {
        self.pipe.dialogs.clear();
        self.downloads = false;
        let result = self.carry_out(action);
        if self.pipe.call("Page.getNavigationHistory", json!({}), ANSWER) == Err(CallError::Closed)
        {
            self.alive = false;
        }
        result
    }

    fn carry_out(&mut self, action: &PageAction) -> Result<Browsed, OsError> {
        self.catch_up()?;
        match action {
            PageAction::Open { url } => self.open(url)?,
            PageAction::Back => self.travel(-1)?,
            PageAction::Forward => self.travel(1)?,
            PageAction::Reload => {
                self.loading = true;
                self.pipe.call("Page.reload", json!({}), FIRST_BYTE)?;
            }
            PageAction::Turn { section } => self.section = *section,
            PageAction::Look => return self.look().map(Browsed::Picture),
            PageAction::Follow { visit, link } => {
                self.check_visit(visit)?;
                self.click(link.node)?;
            }
            PageAction::Fill { visit, fields, button, enter, .. } => {
                self.check_visit(visit)?;
                fields.iter().try_for_each(|field| self.fill(field))?;
                if let Some(button) = button {
                    self.click(button.node)?;
                }
                if let Some(field) = enter {
                    self.press_enter(*field)?;
                }
            }
            PageAction::UseTool { visit, name, input, .. } => {
                self.check_visit(visit)?;
                self.use_tool(name, input)?;
            }
            PageAction::Close => return Ok(Browsed::Nothing),
        }
        self.settle()?;
        self.read().map(Browsed::Page)
    }

    fn open(&mut self, url: &str) -> Result<(), OsError> {
        if !is_web(url) {
            return Err(OsError::Web("Only http and https addresses can be opened".into()));
        }
        self.loading = true;
        match self.pipe.call("Page.navigate", json!({ "url": url }), FIRST_BYTE) {
            Ok(result) if result["isDownload"] == true => Err(no_downloads()),
            Ok(result) => match result["errorText"].as_str() {
                Some(code) => Err(not_loaded(code)),
                None => {
                    // Without a new visit it was only another place on the same page.
                    self.loading &= result["loaderId"].is_string();
                    Ok(())
                }
            },
            Err(CallError::TimedOut) => {
                self.pipe.call("Page.stopLoading", json!({}), ANSWER)?;
                Err(not_loaded("net::ERR_TIMED_OUT"))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Goes so many pages back or forward.
    fn travel(&mut self, steps: i64) -> Result<(), OsError> {
        let history = self.pipe.call("Page.getNavigationHistory", json!({}), ANSWER)?;
        let index = history["currentIndex"].as_i64().unwrap_or(0) + steps;
        let entry = usize::try_from(index).ok().map(|index| &history["entries"][index]["id"]);
        let Some(id) = entry.and_then(Value::as_i64) else {
            return Err(OsError::Web("There is no other page in this direction".into()));
        };
        self.pipe.call("Page.navigateToHistoryEntry", json!({ "entryId": id }), ANSWER)?;
        Ok(())
    }

    /// A click for another page than the one in the window does nothing.
    fn check_visit(&mut self, visit: &str) -> Result<(), OsError> {
        if self.visit.to_string() == visit && self.current_place()?.0 == self.place.0 {
            return Ok(());
        }
        Err(OsError::Web("The page has changed since you saw it. Reload it".into()))
    }

    /// The document that is there now, and its address without the part after `#`.
    pub fn current_place(&mut self) -> Result<(String, String), OsError> {
        let frames = self.pipe.call("Page.getFrameTree", json!({}), ANSWER)?;
        let frame = &frames["frameTree"]["frame"];
        if frame["unreachableUrl"].is_string() {
            return Err(not_loaded("net::ERR_FAILED"));
        }
        Ok((text(&frame["loaderId"]), text(&frame["url"])))
    }

    fn use_tool(&mut self, name: &str, input: &Value) -> Result<(), OsError> {
        let call = json!({ "toolName": name, "frameId": self.main_frame, "input": input });
        let id = self.pipe.call("WebMCP.invokeTool", call, ANSWER)?["invocationId"].take();
        let deadline = Instant::now() + LOAD;
        loop {
            let event = self.pipe.next_event(deadline)?;
            if event.method == "WebMCP.toolResponded" && event.params["invocationId"] == id {
                self.pipe.dialogs.push(tool_answer(&event.params));
                return Ok(());
            }
            self.take(event)?;
        }
    }
}

pub fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

pub fn no_downloads() -> OsError {
    OsError::Web("This is a file to download. SalmOS only opens pages".into())
}

/// What a tool of a website returned, as text. The usual format has a list of texts.
fn tool_answer(params: &Value) -> String {
    let output = &params["output"];
    let texts = output["content"].as_array().into_iter().flatten();
    let texts: Vec<&str> = texts.filter_map(|item| item["text"].as_str()).collect();
    if !texts.is_empty() {
        texts.join("\n")
    } else if let Some(error) = params["errorText"].as_str() {
        error.into()
    } else {
        output.as_str().map_or_else(|| output.to_string(), String::from)
    }
}

/// The codes of Chromium in words, such as `net::ERR_NAME_NOT_RESOLVED`.
fn not_loaded(code: &str) -> OsError {
    let code = code.trim_start_matches("net::");
    let reason = match code {
        "ERR_NAME_NOT_RESOLVED" => "There is no website with this address",
        "ERR_INTERNET_DISCONNECTED" => "There is no connection to the internet",
        "ERR_CONNECTION_REFUSED" | "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" => {
            "The website does not accept the connection"
        }
        "ERR_TIMED_OUT" | "ERR_CONNECTION_TIMED_OUT" => "The website does not answer",
        "ERR_TUNNEL_CONNECTION_FAILED" | "ERR_PROXY_CONNECTION_FAILED" => {
            "The proxy of this network does not let this website through"
        }
        code if code.starts_with("ERR_CERT") || code.starts_with("ERR_SSL") => {
            "The connection to this website is not safe"
        }
        _ => "The page could not be loaded",
    };
    OsError::Web(format!("{reason} ({code})"))
}
