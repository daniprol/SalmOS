//! The question about everything that an app reads at a service.

use os_core::{AnswerWords, UiNode, tr, tr_with};

use super::Question;
use crate::desktop::Windows;
use crate::services::Reading;

impl Question {
    /// The question about one tool, made into one about all that the app reads there, with the list of it.
    pub(super) fn reading_view(
        &self,
        view: UiNode,
        windows: &Windows,
        reading: &Reading,
    ) -> UiNode {
        let UiNode::Permission { id, actor, run, because, trust, diff, .. } = view else {
            return view;
        };
        let what = tr_with("read your data at {service}", &[("service", &reading.service)]);
        let mut sentences =
            vec![because, tr("It asks each time before it changes something there.").into()];
        let mut lasting = String::new();
        if reading.app.is_some() {
            sentences.push(
                tr("You can take “Always allow” back in the app drawer, where this list is too.")
                    .into(),
            );
            lasting = tr("Always allow").into();
        }
        sentences.retain(|sentence| !sentence.is_empty());
        UiNode::Permission {
            id,
            actor,
            run,
            action: self.sentence(&what, windows),
            because: sentences.join(" "),
            detail: reading.list.clone(),
            words: Some(Box::new(AnswerWords {
                allow: tr("Allow in this window").into(),
                deny: tr("Deny").into(),
            })),
            lasting,
            trust,
            diff,
        }
    }
}
