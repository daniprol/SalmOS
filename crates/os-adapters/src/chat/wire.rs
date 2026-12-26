//! The socket, and the lines on it.

use std::io::ErrorKind;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use os_core::{Network, tr, tr_with};
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::crypto::aws_lc_rs::default_provider;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, Error as TlsError};

const PATIENCE: Duration = Duration::from_secs(20);
/// The longest line that the protocol allows has about half of it.
const MAX_LINE: usize = 16 * 1024;
const CHUNK: usize = 8 * 1024;

type Incoming = Pin<Box<dyn AsyncRead>>;
type Outgoing = Pin<Box<dyn AsyncWrite>>;

/// The bytes that came and are not a whole line yet.
pub struct Receiver {
    socket: Incoming,
    bytes: Vec<u8>,
}

pub struct Sender(Outgoing);

/// Encryption that trusts what this computer trusts.
pub fn trusted_by_computer() -> Result<ClientConfig, String> {
    let words = |error: TlsError| error.to_string();
    let builder = ClientConfig::builder_with_provider(Arc::new(default_provider()));
    let builder = builder.with_safe_default_protocol_versions().map_err(words)?;
    Ok(builder.with_platform_verifier().map_err(words)?.with_no_client_auth())
}

/// Errors are in words for the person.
pub async fn connect(
    network: &Network,
    tls: fn() -> Result<ClientConfig, String>,
) -> Result<(Receiver, Sender), String> {
    let Network { host, port, .. } = network;
    let too_slow = || tr_with("{host} does not answer", &[("host", host)]);
    let connecting = TcpStream::connect((host.as_str(), *port));
    let socket = timeout(PATIENCE, connecting).await.map_err(|_| too_slow())?;
    let socket = socket.map_err(|error| match error.kind() {
        ErrorKind::ConnectionRefused => tr_with(
            "nothing answers at {server}. Is it running?",
            &[("server", &format!("{host}:{port}"))],
        ),
        _ => tr_with("no way to {host}: {error}", &[("host", host), ("error", &error)]),
    })?;
    // Without this, short lines wait for more. It is only slower when it fails.
    let _ = socket.set_nodelay(true);
    if !network.tls {
        let (incoming, outgoing) = tokio::io::split(socket);
        return Ok(halves(Box::pin(incoming), Box::pin(outgoing)));
    }
    let unsafe_way = |error: String| {
        tr_with("no safe connection to {host}: {error}", &[("host", host), ("error", &error)])
    };
    let name = ServerName::try_from(host.clone()).map_err(|error| unsafe_way(error.to_string()))?;
    let connector = TlsConnector::from(Arc::new(tls().map_err(unsafe_way)?));
    let greeting = timeout(PATIENCE, connector.connect(name, socket));
    let socket = greeting.await.map_err(|_| too_slow())?;
    let socket = socket.map_err(|error| unsafe_way(error.to_string()))?;
    let (incoming, outgoing) = tokio::io::split(socket);
    Ok(halves(Box::pin(incoming), Box::pin(outgoing)))
}

fn halves(incoming: Incoming, outgoing: Outgoing) -> (Receiver, Sender) {
    (Receiver { socket: incoming, bytes: Vec::new() }, Sender(outgoing))
}

impl Receiver {
    /// The next lines, as many as came together. It can be dropped while it waits, and loses nothing.
    pub async fn next(&mut self) -> Result<Vec<String>, String> {
        loop {
            self.bytes.reserve(CHUNK);
            match self.socket.read_buf(&mut self.bytes).await {
                Ok(0) => return Err(tr("the server closed the connection").into()),
                Ok(_) => {}
                // Many servers just hang up instead of ending the encryption.
                Err(error) if error.kind() == ErrorKind::UnexpectedEof => {
                    return Err(tr("the server closed the connection").into());
                }
                Err(error) => {
                    return Err(tr_with("the connection broke: {error}", &[("error", &error)]));
                }
            }
            let Some(end) = self.bytes.iter().rposition(|byte| *byte == b'\n') else {
                if self.bytes.len() > MAX_LINE {
                    return Err(tr("the server sends something that is not IRC").into());
                }
                continue;
            };
            let rest = self.bytes.split_off(end + 1);
            let whole = std::mem::replace(&mut self.bytes, rest);
            let lines = whole.split(|byte| matches!(byte, b'\n' | b'\r'));
            return Ok(lines.filter(|line| !line.is_empty()).map(in_letters).collect());
        }
    }
}

impl Sender {
    /// Nothing in a line can begin another one.
    pub async fn send(&mut self, line: &str) -> Result<(), String> {
        let line: String = line.chars().filter(|it| !matches!(it, '\r' | '\n' | '\0')).collect();
        let write = async {
            self.0.write_all(format!("{line}\r\n").as_bytes()).await?;
            self.0.flush().await
        };
        let result = timeout(PATIENCE, write).await;
        let result = result.map_err(|_| tr("the server does not answer any more").to_string())?;
        result.map_err(|error| tr_with("the connection broke: {error}", &[("error", &error)]))
    }

    pub async fn close(&mut self) {
        // It ends in any case when this is dropped.
        let _ = timeout(Duration::from_secs(2), self.0.shutdown()).await;
    }
}

/// Everybody writes UTF-8 today, but older programs still use the letters of Windows.
fn in_letters(line: &[u8]) -> String {
    const WINDOWS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match std::str::from_utf8(line) {
        Ok(text) => text.into(),
        Err(_) => line
            .iter()
            .map(|byte| match byte {
                0x80..=0x9f => WINDOWS[usize::from(byte - 0x80)],
                other => char::from(*other),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_letters_are_read_too() {
        assert_eq!(in_letters("señal €".as_bytes()), "señal €");
        assert_eq!(in_letters(b"se\xf1al \x80 \x93hola\x94"), "señal € “hola”");
    }
}
