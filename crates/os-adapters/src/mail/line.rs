//! A connection to a server of mail, line by line, with or without TLS.
//!
//! The certificate of a server is always checked. Only a server on this computer may have one of its own
//! or none at all, because the Proton Mail Bridge works like that. A password never goes over an open
//! connection to another computer.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use os_core::mail::{MailSecurity, MailServer};
use os_core::{fill, to_translate, tr, tr_with};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use rustls_platform_verifier::BuilderVerifierExt;

use super::trouble::Trouble;
use crate::lock::lock;

mod own_certificate;
#[cfg(test)]
mod tests;

const CONNECT_PATIENCE: Duration = Duration::from_secs(10);
/// How long a server may say nothing in the middle of an answer.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long a server may take to say hello. One that expects TLS from the start waits for us instead.
const GREETING_PATIENCE: Duration = Duration::from_secs(20);
/// No honest answer has more in one piece: letters end at about 50 MB.
const MOST_BYTES: usize = 160 * 1024 * 1024;

/// Ends connections from another thread, also when they wait for an answer.
#[derive(Default)]
pub struct Stopper {
    is_stopped: AtomicBool,
    next: AtomicU64,
    open: Mutex<BTreeMap<u64, TcpStream>>,
}

impl Stopper {
    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(Ordering::SeqCst)
    }

    /// Ends all connections, and there will be no new ones.
    pub fn stop(&self) {
        self.is_stopped.store(true, Ordering::SeqCst);
        self.hang_up();
    }

    /// Ends the connections of now, such as after the computer slept.
    pub fn hang_up(&self) {
        for stream in self.lock().values() {
            // It may have ended on its own.
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn add(&self, stream: &TcpStream) -> Result<u64, Trouble> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let copy = stream.try_clone().map_err(|error| Trouble::Offline(error.to_string()))?;
        self.lock().insert(id, copy);
        // `stop` sets this first, so either it sees the new stream or we see that it was called.
        if self.is_stopped() { Err(Trouble::Stopped) } else { Ok(id) }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<u64, TcpStream>> {
        lock(&self.open)
    }
}

pub struct Line {
    stream: Stream,
    /// What came already and nobody has read yet.
    buffer: Vec<u8>,
    host: String,
    id: u64,
    stopper: Arc<Stopper>,
}

enum Stream {
    Open(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

/// Whether this name can only mean this computer.
pub fn is_this_computer(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|address| address.is_loopback())
}

impl Line {
    /// Connects, with TLS from the start if the server wants that.
    pub fn open(server: &MailServer, stopper: &Arc<Stopper>) -> Result<Self, Trouble> {
        let host = server.host.trim().to_string();
        let is_here = is_this_computer(&host);
        if server.security == MailSecurity::None && !is_here {
            return Err(Trouble::No(tr_with(
                "SalmOS sends no password to {host} without encryption",
                &[("host", &host)],
            )));
        }
        let name = host.trim_start_matches('[').trim_end_matches(']');
        let addresses = (name, server.port).to_socket_addrs();
        let mut addresses: Vec<_> = addresses.map(Iterator::collect).unwrap_or_default();
        addresses.retain(|address| !is_here || address.ip().is_loopback());
        if addresses.is_empty() {
            return Err(Trouble::Offline(tr_with(
                "{server} was not found. Is this computer online?",
                &[("server", &host)],
            )));
        }
        let stream = addresses.iter().find_map(|address| {
            if stopper.is_stopped() {
                return None;
            }
            TcpStream::connect_timeout(address, CONNECT_PATIENCE).ok()
        });
        let stream = stream.ok_or_else(|| {
            let port = server.port;
            let values: [(&str, &dyn std::fmt::Display); 2] = [("server", &host), ("port", &port)];
            Trouble::Offline(tr_with("nothing answers at {server}, port {port}", &values))
        })?;
        let id = stopper.add(&stream)?;
        // Only makes small commands faster.
        let _ = stream.set_nodelay(true);
        let mut line = Line {
            stream: Stream::Open(stream),
            buffer: Vec::new(),
            host,
            id,
            stopper: stopper.clone(),
        };
        line.wait_up_to(PATIENCE)?;
        if server.security == MailSecurity::Tls {
            return line.with_tls();
        }
        line.wait_for_greeting(GREETING_PATIENCE)?;
        Ok(line)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn has_tls(&self) -> bool {
        matches!(self.stream, Stream::Tls(_))
    }

    fn wait_for_greeting(&mut self, time: Duration) -> Result<(), Trouble> {
        self.wait_up_to(time)?;
        if self.read_more()? {
            return Ok(());
        }
        Err(Trouble::Offline(self.words(to_translate(
            "{server} says nothing at this port. Most likely it wants another kind of encryption: try \
             Encrypted (TLS)",
        ))))
    }

    /// Goes on with TLS on the same connection.
    pub fn with_tls(mut self) -> Result<Self, Trouble> {
        // Somebody in between could have added words before the encryption began.
        if !self.buffer.is_empty() {
            return Err(self.lost(tr("it said something before the encryption began")));
        }
        let Stream::Open(open) = &self.stream else { return Ok(self) };
        let mut stream = open.try_clone().map_err(|error| self.lost(error))?;
        let name = self.host.trim_start_matches('[').trim_end_matches(']').to_string();
        let name = ServerName::try_from(name).map_err(|error| self.lost(error))?;
        let settings = settings(is_this_computer(&self.host)).map_err(|error| self.lost(error))?;
        let mut tls =
            ClientConnection::new(Arc::new(settings), name).map_err(|error| self.lost(error))?;
        while tls.is_handshaking() {
            tls.complete_io(&mut stream).map_err(|error| self.no_tls(&error))?;
        }
        self.stream = Stream::Tls(Box::new(StreamOwned::new(tls, stream)));
        Ok(self)
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Trouble> {
        let written = match &mut self.stream {
            Stream::Open(stream) => stream.write_all(bytes).and_then(|()| stream.flush()),
            Stream::Tls(stream) => stream.write_all(bytes).and_then(|()| stream.flush()),
        };
        written.map_err(|error| self.lost(error))
    }

    /// The next line without its end.
    pub fn read_line(&mut self) -> Result<Vec<u8>, Trouble> {
        self.wait_up_to(PATIENCE)?;
        let line = self.next_line()?;
        line.ok_or_else(|| {
            Trouble::Offline(self.words(to_translate("{server} doesn't answer anymore")))
        })
    }

    /// The next line, or `None` when there is none for a while. That is no problem then.
    pub fn read_line_within(&mut self, time: Duration) -> Result<Option<Vec<u8>>, Trouble> {
        self.wait_up_to(time)?;
        self.next_line()
    }

    pub fn read_exactly(&mut self, count: usize) -> Result<Vec<u8>, Trouble> {
        self.wait_up_to(PATIENCE)?;
        if count > MOST_BYTES {
            return Err(self.lost(tr("its answer is too long")));
        }
        while self.buffer.len() < count {
            if !self.read_more()? {
                return Err(Trouble::Offline(
                    self.words(to_translate("{server} doesn't answer anymore")),
                ));
            }
        }
        let rest = self.buffer.split_off(count);
        Ok(std::mem::replace(&mut self.buffer, rest))
    }

    fn next_line(&mut self) -> Result<Option<Vec<u8>>, Trouble> {
        let mut looked = 0;
        loop {
            if let Some(end) = self.buffer[looked..].iter().position(|byte| *byte == b'\n') {
                let rest = self.buffer.split_off(looked + end + 1);
                let mut line = std::mem::replace(&mut self.buffer, rest);
                line.pop();
                line.pop_if(|byte| *byte == b'\r');
                return Ok(Some(line));
            }
            looked = self.buffer.len();
            if looked > MOST_BYTES {
                return Err(self.lost(tr("its answer is too long")));
            }
            if !self.read_more()? {
                return Ok(None);
            }
        }
    }

    /// Returns whether something came in time.
    fn read_more(&mut self) -> Result<bool, Trouble> {
        let mut bytes = [0; 16 * 1024];
        let read = match &mut self.stream {
            Stream::Open(stream) => stream.read(&mut bytes),
            Stream::Tls(stream) => stream.read(&mut bytes),
        };
        match read {
            Ok(0) => {
                Err(Trouble::Offline(self.words(to_translate("{server} ended the connection"))))
            }
            Ok(count) => {
                self.buffer.extend_from_slice(&bytes[..count]);
                Ok(true)
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                Ok(false)
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => Ok(true),
            Err(error) => Err(self.lost(error)),
        }
    }

    fn wait_up_to(&self, time: Duration) -> Result<(), Trouble> {
        let stream = match &self.stream {
            Stream::Open(stream) => stream,
            Stream::Tls(stream) => &stream.sock,
        };
        let set = stream.set_read_timeout(Some(time));
        set.and_then(|()| stream.set_write_timeout(Some(PATIENCE)))
            .map_err(|error| self.lost(error))
    }

    fn words(&self, english: &'static str) -> String {
        fill(tr(english), &[("server", &self.host)])
    }

    fn lost(&self, error: impl std::fmt::Display) -> Trouble {
        if self.stopper.is_stopped() {
            return Trouble::Stopped;
        }
        Trouble::Offline(tr_with(
            "the connection to {server} broke: {error}",
            &[("server", &self.host), ("error", &error)],
        ))
    }

    fn no_tls(&self, error: &std::io::Error) -> Trouble {
        let inner = error.get_ref().and_then(|error| error.downcast_ref::<rustls::Error>());
        if matches!(inner, Some(rustls::Error::InvalidMessage(_))) {
            return Trouble::Offline(self.words(to_translate(
                "{server} doesn't begin with encryption at this port. Most likely it wants another kind: try \
                 Encrypted (STARTTLS)",
            )));
        }
        if !matches!(inner, Some(rustls::Error::InvalidCertificate(_))) {
            return self.lost(error);
        }
        Trouble::Offline(tr_with(
            "{server} can't prove who it is, so SalmOS sends it no password: {error}",
            &[("server", &self.host), ("error", &error)],
        ))
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.stopper.lock().remove(&self.id);
    }
}

fn settings(is_here: bool) -> Result<ClientConfig, rustls::Error> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let settings = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?;
    let settings = if is_here {
        let any = Arc::new(own_certificate::AnyCertificate(provider));
        settings.dangerous().with_custom_certificate_verifier(any)
    } else {
        settings.with_platform_verifier()?
    };
    Ok(settings.with_no_client_auth())
}
