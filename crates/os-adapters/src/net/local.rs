//! A connection between two parts of the same program. Tests use it instead of a network.

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use os_core::{NetPacket, OsError, Transport};

pub struct LocalChannelTransport {
    outgoing: Sender<NetPacket>,
    incoming: Receiver<NetPacket>,
}

impl LocalChannelTransport {
    /// The two ends of a new connection. Dropping one closes it.
    pub fn pair() -> (Self, Self) {
        let (to_right, from_left) = channel();
        let (to_left, from_right) = channel();
        (
            LocalChannelTransport { outgoing: to_right, incoming: from_right },
            LocalChannelTransport { outgoing: to_left, incoming: from_left },
        )
    }
}

impl Transport for LocalChannelTransport {
    fn send(&mut self, packet: &NetPacket) -> Result<(), OsError> {
        self.outgoing.send(packet.clone()).map_err(|_| closed())
    }

    fn try_recv(&mut self) -> Result<Option<NetPacket>, OsError> {
        match self.incoming.try_recv() {
            Ok(packet) => Ok(Some(packet)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(closed()),
        }
    }
}

fn closed() -> OsError {
    OsError::Network("the connection is closed".into())
}
