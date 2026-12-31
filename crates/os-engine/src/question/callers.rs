//! The question whether an agent outside of SalmOS gets windows, and which.

use os_core::{AnswerWords, UiNode, tr, tr_with};

use super::Question;
use super::words::title;
use crate::desktop::Windows;

impl Question {
    /// `space` is the name of the workspace that all of it would be. The narrow answer comes before the wide one.
    pub(super) fn caller_view(
        &self,
        name: &str,
        window: Option<&str>,
        space: Option<&str>,
        windows: &Windows,
    ) -> UiNode {
        let all = match space {
            Some(space) => tr_with("The workspace {name}", &[("name", &space)]),
            None => tr("All windows").into(),
        };
        let (allow, lasting) = match window {
            Some(id) => (tr_with("Only {title}", &[("title", &title(windows, id))]), all),
            None => (all, String::new()),
        };
        let words = AnswerWords { allow, deny: tr("Don't let it in").into() };
        UiNode::Permission {
            id: self.id.to_string(),
            actor: self.request.actor.to_string(),
            run: self.request.run().unwrap_or_default().into(),
            action: tr_with("“{name}” wants to use your windows", &[("name", &name)]),
            because: tr(
                "It is an agent that runs outside of SalmOS, and this is what it calls itself. Did you start it?",
            )
            .into(),
            detail: tr(
                "It can see and use the windows that you give it, and change their apps. What it sees goes to the company of its model. It asks before it changes files.",
            )
            .into(),
            words: Some(Box::new(words)),
            lasting,
            trust: String::new(),
            diff: Vec::new(),
        }
    }
}
