//! What a window shows of its page: one section of it as data, or a picture.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use os_core::page::{Look, Page};
use os_core::{Browsed, OsError, PagePart, tr, tr_with};
use serde_json::json;

use super::pipe::{CallError, Event};
use super::reader;
use super::tab::{ANSWER, LOAD, Tab, text};
use super::visit::is_web;

/// How long a page may look the same before nobody waits for a change anymore.
const PATIENCE: Duration = Duration::from_secs(2);

/// How long to wait between two pictures of a page that leaves.
const GLANCE: Duration = Duration::from_millis(300);

/// Whether nothing changed in the page for the time between two pictures.
const STILL: &str = "new Promise(done => {
  let changes = 0;
  const watcher = new MutationObserver(() => changes++);
  watcher.observe(document, { subtree: true, childList: true, characterData: true });
  setTimeout(() => { watcher.disconnect(); done(changes === 0); }, 150);
})";

impl Tab {
    pub fn read(&mut self) -> Result<Page, OsError> {
        let place = self.current_place()?;
        if place != self.place {
            (self.place, self.section, self.left_at) = (place, 0, None);
            self.visit += 1;
        }
        let problem = self.problem()?;
        let (parts, sections) = match problem {
            Some(_) => (Vec::new(), 1),
            None => self.read_section()?,
        };

        let history = self.pipe.call("Page.getNavigationHistory", json!({}), ANSWER)?;
        let index = history["currentIndex"].as_u64().unwrap_or(0) as usize;
        let entry = |index: usize| &history["entries"][index];
        let is_page = |index: usize| is_web(entry(index)["url"].as_str().unwrap_or_default());
        Ok(Page {
            url: text(&entry(index)["url"]),
            title: reader::clean(entry(index)["title"].as_str().unwrap_or_default()),
            problem: problem.unwrap_or_default(),
            visit: self.visit.to_string(),
            section: self.section,
            sections,
            can_go_back: index > 0 && is_page(index - 1),
            can_go_forward: is_page(index + 1),
            parts,
            tools: self.tools.clone(),
        })
    }

    /// The parts of the section that the window shows, and how many sections there are.
    fn read_section(&mut self) -> Result<(Vec<PagePart>, usize), OsError> {
        let display = json!({ "computedStyles": ["display"] });
        let snapshot = self.pipe.call("DOMSnapshot.captureSnapshot", display, ANSWER)?;
        let mut tree = self.pipe.call("Accessibility.getFullAXTree", json!({}), ANSWER)?;
        if self.typed_by_hand {
            reader::empty_fields(&mut tree);
        }
        let mut sections = reader::sections(tree, snapshot);
        let count = sections.len();
        self.section = self.section.min(count - 1);
        let mut parts = sections.swap_remove(self.section);
        let said = self.pipe.dialogs.drain(..).map(|text| reader::clean(&text));
        parts.splice(
            0..0,
            said.map(|text| PagePart::Missing {
                text: tr_with("The page says: {text}", &[("text", &text)]),
            }),
        );
        Ok((parts, count))
    }

    /// What is on the screen of the page now. Nothing while one page leaves and the next one comes.
    pub fn look(&mut self) -> Result<Option<Look>, OsError> {
        let shot = json!({ "format": "png", "optimizeForSpeed": true });
        // When the page leaves just then, nobody answers.
        let has_left = |event: &Event| {
            event.method == "Page.frameNavigated" && event.params["frame"]["parentId"].is_null()
        };
        let shot = match self.pipe.call_until("Page.captureScreenshot", shot, ANSWER, has_left) {
            Ok(shot) => shot,
            Err(CallError::Refused(_)) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let picture = reader::picture(shot["data"].as_str().unwrap_or_default())
            .ok_or_else(|| OsError::Web(tr("There is no picture of this page").into()))?;
        self.seen = Some((picture.clone(), self.loading));
        let said: Vec<String> =
            self.pipe.dialogs.drain(..).map(|text| reader::clean(&text)).collect();
        Ok(Some(Look { picture, loading: self.loading, said: said.join("\n") }))
    }

    /// Gives a page that is on its way a moment, because most of them are quick.
    pub fn wait_a_moment(&mut self) -> Result<(), OsError> {
        self.catch_up()?;
        self.wait_while(Instant::now() + GLANCE, |tab| tab.loading)
    }

    /// Waits until the page looks different, for example because it goes on after a click. Returns
    /// nothing when it stays the same, or when somebody else needs the tab.
    pub fn watch(&mut self) -> Result<Browsed, OsError> {
        let start = Instant::now();
        while start.elapsed() < if self.loading { LOAD } else { PATIENCE } {
            let is_still = self.is_still()?;
            if self.waiting.load(Ordering::Relaxed) > 0 {
                break;
            }
            if self.has_arrived(is_still)? {
                return self.read().map(Browsed::Page);
            }
            let before = self.seen.take();
            let Some(look) = self.look()? else { continue };
            if before != self.seen || !look.said.is_empty() {
                return Ok(Browsed::Picture(look));
            }
        }
        Ok(Browsed::Nothing)
    }

    /// Whether another page is there and ready to be read. One that never keeps still is ready after
    /// a while.
    fn has_arrived(&mut self, is_still: bool) -> Result<bool, OsError> {
        if self.loading || self.current_place()? == self.place {
            return Ok(false);
        }
        let left_at = *self.left_at.get_or_insert_with(Instant::now);
        Ok(is_still || left_at.elapsed() > PATIENCE)
    }

    /// Looks at the page for a moment.
    fn is_still(&mut self) -> Result<bool, OsError> {
        self.catch_up()?;
        if self.loading {
            // The old page answers nothing until the new one is there.
            self.wait_a_moment()?;
            return Ok(false);
        }
        let still = json!({ "expression": STILL, "awaitPromise": true, "returnByValue": true });
        let result = match self.pipe.call("Runtime.evaluate", still, PATIENCE) {
            Ok(result) => result["result"]["value"] == true,
            // Another page came, or is on its way.
            Err(CallError::Refused(_) | CallError::TimedOut) => false,
            Err(error) => return Err(error.into()),
        };
        self.open_new_window()?;
        Ok(result && !self.loading)
    }
}
