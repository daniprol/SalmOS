//! The secret link to a shared desktop: how to reach the host, and what to show it.
//!
//! ```text
//! ws://192.168.1.20:7070/?token=5f3c...
//! quic://192.168.1.20:7070/?token=5f3c...#cert=9b01...
//! ```

use std::fmt;
use std::str::FromStr;

use os_core::OsError;

/// How packets travel. The packets and the rules are the same for both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// WebSocket, over TCP. Not encrypted, but any tunnel can carry it.
    WebSocket,
    /// QUIC, over UDP. Always encrypted.
    Quic,
}

/// Whoever has the text of a link can use it, so it must not end up in an error or a log.
#[derive(Clone, PartialEq, Eq)]
pub struct Link {
    pub protocol: Protocol,
    /// Such as `192.168.1.20:7070`.
    pub address: String,
    /// The secret that decides the role.
    pub token: String,
    /// With QUIC: the fingerprint of the host's certificate, so that nobody else can pretend to
    /// be the host. Empty with WebSocket.
    pub certificate: String,
}

impl Protocol {
    fn scheme(self) -> &'static str {
        match self {
            Protocol::WebSocket => "ws://",
            Protocol::Quic => "quic://",
        }
    }

    /// Splits `quic://host:7070` into the protocol and the rest. `None` without a known protocol.
    pub fn split(text: &str) -> Option<(Protocol, &str)> {
        [Protocol::WebSocket, Protocol::Quic]
            .into_iter()
            .find_map(|protocol| Some((protocol, text.strip_prefix(protocol.scheme())?)))
    }
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}/?token={}", self.protocol.scheme(), self.address, self.token)?;
        match self.protocol {
            Protocol::WebSocket => Ok(()),
            Protocol::Quic => write!(f, "#cert={}", self.certificate),
        }
    }
}

impl FromStr for Link {
    type Err = OsError;

    fn from_str(text: &str) -> Result<Self, OsError> {
        let invalid = |problem: &str| OsError::Invalid(problem.into());
        let form = "the link must look like ws://host:7070/?token=... or \
                    quic://host:7070/?token=...#cert=...";
        let (protocol, rest) = Protocol::split(text).ok_or_else(|| invalid(form))?;
        let (address, secrets) = rest.split_once("?token=").ok_or_else(|| invalid(form))?;
        let (token, certificate) = secrets.split_once("#cert=").unwrap_or((secrets, ""));
        let address = address.trim_end_matches('/');
        if address.is_empty() || token.is_empty() {
            return Err(invalid(form));
        }
        let is_fingerprint =
            certificate.len() == 64 && certificate.bytes().all(|byte| byte.is_ascii_hexdigit());
        if protocol == Protocol::Quic && !is_fingerprint {
            return Err(invalid(
                "the end of the link is missing. It has #cert= and then 64 letters and digits",
            ));
        }
        Ok(Link {
            protocol,
            address: address.into(),
            token: token.into(),
            certificate: certificate.to_ascii_lowercase(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_has_an_address_and_a_secret() {
        let cert = "0a".repeat(32);
        let quic = format!("quic://[::1]:7070/?token=ab#cert={cert}");
        for text in ["ws://pc:7070/?token=ab", &quic] {
            let link: Link = text.parse().unwrap();
            assert_eq!(link.token, "ab");
            assert_eq!(link.to_string(), text);
        }
        assert_eq!(quic.parse::<Link>().unwrap().address, "[::1]:7070");
        assert_eq!(quic.parse::<Link>().unwrap().certificate, cert);
    }

    #[test]
    fn a_link_that_lost_a_part_is_an_error_without_the_secret() {
        for text in [
            "ws://pc:7070",
            "ws://pc:7070/?token=",
            "ws:///?token=secret",
            "http://pc/?token=secret",
            "quic://pc:7070/?token=secret",
            "quic://pc:7070/?token=secret#cert=0a0a",
        ] {
            let error = text.parse::<Link>().err().unwrap().to_string();
            assert!(!error.contains("secret"), "{text}: {error}");
        }
    }
}
