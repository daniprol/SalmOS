//! What the person's own agent found in the code of an app, and the button that lets it look. See
//! [`crate::reviews`].

use os_core::package::PackageKind;
use os_core::{
    Command, Message, PackageSource, Review, ReviewState, SavedApp, TextStyle, UiNode, tr, tr_with,
};
use serde_json::json;

use super::Drawer;
use super::choosing::{Item, Shelf};
use super::importing::Candidate;
use super::mine::titled;
use crate::apps::widgets::{button, count, dim, row, send, text};
use crate::question::visible;

/// The app that the review is or would be about.
pub struct Subject<'a> {
    /// See [`Review::code`].
    code: &'a str,
    is_skill: bool,
    source: Option<&'a PackageSource>,
}

impl<'a> From<&'a Candidate> for Subject<'a> {
    fn from(app: &'a Candidate) -> Self {
        Subject {
            code: &app.code_id,
            is_skill: app.package.kind == PackageKind::Skill,
            source: Some(&app.source),
        }
    }
}

impl<'a> From<&'a SavedApp> for Subject<'a> {
    fn from(app: &'a SavedApp) -> Self {
        let source = app.installed.as_ref().map(|it| &it.source);
        Subject { code: &app.code, is_skill: false, source }
    }
}

impl Drawer {
    fn review_of(&self, app: &Subject) -> Option<&Review> {
        let is_it = |it: &&Review| !app.code.is_empty() && it.code == app.code;
        self.system.reviews.iter().rfind(is_it)
    }

    /// Whether the agent reviewed another version of it.
    fn reviewed_before(&self, app: &Subject) -> bool {
        let is_other = |it: &Review| {
            let is_same = it.source.as_ref().zip(app.source);
            it.is_done()
                && it.code != app.code
                && is_same.is_some_and(|(one, other)| one.is_same_app(other))
        };
        self.system.reviews.iter().any(is_other)
    }

    /// What came out of the review, in a few words.
    pub fn about_review(&self, app: &Subject) -> String {
        if app.code.is_empty() {
            return tr("can't read it").into();
        }
        match self.review_of(app).map(|review| &review.state) {
            None => tr("not yet").into(),
            Some(ReviewState::Working { .. }) => tr("reads the code…").into(),
            Some(ReviewState::Failed { .. }) => tr("it didn't work").into(),
            Some(ReviewState::Done { odd, .. }) if odd.is_empty() => tr("found nothing odd").into(),
            Some(ReviewState::Done { odd, .. }) => {
                count(odd.len(), tr("found 1 thing"), tr("found {count} things"))
            }
        }
    }

    /// The button that lets the agent look at the code, or stops it. Nothing once it is done.
    pub fn review_buttons(&self, app: &Subject) -> Vec<UiNode> {
        if app.code.is_empty() {
            return vec![dim(tr(
                "Your agent can't review this app: it is a compiled program, and nothing proves that it was made from the code beside it.",
            ))];
        }
        let has_agent = self.system.agent.is_some();
        let start = |label: &str| button("review", label, has_agent);
        match self.review_of(app).map(|review| &review.state) {
            None => {
                let label = if self.reviewed_before(app) {
                    tr("Review the changes with my agent")
                } else {
                    tr("Review with my agent")
                };
                if has_agent {
                    return vec![row(vec![start(label)]), dim(tr("It uses your model."))];
                }
                let hint = if app.is_skill {
                    tr(
                        "With an agent, you can let it read the text. Choose one in Settings, on the page Agent.",
                    )
                } else {
                    tr(
                        "With an agent, you can let it read the code. Choose one in Settings, on the page Agent.",
                    )
                };
                vec![row(vec![start(label)]), dim(hint)]
            }
            Some(ReviewState::Working { run }) => {
                vec![row(vec![button(&format!("stop_review:{run}"), tr("Stop"), true)])]
            }
            Some(ReviewState::Failed { problem }) => {
                let words =
                    tr_with("The review didn't work: {problem}", &[("problem", &visible(problem))]);
                vec![row(vec![start(tr("Try the review again"))]), dim(words)]
            }
            Some(ReviewState::Done { .. }) => Vec::new(),
        }
    }

    /// The odd places in the code. They stand above everything else, so that nobody misses them.
    pub fn findings(&self, app: &Subject) -> Option<UiNode> {
        let ReviewState::Done { odd, .. } = &self.review_of(app)?.state else { return None };
        let children = odd.iter().flat_map(|odd| {
            let numbered = (odd.line..).zip(&odd.code);
            let lines: Vec<String> =
                numbered.map(|(number, line)| format!("{number:>4}  {line}")).collect();
            [text(&odd.what, TextStyle::Normal), text(lines.join("\n"), TextStyle::Mono)]
        });
        let label = tr("Your agent found something to look at").into();
        (!odd.is_empty()).then(|| UiNode::Group { label, children: children.collect() })
    }

    /// What the app does and whether it needs what it wants, in the words of the agent.
    pub fn agent_says(&self, app: &Subject) -> Option<UiNode> {
        let review = self.review_of(app)?;
        let ReviewState::Done { does, fits, .. } = &review.state else { return None };
        let mut parts = vec![text(does, TextStyle::Normal), text(fits, TextStyle::Normal)];
        if !review.since.is_empty() {
            parts.push(dim(tr_with(
                "It went on from its review of version {number}.",
                &[("number", &visible(&review.since))],
            )));
        }
        let advice = tr_with(
            "{model} read it on {date}. It can miss something, and what it reads can try to fool it. So this is advice and no proof.",
            &[("model", &visible(&review.by)), ("date", &self.date(review.at_ms))],
        );
        let mut words = vec![dim(advice + " ")];
        if self.system.agent.is_some() {
            let (id, label) = ("review".into(), tr("Review it again").into());
            words.push(UiNode::Link { id, label, style: TextStyle::Normal });
        }
        parts.push(UiNode::Flow { children: words });
        Some(titled(tr("What your agent says"), parts))
    }

    /// The person starts it for the app on the screen.
    pub fn review(&self, msg: &Message) -> Vec<Command> {
        if !msg.actor.is_owner() {
            return Vec::new();
        }
        let update = self.model.update.as_ref().filter(|_| self.shelf() == Shelf::Updates);
        let shown = match &self.model.importing {
            Some(importing) => importing.app.as_ref(),
            None => update.and_then(|it| it.found.as_ref()),
        };
        match (shown, self.selected()) {
            (Some(shown), _) => vec![send("os.review_app", shown.payload())],
            (None, Some(Item::App(_))) => self.about_app("os.review_app", json!({})),
            _ => Vec::new(),
        }
    }
}
