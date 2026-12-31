//! Looks at the window of an app before and after the work of an agent.

use os_core::{App, AppState, MarkKind, Message, UiNode};
use serde_json::Value;

use super::comparing::{Difference, differences};
use super::doubting::{Doubt, doubt_in_window, new_address};
use super::model::Model;
use super::pieces::are_alike;
use super::reversing::find_changes;
use super::things::{Thing, things_in};
use super::{About, Marking, WindowMark};
use crate::desktop::BAR_ID;
use crate::history::is_typing;
use crate::runtime::Runtime;

/// More marks than this help nobody.
const MOST_IN_WINDOW: usize = 400;

/// A window at one moment.
#[derive(Default)]
pub struct Moment {
    pub things: Vec<Thing>,
    pub view: Option<UiNode>,
    /// The model, as an agent sees it.
    pub model: Value,
    pub state: AppState,
}

/// An agent works in a window.
pub struct OpenWork {
    pub run: String,
    before: Moment,
}

impl Runtime {
    pub(super) fn moment(&self, window: &str) -> Option<Moment> {
        let app = self.app(window)?;
        let view = app.view();
        Some(Moment {
            things: things_in(&view),
            view: Some(view),
            model: app.state_json(),
            state: app.snapshot(),
        })
    }

    /// A message is about to come to the app of a window. `run` is the agent's that sent it, and `None` for everybody
    /// else, also for the results of commands: when an agent goes to another page, nothing on it is its work. What
    /// comes back has to be given to [`Runtime::work_went_on`] when the message changed something.
    pub(crate) fn work_goes_on(&mut self, window: &str, run: Option<&str>) -> Option<Moment> {
        if window == BAR_ID || self.is_trial(window) {
            return None;
        }
        let open = self.marking.open.get(window).map(|it| it.run.clone());
        if open.as_deref() == run {
            return None;
        }
        let now = self.moment(window)?;
        let Some(run) = run else { return Some(now) };
        if open.is_some() {
            self.mark_window_work(window);
        }
        // It may show already what the agent wrote into a file.
        let reader = self.marking.readers.remove(window).filter(|it| it.run == run);
        let work = reader.unwrap_or_else(|| OpenWork { run: run.into(), before: now });
        self.marking.open.insert(window.into(), work);
        None
    }

    /// The message changed something.
    pub(crate) fn work_went_on(&mut self, window: &str, message: &Message, before: Option<Moment>) {
        if let Some(before) = before {
            self.mark_until(window, before);
        }
        let is_private = self.app(window).is_some_and(|app| app.is_private());
        if is_private && self.marking.open.contains_key(window) {
            self.look_at_new_fields(window);
        }
        if is_typing(message) && message.actor.is_owner() {
            self.forget_quiet_marks(window);
        }
    }

    /// Of a private app only the fields count, and nobody knows what was in one that has just come. So its first text
    /// is the one before the work. But a line that was empty, beside others that were not, is on the same page as
    /// before: whoever wrote there added something, such as one more receiver of a letter.
    fn look_at_new_fields(&mut self, window: &str) {
        let Some(app) = self.app(window) else { return };
        let things = things_in(&app.view());
        let Some(work) = self.marking.open.get_mut(window) else { return };
        let known = &work.before.things;
        let is_beside = |it: &Thing, other: &Thing| {
            other.widget.starts_with("input:") && other.path.first() == it.path.first()
        };
        let is_added = |it: &Thing| {
            let is_line = it.is_field && it.widget.starts_with("input:");
            is_line && known.iter().any(|other| is_beside(it, other))
        };
        let is_known = |it: &Thing| known.iter().any(|other| other.widget == it.widget);
        let first: Vec<Thing> =
            things.into_iter().filter(|it| !is_known(it) && !is_added(it)).collect();
        work.before.things.extend(first);
    }

    /// The work in a window is over, or somebody else goes on there.
    pub(crate) fn mark_window_work(&mut self, window: &str) {
        if let Some(now) = self.moment(window) {
            self.mark_until(window, now);
        }
        self.marking.open.remove(window);
    }

    /// An agent is about to have changed a file. Apps that show it read it again, and nobody knows which ones.
    pub(super) fn look_at_readers(&mut self, run: &str) {
        let windows = self.windows.iter().filter(|it| it.trial.is_none() && it.view_of.is_none());
        let ids: Vec<String> = windows
            .filter(|it| it.wants_files_changed() && !it.app.is_private())
            .map(|it| it.id.clone())
            .filter(|id| !self.marking.open.contains_key(id))
            .filter(|id| self.marking.readers.get(id).is_none_or(|it| it.run != run))
            .collect();
        for id in ids {
            if let Some(before) = self.moment(&id) {
                self.marking.readers.insert(id, OpenWork { run: run.into(), before });
            }
        }
    }

    /// What is new in a window is the agent's work when it wrote the same into a file.
    pub(super) fn mark_readers(&mut self, run: &str) {
        let readers = self.marking.readers.iter().filter(|(_, it)| it.run == run);
        for window in readers.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            let Some(work) = self.marking.readers.remove(&window) else { continue };
            let Some(after) = self.moment(&window).filter(|it| it.things != work.before.things)
            else {
                continue;
            };
            let known = self.marking.last_id;
            self.marking.open.insert(window.clone(), work);
            self.mark_until(&window, after);
            let marks = self.marking.in_windows.remove(&window).unwrap_or_default();
            let is_written = |it: &WindowMark| self.file_mark_for(it).is_some();
            let marks: Vec<WindowMark> =
                marks.into_iter().filter(|it| it.about.id <= known || is_written(it)).collect();
            self.marking.in_windows.insert(window, marks);
        }
    }

    fn mark_until(&mut self, window: &str, after: Moment) {
        let Some(OpenWork { run, before }) = self.marking.open.remove(window) else { return };
        let is_private = self.app(window).is_some_and(|app| app.is_private());
        let model =
            if is_private { Model::private() } else { Model::new(&before.model, &after.model) };
        let Some(view) = &after.view else { return };
        let mut found = differences(&before.things, &after.things, view, &model);
        if is_private {
            let is_same = |it: &Difference| {
                let was = text_in(&before.things, &it.thing.widget);
                let is = text_in(&after.things, &it.thing.widget);
                // Another letter in the same field, or all of a new one, is no change of this one.
                it.thing.is_field || !was.is_empty() && are_alike(&was, &is)
            };
            found.retain(is_same);
        }
        found.truncate(MOST_IN_WINDOW);
        if found.is_empty() {
            return;
        }
        let moments = (before, after);
        let marking = &mut self.marking;
        let mut marks = Vec::new();
        for difference in found {
            let left = times_there(&difference.kind, &moments.1.things);
            let mut add = |difference: Difference, doubt: Option<String>| {
                let about = About { doubt, ..marking.about(&run) };
                marks.push(WindowMark { about, difference, left, change: None });
            };
            let address = is_private.then(|| new_address(&difference, &moments.0)).flatten();
            match doubt_in_window(&difference, &moments).or(address) {
                Some(Doubt { words, column: Some(at) }) => {
                    add(difference.clone(), None);
                    add(Difference { part: Some((at, at + 1)), ..difference }, Some(words));
                }
                doubt => add(difference, doubt.map(|it| it.words)),
            }
        }
        let states = (&moments.0.state, &moments.1.state);
        if !is_private && let Some(mut app) = self.app_like(window) {
            find_changes(&mut marks, app.as_mut(), states, &moments.1.things);
        }
        let all = self.marking.in_windows.entry(window.into()).or_default();
        // What an earlier request did is old news.
        all.retain(|it| it.about.run == run || !it.about.is_quiet());
        all.extend(marks);
        self.version += 1;
    }

    /// A second copy of the app in a window, to try something. `None` when its model is not what undo is about.
    fn app_like(&self, window: &str) -> Option<Box<dyn App>> {
        let window = self.windows.get(window).filter(|it| it.app.undoes_model())?;
        match &window.source {
            Some(source) => (self.from_source)(&window.app_id, source).ok(),
            None => self.registry.open(&window.app_id).ok(),
        }
    }

    /// The person goes on by themselves.
    fn forget_quiet_marks(&mut self, window: &str) {
        let marks = self.marking.in_windows.get_mut(window);
        marks.into_iter().for_each(|marks| marks.retain(|it| !it.about.is_quiet()));
    }

    /// A window has closed, or somebody went to another moment while an agent worked in it.
    pub(crate) fn forget_work_in(&mut self, window: &str, is_closed: bool) {
        let Marking { open, readers, in_windows, .. } = &mut self.marking;
        open.remove(window);
        readers.remove(window);
        if is_closed {
            in_windows.remove(window);
        }
    }
}

/// All that is in a field.
fn text_in(things: &[Thing], widget: &str) -> String {
    let lines = things.iter().filter(|thing| thing.widget == widget);
    lines.map(Thing::text).collect::<Vec<_>>().join("\n")
}

/// How often what is gone is in a view, for example because two rows were the same.
pub fn times_there(kind: &MarkKind, things: &[Thing]) -> usize {
    let MarkKind::Gone { old } = kind else { return 0 };
    let first = old.lines().next().unwrap_or_default();
    things.iter().filter(|thing| thing.text() == first).count()
}
