//! Collects what is wrong, for a model that has to read it: each mistake once, and not too many.

use std::collections::BTreeSet;

use os_core::{ButtonKind, FitCheck, UiNode};

use super::widgets::nodes;
use crate::desktop::first_size;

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

/// Looks for what is cut off, or looks like something else, in the views that the checks come across.
pub struct Fits<'a> {
    pub check: Option<&'a FitCheck>,
    pub problems: Problems,
    seen: Vec<UiNode>,
    /// How large the window opens. It grows with its content, and never shrinks.
    opens: Option<(i32, i32)>,
}

impl<'a> Fits<'a> {
    pub fn new(check: Option<&'a FitCheck>, limit: usize) -> Fits<'a> {
        Fits { check, problems: Problems::new(limit), seen: Vec::new(), opens: None }
    }

    pub fn look(&mut self, when: &str, views: Vec<UiNode>) {
        for view in views {
            if self.seen.len() < MAX_VIEWS && !self.seen.contains(&view) {
                self.seen.push(view.clone());
                misleading(&view).iter().for_each(|problem| self.problems.add(when, problem));
                let Some(check) = self.check else { continue };
                let view = self.in_its_window(view);
                check(&view).iter().for_each(|problem| self.problems.add(when, problem));
            }
        }
    }

    /// The view with the size that its window has on the desktop.
    fn in_its_window(&mut self, mut view: UiNode) -> UiNode {
        let wanted = first_size(&view);
        let opens = *self.opens.get_or_insert(wanted);
        if let UiNode::Window { w, h, .. } = &mut view {
            (*w, *h) = (wanted.0.max(opens.0), wanted.1.max(opens.1));
        }
        view
    }
}

/// Buttons that look as if the agent of the desktop suggested something. Models like the name `ghost`
/// for a button without a frame.
fn misleading(view: &UiNode) -> Vec<String> {
    let problem = |node: &UiNode| match node {
        UiNode::Button { id, kind: ButtonKind::Ghost | ButtonKind::Fix, .. } => Some(format!(
            "the button `{id}` looks like a suggestion of the agent, because its kind is `ghost` or \
             `fix`. Use `plain` for a button that is less important"
        )),
        _ => None,
    };
    nodes(view).into_iter().filter_map(problem).collect()
}

/// The start of a text, with a mark when there is more.
pub fn short(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}
