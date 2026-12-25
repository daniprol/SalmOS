//! Collects what is wrong, for a model that has to read it: each mistake once, and not too many.

use std::collections::BTreeSet;

use os_core::{FitCheck, UiNode};

/// The most characters of one problem.
const MAX_CHARS: usize = 1_200;
/// How many different views are laid out.
const MAX_VIEWS: usize = 60;

pub struct Problems {
    /// How many are listed. The others are only counted.
    limit: usize,
    list: Vec<String>,
    known: BTreeSet<String>,
}

impl Problems {
    pub fn new(limit: usize) -> Problems {
        Problems { limit, list: Vec::new(), known: BTreeSet::new() }
    }

    /// `when` is what happened before, such as "Pressing `add`". The same error is listed only for
    /// the first time that it happens.
    pub fn add(&mut self, when: &str, error: &str) {
        let error = short(error, MAX_CHARS);
        if self.known.insert(error.clone()) && self.list.len() < self.limit {
            let colon = if when.is_empty() { "" } else { ": " };
            self.list.push(format!("{when}{colon}{error}"));
        }
    }

    pub fn is_full(&self) -> bool {
        self.list.len() >= self.limit
    }

    /// `kind` is what they are called when there are more, such as "failing tests".
    pub fn finish(mut self, kind: &str) -> Vec<String> {
        let more = self.known.len() - self.list.len();
        if more > 0 {
            self.list.push(format!("{more} more {kind}, not listed here"));
        }
        self.list
    }
}

/// Looks for what is cut off in the views that the checks come across.
pub struct Fits<'a> {
    pub check: Option<&'a FitCheck>,
    pub problems: Problems,
    seen: Vec<UiNode>,
}

impl<'a> Fits<'a> {
    pub fn new(check: Option<&'a FitCheck>, limit: usize) -> Fits<'a> {
        Fits { check, problems: Problems::new(limit), seen: Vec::new() }
    }

    pub fn look(&mut self, when: &str, views: Vec<UiNode>) {
        let Some(check) = self.check else { return };
        for view in views {
            if self.seen.len() < MAX_VIEWS && !self.seen.contains(&view) {
                check(&view).iter().for_each(|problem| self.problems.add(when, problem));
                self.seen.push(view);
            }
        }
    }
}

/// The start of a text, with a mark when there is more.
pub fn short(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}
