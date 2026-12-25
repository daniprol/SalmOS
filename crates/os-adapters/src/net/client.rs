//! The viewer's side of sharing: a connection to a host, and a live copy of its desktop.

use std::time::Duration;

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use os_core::{Desktop, Message, NetPacket, OsError, Transport};
use serde::Deserialize;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::sync::mpsc::{self, error::TryRecvError, error::TrySendError};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

use super::diff::apply;
use super::{People, Wake, WakeUp};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How many packets can wait in each direction.
const PACKET_QUEUE: usize = 256;
/// A desktop with large pictures can be big.
const MAX_PACKET_BYTES: usize = 64 * 1024 * 1024;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A connection to a [`super::DesktopServer`]. It runs on its own thread until it is dropped.
pub struct WebSocketTransport {
    outgoing: mpsc::Sender<NetPacket>,
    /// Packets, and at the end the reason why the connection closed.
    incoming: mpsc::Receiver<Result<NetPacket, OsError>>,
    wake: WakeUp,
}

impl WebSocketTransport {
    /// Connects to a host, such as `ws://192.168.1.20:7070`, and says HELLO. Waits up to ten
    /// seconds for the connection. A wrong token is reported later, by `try_recv`.
    pub fn connect(url: &str, name: &str, token: &str) -> Result<Self, OsError> {
        let network_error = |error: String| OsError::Network(format!("{url}: {error}"));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| network_error(error.to_string()))?;
        let limits = WebSocketConfig::default()
            .max_message_size(Some(MAX_PACKET_BYTES))
            .max_frame_size(Some(MAX_PACKET_BYTES));
        let connecting = async {
            timeout(CONNECT_TIMEOUT, connect_async_with_config(url, Some(limits), true)).await
        };
        let (socket, _) = runtime
            .block_on(connecting)
            .map_err(|_| network_error("no answer".into()))?
            .map_err(|error| network_error(error.to_string()))?;

        let (outgoing, to_send) = mpsc::channel(PACKET_QUEUE);
        let (received, incoming) = mpsc::channel(PACKET_QUEUE);
        let wake = WakeUp::default();
        let waker = wake.clone();
        let exchange = async move {
            let (sink, stream) = socket.split();
            tokio::select! {
                () = send_packets(sink, to_send) => {}
                () = receive_packets(stream, received, waker) => {}
            }
        };
        std::thread::Builder::new()
            .name("salmos-view".into())
            .spawn(move || runtime.block_on(exchange))
            .map_err(|error| network_error(error.to_string()))?;

        let mut transport = WebSocketTransport { outgoing, incoming, wake };
        transport.send(&NetPacket::Hello { name: name.into(), token: token.into() })?;
        Ok(transport)
    }

    /// Sets the function that is called when a packet arrived or the connection closed. Only
    /// the first one counts.
    pub fn on_wake(&self, wake: Wake) {
        self.wake.set(wake);
    }
}

impl Transport for WebSocketTransport {
    fn send(&mut self, packet: &NetPacket) -> Result<(), OsError> {
        self.outgoing.try_send(packet.clone()).map_err(|error| match error {
            TrySendError::Full(_) => OsError::Network("the connection is too slow".into()),
            TrySendError::Closed(_) => OsError::Network("the connection is closed".into()),
        })
    }

    fn try_recv(&mut self) -> Result<Option<NetPacket>, OsError> {
        match self.incoming.try_recv() {
            Ok(packet) => packet.map(Some),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err(OsError::Network("the connection is closed".into()))
            }
        }
    }
}

/// Runs until the [`WebSocketTransport`] is dropped.
async fn send_packets(mut sink: SplitSink<Socket, Frame>, mut to_send: mpsc::Receiver<NetPacket>) {
    while let Some(packet) = to_send.recv().await {
        let Ok(text) = serde_json::to_string(&packet) else { continue };
        if sink.send(Frame::text(text)).await.is_err() {
            // The connection broke. `receive_packets` is about to find out why and end.
            return std::future::pending().await;
        }
    }
    // The program doesn't listen any more, so it doesn't matter whether this works.
    let _ = sink.close().await;
}

/// Runs until the connection closes.
async fn receive_packets(
    mut stream: SplitStream<Socket>,
    received: mpsc::Sender<Result<NetPacket, OsError>>,
    wake: WakeUp,
) {
    loop {
        let packet = match stream.next().await {
            Some(Ok(Frame::Text(text))) => serde_json::from_str(&text).map_err(OsError::from),
            Some(Ok(Frame::Close(Some(frame)))) => {
                Err(OsError::Network(format!("the host closed the connection: {}", frame.reason)))
            }
            Some(Ok(Frame::Close(None))) | None => {
                Err(OsError::Network("the host closed the connection".into()))
            }
            Some(Ok(_)) => continue,
            Some(Err(error)) => Err(OsError::Network(error.to_string())),
        };
        let ended = packet.is_err();
        if received.send(packet).await.is_err() {
            return;
        }
        wake.call();
        if ended {
            return;
        }
    }
}

/// A copy of somebody else's desktop that stays up to date.
pub struct RemoteDesktop {
    transport: Box<dyn Transport>,
    /// The version of `state`. `None` while waiting for a snapshot.
    version: Option<u64>,
    state: Value,
    desktop: Desktop,
    people: People,
}

impl RemoteDesktop {
    /// Asks the host for its desktop. The first `poll` that returns `true` has it.
    pub fn new(mut transport: Box<dyn Transport>) -> Result<Self, OsError> {
        transport.send(&NetPacket::Subscribe)?;
        Ok(RemoteDesktop {
            transport,
            version: None,
            state: Value::Null,
            desktop: Desktop::default(),
            people: People::new(),
        })
    }

    pub fn desktop(&self) -> &Desktop {
        &self.desktop
    }

    /// The other remote people who are looking at a window.
    pub fn people(&self) -> &People {
        &self.people
    }

    /// Handles what arrived. Returns true when the desktop or the people changed, and an error
    /// when the connection closed.
    pub fn poll(&mut self) -> Result<bool, OsError> {
        let mut desktop_changed = false;
        let mut people_changed = false;
        let connection = loop {
            match self.transport.try_recv() {
                Ok(Some(NetPacket::Snapshot { version, desktop })) => {
                    self.state = serde_json::to_value(desktop)?;
                    self.version = Some(version);
                    // The host sends everybody's place again after a snapshot.
                    self.people.clear();
                    desktop_changed = true;
                }
                Ok(Some(NetPacket::Patch { version, ops })) => {
                    // While waiting for a snapshot, patches are of no use.
                    let Some(current) = self.version else { continue };
                    if version <= current {
                        continue;
                    }
                    if version == current + 1 && apply(&mut self.state, &ops).is_ok() {
                        self.version = Some(version);
                        desktop_changed = true;
                    } else {
                        self.version = None;
                        self.transport.send(&NetPacket::Subscribe)?;
                    }
                }
                Ok(Some(NetPacket::Presence { name, window_id })) => {
                    match window_id {
                        Some(_) => self.people.insert(name, window_id),
                        None => self.people.remove(&name),
                    };
                    people_changed = true;
                }
                Ok(Some(_)) => {}
                Ok(None) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        // `state` may be half patched while waiting for a snapshot. Then the old desktop stays.
        if desktop_changed && self.version.is_some() {
            self.desktop = Desktop::deserialize(&self.state)?;
        }
        connection.map(|()| desktop_changed || people_changed)
    }

    /// Asks the host to do something. The host puts our name on it, and ignores it when we are
    /// not allowed to do that.
    pub fn send(&mut self, message: Message) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Dispatch { message })
    }

    /// Tells the others which window we are looking at. The host fills in our name.
    pub fn look_at(&mut self, window_id: Option<String>) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Presence { name: String::new(), window_id })
    }
}
