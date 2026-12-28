//! Agora, the marketplace. What reaches it is an adapter, and slow, so it works on a background thread.
//!
//! What goes wrong is an answer too, because the page Agora says it in its own place.

use os_core::online::Publish;
use os_core::{MarketAction, tr};
use serde_json::{Value, json};

use super::{Outcome, Request};
use crate::runtime::Runtime;

/// The answers to [`os_core::Command::Market`].
pub(super) const APPS_FOUND: &str = "apps_found";
pub(super) const APP_PUBLISHED: &str = "app_published";
pub(super) const APP_CHECKED: &str = "app_checked";

impl Runtime {
    pub(super) fn use_market(&mut self, request: Request, action: MarketAction) {
        let (msg_type, mut payload) = match &action {
            MarketAction::Find { search } => (APPS_FOUND, json!({ "search": search })),
            MarketAction::Publish { repo, .. } => (APP_PUBLISHED, json!({ "repo": repo })),
            MarketAction::Check { wish } => (APP_CHECKED, json!({ "app": wish.repo })),
            MarketAction::Got { .. } => ("", json!({})),
        };
        let Some(online) = self.online.clone() else {
            payload["problem"] = json!(tr("No server is set."));
            return self.finish(request, Ok(Outcome { msg_type, payload, ..Outcome::default() }));
        };
        if matches!(action, MarketAction::Find { .. }) {
            self.look_for_checks();
        }
        self.run_in_background(request, move || {
            let answer = match action {
                MarketAction::Find { search } => {
                    (online.find_apps)(search).map(|apps| ("apps", json!(apps)))
                }
                MarketAction::Publish { repo, files } => {
                    let order = Publish { repo, files, at_ms: 0 };
                    (online.publish)(order).map(|listing| ("listing", json!(listing)))
                }
                MarketAction::Check { wish } => (online.check)(wish).map(|()| ("", Value::Null)),
                MarketAction::Got { repo } => (online.got)(repo).map(|()| ("", Value::Null)),
            };
            let (name, value) = answer.unwrap_or_else(|it| ("problem", json!(it.to_string())));
            payload[name] = value;
            Ok(Outcome { msg_type, payload, ..Outcome::default() })
        });
    }
}
