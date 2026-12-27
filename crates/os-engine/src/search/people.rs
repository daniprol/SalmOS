//! The people whom the person can name in a request, while they type `@`.

use os_core::{Found, IconName, tr};
use serde_json::json;

use super::{MAX_FOUND, to_desktop};
use crate::apps::PEOPLE_ID;
use crate::runtime::Runtime;

impl Runtime {
    /// Whom the last word can mean. `None` when it is no `@name`. A complete name needs no help, so that
    /// Enter sends the request.
    pub(super) fn found_people(&self, text: &str) -> Option<Vec<Found>> {
        let word = text.rsplit(char::is_whitespace).next()?;
        let start = word.strip_prefix('@')?.to_lowercase();
        let before = &text[..text.len() - word.len()];
        let groups = self.circle.groups.iter().map(|it| (IconName::Users, &it.handle, &it.name));
        let contacts = self.circle.contacts.iter().filter(|it| it.agreed);
        let contacts = contacts.map(|it| (IconName::Person, &it.card.handle, &it.card.name));
        let all: Vec<_> = contacts.chain(groups).collect();
        if all.iter().any(|(_, handle, _)| **handle == start) {
            return Some(Vec::new());
        }
        let fits = |name: &str| {
            name.to_lowercase().split_whitespace().any(|part| part.starts_with(&start))
        };
        let all = all.into_iter().filter(|(_, handle, name)| fits(handle) || fits(name));
        let found = all.take(MAX_FOUND).map(|(icon, handle, name)| Found {
            icon,
            title: name.clone(),
            detail: match icon {
                IconName::Users => tr("Asks the agents of this group").into(),
                _ => format!("@{handle}"),
            },
            by_name: true,
            message: to_desktop("os.open", json!({ "app": PEOPLE_ID })),
            fill: Some(format!("{before}@{handle} ")),
        });
        Some(found.collect())
    }
}
