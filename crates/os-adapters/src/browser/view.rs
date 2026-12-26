//! What a window shows of its page: one section of it as data, or a picture.

use std::time::{Duration, Instant};

use os_core::page::{Look, Page};
use os_core::{Browsed, OsError, PagePart, tr, tr_with};
use serde_json::json;

use super::pipe::{CallError, Event};
use super::reader;
use super::tab::{ANSWER, LOAD, Tab, text};
use super::touch::{LARGEST, SMALLEST};
use super::visit::is_web;

/// How long a page may look the same before nobody waits for a change anymore.
const PATIENCE: Duration = Duration::from_secs(2);

/// How long to wait for the next picture before looking at the rest, such as who else waits.
const GLANCE: Duration = Duration::from_millis(30);

/// A page without a new picture for so long keeps still.
const STILL: Duration = Duration::from_millis(150);

impl Tab {
    pub fn read(&mut self) -> Result<Page, OsError> {
        let place = self.current_place()?;
        if place != self.place {
            (self.place, self.section, self.left_at) = (place, 0, None);
            self.visit = self.space.next_visit();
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
            // The window knows them.
            tabs: Vec::new(),
            tab: 0,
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
        if !self.is_streaming {
            let stream = json!({ "format": "png", "everyNthFrame": 1 });
            self.pipe.call("Page.startScreencast", stream, ANSWER)?;
            self.is_streaming = true;
        }
        let shot = json!({ "format": "png", "optimizeForSpeed": true });
        // When the page leaves just then, nobody answers.
        let has_left = |event: &Event| {
            event.method == "Page.frameNavigated" && event.params["frame"]["parentId"].is_null()
        };
        match self.pipe.call_until("Page.captureScreenshot", shot, ANSWER, has_left) {
            Ok(shot) => self.show(shot["data"].as_str().unwrap_or_default()).map(Some),
            Err(CallError::Refused(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// A picture of the stream. It has the scale that Chromium started with. When the person chose another
    /// one since then, this takes a sharp picture instead, which is slower.
    fn show_frame(&mut self, png: &str) -> Result<Option<Look>, OsError> {
        let wanted = self.size.0.clamp(SMALLEST, LARGEST) * u32::from(self.scale) / 100;
        match reader::width(png) {
            Some(width) if self.scale != 100 && width.abs_diff(wanted) > 2 => self.look(),
            _ => self.show(png).map(Some),
        }
    }

    /// Remembers what the person sees from now on.
    fn show(&mut self, png: &str) -> Result<Look, OsError> {
        let picture = reader::picture(png)
            .ok_or_else(|| OsError::Web(tr("There is no picture of this page").into()))?;
        self.seen = Some((picture.clone(), self.loading));
        let said: Vec<String> =
            self.pipe.dialogs.drain(..).map(|text| reader::clean(&text)).collect();
        Ok(Look { picture, loading: self.loading, said: said.join("\n") })
    }

    /// The first picture after the person did something. When it takes longer, [`Tab::watch`] finds
    /// it, and the person can already do the next thing.
    pub fn see_what_happens(&mut self) -> Result<Browsed, OsError> {
        if !self.is_streaming {
            return self.look().map(|look| look.map_or(Browsed::Nothing, Browsed::Picture));
        }
        self.catch_up()?;
        self.wait_while(Instant::now() + GLANCE, |tab| tab.frame.is_none())?;
        match self.frame.take() {
            Some(png) => {
                let look = self.show_frame(&png)?;
                Ok(look.map_or(Browsed::Nothing, Browsed::Picture))
            }
            None => Ok(Browsed::Nothing),
        }
    }

    /// Waits until the page looks different, for example because it goes on after a click. Returns
    /// nothing when it stays the same, or when somebody else needs the tab.
    pub fn watch(&mut self) -> Result<Browsed, OsError> {
        let start = Instant::now();
        // Chromium leaves out pictures when it is in a hurry, also the last one. So the first time
        // that nothing moves, this looks for itself.
        let mut is_sure = false;
        while start.elapsed() < if self.loading { LOAD } else { PATIENCE } {
            if self.others.are_in_a_hurry() {
                break;
            }
            self.wait_while(Instant::now() + GLANCE, |tab| tab.frame.is_none())?;
            self.close_new_window()?;
            if self.next_window.is_some() {
                break;
            }
            let is_still = self.frame.is_none() && start.elapsed() > STILL;
            if self.has_arrived(is_still)? {
                return self.read().map(Browsed::Page);
            }
            let before = self.seen.take();
            let look = match self.frame.take() {
                Some(png) => self.show_frame(&png)?,
                None if is_still && !is_sure && !self.loading => {
                    is_sure = true;
                    self.look()?
                }
                None => None,
            };
            match (look, before) {
                (Some(look), before) if before != self.seen || !look.said.is_empty() => {
                    return Ok(Browsed::Picture(look));
                }
                (Some(_), _) => {}
                // It began or stopped to load, and looks the same.
                (None, Some((picture, loading))) if loading != self.loading => {
                    let loading = self.loading;
                    self.seen = Some((picture.clone(), loading));
                    return Ok(Browsed::Picture(Look { picture, loading, said: String::new() }));
                }
                (None, before) => self.seen = before,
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
}
