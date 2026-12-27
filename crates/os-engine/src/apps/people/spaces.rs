//! The page with what the person shares now: windows, workspaces or the whole desktop.
//!
//! The links are not here, because agents and guests can see this window too.

use os_core::{Invite, Role, Scope, SystemInfo, UiNode, tr};

use crate::apps::widgets::{button, column, dim, row, text};

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    if system.invites.is_empty() {
        return vec![dim(tr("Nothing is shared now."))];
    }
    system.invites.iter().map(|invite| shared(invite, system)).collect()
}

fn shared(invite: &Invite, system: &SystemInfo) -> UiNode {
    let what = match &invite.scope {
        Scope::Desktop => tr("Whole desktop").to_string(),
        Scope::Space { id } | Scope::Window { id } => {
            let window = system.windows.iter().find(|window| window.id == *id);
            window.map_or(id, |window| &window.title).clone()
        }
    };
    let how = match invite.role {
        Role::Viewer => tr("Others can look at it."),
        Role::Editor | Role::Owner => tr("Others can use it."),
    };
    let stop = button(&format!("os.unshare:{}", invite.id), tr("Stop sharing"), true);
    column(vec![row(vec![text(what, Default::default()), stop]), dim(how)])
}
