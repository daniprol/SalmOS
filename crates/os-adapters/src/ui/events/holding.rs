//! Files from the computer around SalmOS: where the person holds them, and where a paste puts them. What happens
//! with them there is decided in [`os_core::taking`].

use os_core::{Desktop, Held, Target, UiNode, tr, what_happens};

use super::{Controller, find};
use crate::ui::card::covering;
use crate::ui::layout::{Placed, ScreenLayout};
use crate::ui::view_state::{HeldFiles, ViewState};
use crate::ui::with_other::can_ask;

impl Controller {
    /// The person holds files over the screen, here if anybody knows where.
    pub fn hold_files(
        &mut self,
        files: Vec<Held>,
        at: Option<(i32, i32)>,
        desktop: &Desktop,
        layout: &ScreenLayout,
    ) {
        if covering(desktop).is_some() {
            self.view.held = None;
            return;
        }
        let (target, words) = if !desktop.device.is_empty() {
            // The files are here, and what would open them is there.
            let words = tr("Files from here can't go to the other computer").to_string();
            (None, [words, String::new()])
        } else {
            let target = match at {
                Some((x, y)) => target_at(desktop, &self.view, layout, x, y),
                None => self.target_of_keyboard(desktop),
            };
            let words = what_happens(&target, desktop, &files).words(&files);
            (Some(target), words)
        };
        self.view.held = Some(HeldFiles { at, target, words });
    }

    /// They let go of the files, or took them away again. Returns where they go.
    pub fn let_go_of_files(&mut self) -> Option<Target> {
        self.view.held.take()?.target
    }

    /// Where files go that the person pastes. `None` where a paste is only for text: a program gets whatever is
    /// typed, and a key is no picture.
    pub fn paste_target(&self, desktop: &Desktop) -> Option<Target> {
        let focused = self.view.focus.as_ref().and_then(|key| find::node(desktop, key));
        let is_only_text =
            matches!(focused, Some(UiNode::Terminal { .. } | UiNode::Input { secret: true, .. }));
        let is_covered = !desktop.device.is_empty() || covering(desktop).is_some();
        (!is_only_text && !is_covered).then(|| self.target_of_keyboard(desktop))
    }

    fn target_of_keyboard(&self, desktop: &Desktop) -> Target {
        match &desktop.focused {
            _ if self.view.is_asking() && can_ask(desktop, &self.view) => Target::Agent,
            Some(front) => Target::Window(front.clone()),
            None => Target::Desktop,
        }
    }

    /// The copies for the agent are there: they go along with the next request.
    pub fn give_files(&mut self, paths: Vec<String>, desktop: &Desktop) {
        if !self.view.is_asking() {
            self.open_box(desktop);
        }
        let files = &mut self.view.agent_box.files;
        for path in paths {
            if !files.contains(&path) {
                files.push(path);
            }
        }
    }
}

pub(super) fn target_at(
    desktop: &Desktop,
    view: &ViewState,
    layout: &ScreenLayout,
    x: i32,
    y: i32,
) -> Target {
    let is_at = |boxes: &[Placed]| boxes.first().is_some_and(|it| it.rect.contains(x, y));
    if can_ask(desktop, view) && is_at(&layout.agent_box) {
        return Target::Agent;
    }
    // Nothing else can be used while a dialog is open.
    let is_dialog = |boxes: &[Placed]| {
        let node = boxes.first().map(|it| &*it.node);
        matches!(node, Some(UiNode::Window { modal: true, .. }))
    };
    let front = layout.windows.last().filter(|front| is_dialog(front));
    let window = front.or_else(|| layout.windows.iter().rev().find(|boxes| is_at(boxes)));
    match window.and_then(|boxes| boxes.first()) {
        Some(frame) => Target::Window(frame.window.into()),
        None => Target::Desktop,
    }
}
