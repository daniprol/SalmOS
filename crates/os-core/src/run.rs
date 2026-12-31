//! What agents work on: a run for each request, with every step, and the conversations they belong
//! to.
//!
//! The runs of one conversation go one after the other. Different conversations go on at the same
//! time, and so do the agents that a run starts to help it.

use serde::{Deserialize, Serialize};

use crate::filling::Fill;
use crate::foreign::Source;
use crate::language::{Language, spoken, tr, tr_with};
use crate::matter::MATTER;
use crate::mode::Mode;
use crate::usage::Used;

/// What the person and the agent said about one thing. It lasts over a restart.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Conversation {
    /// The id of a window, `desktop`, or a word and a name, such as `schedule:3`.
    pub id: String,
    /// For people. Empty for `desktop`.
    pub title: String,
    /// The open window that shows the work of this conversation, see [`crate::matter`]. What the person says there is
    /// said here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub window: String,
    #[serde(default)]
    pub mode: Mode,
    /// What the person said is fine to read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted: Vec<Source>,
    /// The number of the last event before YOLO began, also when it is over again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yolo_from: Option<u64>,
    /// The runs that changed something since then and are forgotten by now. Their changes are not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub yolo_runs: Vec<String>,
    /// Whether `os.undo_run` with this `conversation` can take back everything that its agents changed since then.
    #[serde(default)]
    pub can_undo_yolo: bool,
}

/// One request to an agent, and everything that came of it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    /// Stays the same while the rest changes.
    pub id: String,
    /// The run that started this one for help. `None` for what a person, an app or the clock asked.
    pub parent: Option<String>,
    /// The id of the [`Conversation`].
    pub conversation: String,
    /// What the helper of another agent is called, such as `Tests`. Empty for all others.
    pub name: String,
    /// The window that the request is about, or `desktop`.
    pub window_id: String,
    /// The title that the window had then. Empty for `desktop`.
    pub window_title: String,
    /// The words of the person, or what a helper has to do.
    pub request: String,
    /// What the agent wants to do, for a long run.
    pub plan: Vec<PlanItem>,
    /// Oldest first. The last one is what happens now.
    pub steps: Vec<RunStep>,
    /// What the agent said.
    pub reply: String,
    pub outcome: Outcome,
    /// The person paused this one. It goes on when they want it to.
    pub paused: bool,
    /// `None` while it waits for its turn.
    pub started_ms: Option<u64>,
    pub ended_ms: Option<u64>,
    /// What it cost so far, without its helpers.
    pub used: Used,
    /// The window that asked shows the answer itself, so the agent box need not open for it.
    pub shown_in_window: bool,
    /// Whether `os.undo_run:<id>` can take back something that it or its helpers changed. What
    /// somebody else changed again since then stays.
    pub can_undo: bool,
    /// Whether it changed an installed app, and `os.keep_changes` with this `run` would keep that for the next
    /// time that the app opens.
    pub can_keep: bool,
    /// The person did that, and nothing has changed since then.
    pub is_kept: bool,
    /// Where in the history its first and last change of texts, code or data are, for
    /// [`crate::Command::ReadChanges`].
    pub changed: Option<(usize, usize)>,
    /// `None` when it has the mode of its parent or its conversation.
    pub mode: Option<Mode>,
    /// What it has read that is not from the person.
    pub foreign: Vec<Source>,
    /// A service that the agent wanted to use, when it didn't work. The person gets a button for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<NeededService>,
    /// It goes on with what the person began by hand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goes_on: bool,
    /// It looks for entries in what the person brought to the window. Words can't ask for that again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub brings: bool,
    /// The cells that it fills, when that is what goes on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    /// What it did and is not sure about, for the person to look at.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsure: Vec<Unsure>,
    /// The id of the [`crate::Build`] that was made from it.
    pub build: Option<String>,
    /// The id of the [`crate::Branch`] that it works on instead of the person's files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The name of the program of others that does it, such as `Codex`. Empty for the agent of SalmOS.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub program: String,
}

/// See [`Run::unsure`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsure {
    /// The file that it is in. `None` when it is in the window itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The line or the value that the agent put there. It can have moved since then.
    pub text: String,
    /// Other values of the same row, because the same text can be in several.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<String>,
    pub why: String,
}

/// See [`Run::needs`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeededService {
    /// The id of a [`crate::Service`], or of a server that SalmOS knows the address of.
    pub service: String,
    pub name: String,
    pub state: NeededState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeededState {
    NotConnected,
    /// It worked before, and the sign-in is over.
    SignInAgain,
    /// The person has connected it since then, so the request can be tried again.
    Works,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Another request comes first.
    #[default]
    Waiting,
    Working,
    Done,
    /// The person stopped it, or closed the window.
    Stopped,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanItem {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// One thing that an agent does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunStep {
    pub kind: StepKind,
    /// `Reading a.txt` while it happens, and `Read a.txt` afterwards.
    pub label: String,
    pub state: StepState,
    /// When it began.
    pub at_ms: u64,
    pub took_ms: Option<u64>,
    /// What exactly the agent wants. Short in [`crate::Desktop`], and longer in
    /// [`crate::SystemInfo`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub input: String,
    /// What came of it. For [`StepKind::Think`] it is the thinking, and only if the provider shows
    /// it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
}

/// So that every kind can have its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// The model works on its answer.
    Think,
    /// It looks at a window, a file or a folder.
    Look,
    /// It uses an app, or arranges the desktop.
    Use,
    /// It makes an app, or changes the code of one.
    Make,
    /// It writes or deletes a file.
    File,
    /// It runs a shell command.
    Command,
    /// It changes or sends something with an outside service. Nobody can take that back.
    Send,
    /// Its helpers work.
    Agents,
    /// It makes its plan, or goes on in it.
    Plan,
    /// It says something to the person.
    Say,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Running,
    /// The person has to allow it first.
    Asking,
    Done,
    Failed,
}

impl Outcome {
    /// Whether there is more to come.
    pub fn is_open(&self) -> bool {
        matches!(self, Outcome::Waiting | Outcome::Working)
    }
}

/// A sentence as the next part of another one. In German it can begin with a noun, which has a capital
/// letter everywhere.
pub fn go_on_with(sentence: &str) -> String {
    let mut letters = sentence.chars();
    match letters.next() {
        Some(first) if spoken() != Language::German => {
            first.to_lowercase().chain(letters).collect()
        }
        _ => sentence.into(),
    }
}

impl Run {
    /// Whether this is a round of a work that nobody asked for just now, see [`crate::matter`]. Its window says what came of
    /// it, and a notice when the person is needed.
    pub fn is_round(&self) -> bool {
        self.mode == Some(Mode::Ask) && self.conversation.starts_with(MATTER)
    }

    /// What it did, in a few words each. What it only looked at is no news, and what failed it
    /// tried again.
    pub fn deeds(&self) -> Vec<&str> {
        let is_deed = |step: &&RunStep| {
            step.state == StepState::Done
                && !matches!(
                    step.kind,
                    StepKind::Think | StepKind::Look | StepKind::Plan | StepKind::Say
                )
        };
        let mut deeds: Vec<&str> =
            self.steps.iter().filter(is_deed).map(|step| step.label.as_str()).collect();
        deeds.dedup();
        deeds
    }

    /// The agent's words, or else what it did: `Done. Changed Notes, wrote a.txt.`
    pub fn said(&self) -> String {
        /// A longer list says how much is missing.
        const MAX_DEEDS: usize = 4;
        if !self.reply.is_empty() {
            return self.reply.clone();
        }
        let deeds = self.deeds();
        let Some((first, others)) = deeds.split_first() else { return tr("Done.").into() };
        let mut said = format!("{} {first}", tr("Done."));
        for deed in others.iter().take(MAX_DEEDS - 1) {
            said += &format!(", {}", go_on_with(deed));
        }
        match deeds.len().saturating_sub(MAX_DEEDS) {
            0 => said + ".",
            more => tr_with("{said}, and {more} more.", &[("said", &said), ("more", &more)]),
        }
    }

    /// Whether it is worth an app that does the same again. A question that was only answered is not.
    /// When the agent made or changed an app, there is one already, and what is on a web page is out of
    /// reach for an app.
    pub fn can_be_app(&self) -> bool {
        /// To look something up is only work when it takes a few steps.
        const MANY_LOOKS: usize = 3;
        let count = |kinds: &[StepKind]| {
            let is_one =
                |step: &&RunStep| step.state == StepState::Done && kinds.contains(&step.kind);
            self.steps.iter().filter(is_one).count()
        };
        let is_request = self.parent.is_none() && !self.conversation.starts_with("build:");
        let read_page = self.foreign.iter().any(|source| matches!(source, Source::Page { .. }));
        let did = count(&[StepKind::File, StepKind::Command, StepKind::Send, StepKind::Agents]) > 0;
        // It waits for an answer, so the work isn't over.
        let asks = self.reply.trim_end_matches(['"', '”', '*', ')', ' ', '\n']).ends_with('?');
        self.outcome == Outcome::Done
            && is_request
            && !asks
            && !read_page
            && count(&[StepKind::Make]) == 0
            && (did || count(&[StepKind::Look]) >= MANY_LOOKS)
    }

    /// The number of the scheduled task, if that is what it is about.
    pub fn scheduled(&self) -> Option<u64> {
        self.conversation.strip_prefix("schedule:")?.parse().ok()
    }

    /// What happens now, for one line. `None` while it waits and when it is over.
    pub fn now(&self) -> Option<&RunStep> {
        let is_now = |step: &&RunStep| matches!(step.state, StepState::Running | StepState::Asking);
        self.steps.last().filter(is_now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: StepKind, label: &str, state: StepState) -> RunStep {
        let (label, input, output) = (label.into(), String::new(), String::new());
        RunStep { kind, label, state, at_ms: 1, took_ms: None, input, output }
    }

    #[test]
    fn a_run_without_a_reply_says_what_it_did() {
        let mut run = Run::default();
        assert_eq!(run.said(), "Done.");
        run.steps = vec![
            step(StepKind::Look, "Read a.txt", StepState::Done),
            step(StepKind::Make, "Changed Notes", StepState::Done),
            step(StepKind::Make, "Changed Notes", StepState::Done),
            step(StepKind::File, "Write b.txt", StepState::Failed),
            step(StepKind::File, "Wrote b.txt", StepState::Done),
        ];
        assert_eq!(run.said(), "Done. Changed Notes, wrote b.txt.");
        run.steps.extend(["A", "B", "C"].map(|label| step(StepKind::Use, label, StepState::Done)));
        assert_eq!(run.said(), "Done. Changed Notes, wrote b.txt, a, b, and 1 more.");
        run.reply = "Here it is.".into();
        assert_eq!(run.said(), "Here it is.");
    }

    #[test]
    fn only_work_that_an_app_could_do_again_can_become_one() {
        let run = |kinds: &[StepKind]| Run {
            outcome: Outcome::Done,
            steps: kinds.iter().map(|kind| step(*kind, "", StepState::Done)).collect(),
            ..Run::default()
        };
        use StepKind::{Command, File, Look, Make, Plan, Say, Think, Use};
        assert!(run(&[Look, File]).can_be_app());
        assert!(run(&[Command]).can_be_app());
        assert!(run(&[Look, Look, Look]).can_be_app());
        assert!(!run(&[Think, Plan, Look, Look, Say]).can_be_app(), "it only answered");
        assert!(!run(&[Use, Use, Use]).can_be_app(), "an app can't use other windows");
        assert!(!run(&[File, Make]).can_be_app(), "it made one already");

        let good = run(&[File]);
        assert!(!Run { outcome: Outcome::Stopped, ..good.clone() }.can_be_app());
        assert!(!Run { parent: Some("task-1".into()), ..good.clone() }.can_be_app());
        assert!(!Run { conversation: "build:trips".into(), ..good.clone() }.can_be_app());
        let page = Source::Page { site: "a.example".into() };
        assert!(!Run { foreign: vec![page], ..good }.can_be_app());
        assert!(!Run { reply: "Should I replace it?".into(), ..run(&[File]) }.can_be_app());
        let failed = vec![step(File, "", StepState::Failed)];
        assert!(!Run { steps: failed, ..run(&[]) }.can_be_app());
    }

    #[test]
    fn a_run_that_was_stored_can_miss_new_fields() {
        let run: Run = serde_json::from_str(r#"{ "id": "task-1", "outcome": "done" }"#).unwrap();
        assert_eq!((run.id.as_str(), run.outcome), ("task-1", Outcome::Done));
    }
}
