//! The skills that the person can name at the start of a request, while they type `/`.

use os_core::{Found, IconName};
use serde_json::json;

use super::{MAX_FOUND, to_desktop};
use crate::apps::DRAWER_ID;
use crate::question::visible;
use crate::runtime::Runtime;

impl Runtime {
    /// Which skills the words can mean, also those that the agent doesn't use by itself. `None` when the words begin
    /// with no `/name`, or with something else that has a slash, such as a path. A complete name needs no help, so that
    /// Enter sends the request.
    pub(super) fn found_skills(&self, text: &str) -> Option<Vec<Found>> {
        let start = text.trim_start().strip_prefix('/')?.to_lowercase();
        let is_name = |it: char| it.is_ascii_alphanumeric() || it == '-';
        if !start.chars().all(is_name) {
            return None;
        }
        let skills = self.skill_shelf.skills().filter(|skill| skill.problem.is_none());
        let fits = |id: &str| id.starts_with(&start) || id.contains(&format!("-{start}"));
        let mut found: Vec<_> = skills.filter(|skill| fits(&skill.id)).collect();
        if found.iter().any(|skill| skill.id == start) {
            return Some(Vec::new());
        }
        // Those of the person first, and those that begin with the word.
        found.sort_by_key(|skill| (!skill.id.starts_with(&start), skill.is_built_in));
        let found = found.into_iter().take(MAX_FOUND).map(|skill| Found {
            icon: IconName::Skill,
            title: format!("/{}", skill.id),
            detail: first_sentence(&visible(&skill.head.about)),
            by_name: true,
            message: to_desktop("os.open", json!({ "app": DRAWER_ID })),
            fill: Some(format!("/{} ", skill.id)),
        });
        Some(found.collect())
    }
}

/// What a skill does. The rest of its description says when to use it, which is for the agent.
pub(crate) fn first_sentence(text: &str) -> String {
    text.split_once(". ").map_or(text, |(first, _)| first).trim_end_matches('.').into()
}
