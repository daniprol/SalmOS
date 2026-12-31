//! Windows of somebody else's computer on this desktop. The person opens one with a link (`os.join`). When
//! it is the link of a workspace, that becomes a workspace here, see [`space`].
//!
//! The app runs over there. Here, [`JoinedApp`] shows the tree that arrives and sends back what the person
//! does. A [`Visit`] is the connection behind it. Who may do what is up to the host.

mod app;
mod space;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use os_core::{Message, OsError, RemoteDesktop, Role, Source, Transport, UiNode, tr};

pub(crate) use app::JoinedApp;
use app::Shown;

use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// What the ids of these windows begin with.
pub(crate) const JOINED: &str = "joined";

/// A connection to somebody else's desktop, and the windows here that show it.
pub(crate) struct Visit {
    /// The jobs name it, because the window can be gone when they are done.
    number: u64,
    /// Whoever has it can come in, so nobody can read it here.
    link: String,
    windows: Vec<Joined>,
    /// The id of the workspace here, once the host has said that it is one.
    space: Option<String>,
    /// The window over there that the person looks at.
    looks_at: Option<String>,
    state: State,
    host: String,
    role: Option<Role>,
}

struct Joined {
    /// The id of the window here.
    id: String,
    shown: Rc<RefCell<Shown>>,
}

enum State {
    Connecting,
    Here(Box<RemoteDesktop>),
    /// The host doesn't answer. It can come back.
    Gone,
    /// The host said something that this SalmOS doesn't know.
    OtherVersion,
    /// The host doesn't share it any more, or never did.
    Over,
}

impl Visit {
    /// Whose window it is. Before the host has said it, just the other computer.
    pub fn host(&self) -> &str {
        if self.host.is_empty() { tr("Somebody") } else { &self.host }
    }

    pub fn is_gone(&self) -> bool {
        matches!(self.state, State::Gone)
    }

    pub fn is_over(&self) -> bool {
        matches!(self.state, State::Over)
    }

    pub fn is_other_version(&self) -> bool {
        matches!(self.state, State::OtherVersion)
    }

    /// Why a window doesn't show everything that the host has in it. `None` when it does.
    pub fn why_partial(&self, id: &str) -> Option<String> {
        let State::Here(remote) = &self.state else { return None };
        let window = self.windows.iter().find(|window| window.id == id)?;
        let is_partial = remote.is_partial(Some(&window.shown.borrow().window));
        is_partial.then(|| remote.why_partial(self.host()))
    }

    /// `None` until the host has said it.
    pub fn can_use(&self) -> Option<bool> {
        self.role.map(|role| role != Role::Viewer)
    }

    pub fn is_space(&self) -> bool {
        self.space.is_some()
    }

    fn has_window(&self, id: &str) -> bool {
        self.windows.iter().any(|window| window.id == id)
    }

    fn ended(&mut self, error: &OsError) {
        self.state = match error {
            OsError::Denied(_) => State::Over,
            OsError::OtherVersion => State::OtherVersion,
            _ => State::Gone,
        };
        for window in &self.windows {
            window.shown.borrow_mut().problem = Some(error.to_string());
        }
    }

    /// Sends what the person did and takes in what changed over there. `front` is the window that the person
    /// looks at. Returns whether there is something new to see.
    fn follow(&mut self, front: Option<&str>) -> bool {
        let State::Here(remote) = &mut self.state else { return false };
        let mut outboxes =
            self.windows.iter().map(|it| std::mem::take(&mut it.shown.borrow_mut().outbox));
        let sent = outboxes
            .try_for_each(|done| done.into_iter().try_for_each(|message| remote.send(message)));
        let result = sent.and_then(|()| remote.poll());
        if let Some(welcome) = remote.welcome() {
            self.host = welcome.host.clone();
            self.role = Some(welcome.role);
        }
        let looks_at = self.windows.iter().find(|it| Some(it.id.as_str()) == front);
        let looks_at = looks_at.map(|it| it.shown.borrow().window.clone());
        if let Some(window) = looks_at.filter(|id| !id.is_empty())
            && self.looks_at.as_ref() != Some(&window)
        {
            // It fails when the connection has just broken, and the next look says so.
            let _ = remote.look_at(Some(window.clone()));
            self.looks_at = Some(window);
        }
        if let Err(error) = &result {
            self.ended(error);
        }
        !matches!(result, Ok(false))
    }
}

impl Runtime {
    pub(crate) fn visit(&self, window_id: &str) -> Option<&Visit> {
        self.visits.iter().find(|visit| visit.has_window(window_id))
    }

    pub(crate) fn is_visit(&self, window_id: &str) -> bool {
        self.visit(window_id).is_some()
    }

    /// Sends what somebody typed or looked at in a document to the host, when it is open over there.
    pub(crate) fn pass_to_host(&mut self, message: &Message) -> bool {
        let Some(visit) = self.visit(&message.window_id) else { return false };
        let joined = visit.windows.iter().find(|window| window.id == message.window_id);
        let Some(joined) = joined else { return false };
        let mut shown = joined.shown.borrow_mut();
        if !message.text("id").is_some_and(|id| shown.has_document(id)) {
            return false;
        }
        if shown.problem.is_none() {
            let window_id = shown.window.clone();
            shown.outbox.push(Message { window_id, ..message.clone() });
        }
        true
    }

    /// `os.join`: opens the window behind a link, or connects one of them again that has lost its host.
    pub(crate) fn join(&mut self, message: &Message) -> Result<(), OsError> {
        let Some(link) = message.text("link").or_else(|| message.text("arg")).map(str::trim) else {
            let again = self.visit(&message.window_id);
            let number = again.map(|visit| visit.number);
            let missing = || OsError::Invalid("the message needs `link`".into());
            return self.connect(number.ok_or_else(missing)?);
        };
        if let Some(open) = self.visits.iter().find(|visit| visit.link == link) {
            if let Some(space) = open.space.clone() {
                self.go_to(Some(space));
                return Ok(());
            }
            let id = open.windows.first().map(|window| window.id.clone()).unwrap_or_default();
            return self.windows.focus(&id);
        }
        let title = message.text("title").filter(|title| !title.is_empty());
        let shown = Rc::new(RefCell::new(Shown::default()));
        let app = JoinedApp::new(title.unwrap_or(tr("Shared window")), shown.clone());
        let id = self.open_window(JOINED, Box::new(app), None);
        let number = self.next_id();
        self.visits.push(Visit {
            number,
            link: link.into(),
            windows: vec![Joined { id, shown }],
            space: None,
            looks_at: None,
            state: State::Connecting,
            host: String::new(),
            role: None,
        });
        self.connect(number)
    }

    fn connect(&mut self, number: u64) -> Result<(), OsError> {
        let join = self.join.clone();
        let join = join.ok_or_else(|| OsError::Invalid(tr("There is no network here").into()))?;
        let name = self.person_name();
        let Some(visit) = self.visits.iter_mut().find(|visit| visit.number == number) else {
            return Ok(());
        };
        visit.state = State::Connecting;
        let link = visit.link.clone();
        let heard = self.jobs.waker();
        self.jobs.spawn(
            move || join(&link, &name, heard),
            move |result| JobResult::Joined {
                number,
                result: result.unwrap_or_else(|panic| Err(OsError::Network(panic))),
            },
        );
        Ok(())
    }

    /// The connection is there, or it failed.
    pub(crate) fn joined(&mut self, number: u64, result: Result<Box<dyn Transport>, OsError>) {
        // Without its window, the connection ends right here.
        let Some(visit) = self.visits.iter_mut().find(|visit| visit.number == number) else {
            return;
        };
        match result.and_then(RemoteDesktop::new) {
            Ok(remote) => {
                visit.state = State::Here(Box::new(remote));
                visit.looks_at = None;
                for window in &visit.windows {
                    window.shown.borrow_mut().problem = None;
                }
            }
            Err(error) => visit.ended(&error),
        }
        self.version += 1;
        self.follow_visits();
    }

    /// Exchanges news with the other computers.
    pub(crate) fn follow_visits(&mut self) {
        let front = self.windows.front().map(|window| window.id.clone());
        for index in 0..self.visits.len() {
            self.open_card(index);
            if self.visits[index].follow(front.as_deref()) {
                self.version += 1;
                self.show_visit(index);
            }
        }
    }

    fn show_visit(&mut self, index: usize) {
        let visit = &self.visits[index];
        let State::Here(remote) = &visit.state else { return };
        if remote.welcome().is_some_and(|welcome| welcome.is_space) {
            return self.show_space(index);
        }
        let Some(tree) = remote.desktop().windows.first().cloned() else { return };
        let Joined { id, shown } = &visit.windows[0];
        let (id, shown) = (id.clone(), shown.clone());
        let is_first = shown.borrow().tree.is_none();
        shown.borrow_mut().show(tree);
        self.show_joined(&id, &shown, index);
        if is_first {
            self.windows.grow(&id);
        }
    }

    /// The window has something new.
    fn show_joined(&mut self, id: &str, shown: &Rc<RefCell<Shown>>, index: usize) {
        let title = shown.borrow().title();
        let Some(window) = self.windows.get_mut(id) else { return };
        let (Some(title), patches) = (title, window.app.snapshot()) else { return };
        if window.app.title() != title {
            let mut app = JoinedApp::new(&title, shown.clone());
            // They were fine a moment ago, and without them the window is still right.
            let _ = app.restore_patches(&patches);
            window.app = Box::new(app);
        }
        // An agent that looks at it reads somebody else's words.
        let host = self.visits[index].host.clone();
        self.mark_window(id, &[Source::Guest { name: host }]);
    }

    /// The window is closed, so the person leaves. In a workspace, only this window is gone.
    pub(crate) fn end_visit(&mut self, window_id: &str) {
        let index = self.visits.iter().position(|visit| visit.has_window(window_id));
        let Some(index) = index else { return };
        if self.visits[index].is_space() {
            self.visits[index].windows.retain(|window| window.id != window_id);
        } else {
            self.leave(index);
        }
    }

    fn leave(&mut self, index: usize) {
        if let State::Here(remote) = self.visits.remove(index).state {
            // The goodbye can take a moment.
            self.jobs.spawn(move || drop(remote), |_| JobResult::Deleted);
        }
    }
}

/// What may be shown of a window from somewhere else: nothing that would speak to the OS here.
fn harmless(mut window: UiNode) -> UiNode {
    window.keep_ids(&|id| !id.starts_with("os."));
    // The files would be here, and its app is there.
    if let UiNode::Window { takes, .. } = &mut window {
        takes.clear();
    }
    window
}
