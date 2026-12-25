//! The host's side of one client: checks who it is, forwards its messages and keeps its copy of
//! the desktop up to date. Nothing that a client says is trusted.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use os_core::{Actor, Message, NetPacket, Role};
use tokio::net::TcpStream;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::Utf8Bytes;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::{WebSocketStream, accept_async_with_config};

use super::server::{Hub, Update};

/// A new client must say HELLO within this time.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// A client that doesn't accept a packet within this time is disconnected.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a client gets to answer a goodbye.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// Enough for the text of a long note.
const MAX_PACKET_BYTES: usize = 1024 * 1024;
const MAX_NAME_CHARS: usize = 32;

/// Messages that only the person at this computer may send: they answer the questions of the OS.
const HUMAN_ONLY: [&str; 3] = ["os.permit", "os.deny", "os.accept_ghost"];

/// Why a connection ends. The client gets this text.
type Goodbye = &'static str;

struct Connection<'a> {
    hub: &'a Hub,
    socket: &'a mut WebSocketStream<TcpStream>,
    name: String,
    role: Role,
    /// The version of the desktop that the client has. `None` until it subscribes.
    version: Option<u64>,
    updates: broadcast::Receiver<Update>,
}

/// Serves one client until it leaves or does something wrong.
pub(super) async fn serve(stream: TcpStream, hub: &Hub) {
    // Without this, small packets wait for more data. It is only slower when it fails.
    let _ = stream.set_nodelay(true);
    let limits = WebSocketConfig::default()
        .max_message_size(Some(MAX_PACKET_BYTES))
        .max_frame_size(Some(MAX_PACKET_BYTES));
    let handshake = timeout(HELLO_TIMEOUT, accept_async_with_config(stream, Some(limits)));
    let Ok(Ok(mut socket)) = handshake.await else { return };

    let hello = timeout(HELLO_TIMEOUT, receive_hello(&mut socket, hub)).await;
    let goodbye = match hello.unwrap_or(Err("HELLO took too long")) {
        Ok((wanted_name, role)) => {
            let name = join(hub, &wanted_name);
            let updates = hub.updates.subscribe();
            let mut connection = Connection {
                hub,
                socket: &mut socket,
                name: name.clone(),
                role,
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
    let _ = timeout(CLOSE_TIMEOUT, say_goodbye(&mut socket, goodbye)).await;
}

/// The first packet must be HELLO with a valid token.
async fn receive_hello(
    socket: &mut WebSocketStream<TcpStream>,
    hub: &Hub,
) -> Result<(String, Role), Goodbye> {
    let Some(Ok(Frame::Text(text))) = socket.next().await else {
        return Err("the first packet must be HELLO");
    };
    let Ok(NetPacket::Hello { name, token }) = serde_json::from_str(&text) else {
        return Err("the first packet must be HELLO");
    };
    let role = hub.role(&token).ok_or("wrong token")?;
    Ok((clean_name(&name), role))
}

async fn say_goodbye(socket: &mut WebSocketStream<TcpStream>, reason: Goodbye) {
    let frame = CloseFrame { code: CloseCode::Policy, reason: reason.into() };
    if socket.close(Some(frame)).await.is_ok() {
        // Closing with unread packets would reset the connection and lose the reason.
        while let Some(Ok(_)) = socket.next().await {}
    }
}

impl Connection<'_> {
    async fn run(&mut self) -> Goodbye {
        loop {
            let result = tokio::select! {
                frame = self.socket.next() => match frame {
                    Some(Ok(Frame::Text(text))) => self.receive(&text).await,
                    Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => Ok(()),
                    Some(Ok(Frame::Close(_))) | None => Err("goodbye"),
                    Some(Ok(_)) => Err("packets must be text"),
                    Some(Err(_)) => Err("the connection failed or a packet was too large"),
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

    async fn receive(&mut self, text: &str) -> Result<(), Goodbye> {
        match serde_json::from_str(text) {
            Ok(NetPacket::Subscribe) => self.send_everything().await,
            Ok(NetPacket::Dispatch { message }) => {
                if let Some(message) = checked(message, self.role, &self.name) {
                    self.hub.messages.send(message).await.map_err(|_| "sharing stopped")?;
                    self.hub.wake.call();
                }
                Ok(())
            }
            Ok(NetPacket::Presence { window_id, .. }) => {
                let desktop = self.hub.published().desktop;
                let exists = |id: &String| desktop.windows.iter().any(|w| w.id() == Some(id));
                let window_id = window_id.filter(exists);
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
            Ok(Update::Patch { version, text }) if self.version < Some(version) => {
                self.version = Some(version);
                self.send(text).await
            }
            Ok(Update::Presence { name, text }) if name != self.name => self.send(text).await,
            Ok(_) => Ok(()),
            Err(RecvError::Lagged(_)) => self.send_everything().await,
            Err(RecvError::Closed) => Err("sharing stopped"),
        }
    }

    /// Sends the whole desktop and where everybody is. Later updates continue from there.
    async fn send_everything(&mut self) -> Result<(), Goodbye> {
        self.updates = self.hub.updates.subscribe();
        let published = self.hub.published();
        let others = self.hub.people().clone();
        self.version = Some(published.version);
        let desktop = published.desktop.as_ref().clone();
        self.send(to_text(&NetPacket::Snapshot {
            version: published.version,
            desktop: desktop.into(),
        })?)
        .await?;
        for (name, window_id) in others {
            if name != self.name && window_id.is_some() {
                self.send(to_text(&NetPacket::Presence { name, window_id })?).await?;
            }
        }
        Ok(())
    }

    async fn send(&mut self, text: Utf8Bytes) -> Result<(), Goodbye> {
        match timeout(SEND_TIMEOUT, self.socket.send(Frame::Text(text))).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err("the connection failed"),
            Err(_) => Err("the connection is too slow"),
        }
    }
}

/// The message as the OS may see it, or `None` when this client may not send it.
fn checked(message: Message, role: Role, name: &str) -> Option<Message> {
    let allowed = role == Role::Editor && !HUMAN_ONLY.contains(&message.msg_type.as_str());
    allowed.then(|| Message { actor: Actor::Remote(name.into()), ..message })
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
    let packet = NetPacket::Presence { name: name.into(), window_id };
    if let Ok(text) = to_text(&packet) {
        hub.broadcast(Update::Presence { name: name.into(), text });
    }
    hub.wake.call();
}

fn to_text(packet: &NetPacket) -> Result<Utf8Bytes, Goodbye> {
    serde_json::to_string(packet)
        .map(Utf8Bytes::from)
        .map_err(|_| "the host could not write a packet")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn the_host_decides_the_actor() {
        for forged in [Actor::Human, Actor::System, Actor::Agent("claude".into())] {
            let sent = Message::new(forged, "notes", "save", json!({ "arg": "1" }));
            let expected =
                Message::new(Actor::Remote("ana".into()), "notes", "save", sent.payload.clone());
            assert_eq!(checked(sent, Role::Editor, "ana"), Some(expected));
        }
    }

    #[test]
    fn viewers_only_watch_and_nobody_remote_answers_questions() {
        let message = |msg_type| Message::new(Actor::Human, "notes", msg_type, Value::Null);
        assert_eq!(checked(message("save"), Role::Viewer, "ana"), None);
        for msg_type in HUMAN_ONLY {
            assert_eq!(checked(message(msg_type), Role::Editor, "ana"), None);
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
