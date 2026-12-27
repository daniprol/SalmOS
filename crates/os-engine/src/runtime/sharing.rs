//! The invitations to this desktop. The engine knows who may see which part. The network, with its links
//! and tokens, is up to the program around it, which asks for [`Runtime::invites`] again and again.

use os_core::{Desktop, Invite, Message, OsError, Role, Scope, tr_with};

use super::Runtime;
use crate::desktop::DESKTOP_ID;

impl Runtime {
    pub fn invites(&self) -> &[Invite] {
        &self.invites
    }

    /// The desktop as somebody sees it who gets only this part.
    pub fn desktop_for(&mut self, scope: &Scope) -> Desktop {
        scope.part_of(self.desktop(), &[])
    }

    /// Invites others to a part of the desktop, and returns the id of the invitation. The same invitation
    /// again is no second one.
    pub fn share(&mut self, scope: Scope, role: Role) -> String {
        let is_same = |it: &&Invite| it.scope == scope && it.role == role;
        if let Some(invite) = self.invites.iter().find(is_same) {
            return invite.id.clone();
        }
        let id = self.next_id().to_string();
        self.invites.push(Invite { id: id.clone(), scope, role, link: None });
        self.version += 1;
        id
    }

    /// The network is ready for an invitation.
    pub fn set_link(&mut self, id: &str, link: String) {
        if let Some(invite) = self.invites.iter_mut().find(|it| it.id == id) {
            invite.link = Some(link);
            self.version += 1;
        }
    }

    /// The network doesn't work, so nobody can come.
    pub fn sharing_failed(&mut self, error: &OsError) {
        self.invites.clear();
        self.version += 1;
        self.show_error("", tr_with("Nothing is shared now. {error}", &[("error", error)]));
    }

    /// `os.share`.
    pub(crate) fn invite(&mut self, message: &Message) -> Result<(), OsError> {
        let role = message.payload.get("role").or_else(|| message.payload.get("arg"));
        let role = role.and_then(|role| serde_json::from_value(role.clone()).ok());
        let role = role.filter(|role| *role != Role::Owner).ok_or_else(|| {
            OsError::Invalid("the message needs `role`, which is viewer or editor".into())
        })?;
        let id = &message.window_id;
        let scope = if id == DESKTOP_ID {
            Scope::Desktop
        } else {
            self.windows.find_mut(id)?;
            Scope::window(id)
        };
        self.share(scope, role);
        Ok(())
    }

    /// `os.unshare`.
    pub(crate) fn end_invite(&mut self, id: &str) -> Result<(), OsError> {
        let count = self.invites.len();
        self.invites.retain(|it| it.id != id);
        if self.invites.len() == count {
            return Err(OsError::Invalid(format!("there is no invitation `{id}`")));
        }
        Ok(())
    }

    /// The window is gone. Another one can get its id, and nobody was invited to that.
    pub(crate) fn end_invites_of(&mut self, window_id: &str) {
        self.invites.retain(|it| it.scope != Scope::window(window_id));
    }
}
