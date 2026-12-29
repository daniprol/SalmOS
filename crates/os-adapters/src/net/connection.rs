//! The host's side of one client: checks who it is, forwards its messages and keeps its copy of
//! the desktop up to date, see [`super::catching_up`]. Nothing that a client says is trusted.

use std::sync::Arc;
use std::time::Duration;

use os_core::remote::WIRE;
use os_core::{Desktop, Message, NetPacket, Package, Role, Welcome, clean_name};
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout};

use super::catching_up::{NOT_WRITTEN, Viewer, has_window, who_looks};
use super::hub::{Access, Fetch, Hub};
use super::packing::{self, Packet};
use super::pairing;
use super::presence::{add_device, add_guest, announce, remove_device, remove_guest};
use super::wire::{self, Caller, Ended, Receiver, Sender};

/// A new client must say HELLO within this time.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// A client that doesn't accept a packet within this time is disconnected.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// The same for a package with files.
const PACKAGE_TIMEOUT: Duration = Duration::from_secs(300);
/// How long a client gets to answer a goodbye.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// Enough for the text of a long note.
const MAX_PACKET_BYTES: usize = 1024 * 1024;

/// Messages that only the person may send, here or at another computer of theirs: they answer the questions
/// of the OS, and what they want ideas for costs something.
const HUMAN_ONLY: [&str; 4] = ["os.permit", "os.deny", "os.suggest", "os.accept_idea"];

/// The goodbyes to somebody who may not be here, now or any more.
pub(super) const NOT_INVITED: [&str; 3] = [WRONG_TOKEN, INVITATION_OVER, SHARING_STOPPED];
const WRONG_TOKEN: &str = "wrong token";
const INVITATION_OVER: &str = "the invitation is over";
pub(super) const SHARING_STOPPED: &str = "sharing stopped";

const NO_PACKET: Goodbye = "that is not a SalmOS packet";

/// Why a connection ends. The client gets this text.
pub(super) type Goodbye = &'static str;

struct Connection<'a> {
    hub: &'a Hub,
    sender: &'a mut Sender,
    receiver: &'a mut Receiver,
    name: String,
    access: Access,
    /// See [`WIRE`].
    wire: u32,
    viewer: Viewer,
    /// The desktop, the people or the invitations may be different now.
    changed: watch::Receiver<()>,
    /// What this device wants to take along is on its way.
    packing: Option<oneshot::Receiver<Package>>,
}

/// What a client can begin with.
enum Hello {
    /// The name that it wants, what its token allows, and the [`WIRE`] that both know.
    Access(String, Access, u32),
    /// It wants to be a device of the person, see [`super::pairing`].
    NewDevice(String),
}

/// Serves one client until it leaves or does something wrong.
pub(super) async fn serve(caller: Caller, hub: &Hub) {
    let entering = timeout(HELLO_TIMEOUT, caller.let_in(MAX_PACKET_BYTES));
    let Ok(Ok((mut sender, mut receiver))) = entering.await else { return };

    let hello = timeout(HELLO_TIMEOUT, receive_hello(&mut receiver, hub)).await;
    let goodbye = match hello.unwrap_or(Err("HELLO took too long")) {
        Ok(Hello::NewDevice(hi)) => {
            pair(&mut sender, &mut receiver, &hi, hub).await.err().unwrap_or("goodbye")
        }
        Ok(Hello::Access(wanted_name, access, wire)) => {
            let is_device = access.role == Role::Owner;
            let name =
                if is_device { add_device(hub, wanted_name) } else { add_guest(hub, &wanted_name) };
            let mut connection = Connection {
                hub,
                sender: &mut sender,
                receiver: &mut receiver,
                name: name.clone(),
                access,
                wire,
                viewer: Viewer::new(wire),
                changed: hub.changed.subscribe(),
                packing: None,
            };
            let goodbye = connection.run().await;
            if is_device {
                remove_device(hub, &name)
            } else {
                remove_guest(hub, &name)
            }
            goodbye
        }
        Err(goodbye) => goodbye,
    };
    // The client may be gone already, so it doesn't matter whether this works.
    let _ = timeout(CLOSE_TIMEOUT, wire::dismiss(sender, receiver, goodbye)).await;
}

/// The first packet must be HELLO with a valid token, or HI from a new device.
async fn receive_hello(receiver: &mut Receiver, hub: &Hub) -> Result<Hello, Goodbye> {
    let Ok(text) = receiver.next_text().await else {
        return Err("the first packet must be HELLO");
    };
    if pairing::is_hi(&text) {
        return Ok(Hello::NewDevice(text.to_string()));
    }
    let Ok(NetPacket::Hello { name, token, wire }) = serde_json::from_str(&text) else {
        return Err("the first packet must be HELLO");
    };
    let access = hub.access(&token).ok_or(WRONG_TOKEN)?;
    let name = guest_name(access.name.as_ref().unwrap_or(&name));
    Ok(Hello::Access(name, access, wire.min(WIRE)))
}

async fn pair(
    sender: &mut Sender,
    receiver: &mut Receiver,
    hi: &str,
    hub: &Hub,
) -> Result<(), Goodbye> {
    let words = hub.take_try().ok_or(pairing::NOT_WAITING)?;
    let ask = |asking| {
        hub.end_offer();
        // It fails when somebody else is asked about, and then this one hears a no.
        let _ = hub.askings.try_send(asking);
        hub.wake.call();
    };
    let result = pairing::host(sender, receiver, hi, &words, &hub.id, ask).await;
    // The person sees that the words are over, or that nobody waits any more.
    hub.wake.call();
    result
}

impl Connection<'_> {
    async fn run(&mut self) -> Goodbye {
        // Whoever is gone already may still have sent something.
        let _ = self.greet().await;
        loop {
            let look_at = self.viewer.wants_a_look_at();
            let result = tokio::select! {
                packet = self.receiver.next() => match packet {
                    Ok(packet) => self.receive(packet).await,
                    Err(Ended::Closed(_)) => Err("goodbye"),
                    Err(Ended::Failed(_)) => {
                        Err("the connection failed, or a packet was too large or not text")
                    }
                },
                changed = self.changed.changed() => match changed {
                    Ok(()) => self.catch_up().await,
                    Err(_) => Err(SHARING_STOPPED),
                },
                () = at(look_at) => self.catch_up().await,
                package = packed(&mut self.packing) => self.hand_over(package).await,
            };
            if let Err(goodbye) = result {
                return goodbye;
            }
        }
    }

    async fn greet(&mut self) -> Result<(), Goodbye> {
        let welcome = Welcome { wire: self.wire, ..self.hub.welcome(&self.access) };
        self.send(to_text(&NetPacket::Welcome(welcome))?).await
    }

    /// The person can end an invitation while its guests are here. A device can become a second screen, and
    /// then it stays, with another part of the desktop.
    fn check_access(&mut self) -> Result<(), Goodbye> {
        let now = self.hub.access(&self.access.token).ok_or(INVITATION_OVER)?;
        if !self.access.is_still(&now) {
            return Err(INVITATION_OVER);
        }
        self.access = now;
        Ok(())
    }

    /// What this client may see now.
    fn desktop(&self) -> Arc<Desktop> {
        self.hub.published(&self.access.part()).desktop
    }

    async fn receive(&mut self, packet: Packet) -> Result<(), Goodbye> {
        self.check_access()?;
        if self.wire == 0 && matches!(packet, Packet::Binary(_)) {
            return Err(NO_PACKET);
        }
        let text = packing::text_of(packet, MAX_PACKET_BYTES).ok_or(NO_PACKET)?;
        match serde_json::from_str(&text) {
            Ok(NetPacket::Subscribe { pictures }) => {
                self.viewer.subscribe(pictures);
                self.catch_up().await
            }
            Ok(NetPacket::Got { version }) => {
                self.viewer.got(version);
                self.catch_up().await
            }
            Ok(NetPacket::Dispatch { message }) => {
                if let Some(message) = checked(message, &self.access, &self.name, &self.desktop()) {
                    self.hub.messages.send(message).await.map_err(|_| SHARING_STOPPED)?;
                    self.hub.wake.call();
                }
                Ok(())
            }
            Ok(NetPacket::Fetch { what }) if self.access.role == Role::Owner => {
                let (answer, packing) = oneshot::channel();
                if self.hub.fetches.try_send(Fetch { what, answer }).is_ok() {
                    self.packing = Some(packing);
                    self.hub.wake.call();
                }
                Ok(())
            }
            // It is always connected, so where it looks says nothing to the others.
            Ok(NetPacket::Presence { .. }) if self.access.role == Role::Owner => Ok(()),
            Ok(NetPacket::Presence { window_id, .. }) => {
                let window_id = window_id.filter(|id| has_window(&self.desktop(), id));
                self.hub.people().insert(self.name.clone(), window_id);
                announce(self.hub);
                Ok(())
            }
            Ok(_) => Err("only the host can send that packet"),
            Err(_) => Err(NO_PACKET),
        }
    }

    /// Sends what is new, as far as the client can take it now.
    async fn catch_up(&mut self) -> Result<(), Goodbye> {
        self.check_access()?;
        let published = self.hub.published(&self.access.part());
        let people = who_looks(&self.hub.people(), &self.name, &published.desktop);
        for packet in self.viewer.next(&published, people).await? {
            self.send(packet).await?;
        }
        Ok(())
    }

    /// Everything that a device takes along at once. `None` when there is nothing for it.
    async fn hand_over(&mut self, package: Option<Package>) -> Result<(), Goodbye> {
        self.packing = None;
        let Some(package) = package else { return Ok(()) };
        self.send_within(to_text(&NetPacket::Package { package: package.into() })?, PACKAGE_TIMEOUT)
            .await
    }

    async fn send(&mut self, packet: Packet) -> Result<(), Goodbye> {
        self.send_within(packet, SEND_TIMEOUT).await
    }

    async fn send_within(&mut self, packet: Packet, time: Duration) -> Result<(), Goodbye> {
        match timeout(time, self.sender.send(packet)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err("the connection failed"),
            Err(_) => Err("the connection is too slow"),
        }
    }
}

/// Never ends without a time.
async fn at(time: Option<Instant>) {
    match time {
        Some(time) => sleep_until(time).await,
        None => std::future::pending().await,
    }
}

/// Never ends while nothing is being packed.
async fn packed(packing: &mut Option<oneshot::Receiver<Package>>) -> Option<Package> {
    match packing {
        Some(packing) => packing.await.ok(),
        None => std::future::pending().await,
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

/// The name that somebody gave, or `guest`.
pub(super) fn guest_name(wanted: &str) -> String {
    clean_name(wanted).unwrap_or_else(|| "guest".into())
}

/// As plain text, for packets from before both sides agreed on more, and for packages, which are large and rare.
fn to_text(packet: &NetPacket) -> Result<Packet, Goodbye> {
    let text = serde_json::to_string(packet).map_err(|_| NOT_WRITTEN)?;
    Ok(Packet::Text(text.into()))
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
            &Access { token, role, scope, title, name: None, screen: None },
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
}
