//! Styles that an app's button or an agent wants, and what is in a document: its titles and how many words it has.

use os_core::document::lists::numbers_of;
use os_core::document::{LineKind, MarkLook, Page, Selection, StyleHere};
use os_core::{Actor, Command, OsError, tr};
use serde_json::{Value, json};

use super::{DOCUMENT_OUTLINE, Document, Documents};
use crate::effects::{Outcome, Request};
use crate::runtime::Runtime;

/// More titles than this are no overview.
const MOST_TITLES: usize = 1000;

impl Runtime {
    /// Makes the steps of a command that asks for a style, before the gate. Afterwards `at` is what is selected
    /// then.
    pub(super) fn with_style(&self, request: &mut Request, path: &str) -> Result<(), OsError> {
        let window = &request.window_id;
        let document = self.documents.opened_by(window, path)?;
        let selected = self.documents.selected_by(window, path, &request.actor);
        let Command::EditDocument { steps, style: Some(style), .. } = &mut request.command else {
            return Ok(());
        };
        let selection = style.at.unwrap_or(selected);
        let styled = document.with_page(selection, |page| page.style(selection, style));
        let Some(styled) = styled else {
            return Err(OsError::File(tr("this file can't have styles").into()));
        };
        let (step, after) = styled.unwrap_or((None, selection));
        *steps = step.into_iter().collect();
        style.at = Some(after);
        Ok(())
    }

    pub(super) fn outline(&self, window_id: &str, path: &str) -> Result<Outcome, OsError> {
        let document = self.documents.opened_by(window_id, path)?;
        let mut payload = document.outline();
        payload["path"] = json!(path);
        payload["version"] = json!(document.version);
        Ok(Outcome { msg_type: DOCUMENT_OUTLINE, payload, ..Outcome::default() })
    }
}

impl Documents {
    /// What somebody has selected in a window. An agent and an app mean what the person has.
    pub(super) fn selected_by(&self, window_id: &str, path: &str, who: &Actor) -> Selection {
        let by = |who: &Actor| {
            let who = who.to_string();
            let mut looks = self.looks.iter();
            looks.find(|(it, look)| it.window == window_id && it.who == who && look.path == path)
        };
        by(who).or_else(|| by(&Actor::Human)).map(|(_, look)| look.selection).unwrap_or_default()
    }

    /// Moves what the person has selected in a window. A style has signs, and the words are beside them now.
    pub(super) fn select(&mut self, window_id: &str, path: &str, selection: Selection) {
        let who = Actor::Human.to_string();
        let looks = self.looks.iter_mut();
        looks
            .filter(|(it, look)| it.window == window_id && it.who == who && look.path == path)
            .for_each(|(_, look)| look.selection = selection);
    }
}

impl Document {
    /// Hands over the selected lines and the one above them as a page. `None` for a file without styles.
    fn with_page<T>(&self, selection: Selection, does: impl Fn(&Page) -> T) -> Option<T> {
        let (from, to) = selection.ends();
        let end = (to.line + 1).min(self.lines().len());
        let range = from.line.saturating_sub(1).min(end)..end;
        let kinds = match self.is_rich() {
            true => Vec::new(),
            false => self.page(range.clone())?.0,
        };
        Some(does(&Page { first: range.start, lines: &self.lines()[range], kinds: &kinds }))
    }

    pub(super) fn style_here(&self, selection: Selection) -> Option<StyleHere> {
        self.with_page(selection, |page| page.style_here(selection))
    }

    /// `{ words, letters, titles: [{ line, level, text }] }`
    fn outline(&self) -> Value {
        let mut titles = Vec::new();
        let (mut words, mut letters) = (0, 0);
        let is_rich = self.is_rich();
        let numbers = if is_rich { numbers_of(self.lines()) } else { Vec::new() };
        for (index, line) in self.lines().iter().enumerate() {
            for word in line.text.split_whitespace() {
                letters += word.chars().count();
                words += usize::from(word.contains(char::is_alphanumeric));
            }
            // Only these can be titles, so the others are not read.
            if titles.len() == MOST_TITLES {
                continue;
            }
            if let (true, LineKind::Heading(level)) = (is_rich, line.kind) {
                let text = [numbers[index].as_str(), line.copied().trim()].join(" ");
                titles.push(json!({ "line": index, "level": level, "text": text.trim() }));
            }
            if is_rich || !line.text.trim_start().starts_with('#') {
                continue;
            }
            let Some((kinds, marks)) = self.page(index..index + 1) else { continue };
            if let LineKind::Heading(level) = kinds[0] {
                let is_sign = |at: usize| {
                    let mut marks = marks[0].iter();
                    marks.any(|it| it.look == MarkLook::Sign && (it.from..it.to).contains(&at))
                };
                let text = line.text.chars().enumerate().filter(|(at, _)| !is_sign(*at));
                let text: String = text.map(|(_, letter)| letter).collect();
                titles.push(json!({ "line": index, "level": level, "text": text.trim() }));
            }
        }
        json!({ "words": words, "letters": letters, "titles": titles })
    }
}
