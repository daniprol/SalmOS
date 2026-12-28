//! What the person's own agent found in the code of an app, and the button that lets it look. See
//! [`crate::reviews`].

use os_core::{
    Command, Message, Odd, PackageSource, Review, ReviewState, SavedApp, TextStyle, UiNode, tr,
    tr_with,
};
use serde_json::json;

use super::Drawer;
use super::choosing::{Item, Shelf};
use super::importing::Candidate;
use super::mine::titled;
use crate::apps::widgets::{button, dim, row, send, spaced, text};
use crate::question::visible;

/// The app that the review is or would be about.
pub struct Subject<'a> {
    /// See [`Review::code`].
    code: &'a str,
    source: Option<&'a PackageSource>,
}

impl<'a> From<&'a Candidate> for Subject<'a> {
    fn from(app: &'a Candidate) -> Self {
        Subject { code: &app.code_id, source: Some(&app.source) }
    }
}

impl<'a> From<&'a SavedApp> for Subject<'a> {
    fn from(app: &'a SavedApp) -> Self {
        let source = app.installed.as_ref().map(|it| &it.source);
        Subject { code: &app.code, source }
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

    /// The button that lets the agent look at the code, how far it is, or what it found.
    pub fn about_review(&self, app: &Subject) -> Vec<UiNode> {
        if app.code.is_empty() {
            return vec![dim(tr(
                "Your agent can't review this app: it is a compiled program, and nothing proves that it was made from the code beside it.",
            ))];
        }
        let start = |label: &str| button("review", label, self.system.agent.is_some());
        let Some(review) = self.review_of(app) else {
            let label = if self.reviewed_before(app) {
                tr("Review the changes with my agent")
            } else {
                tr("Review with my agent")
            };
            let hint = if self.system.agent.is_some() {
                tr("Your agent can read the code and tell you what it does. It uses your model.")
            } else {
                tr(
                    "With an agent, you can let it read the code. Choose one in Settings, on the page Agent.",
                )
            };
            return vec![start(label), dim(hint)];
        };
        match &review.state {
            ReviewState::Working { run } => vec![row(vec![
                dim(tr("Your agent reads the code…")),
                button(&format!("stop_review:{run}"), tr("Stop"), true),
            ])],
            ReviewState::Failed { problem } => {
                let words =
                    tr_with("The review didn't work: {problem}", &[("problem", &visible(problem))]);
                vec![start(tr("Try the review again")), dim(words)]
            }
            ReviewState::Done { does, fits, odd } => {
                let found = self.findings(review, [does, fits], odd);
                vec![titled(tr("What your agent found"), found), start(tr("Review it again"))]
            }
        }
    }

    fn findings(&self, review: &Review, [does, fits]: [&String; 2], odd: &[Odd]) -> Vec<UiNode> {
        let normal = |words: &str| text(words, TextStyle::Normal);
        let mut found = vec![
            spaced(2, vec![dim(tr("What it does")), normal(does)]),
            spaced(2, vec![dim(tr("Does it need what it wants to do?")), normal(fits)]),
        ];
        if odd.is_empty() {
            found.push(normal(tr("It found nothing odd.")));
        }
        found.extend(odd.iter().map(|odd| {
            let numbered = (odd.line..).zip(&odd.code);
            let lines: Vec<String> =
                numbered.map(|(number, line)| format!("{number:>4}  {line}")).collect();
            UiNode::Group {
                label: tr("Look at this").into(),
                children: vec![normal(&odd.what), text(lines.join("\n"), TextStyle::Mono)],
            }
        }));
        if !review.since.is_empty() {
            found.push(dim(tr_with(
                "It went on from its review of version {number}.",
                &[("number", &visible(&review.since))],
            )));
        }
        found.push(dim(tr_with(
            "{model} read it on {date}. It can miss something, and code can try to fool it. So this is advice and no proof.",
            &[("model", &visible(&review.by)), ("date", &self.date(review.at_ms))],
        )));
        found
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
