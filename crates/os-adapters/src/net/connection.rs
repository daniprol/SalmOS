//! The host's side of one client: checks who it is, forwards its messages and keeps its copy of
//! the desktop up to date. Nothing that a client says is trusted.

use std::sync::Arc;
use std::time::Duration;

use os_core::{Desktop, Message, NetPacket, Role};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::server::{Access, Hub, Update};
use super::wire::{self, Caller, Ended, Receiver, Sender};

/// A new client must say HELLO within this time.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// A client that doesn't accept a packet within this time is disconnected.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a client gets to answer a goodbye.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// Enough for the text of a long note.
const MAX_PACKET_BYTES: usize = 1024 * 1024;
const MAX_NAME_CHARS: usize = 32;

/// Messages that only the person may send, here or at another computer of theirs: they answer the questions
/// of the OS.
const HUMAN_ONLY: [&str; 3] = ["os.permit", "os.deny", "os.accept_ghost"];

/// The goodbyes to somebody who may not be here, now or any more.
pub(super) const NOT_INVITED: [&str; 3] = [WRONG_TOKEN, INVITATION_OVER, SHARING_STOPPED];
const WRONG_TOKEN: &str = "wrong token";
const INVITATION_OVER: &str = "the invitation is over";
pub(super) const SHARING_STOPPED: &str = "sharing stopped";

/// Why a connection ends. The client gets this text.
type Goodbye = &'static str;

struct Connection<'a> {
    hub: &'a Hub,
    sender: &'a mut Sender,
    receiver: &'a mut Receiver,
    name: String,
    access: Access,
    /// The version of the desktop that the client has. `None` until it subscribes.
    version: Option<u64>,
    updates: broadcast::Receiver<Update>,
}

/// Serves one client until it leaves or does something wrong.
pub(super) async fn serve(caller: Caller, hub: &Hub) {
    let entering = timeout(HELLO_TIMEOUT, caller.let_in(MAX_PACKET_BYTES));
    let Ok(Ok((mut sender, mut receiver))) = entering.await else { return };

    let hello = timeout(HELLO_TIMEOUT, receive_hello(&mut receiver, hub)).await;
    let goodbye = match hello.unwrap_or(Err("HELLO took too long")) {
        Ok((wanted_name, access)) => {
            let name = join(hub, &wanted_name);
            let updates = hub.updates.subscribe();
            let mut connection = Connection {
                hub,
                sender: &mut sender,
                receiver: &mut receiver,
                name: name.clone(),
                access,
                version: None,
                updates,
            };
            let goodbye = connection.run().await;
            leave(hub, &name);
            goodbye
        }
        Err(goodbye) => goodbye,
    };
    // The client may be gone already, so it doesn't matter whether this works.
    let _ = timeout(CLOSE_TIMEOUT, wire::dismiss(sender, receiver, goodbye)).await;
}

/// The first packet must be HELLO with a valid token.
async fn receive_hello(receiver: &mut Receiver, hub: &Hub) -> Result<(String, Access), Goodbye> {
    let Ok(text) = receiver.next().await else {
        return Err("the first packet must be HELLO");
    };
    let Ok(NetPacket::Hello { name, token }) = serde_json::from_str(&text) else {
        return Err("the first packet must be HELLO");
    };
    let access = hub.access(&token).ok_or(WRONG_TOKEN)?;
    Ok((clean_name(access.name.as_ref().unwrap_or(&name)), access))
}

impl Connection<'_> {
    async fn run(&mut self) -> Goodbye {
        // Whoever is gone already may still have sent something.
        let _ = self.greet().await;
        loop {
            let result = tokio::select! {
                packet = self.receiver.next() => match packet {
                    Ok(text) => self.receive(&text).await,
                    Err(Ended::Closed(_)) => Err("goodbye"),
                    Err(Ended::Failed(_)) => {
                        Err("the connection failed, or a packet was too large or not text")
                    }
                },
                update = self.updates.recv(), if self.version.is_some() => {
                    self.forward(update).await
                }
            };
            if let Err(goodbye) = result {
                return goodbye;
            }
        }
    }

    async fn greet(&mut self) -> Result<(), Goodbye> {
        let welcome = self.hub.welcome(&self.access);
        self.send(to_text(&NetPacket::Welcome(welcome))?).await
    }

    /// The person can end an invitation while its guests are here.
    fn check_access(&self) -> Result<(), Goodbye> {
        let now = self.hub.access(&self.access.token);
        now.is_some_and(|now| self.access.is_still(&now)).then_some(()).ok_or(INVITATION_OVER)
    }

    /// What this client may see now.
    fn desktop(&self) -> Arc<Desktop> {
        self.hub.published(&self.access.part()).desktop
    }

    async fn receive(&mut self, text: &str) -> Result<(), Goodbye> {
        self.check_access()?;
        match serde_json::from_str(text) {
            Ok(NetPacket::Subscribe) => self.send_everything().await,
            Ok(NetPacket::Dispatch { message }) => {
                if let Some(message) = checked(message, &self.access, &self.name, &self.desktop()) {
                    self.hub.messages.send(message).await.map_err(|_| SHARING_STOPPED)?;
                    self.hub.wake.call();
                }
                Ok(())
            }
            Ok(NetPacket::Presence { window_id, .. }) => {
                let window_id = window_id.filter(|id| has_window(&self.desktop(), id));
                self.hub.people().insert(self.name.clone(), window_id.clone());
                announce(self.hub, &self.name, window_id);
                Ok(())
            }
            Ok(_) => Err("only the host can send that packet"),
            Err(_) => Err("that is not a SalmOS packet"),
        }
    }

    async fn forward(&mut self, update: Result<Update, RecvError>) -> Result<(), Goodbye> {
        match update {
            Ok(Update::Access) => self.check_access(),
            Ok(Update::Patch { part, version, text })
                if part == self.access.part() && self.version < Some(version) =>
            {
                self.version = Some(version);
                self.send(text).await
            }
            Ok(Update::Presence { name, window_id }) if name != self.name => {
                // A window that this client doesn't have is none of its business.
                let window_id = window_id.filter(|id| has_window(&self.desktop(), id));
                self.send(to_text(&NetPacket::Presence { name, window_id })?).await
            }
            Ok(_) => Ok(()),
            Err(RecvError::Lagged(_)) => self.send_everything().await,
            Err(RecvError::Closed) => Err(SHARING_STOPPED),
        }
    }

    /// Sends the whole desktop and where everybody is. Later updates continue from there.
    async fn send_everything(&mut self) -> Result<(), Goodbye> {
        self.updates = self.hub.updates.subscribe();
        let published = self.hub.published(&self.access.part());
        let others = self.hub.people().clone();
        self.version = Some(published.version);
        let desktop = published.desktop.as_ref().clone();
        self.send(to_text(&NetPacket::Snapshot {
            version: published.version,
            desktop: desktop.into(),
        })?)
        .await?;
        for (name, window_id) in others {
            let window_id = window_id.filter(|id| has_window(&published.desktop, id));
            if name != self.name && window_id.is_some() {
                self.send(to_text(&NetPacket::Presence { name, window_id })?).await?;
            }
        }
        Ok(())
    }

    async fn send(&mut self, text: Utf8Bytes) -> Result<(), Goodbye> {
        match timeout(SEND_TIMEOUT, self.sender.send(text)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err("the connection failed"),
            Err(_) => Err("the connection is too slow"),
        }
    }
}

/// The message as the OS may see it, or `None` when this client may not send it.
fn checked(message: Message, access: &Access, name: &str, part: &Desktop) -> Option<Message> {
    let may_send = match access.role {
        Role::Viewer => false,
        Role::Editor => !HUMAN_ONLY.contains(&message.msg_type.as_str()),
        Role::Owner => true,
    };
    let is_allowed = may_send && access.scope.allows(&message, part);
    is_allowed.then(|| Message { actor: access.role.actor(name), ..message })
}

fn has_window(desktop: &Desktop, id: &str) -> bool {
    desktop.windows.iter().any(|window| window.id() == Some(id))
}

/// Keeps letters, digits and a few signs, so that a name can't pretend to be something else.
fn clean_name(wanted: &str) -> String {
    let kept: String = wanted
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
        .take(MAX_NAME_CHARS)
        .collect();
    match kept.trim() {
        "" => "guest".into(),
        name => name.into(),
    }
}

/// Adds a person. When the name is taken they get a number, so nobody can act as another.
fn join(hub: &Hub, wanted_name: &str) -> String {
    let mut people = hub.people();
    let mut name = wanted_name.to_string();
    let mut number = 2;
    while people.contains_key(&name) {
        name = format!("{wanted_name} {number}");
        number += 1;
    }
    people.insert(name.clone(), None);
    drop(people);
    hub.wake.call();
    name
}

fn leave(hub: &Hub, name: &str) {
    hub.people().remove(name);
    announce(hub, name, None);
}

/// Tells the host and the other clients where somebody is looking now.
fn announce(hub: &Hub, name: &str, window_id: Option<String>) {
    hub.broadcast(Update::Presence { name: name.into(), window_id });
    hub.wake.call();
}

fn to_text(packet: &NetPacket) -> Result<Utf8Bytes, Goodbye> {
    serde_json::to_string(packet)
        .map(Utf8Bytes::from)
        .map_err(|_| "the host could not write a packet")
}

#[cfg(test)]
mod tests {
    use os_core::{Actor, Scope};
    use serde_json::{Value, json};

    use super::*;

    fn sent(message: Message, role: Role) -> Option<Message> {
        let (token, scope, title) = ("t".into(), Scope::Desktop, String::new());
        checked(
            message,
            &Access { token, role, scope, title, name: None },
            "ana",
            &Desktop::default(),
        )
    }

    #[test]
    fn the_host_decides_the_actor() {
        for forged in [Actor::Human, Actor::System, Actor::Agent("claude".into())] {
            let forged = Message::new(forged, "notes", "save", json!({ "arg": "1" }));
            let expected =
                Message::new(Actor::Remote("ana".into()), "notes", "save", forged.payload.clone());
            assert_eq!(sent(forged, Role::Editor), Some(expected));
        }
    }

    #[test]
    fn viewers_only_watch_and_only_the_person_answers_questions() {
        let message = |msg_type| Message::new(Actor::Human, "notes", msg_type, Value::Null);
        assert_eq!(sent(message("save"), Role::Viewer), None);
        for msg_type in HUMAN_ONLY {
            assert_eq!(sent(message(msg_type), Role::Editor), None);
            let arrived = sent(message(msg_type), Role::Owner).unwrap();
            assert_eq!(arrived.actor, Actor::Device("ana".into()));
        }
    }

    #[test]
    fn names_are_short_and_harmless() {
        assert_eq!(clean_name("José 2"), "José 2");
        assert_eq!(clean_name(" \u{202e}ana:\n\u{1b}[31m "), "ana31m");
        assert_eq!(clean_name("\u{200b}\t"), "guest");
        assert_eq!(clean_name(&"x".repeat(1_000)).len(), MAX_NAME_CHARS);
    }
}
