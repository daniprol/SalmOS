//! The viewer's side of sharing: a connection to a host. [`os_core::RemoteDesktop`] makes a live copy of the
//! host's desktop from it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use os_core::remote::WIRE;
use os_core::{NetPacket, OsError, Transport};
use tokio::sync::mpsc::{self, error::TryRecvError, error::TrySendError};
use tokio::time::timeout;

use super::connection::NOT_INVITED;
use super::link::Link;
use super::packing::{self, Packet};
use super::wire::{self, Ended, Receiver, Sender};
use super::{Wake, WakeUp};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the host gets to notice that we leave.
const LEAVE_TIMEOUT: Duration = Duration::from_secs(1);
/// How many packets can wait on their way out.
const PACKET_QUEUE: usize = 256;
/// The same for those that arrived. When there are more, the host has to wait.
const ARRIVED_QUEUE: usize = 16;
/// A desktop with large pictures can be big.
const MAX_PACKET_BYTES: usize = 64 * 1024 * 1024;

/// A connection to a [`super::DesktopServer`], over WebSocket or QUIC. It runs on its own thread
/// until it is dropped.
pub struct NetworkTransport {
    /// `None` only while it is being dropped.
    outgoing: Option<mpsc::Sender<NetPacket>>,
    /// Packets, and at the end the reason why the connection closed.
    incoming: mpsc::Receiver<Result<NetPacket, OsError>>,
    wake: WakeUp,
    /// Never gets anything. It closes when the thread ends.
    ended: std_mpsc::Receiver<()>,
}

impl NetworkTransport {
    /// Connects to the host of a link and says HELLO. Waits up to ten seconds for the
    /// connection. `try_recv` says later that the host doesn't let us in, with [`OsError::Denied`].
    pub fn connect(link: &Link, name: &str) -> Result<Self, OsError> {
        let network_error = |error: String| OsError::Network(format!("{}: {error}", link.address));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| network_error(error.to_string()))?;
        let connecting =
            async { timeout(CONNECT_TIMEOUT, wire::connect(link, MAX_PACKET_BYTES)).await };
        let (sender, receiver) = runtime
            .block_on(connecting)
            .map_err(|_| network_error("no answer".into()))?
            .map_err(network_error)?;

        let (outgoing, to_send) = mpsc::channel(PACKET_QUEUE);
        let (received, incoming) = mpsc::channel(ARRIVED_QUEUE);
        let (running, ended) = std_mpsc::channel();
        let wake = WakeUp::default();
        let waker = wake.clone();
        let knows_zip = Arc::new(AtomicBool::new(false));
        let host_knows_zip = knows_zip.clone();
        let exchange = async move {
            tokio::select! {
                () = send_packets(sender, to_send, &knows_zip) => {}
                () = receive_packets(receiver, received, waker, &host_knows_zip) => {}
            }
        };
        std::thread::Builder::new()
            .name("salmos-view".into())
            .spawn(move || {
                runtime.block_on(exchange);
                drop(running);
            })
            .map_err(|error| network_error(error.to_string()))?;

        let mut transport = NetworkTransport { outgoing: Some(outgoing), incoming, wake, ended };
        let (name, token) = (name.into(), link.token.clone());
        transport.send(&NetPacket::Hello { name, token, wire: WIRE })?;
        Ok(transport)
    }

    /// Sets the function that is called when a packet arrived or the connection closed. Only
    /// the first one counts.
    pub fn on_wake(&self, wake: Wake) {
        self.wake.set(wake);
    }
}

impl Transport for NetworkTransport {
    fn send(&mut self, packet: &NetPacket) -> Result<(), OsError> {
        let closed = || OsError::Network("the connection is closed".into());
        let outgoing = self.outgoing.as_ref().ok_or_else(closed)?;
        outgoing.try_send(packet.clone()).map_err(|error| match error {
            TrySendError::Full(_) => OsError::Network("the connection is too slow".into()),
            TrySendError::Closed(_) => closed(),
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

impl Drop for NetworkTransport {
    /// Waits a moment for the goodbye. If the program ended before, a host with QUIC would
    /// think for a while that we are still there.
    fn drop(&mut self) {
        drop(self.outgoing.take());
        // It always fails: because the thread ended, or because that took too long.
        let _ = self.ended.recv_timeout(LEAVE_TIMEOUT);
    }
}

/// Runs until the [`NetworkTransport`] is dropped. `knows_zip` is true once the host has said it.
async fn send_packets(
    mut sender: Sender,
    mut to_send: mpsc::Receiver<NetPacket>,
    knows_zip: &AtomicBool,
) {
    while let Some(packet) = to_send.recv().await {
        let Ok(text) = serde_json::to_string(&packet) else { continue };
        let is_known = knows_zip.load(Ordering::Relaxed);
        let packet = if is_known { packing::pack(text) } else { Packet::Text(text.into()) };
        if sender.send(packet).await.is_err() {
            // The connection broke. `receive_packets` is about to find out why and end.
            return std::future::pending().await;
        }
    }
    // `receive_packets` ends when the host says goodbye. Until then it has to go on reading: if something
    // is unread when a connection closes, Windows throws away what the host didn't read yet, too.
    let leaving = async {
        sender.leave().await;
        std::future::pending().await
    };
    // If the host doesn't answer, it has to find out by itself.
    let _: Result<(), _> = timeout(LEAVE_TIMEOUT, leaving).await;
}

/// Runs until the connection closes.
async fn receive_packets(
    mut receiver: Receiver,
    received: mpsc::Sender<Result<NetPacket, OsError>>,
    wake: WakeUp,
    knows_zip: &AtomicBool,
) {
    loop {
        let packet = match receiver.next().await {
            Ok(packet) => packing::read(packet, MAX_PACKET_BYTES),
            Err(Ended::Closed(reason)) if reason.is_empty() => {
                Err(OsError::Network("the host closed the connection".into()))
            }
            Err(Ended::Closed(reason)) if NOT_INVITED.contains(&reason.as_str()) => {
                Err(OsError::Denied(reason))
            }
            Err(Ended::Closed(reason)) => {
                Err(OsError::Network(format!("the host closed the connection: {reason}")))
            }
            Err(Ended::Failed(error)) => Err(OsError::Network(error)),
        };
        if let Ok(NetPacket::Welcome(welcome)) = &packet {
            knows_zip.store(welcome.wire > 0, Ordering::Relaxed);
        }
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
