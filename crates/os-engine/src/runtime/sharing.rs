//! The invitations to this desktop. The engine knows who may see which part. The network, with its links
//! and tokens, is up to the program around it, which asks for [`Runtime::invites`] again and again.

use os_core::{Desktop, Invite, Message, OsError, People, Role, Scope, tr, tr_with};
use serde_json::json;

use super::{Origin, Runtime};
use crate::apps::SHARE_ID;
use crate::desktop::DESKTOP_ID;

impl Runtime {
    pub fn invites(&self) -> &[Invite] {
        &self.invites
    }

    /// The desktop as somebody sees it who gets only this part.
    pub fn desktop_for(&mut self, scope: &Scope) -> Desktop {
        let mut desktop = self.desktop();
        if *scope != Scope::Desktop {
            desktop.windows = self.all_windows();
        }
        scope.part_of(desktop, &self.spaces)
    }

    /// How others see the person, such as `Dani`.
    pub fn person_name(&self) -> String {
        let names = [self.settings.online.name.trim(), self.person.trim()];
        let name = names.into_iter().find(|name| !name.is_empty());
        name.map_or_else(|| tr("Somebody").into(), String::from)
    }

    /// The name of a part of the desktop. Empty for all of it.
    pub fn title_of_part(&self, scope: &Scope) -> String {
        match scope {
            Scope::Desktop => String::new(),
            Scope::Space { id } => self.space(id).map(|it| it.name.clone()).unwrap_or_default(),
            Scope::Window { id } => self.title_of(id),
        }
    }

    /// Who is here from other computers, and which window they look at.
    pub fn set_guests(&mut self, guests: &People) {
        if self.guests != *guests {
            self.guests = guests.clone();
            self.version += 1;
        }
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
            if self.wanted_link.as_deref() == Some(id) {
                self.to_copy = Some(link.clone());
                self.wanted_link = None;
            }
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
        let scope = self.scope_of(id);
        if matches!(scope, Scope::Window { .. }) {
            self.windows.find_mut(id)?;
            if let Some(why) = self.windows.get(id).and_then(|it| self.why_not_shared(it)) {
                return Err(OsError::Denied(why.into()));
            }
        }
        self.share(scope, role);
        Ok(())
    }

    /// `os.unshare`. Without an id, nobody has the window any more.
    pub(crate) fn unshare(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.text("id").or_else(|| message.text("arg"));
        let scope = self.scope_of(&message.window_id);
        let count = self.invites.len();
        self.invites.retain(|it| id.map_or(it.scope != scope, |id| it.id != id));
        if self.invites.len() == count {
            return Err(OsError::Invalid("there is no such invitation".into()));
        }
        Ok(())
    }

    /// `os.offer`.
    pub(crate) fn offer(&mut self, message: &Message) -> Result<(), OsError> {
        let window = json!({ "window": message.window_id });
        let first = json!({ "msg_type": "about", "payload": window });
        let payload = json!({ "app": SHARE_ID, "message": first });
        self.enqueue(
            Message::new(message.actor.clone(), DESKTOP_ID, "os.open", payload),
            Origin::Action(None),
        );
        Ok(())
    }

    /// `os.copy_link`. The network may need a moment to make the link.
    pub(crate) fn copy_link(&mut self, message: &Message) -> Result<(), OsError> {
        let role = message.payload.get("role").cloned();
        let role: Option<Role> = role.and_then(|role| serde_json::from_value(role).ok());
        let scope = self.scope_of(&message.window_id);
        let is_it = |it: &&Invite| it.scope == scope && role.is_none_or(|role| it.role == role);
        let invite = self.invites.iter().rev().find(is_it);
        let invite = invite.ok_or_else(|| OsError::Invalid("this is not shared".into()))?;
        match &invite.link {
            Some(link) => self.to_copy = Some(link.clone()),
            None => self.wanted_link = Some(invite.id.clone()),
        }
        Ok(())
    }

    /// The window or workspace is gone. Another one can get its id, and nobody was invited to that.
    pub(crate) fn end_invites_of(&mut self, id: &str) {
        let is_it = |scope: &Scope| match scope {
            Scope::Desktop => false,
            Scope::Space { id: other } | Scope::Window { id: other } => other == id,
        };
        self.invites.retain(|it| !is_it(&it.scope));
    }

    /// What a message about sharing means: a window, a workspace or the whole desktop.
    fn scope_of(&self, id: &str) -> Scope {
        match id {
            DESKTOP_ID => Scope::Desktop,
            space if self.space(space).is_some() => Scope::Space { id: space.into() },
            window => Scope::window(window),
        }
    }
}
