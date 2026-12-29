//! The strips below the titles: what the person must know about a window, such as who else uses it.

use std::collections::BTreeMap;

use os_core::language::fill;
use os_core::{IconName, Role, Scope, TextStyle, UiNode, WindowSign, tr};

use crate::runtime::Runtime;

impl Runtime {
    pub(super) fn signs(&self) -> BTreeMap<String, WindowSign> {
        let ids = self.windows.iter().map(|window| window.id.clone());
        ids.filter_map(|id| Some((id.clone(), self.sign_of(&id)?))).collect()
    }

    fn sign_of(&self, id: &str) -> Option<WindowSign> {
        self.visit_sign(id).or_else(|| self.shared_sign(id)).or_else(|| self.view_sign(id))
    }

    /// Who has the window, or who could.
    fn shared_sign(&self, id: &str) -> Option<WindowSign> {
        let scope = Scope::window(id);
        let roles = self.invites.iter().filter(|it| it.scope == scope).map(|it| it.role);
        let can_use = roles.max()? != Role::Viewer;
        let here = self.guests.iter().filter(|(_, window)| window.as_deref() == Some(id));
        let names: Vec<&str> = here.map(|(name, _)| name.as_str()).collect();
        let text = match (names.len(), can_use) {
            (0, true) => tr("Whoever has the link can use it"),
            (0, false) => tr("Whoever has the link can watch it"),
            (1, true) => tr("{names} can use this window"),
            (1, false) => tr("{names} watches this window"),
            (_, true) => tr("They can use this window: {names}"),
            (_, false) => tr("They watch this window: {names}"),
        };
        Some(WindowSign {
            icon: IconName::Share,
            text: fill(text, &[("names", &names.join(", "))]),
            links: vec![link("os.unshare", tr("Stop sharing"))],
        })
    }

    /// Where the window is from, when it is from another computer.
    fn visit_sign(&self, id: &str) -> Option<WindowSign> {
        let visit = self.visit(id)?;
        let space = self.space_of(id).map(|space| format!("os.remove_space:{}", space.id));
        let is_away = visit.is_gone() || visit.is_over() || visit.is_other_version();
        let why_partial = visit.why_partial(id);
        // In a workspace, the taskbar says whose it is.
        if space.is_some() && !is_away && why_partial.is_none() {
            return None;
        }
        let leave = || link(space.as_deref().unwrap_or("os.close"), tr("Leave"));
        let again = || link("os.join", tr("Try again"));
        let host = visit.host();
        let say = |text| fill(text, &[("name", &host)]);
        let (text, links) = if visit.is_over() {
            (say(tr("{name} doesn't share this any more")), vec![leave()])
        } else if visit.is_gone() {
            (say(tr("{name}'s computer doesn't answer")), vec![again(), leave()])
        } else if visit.is_other_version() {
            let text = tr("{name} has another version of SalmOS. Update both to see everything");
            (say(text), vec![again(), leave()])
        } else if let Some(why) = why_partial {
            (why, vec![leave()])
        } else if visit.can_use()? {
            (say(tr("From {name}'s computer. You can use it")), vec![leave()])
        } else {
            (say(tr("From {name}'s computer. You can watch it")), vec![leave()])
        };
        Some(WindowSign { icon: IconName::Share, text, links })
    }
}

fn link(id: &str, label: &str) -> UiNode {
    UiNode::Link { id: id.into(), label: label.into(), style: TextStyle::Normal }
}
