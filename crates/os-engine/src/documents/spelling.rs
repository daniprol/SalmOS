//! The words in a document that are spelled wrong, for the widgets that ask for it.

use os_core::document::{Line, LineKind, Mark};
use os_core::spelling::{WordHere, words_in};
use os_core::{Actor, DocumentLook, Language, Seen, Selection, Spot, UiNode};

use super::showing::WHOLE;
use super::{Document, Look, Place, plain};
use crate::runtime::Runtime;
use crate::spelling::Spelled;

/// What was looked at last in a widget, so that nothing is read twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Checked {
    window: String,
    widget: String,
    path: String,
    language: Language,
    version: u64,
    lines: (usize, usize),
    selection: Selection,
}

impl Runtime {
    /// Looks up the words on the screen that are new, and what the person could have meant where they are.
    pub(crate) fn check_spelling(&mut self) {
        let mut checked = Vec::new();
        let mut windows: Vec<&String> =
            self.documents.opened.iter().map(|(window, _)| window).collect();
        windows.dedup();
        for window in windows {
            let Some(app) = self.app(window) else { continue };
            app.view().each(&mut |node| {
                let UiNode::Document { id, path, look, spelling: Some(language), .. } = node else {
                    return;
                };
                let path = plain(&self.whole_path(window, path));
                let Ok(document) = self.documents.opened_by(window, &path) else { return };
                if *look != DocumentLook::Table && self.spelling.can_check(*language) {
                    let look = self.look_of_person(window, id);
                    checked.push(Checked {
                        window: window.clone(),
                        widget: id.clone(),
                        path,
                        language: *language,
                        version: document.version,
                        lines: self.lines_shown((window, id, ""), document.lines().len()),
                        selection: look.map(|look| look.selection).unwrap_or_default(),
                    });
                }
            });
        }
        let before = std::mem::replace(&mut self.documents.checked, checked.clone());
        for new in checked.into_iter().filter(|it| !before.contains(it)) {
            let Some(document) = self.documents.loaded.get(&new.path) else { continue };
            let lines = document.lines()[new.lines.0..new.lines.1].iter();
            let words = lines.flat_map(|line| words_in(&line.text, &line.marks));
            let words: Vec<String> = words.map(|(_, word)| word).collect();
            self.check_words(new.language, words);
            self.suggest_here(&new);
        }
    }

    /// Only a wrong word that the person went to needs suggestions. While somebody writes, every word is wrong until it
    /// ends.
    fn suggest_here(&mut self, at: &Checked) {
        let look = self.look_of_person(&at.window, &at.widget);
        if look.is_none_or(|look| look.is_typing) {
            return;
        }
        let Some(document) = self.documents.loaded.get(&at.path) else { return };
        let line = at.selection.to.line;
        let text = document.lines().get(line).map(|line| line.text.clone()).unwrap_or_default();
        let spelled = self.spelling.wrong_in(&text, &[], at.language);
        let here = spelled.into_iter().find(|it| is_at(it, line, at.selection));
        if let Some(here) = here.filter(|it| !it.is_own) {
            self.suggest_for(at.language, &here.word);
        }
    }

    fn look_of_person(&self, window: &str, widget: &str) -> Option<&Look> {
        let who = Actor::Human.to_string();
        let place = Place { window: window.into(), widget: widget.into(), who };
        self.documents.looks.get(&place)
    }

    /// Marks the wrong words in the lines that a widget gets. The one that the person is writing just now has none.
    pub(super) fn mark_wrong(
        &self,
        seen: &mut Seen,
        (window, widget): (&str, &str),
        language: Language,
    ) {
        if !self.spelling.can_check(language) {
            return;
        }
        let look = self.look_of_person(window, widget);
        let selection = look.map(|look| look.selection);
        let is_typing = look.is_some_and(|look| look.is_typing);
        let wrong = self.wrong_in_lines(&seen.lines, &seen.kinds, &seen.colors, language);
        seen.colors.resize(seen.lines.len(), Vec::new());
        for (index, spelled) in wrong {
            let line = seen.first + index;
            let is_here = selection.is_some_and(|it| is_at(&spelled, line, it));
            if !spelled.is_own && !(is_here && is_typing) {
                seen.colors[index].push(spelled.mark);
            }
            if is_here && !is_typing {
                seen.word = Some(WordHere {
                    from: Spot { line, letter: spelled.mark.from },
                    to: spelled.mark.to,
                    suggestions: self.spelling.suggestions(&spelled.word, language),
                    word: spelled.word,
                    is_own: spelled.is_own,
                });
            }
        }
    }

    /// The wrong words on the screen, for an agent. Each of them once.
    pub(super) fn wrong_words(&self, document: &Document, language: Language) -> Vec<String> {
        let count = document.lines().len().min(WHOLE);
        let lines = document.lines()[..count].to_vec();
        let (kinds, colors) = document.page(0..count).unwrap_or_default();
        let mut words: Vec<String> = Vec::new();
        for (_, spelled) in self.wrong_in_lines(&lines, &kinds, &colors, language) {
            if !spelled.is_own && !words.contains(&spelled.word) {
                words.push(spelled.word);
            }
        }
        words
    }

    /// The words that are wrong, with the index of their line. `kinds` and `colors` are as in [`Seen`].
    fn wrong_in_lines(
        &self,
        lines: &[Line],
        kinds: &[LineKind],
        colors: &[Vec<Mark>],
        language: Language,
    ) -> Vec<(usize, Spelled)> {
        let is_text = |(index, line): &(usize, &Line)| {
            *kinds.get(*index).unwrap_or(&line.kind) != LineKind::Code
        };
        let wrong = lines.iter().enumerate().filter(is_text).flat_map(|(index, line)| {
            let colors = colors.get(index).map_or(&[][..], |colors| colors);
            let marks = [&line.marks[..], colors].concat();
            let wrong = self.spelling.wrong_in(&line.text, &marks, language);
            wrong.into_iter().map(move |spelled| (index, spelled))
        });
        wrong.collect()
    }
}

/// Whether all that is selected is in this word, or the caret is at it.
fn is_at(spelled: &Spelled, line: usize, selection: Selection) -> bool {
    let place = spelled.mark.from..=spelled.mark.to;
    let is_in = |spot: Spot| spot.line == line && place.contains(&spot.letter);
    is_in(selection.from) && is_in(selection.to)
}
