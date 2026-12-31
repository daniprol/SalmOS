//! Answers that arrive. The box opens for them, unless the person talks with the agent about
//! something else: then the button of the window has a sign until they go there.

use os_core::{Desktop, Outcome, Run, UiNode};
use os_look::widgets::TURNS;

use super::{Controller, find};
use crate::ui::agent_box::{build_of, conversation, conversation_id, making};
use crate::ui::view_state::Unread;

/// An answer without words goes away by itself.
pub(super) const DONE_MS: u64 = 6000;
/// How long the turning sign stays in one place while the agent works.
const BEAT_MS: u64 = 160;

/// What the controller remembers about the conversations.
#[derive(Default)]
pub struct Conversation {
    /// The requests that were over at the last look. `None` before the first one.
    finished: Option<Vec<String>>,
    /// When the answer goes away.
    pub(super) until_ms: Option<u64>,
    /// How many requests Up went back.
    pub(super) recalled: usize,
    /// The windows that were there at the last look.
    windows: Vec<String>,
    /// The sign turns.
    is_working: bool,
}

impl Conversation {
    pub fn is_moving(&self) -> bool {
        self.until_ms.is_some() || self.is_working
    }
}

impl Controller {
    /// Opens the box when an answer comes, and closes it again when the answer was only "Done".
    pub(super) fn follow_conversation(&mut self, desktop: &Desktop, now_ms: u64) {
        let agent = &desktop.agent;
        let ids = || desktop.windows.iter().filter_map(UiNode::id);
        let is_new = |id| !self.talk.windows.iter().any(|known| known == id);
        // The person opened an app, so they are done here. The agent opens windows while it works.
        if self.view.agent_box.open && !self.talk.is_working && ids().any(is_new) {
            self.click_beside_box(desktop);
        }
        self.talk.windows = ids().map(String::from).collect();
        self.talk.is_working = agent.working().is_some();
        self.view.beat = agent.working().map_or(0, |_| (now_ms / BEAT_MS % u64::from(TURNS)) as u8);

        let is_over = |run: &&Run| !run.outcome.is_open() && run.parent.is_none();
        let finished: Vec<&Run> = agent.runs.iter().filter(is_over).collect();
        let ids = finished.iter().map(|run| run.id.clone()).collect();
        let known = self.talk.finished.replace(ids);
        // Several can end between two looks. What was there before the first look is no news.
        for run in finished.into_iter().filter(|_| known.is_some()) {
            // The terminal shows the answers to its own questions. Only what can be undone is here too.
            let is_news = (!run.shown_in_window || run.can_undo) && !run.is_round();
            if !is_news || known.iter().flatten().any(|known| *known == run.id) {
                continue;
            }
            if self.is_busy_with_another(run, desktop) {
                let (run, window) = (run.id.clone(), run.conversation.clone());
                self.view.unread.push(Unread { run, window });
            } else {
                self.show_answer(run, desktop, now_ms);
            }
        }
        self.follow_unread(desktop, now_ms);
        if self.talk.until_ms.is_some_and(|until| now_ms >= until) {
            self.talk.until_ms = None;
            self.view.agent_box.answer = None;
            if !self.view.is_asking() && self.view.agent_box.draft.is_empty() {
                self.close_box();
            }
        }
    }

    /// Whether the person would lose what they are at if this answer was in the box now.
    fn is_busy_with_another(&self, run: &Run, desktop: &Desktop) -> bool {
        let it = &self.view.agent_box;
        let waits = || conversation(desktop, &self.view).any(|run| run.outcome.is_open());
        // No window has a sign for an app that is ready. The answer stays in its conversation.
        let has_answer = it.answer.is_some() && build_of(run).is_none();
        let is_making = making(desktop, &self.view).is_some();
        is_making
            || it.open
                && run.conversation != conversation_id(desktop, &self.view)
                && (it.is_grown || has_answer || !it.draft.trim().is_empty() || waits())
    }

    fn show_answer(&mut self, run: &Run, desktop: &Desktop, now_ms: u64) {
        let is_shown = run.conversation == conversation_id(desktop, &self.view);
        let it = &mut self.view.agent_box;
        (it.open, it.answer) = (true, Some(run.id.clone()));
        if it.is_grown && is_shown {
            return;
        }
        // The answer to a request about something else.
        it.is_grown = false;
        self.talk.until_ms = (!is_worth_reading(run)).then_some(now_ms + DONE_MS);
    }

    /// The person sees an answer when they go to its window. One that is about no window comes when
    /// the box is free.
    fn follow_unread(&mut self, desktop: &Desktop, now_ms: u64) {
        let about = conversation_id(desktop, &self.view);
        let is_window = |id: &str| find::window(desktop, id).is_some() || id == about;
        let is_free = !self.view.agent_box.open;
        self.view.unread.retain(|it| desktop.agent.run(&it.run).is_some());
        if making(desktop, &self.view).is_some() {
            return;
        }
        let mut unread = self.view.unread.iter();
        let next = unread.position(|it| it.window == about || is_free && !is_window(&it.window));
        if let Some(index) = next
            && let Some(run) = desktop.agent.run(&self.view.unread.remove(index).run)
        {
            self.show_answer(run, desktop, now_ms);
        }
    }
}

/// Words and problems stay until the person closes them, and so does what waits on a copy.
pub(super) fn is_worth_reading(run: &Run) -> bool {
    let is_waiting = run.branch.is_some() || run.needs.is_some();
    !run.reply.is_empty() || is_waiting || matches!(run.outcome, Outcome::Failed(_))
}
