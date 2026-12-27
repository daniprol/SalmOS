//! The question whether somebody else's agent gets an answer. The person sees all that would be sent.

use os_core::{AnswerWords, Circle, TalkKind, UiNode, tr, tr_with};

use super::Question;

impl Question {
    /// Without a text the agent found no answer, and the person can write one.
    pub(super) fn answer_view(
        &self,
        circle: &Circle,
        talk: &str,
        text: &str,
        sources: &[String],
    ) -> UiNode {
        let asked = circle.talk(talk);
        let name = asked.and_then(|it| circle.contact(&it.with)).map(|it| it.card.name.clone());
        let name = name.unwrap_or_default();
        let question = match asked.map(|it| &it.what) {
            Some(TalkKind::Asked { question, .. }) => question.as_str(),
            _ => "",
        };
        let is_ready = !text.is_empty();
        let because = match (is_ready, sources) {
            (false, _) => {
                tr("Your agent has no answer to this. You can write one yourself.").into()
            }
            (true, []) => tr("Your agent would answer this:").into(),
            (true, _) => tr_with(
                "Your agent would answer this, from {files}:",
                &[("files", &sources.join(", "))],
            ),
        };
        let allow = if is_ready { tr("Answer once") } else { tr("Write an answer") };
        let words = AnswerWords { allow: allow.into(), deny: tr("Don't answer").into() };
        let lasting = match is_ready {
            true => tr_with("Always answer {name}", &[("name", &name)]),
            false => String::new(),
        };
        UiNode::Permission {
            id: self.id.to_string(),
            actor: self.request.actor.to_string(),
            run: self.request.run().unwrap_or_default().into(),
            action: tr_with(
                "{name}'s agent asks: {question}",
                &[("name", &name), ("question", &question)],
            ),
            because,
            detail: text.into(),
            words: Some(Box::new(words)),
            lasting,
            trust: String::new(),
            diff: Vec::new(),
        }
    }
}
