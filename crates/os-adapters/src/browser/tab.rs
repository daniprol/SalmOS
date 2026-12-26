//! One page in Chromium, and what can be done with it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use os_core::page::{Look, PageTool, Picture};
use os_core::{Browsed, OsError, Page, PageAction};
use serde_json::{Value, json};

use super::chromium::{START, Space};
use super::pipe::{CallError, Pipe};
use super::visit::FIRST_BYTE;
use super::window::Others;
use crate::services::open_browser;

/// How long Chromium may take for something that needs no network.
pub const ANSWER: Duration = Duration::from_secs(10);
/// How long it may take to send a page.
pub const LOAD: Duration = Duration::from_secs(12);

/// The size of the invisible window, until SalmOS shows a picture of it and says how large that is.
const SIZE: (u32, u32) = (760, 440);

/// Chromium opens the list of a `select` in a window of its own, which is on no picture. With this
/// style it is a part of the page.
const LISTS: &str = "const sheet = new CSSStyleSheet();
sheet.replaceSync('select:not([multiple], [size]), ::picker(select) \
  { appearance: base-select !important }');
document.adoptedStyleSheets.push(sheet);";

pub struct Tab {
    pub pipe: Pipe,
    /// After the pipe, because Chromium ends when that is closed.
    pub space: Arc<Space>,
    /// The name of Chromium for the page.
    target: String,
    pub main_frame: String,
    /// A page is on its way.
    pub loading: bool,
    /// The page still fetches things.
    pub busy: bool,
    pub downloads: bool,
    /// The address for a new window, which the page just wanted to open.
    pub new_window: Option<String>,
    /// The same, when the window of Chromium is closed again. The person gets a new tab for it.
    pub next_window: Option<String>,
    /// The size of the page, and the real pixels of the screen for 100 of its pixels.
    pub size: (u32, u32),
    pub scale: u16,
    /// Chromium sends a picture whenever the page changes. This is the last one that nobody has seen
    /// yet, as the base64 text of a PNG file.
    pub frame: Option<String>,
    /// We asked it to do that.
    pub is_streaming: bool,
    /// The last picture, and whether a page was on its way, to notice when that is different.
    pub seen: Option<(Picture, bool)>,
    pub others: Arc<Others>,
    pub alive: bool,
    /// Counts the pages, so that a click for an earlier one does nothing.
    pub visit: u64,
    /// The document and the address of this visit. Some sites change only the address when
    /// another page comes.
    pub place: (String, String),
    /// The person typed on the picture of a page. From then on nobody reads what the fields of a page
    /// contain, because it can be a password. Not even later, because a page that comes back fills
    /// its fields again.
    pub typed_by_hand: bool,
    /// Since when the page is at another place, while the picture shows and nobody read it yet.
    pub left_at: Option<Instant>,
    /// The section that the window shows.
    pub section: usize,
    pub tools: Vec<PageTool>,
}

impl Tab {
    /// Opens an empty page and turns on what we need to know about it.
    pub fn new(space: Arc<Space>) -> Result<Self, OsError> {
        let (pipe, target) = space.new_page()?;
        let mut tab = Tab {
            pipe,
            space,
            target,
            main_frame: String::new(),
            loading: false,
            busy: false,
            downloads: false,
            new_window: None,
            next_window: None,
            size: SIZE,
            scale: 100,
            frame: None,
            is_streaming: false,
            seen: None,
            others: Arc::default(),
            alive: true,
            visit: 0,
            place: Default::default(),
            typed_by_hand: false,
            left_at: None,
            section: 0,
            tools: Vec::new(),
        };
        tab.prepare()?;
        Ok(tab)
    }

    fn prepare(&mut self) -> Result<(), CallError> {
        let no_downloads = json!({
            "behavior": "deny", "eventsEnabled": true, "browserContextId": self.space.id,
        });
        let lists = json!({ "source": LISTS, "worldName": "salmos" });
        for (method, params) in [
            ("Browser.setDownloadBehavior", no_downloads),
            // Every page thinks that it is the one in front, also when two of them move.
            ("Emulation.setFocusEmulationEnabled", json!({ "enabled": true })),
            ("Page.enable", json!({})),
            ("Page.setLifecycleEventsEnabled", json!({ "enabled": true })),
            ("Accessibility.enable", json!({})),
            ("Page.addScriptToEvaluateOnNewDocument", lists),
        ] {
            self.pipe.call(method, params, START)?;
        }
        self.tell_size().map_err(|_| CallError::Closed)?;
        self.say_who_it_is()?;
        // An older Chromium has no tools of websites. Everything else works.
        let _ = self.pipe.call("WebMCP.enable", json!({}), START);
        let frames = self.pipe.call("Page.getFrameTree", json!({}), START)?;
        self.main_frame = text(&frames["frameTree"]["frame"]["id"]);
        Ok(())
    }

    /// A Chromium without a window calls itself headless, and many websites take that for a robot.
    /// Here a person looks at the page, in SalmOS.
    fn say_who_it_is(&mut self) -> Result<(), CallError> {
        let version = self.pipe.call("Browser.getVersion", json!({}), START)?;
        if let Some(name) = version["userAgent"].as_str() {
            let name = name.replace("HeadlessChrome/", "Chrome/");
            let name = format!("{name} SalmOS/{}", env!("CARGO_PKG_VERSION"));
            let name = json!({ "userAgent": name });
            self.pipe.call("Emulation.setUserAgentOverride", name, START)?;
        }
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
            PageAction::Look { wait: false } => return Ok(picture(self.look()?)),
            PageAction::Look { wait: true } => return self.watch(),
            PageAction::Touch { touches } => {
                touches.iter().try_for_each(|touch| self.touch(touch))?;
                self.close_new_window()?;
                return self.see_what_happens();
            }
            PageAction::Follow { visit, link, click } => {
                self.check_visit(visit)?;
                if *click {
                    self.click(link.node)?;
                } else {
                    let address = self.address_of(link.node)?;
                    self.open(&address)?;
                }
            }
            PageAction::Fill { visit, fields, button, enter, .. } => {
                self.check_visit(visit)?;
                fields.iter().try_for_each(|field| self.fill(field))?;
                if let Some(button) = button {
                    self.press(button)?;
                }
                if let Some(field) = enter {
                    self.press_enter(*field)?;
                }
            }
            PageAction::UseTool { visit, name, input, .. } => {
                self.check_visit(visit)?;
                self.use_tool(name, input)?;
            }
            // A new tab, or one whose first page did not come.
            action if action.is_about_tabs() && self.visit == 0 => {
                return Ok(Browsed::Page(Page::default()));
            }
            PageAction::NewTab | PageAction::SelectTab { .. } | PageAction::CloseTab { .. } => {}
            PageAction::OpenOutside => {
                open_browser(&self.address()?)?;
                return Ok(Browsed::Nothing);
            }
            PageAction::Close => return Ok(Browsed::Nothing),
        }
        self.settle()?;
        self.read().map(Browsed::Page)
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

impl Drop for Tab {
    fn drop(&mut self) {
        self.space.close_page(&self.target);
    }
}

fn picture(look: Option<Look>) -> Browsed {
    look.map_or(Browsed::Nothing, Browsed::Picture)
}

pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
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
