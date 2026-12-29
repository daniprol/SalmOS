//! One connection, whatever carries it: packets in both directions, and a reason at the end.
//! Everything above this file is the same for WebSocket and QUIC.

use std::io;
use std::net::SocketAddr;

use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::device_keys::Identity;
use super::link::{Link, Protocol};
use super::packing::Packet;
use super::{quic, websocket};

/// Waits for clients.
pub(super) enum Listener {
    WebSocket(TcpListener),
    Quic(quic::Listener),
}

/// A client that wants to come in. Dropping it sends it away.
pub(super) enum Caller {
    WebSocket(TcpStream),
    Quic(Box<quinn::Incoming>),
}

pub(super) enum Sender {
    WebSocket(websocket::Sender),
    Quic(quic::Sender),
}

pub(super) enum Receiver {
    WebSocket(websocket::Receiver),
    Quic(quic::Receiver),
}

/// Why no more packets come.
pub(super) enum Ended {
    /// The other side closed the connection. The reason can be empty.
    Closed(String),
    Failed(String),
}

impl Listener {
    /// Port 0 picks a free one. Must be called inside a tokio runtime.
    /// QUIC shows the certificate of `identity`.
    pub fn bind(protocol: Protocol, address: &str, identity: &Identity) -> io::Result<Self> {
        Ok(match protocol {
            Protocol::WebSocket => {
                let listener = std::net::TcpListener::bind(address)?;
                listener.set_nonblocking(true)?;
                Listener::WebSocket(TcpListener::from_std(listener)?)
            }
            Protocol::Quic => Listener::Quic(quic::Listener::bind(address, identity)?),
        })
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        match self {
            Listener::WebSocket(listener) => listener.local_addr(),
            Listener::Quic(listener) => listener.endpoint.local_addr(),
        }
    }

    /// The fingerprint that goes into the links. Empty with WebSocket, which has no certificate.
    pub fn certificate(&self) -> &str {
        match self {
            Listener::WebSocket(_) => "",
            Listener::Quic(listener) => &listener.fingerprint,
        }
    }

    pub async fn accept(&self) -> io::Result<Caller> {
        match self {
            Listener::WebSocket(listener) => {
                listener.accept().await.map(|(stream, _)| Caller::WebSocket(stream))
            }
            Listener::Quic(listener) => {
                let caller = listener.endpoint.accept().await;
                caller
                    .map(|caller| Caller::Quic(caller.into()))
                    .ok_or_else(|| io::ErrorKind::NotConnected.into())
            }
        }
    }

    /// Tells all clients that it is over. TCP does that by itself.
    pub async fn stop(self) {
        if let Listener::Quic(listener) = self {
            listener.stop().await;
        }
    }
}

impl Caller {
    pub async fn let_in(self, max_packet: usize) -> Result<(Sender, Receiver), String> {
        Ok(match self {
            Caller::WebSocket(stream) => {
                let (sender, receiver) = websocket::accept(stream, max_packet).await?;
                (Sender::WebSocket(sender), Receiver::WebSocket(receiver))
            }
            Caller::Quic(incoming) => {
                let (sender, receiver) = quic::accept(*incoming, max_packet).await?;
                (Sender::Quic(sender), Receiver::Quic(receiver))
            }
        })
    }
}

/// Connects to the host of a link. The token is not sent yet.
pub(super) async fn connect(link: &Link, max_packet: usize) -> Result<(Sender, Receiver), String> {
    Ok(match link.protocol {
        Protocol::WebSocket => {
            let (sender, receiver) = websocket::connect(&link.address, max_packet).await?;
            (Sender::WebSocket(sender), Receiver::WebSocket(receiver))
        }
        Protocol::Quic => {
            let (sender, receiver) =
                quic::connect(&link.address, &link.certificate, max_packet).await?;
            (Sender::Quic(sender), Receiver::Quic(receiver))
        }
    })
}

impl Sender {
    /// Fails when the connection broke. The [`Receiver`] knows why.
    pub async fn send(&mut self, packet: Packet) -> Result<(), ()> {
        match self {
            Sender::WebSocket(sender) => sender.send(packet).await,
            Sender::Quic(sender) => sender.send(packet).await,
        }
    }

    /// Ends the connection for a client, after everything that it sent has arrived.
    pub async fn leave(self) {
        match self {
            Sender::WebSocket(sender) => sender.leave().await,
            Sender::Quic(sender) => sender.leave().await,
        }
    }
}

impl Receiver {
    /// Where the other computer is. `None` for WebSocket, because a tunnel would hide it.
    pub fn place(&self) -> Option<std::net::IpAddr> {
        match self {
            Receiver::WebSocket(_) => None,
            Receiver::Quic(receiver) => Some(receiver.place()),
        }
    }

    /// The next packet. No packet gets lost when the caller stops waiting.
    pub async fn next(&mut self) -> Result<Packet, Ended> {
        match self {
            Receiver::WebSocket(receiver) => receiver.next().await,
            Receiver::Quic(receiver) => receiver.next().await,
        }
    }

    /// The next packet, before both sides have agreed on more than text.
    pub async fn next_text(&mut self) -> Result<Utf8Bytes, Ended> {
        match self.next().await? {
            Packet::Text(text) => Ok(text),
            Packet::Binary(_) => Err(Ended::Failed("a packet was not text".into())),
        }
    }
}

/// Ends the connection for the host and tells the client why.
pub(super) async fn dismiss(sender: Sender, mut receiver: Receiver, reason: &'static str) {
    match sender {
        Sender::WebSocket(sender) => sender.say_goodbye(reason).await,
        Sender::Quic(sender) => return sender.say_goodbye(reason),
    }
    // Closing TCP with unread packets would reset the connection and lose the reason.
    while receiver.next().await.is_ok() {}
}
