//! A workspace from another computer: a workspace here with a window for each window over there. Everybody
//! arranges them on their own screen. What is in it is up to the host.

use std::cell::RefCell;
use std::rc::Rc;

use os_core::{People, Space, UiNode};

use super::{JOINED, Joined, JoinedApp, Shown, State};
use crate::runtime::Runtime;

/// What the ids of these workspaces begin with. Those of the person have `space:`.
const VISIT: &str = "visit:";

impl Runtime {
    /// Opens a window for each new one over there, and closes those that are gone.
    pub(super) fn show_space(&mut self, index: usize) {
        let State::Here(remote) = &self.visits[index].state else { return };
        let trees: Vec<UiNode> = remote.desktop().windows.clone();
        let title = remote.welcome().map(|welcome| welcome.title.clone()).unwrap_or_default();
        let space = match self.visits[index].space.clone() {
            Some(space) => space,
            None => self.enter_space(index, &title),
        };
        let gone = self.visits[index].windows.extract_if(.., |window| {
            !trees.iter().any(|tree| tree.id() == Some(&window.shown.borrow().window))
        });
        for window in gone.collect::<Vec<_>>() {
            // Its window here can only be gone already.
            let _ = self.remove_window(&window.id);
        }
        for tree in trees {
            let known = self.visits[index].windows.iter();
            let known = known.map(|window| (window.id.clone(), window.shown.clone()));
            let known =
                known.into_iter().find(|(_, shown)| tree.id() == Some(&shown.borrow().window));
            let (id, shown) = known.unwrap_or_else(|| self.join_window(index, &space, &tree));
            shown.borrow_mut().show(tree);
            self.show_joined(&id, &shown, index);
        }
    }

    /// The window that said `Connecting` becomes a workspace.
    fn enter_space(&mut self, index: usize, title: &str) -> String {
        let visit = &mut self.visits[index];
        let id = format!("{VISIT}{}", visit.number);
        visit.space = Some(id.clone());
        self.spaces.push(Space {
            id: id.clone(),
            name: title.into(),
            host: Some(visit.host().into()),
            ..Space::default()
        });
        self.go_to(Some(id.clone()));
        id
    }

    fn join_window(
        &mut self,
        index: usize,
        space: &str,
        tree: &UiNode,
    ) -> (String, Rc<RefCell<Shown>>) {
        let shown = Rc::new(RefCell::new(Shown::default()));
        shown.borrow_mut().show(tree.clone());
        let title = shown.borrow().title().unwrap_or_default();
        let id = self.open_window(JOINED, Box::new(JoinedApp::new(&title, shown.clone())), None);
        if let Some(space) = self.spaces.iter_mut().find(|it| it.id == space) {
            space.windows.push(id.clone());
        }
        self.place_in_spaces();
        self.visits[index].windows.push(Joined { id: id.clone(), shown: shown.clone() });
        (id, shown)
    }

    /// Who else is in such a workspace: the host, and everybody whom they let in.
    pub(crate) fn people_at(&self, space: &str) -> People {
        let visit = self.visits.iter().find(|visit| visit.space.as_deref() == Some(space));
        let Some(visit) = visit else { return People::new() };
        let State::Here(remote) = &visit.state else { return People::new() };
        let here = |id: &Option<String>| {
            let window =
                visit.windows.iter().find(|it| Some(&it.shown.borrow().window) == id.as_ref());
            window.map(|window| window.id.clone())
        };
        let others = remote.people().iter().map(|(name, window)| (name.clone(), here(window)));
        others.chain([(visit.host.clone(), None)]).collect()
    }

    /// The person leaves the workspace.
    pub(crate) fn end_visit_of_space(&mut self, space: &str) {
        let index = self.visits.iter().position(|visit| visit.space.as_deref() == Some(space));
        if let Some(index) = index {
            self.leave(index);
        }
    }
}
