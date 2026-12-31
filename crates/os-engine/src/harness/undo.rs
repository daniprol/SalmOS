//! Taking back what one run of an agent changed, together with its helpers.
//!
//! When nothing else happened since then, the desktop goes back in the history, and redo brings all
//! of it again. Otherwise the history gets new changes that take back the old ones, so that the work
//! of everybody else stays. `history/revert.rs` knows what would destroy such work. It is the same
//! while another agent works, because nobody can change anything in the past.

use std::collections::BTreeSet;

use os_core::{
    Actor, Change, ChangeKind, Conversation, OsError, Outcome, Run, RunStep, StepKind, StepState,
    tr, tr_with,
};

use super::steps::what_was_used;
use crate::builds::build_of;
use crate::compare::has_text;
use crate::documents::tracing::{turned, way_back};
use crate::effects::changed_paths;
use crate::history::revert::{Obstacle, are_all_by, deeds, in_the_way, is_work_of, without};
use crate::history::{Author, took_back_label};
use crate::reviews::review_of;
use crate::runtime::Runtime;

/// How many names are in a sentence.
const MAX_NAMES: usize = 4;

/// What stayed as it is, by its name for people.
type Missed = Vec<(String, Obstacle)>;

impl Runtime {
    /// Whether a run can be taken back, and where its first and last change of texts are.
    pub(super) fn changes_of_run(&self, id: &str) -> (bool, Option<(usize, usize)>) {
        let changes = self.history.part(0..self.history.position());
        let family = self.harness.family(id);
        let mut own = changes.iter().enumerate().filter(|(_, it)| is_work_of(&family, it));
        let Some((from, first)) = own.next() else { return (false, None) };
        let (to, any_text) = own.fold((from + 1, has_text(first)), |(_, any_text), (index, it)| {
            (index + 1, any_text || has_text(it))
        });
        let can_undo = deeds(&changes[from..], &family).iter().any(|deed| deed.obstacle.is_none());
        (can_undo, any_text.then_some((from, to)))
    }

    /// The windows with code of a run that nobody took back.
    pub(crate) fn patched_by(&self, id: &str) -> Vec<String> {
        let changes = self.history.part(0..self.history.position());
        let family = self.harness.family(id);
        let is_code = |kind: &ChangeKind| matches!(kind, ChangeKind::App { before, after } if before.patches != after.patches);
        let deeds = deeds(changes, &family).into_iter().map(|deed| deed.change);
        let patched = deeds.filter(|change| is_code(&change.kind));
        let ids: BTreeSet<String> = patched.map(|change| change.window_id.clone()).collect();
        ids.into_iter().collect()
    }

    /// Takes back everything that a run changed.
    pub(crate) fn undo_run(&mut self, id: &str, actor: &Actor) -> Result<(), OsError> {
        if self.harness.rests(id) {
            // It only never said that it was done, so its caller may stay.
            self.end_task(id, None);
        }
        // Whoever takes it back doesn't want more of it.
        self.stop_runs(|run| run.id == id);
        let family = self.harness.family(id);
        self.take_back(id, &family, 0, actor)
    }

    pub(super) fn can_undo_yolo(&self, conversation: &Conversation) -> bool {
        let Some(from) = conversation.yolo_from else { return false };
        let family = self.runs_of(conversation);
        let changes = self.history.part(self.history.after(from)..self.history.position());
        deeds(changes, &family).iter().any(|deed| deed.obstacle.is_none())
    }

    /// Takes back everything that the agents of a conversation changed since YOLO began there.
    pub(crate) fn undo_yolo(&mut self, id: &str, actor: &Actor) -> Result<(), OsError> {
        let conversation = self.conversation(id);
        let Some(from) = conversation.yolo_from.filter(|_| self.can_undo_yolo(&conversation))
        else {
            return Err(OsError::Invalid(format!("there is nothing to undo for `{id}`")));
        };
        self.stop_runs(|run| run.conversation == id);
        let runs = self.runs_of(&conversation);
        let is_request = |run: &&Run| run.conversation == id && run.parent.is_none();
        let latest = self.harness.runs.iter().rfind(is_request).map(|run| run.id.clone());
        let from = self.history.after(from);
        self.take_back(&latest.unwrap_or_default(), &runs, from, actor)
    }

    /// The ids of all runs of a conversation, together with their helpers. Those that are forgotten
    /// are there when they changed something since YOLO began.
    fn runs_of(&self, conversation: &Conversation) -> Vec<String> {
        let runs = self.harness.runs.iter().filter(|run| run.conversation == conversation.id);
        conversation.yolo_runs.iter().cloned().chain(runs.map(|run| run.id.clone())).collect()
    }

    /// These runs are about to be forgotten. What they did since YOLO began can still be taken back.
    pub(super) fn keep_for_yolo(&mut self, conversation: &str, runs: &[String]) {
        let mut kept = self.conversation(conversation);
        let Some(from) = kept.yolo_from else { return };
        kept.yolo_runs.extend(runs.iter().cloned());
        kept.yolo_runs.retain(|run| self.history.knows_run(run, from));
        let result = self.change_conversation(conversation, |it| it.yolo_runs = kept.yolo_runs);
        if let Err(error) = result {
            self.show_error("", error.to_string());
        }
    }

    /// Takes back what these runs changed after the first `from` changes. `id` is the run that tells
    /// the person about it.
    pub(super) fn take_back(
        &mut self,
        id: &str,
        runs: &[String],
        from: usize,
        actor: &Actor,
    ) -> Result<(), OsError> {
        let end = self.history.position();
        let from = from.min(end);
        let changes = self.history.part(from..end);
        let found: Vec<(usize, Change, Option<Obstacle>)> = deeds(changes, runs)
            .into_iter()
            .map(|deed| (from + deed.index, deed.change.clone(), deed.obstacle))
            .collect();
        let sent = self.sent_by(runs);
        // An agent that builds or reviews an app changes nothing that is in the history.
        let others_work = |run: &Run| {
            run.outcome.is_open()
                && !runs.contains(&run.id)
                && build_of(&run.conversation).is_none()
                && review_of(&run.conversation).is_none()
        };
        let can_go_back = found.iter().any(|(_, _, obstacle)| obstacle.is_none())
            && !self.harness.runs.iter().any(others_work);
        if let Some((first, ..)) = found.last().filter(|_| can_go_back)
            && are_all_by(runs, &changes[first - from..])
        {
            self.travel(*first)?;
            if !sent.is_empty() {
                self.show_error("", in_words(&sent));
            }
            return Ok(());
        }

        self.check_moment(actor)?;
        let seq = self.last_seq();
        let own_windows: Vec<String> = found
            .iter()
            .filter(|(_, change, _)| matches!(change.kind, ChangeKind::WindowOpened { .. }))
            .map(|(_, change, _)| change.window_id.clone())
            .collect();
        let as_kept = self.windows_as_kept();
        let (mut done, mut stayed, mut missed) = (0, Vec::new(), sent);
        for (index, change, obstacle) in found {
            // It may have turned out only now that a later one stays.
            let obstacle =
                obstacle.or_else(|| stayed.iter().find_map(|later| in_the_way(&change, later)));
            let obstacle = match obstacle {
                Some(obstacle) => Some(obstacle),
                None => self.revert(&change, end + done - index, seq, actor)?,
            };
            let Some(obstacle) = obstacle else {
                done += 1;
                if let ChangeKind::FilesChanged { missed: files, .. } = &change.kind {
                    missed.extend(files.iter().map(|path| (path.clone(), Obstacle::NoCopy)));
                }
                continue;
            };
            // A window of its own that is closed is what the person wants, and a place is no work.
            let is_no_loss = obstacle == Obstacle::Closed
                && (own_windows.contains(&change.window_id)
                    || matches!(change.kind, ChangeKind::WindowPlaced { .. }));
            let name = self.name_of(&change);
            if !is_no_loss && missed.iter().all(|(known, _)| *known != name) {
                missed.push((name, obstacle));
            }
            stayed.push(change);
        }
        if done > 0 {
            runs.iter().for_each(|run| self.forget_notes_of(run));
        }
        self.take_back_kept(seq, &actor.clone().into(), &as_kept)?;
        self.tell_what_came_back(id, done > 0, &missed)
    }

    /// What these runs changed or sent at outside services, where nothing comes back.
    fn sent_by(&self, runs: &[String]) -> Missed {
        let runs = self.harness.runs.iter().filter(|run| runs.contains(&run.id));
        let is_sent =
            |step: &&RunStep| step.kind == StepKind::Send && step.state == StepState::Done;
        let mut names: Vec<String> = runs
            .flat_map(|run| run.steps.iter().filter(is_sent))
            .map(|step| what_was_used(&step.label).into())
            .collect();
        names.dedup();
        names.into_iter().map(|name| (name, Obstacle::Sent)).collect()
    }

    /// Adds a change to the history that takes back an earlier one, which is `ago` places before it.
    /// Returns why that was not possible.
    fn revert(
        &mut self,
        change: &Change,
        ago: usize,
        seq: u64,
        actor: &Actor,
    ) -> Result<Option<Obstacle>, OsError> {
        let id = &change.window_id;
        let mut inner = change.kind.clone();
        match &mut inner {
            ChangeKind::App { before, after } => {
                let Some(app) = self.app(id) else { return Ok(Some(Obstacle::Closed)) };
                let now = app.snapshot();
                let Some(state) = without(before, after, &now) else {
                    return Ok(Some(Obstacle::Changed));
                };
                (*before, *after) = (state, now);
            }
            ChangeKind::Edited { path, steps, .. } => {
                let end = self.history.position();
                let later = self.history.part((end - ago + 1).min(end)..end);
                let Some(back) = way_back(path, steps, later) else {
                    return Ok(Some(Obstacle::Changed));
                };
                *steps = turned(&back);
            }
            // Otherwise it would report these files again and again.
            ChangeKind::FilesChanged { missed, .. } => missed.clear(),
            _ => {}
        }
        let mut kind = ChangeKind::Reverted { change: Box::new(inner), ago };
        if let Err(error) = self.apply_change(id, &mut kind, false) {
            let reason = if let OsError::File(text) = error { text } else { error.to_string() };
            return Ok(Some(Obstacle::Failed(reason)));
        }
        let by = Author { actor: actor.clone(), run: change.run.clone() };
        self.record(seq, &by, id, took_back_label(&change.label), kind)?;
        Ok(None)
    }

    /// The front window says what stayed, because the answer in the agent box is closed by now. The
    /// steps of the run say it too, so that the agent knows it in its next answer.
    fn tell_what_came_back(
        &mut self,
        id: &str,
        any_came_back: bool,
        missed: &Missed,
    ) -> Result<(), OsError> {
        let problem = in_words(missed);
        if !missed.is_empty() {
            self.show_error("", problem.clone());
        }
        if !any_came_back {
            let nothing = || format!("there is nothing to undo for `{id}`");
            return Err(OsError::Invalid(if missed.is_empty() { nothing() } else { problem }));
        }
        self.announce_changed_files();
        let label = if missed.is_empty() {
            tr("Took back what it changed")
        } else {
            tr("Took back a part of what it changed")
        };
        let step = RunStep {
            kind: StepKind::Use,
            label: label.into(),
            state: StepState::Done,
            at_ms: (self.clock)(),
            took_ms: Some(0),
            input: String::new(),
            output: problem,
        };
        self.change_run(id, |run| {
            // What an agent does just now has to stay the last step.
            let is_busy = run.outcome == Outcome::Working && run.now().is_some();
            run.steps.insert(run.steps.len() - usize::from(is_busy), step);
        });
        self.store_run(id);
        Ok(())
    }

    /// What a change is about, for a sentence.
    fn name_of(&self, change: &Change) -> String {
        let paths: Vec<String> = changed_paths(&change.kind).into_iter().cloned().collect();
        let title = match self.title_of(&change.window_id) {
            title if title.is_empty() => {
                change.label.split_once(": ").map_or(&*change.window_id, |(title, _)| title).into()
            }
            title => title,
        };
        match &change.kind {
            ChangeKind::FilesChanged { .. } if paths.is_empty() => {
                tr("what a command changed").into()
            }
            ChangeKind::FilesChanged { .. } => list(&paths),
            ChangeKind::FileRenamed { new_path, .. } => new_path.clone(),
            ChangeKind::FileWritten { path, .. }
            | ChangeKind::Edited { path, .. }
            | ChangeKind::FileTrashed { path, .. }
            | ChangeKind::PathMade { path, .. } => path.clone(),
            ChangeKind::WindowPlaced { .. } => {
                tr_with("the place of {title}", &[("title", &title)])
            }
            ChangeKind::ThemeChanged { .. } => tr("the theme").into(),
            _ => title,
        }
    }
}

/// Such as `Could not take back a.txt and Notes, because somebody changed that later.` Empty when
/// nothing is missing.
fn in_words(missed: &Missed) -> String {
    let mut reasons: Vec<(&Obstacle, Vec<String>)> = Vec::new();
    for (name, obstacle) in missed {
        match reasons.iter_mut().find(|(known, _)| *known == obstacle) {
            Some((_, names)) => names.push(name.clone()),
            None => reasons.push((obstacle, vec![name.clone()])),
        }
    }
    let sentence = |(obstacle, names): &(&Obstacle, Vec<String>)| {
        let reason = match obstacle {
            Obstacle::Changed => tr(", because somebody changed that later"),
            Obstacle::Closed if names.len() > 1 => tr(", because the windows are closed"),
            Obstacle::Closed => tr(", because the window is closed"),
            Obstacle::Sent => tr(", because it is not on this computer"),
            Obstacle::NoCopy => tr(", because there is no copy from before"),
            Obstacle::Failed(reason) => &format!(": {reason}"),
        };
        tr_with(
            "Could not take back {names}{reason}.",
            &[("names", &list(names)), ("reason", &reason)],
        )
    };
    reasons.iter().map(sentence).collect::<Vec<_>>().join(" ")
}

/// `a, b and c`.
fn list(names: &[String]) -> String {
    let shown = names.len().min(MAX_NAMES);
    match (&names[..shown], names.len() - shown) {
        ([], _) => String::new(),
        ([one], 0) => one.clone(),
        ([first @ .., last], 0) => {
            tr_with("{names} and {last}", &[("names", &first.join(", ")), ("last", &last)])
        }
        (shown, more) => {
            tr_with("{names} and {count} more", &[("names", &shown.join(", ")), ("count", &more)])
        }
    }
}
