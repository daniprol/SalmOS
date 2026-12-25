//! What a window shows of its page: one section of it as data, or a picture.

use os_core::page::{Page, Picture};
use os_core::{OsError, PagePart};
use serde_json::json;

use super::reader;
use super::tab::{ANSWER, HEIGHT, Tab, WIDTH, is_web, text};

impl Tab {
    pub fn read(&mut self) -> Result<Page, OsError> {
        let place = self.current_place()?;
        if place != self.place {
            (self.place, self.section) = (place, 0);
            self.visit += 1;
        }
        let display = json!({ "computedStyles": ["display"] });
        let snapshot = self.pipe.call("DOMSnapshot.captureSnapshot", display, ANSWER)?;
        let tree = self.pipe.call("Accessibility.getFullAXTree", json!({}), ANSWER)?;
        let mut sections = reader::sections(tree, snapshot);
        self.section = self.section.min(sections.len() - 1);
        let mut parts = sections.swap_remove(self.section);
        let said = self.pipe.dialogs.drain(..).map(|text| reader::clean(&text));
        parts.splice(
            0..0,
            said.map(|text| PagePart::Missing { text: format!("The page says: {text}") }),
        );

        let history = self.pipe.call("Page.getNavigationHistory", json!({}), ANSWER)?;
        let index = history["currentIndex"].as_u64().unwrap_or(0) as usize;
        let entry = |index: usize| &history["entries"][index];
        let is_page = |index: usize| is_web(entry(index)["url"].as_str().unwrap_or_default());
        Ok(Page {
            url: text(&entry(index)["url"]),
            title: reader::clean(entry(index)["title"].as_str().unwrap_or_default()),
            visit: self.visit.to_string(),
            section: self.section,
            sections: sections.len() + 1,
            can_go_back: index > 0 && is_page(index - 1),
            can_go_forward: is_page(index + 1),
            parts,
            tools: self.tools.clone(),
        })
    }

    /// A picture of the start of the page. A page that is wider than the window is made smaller.
    pub fn look(&mut self) -> Result<Picture, OsError> {
        let size = self.pipe.call("Page.getLayoutMetrics", json!({}), ANSWER)?;
        let side = |name: &str, least: u32| {
            size["cssContentSize"][name].as_f64().unwrap_or(0.0).max(f64::from(least))
        };
        let (width, height) = (side("width", WIDTH), side("height", 1));
        let scale = f64::from(WIDTH) / width;
        let height = height.min(f64::from(HEIGHT) / scale);
        let shot = json!({
            "format": "png",
            "captureBeyondViewport": true,
            "clip": { "x": 0, "y": 0, "width": width, "height": height, "scale": scale },
        });
        let shot = self.pipe.call("Page.captureScreenshot", shot, ANSWER)?;
        reader::picture(shot["data"].as_str().unwrap_or_default())
            .ok_or_else(|| OsError::Web("There is no picture of this page".into()))
    }
}
