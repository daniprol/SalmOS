//! Packets over QUIC: one line of text each, in one stream. QUIC is always encrypted with TLS.
//!
//! The host has a certificate of its own, and its fingerprint is in the links. It is a new one each time that
//! it starts to share, unless the person has added devices: those know it for good, see `device_keys`. A client
//! accepts that certificate and no other, and sends its token only after that. So nobody on the way can read along
//! or pretend to be the host, and no authority is needed.
//!
//! QUIC could send the first packets before the handshake (0-RTT). It is off on both sides,
//! because somebody could record such packets and repeat a click.

use std::io;
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures_util::{SinkExt, StreamExt};
use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use quinn::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use quinn::rustls::crypto::{CryptoProvider, aws_lc_rs::default_provider, verify_tls13_signature};
use quinn::rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use quinn::rustls::version::TLS13;
use quinn::rustls::{self, DigitallySignedStruct, SignatureScheme};
use quinn::{Connection, ConnectionError, Endpoint, Incoming, RecvStream, SendStream, VarInt};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Utf8Bytes;
use tokio_util::codec::{FramedRead, FramedWrite, LinesCodec};

use super::connection::SHARING_STOPPED;
use super::device_keys::Identity;
use super::wire::Ended;

#[cfg(test)]
mod tests;

/// Both sides name the protocol, so that another QUIC program is not mistaken for SalmOS.
const PROTOCOL: &[u8] = b"salmos";
/// TLS wants a name in the certificate. The fingerprint is what counts.
const HOST_NAME: &str = "salmos";
/// UDP doesn't tell when the other computer is gone. After this silence it counts as gone.
const SILENCE: Duration = Duration::from_secs(20);
const KEEP_ALIVE: Duration = Duration::from_secs(5);
/// How long the clients get to hear that sharing stopped.
const STOP_TIMEOUT: Duration = Duration::from_secs(1);
/// QUIC closes with a number. SalmOS uses only the text next to it.
const CLOSED: VarInt = VarInt::from_u32(0);

pub(super) struct Listener {
    pub endpoint: Endpoint,
    pub fingerprint: String,
}

pub(super) struct Sender {
    lines: FramedWrite<SendStream, LinesCodec>,
    connection: Connection,
}

pub(super) struct Receiver {
    lines: FramedRead<RecvStream, LinesCodec>,
    connection: Connection,
}

impl Listener {
    pub fn bind(address: &str, identity: &Identity) -> io::Result<Self> {
        let key = PrivateKeyDer::Pkcs8(from_base64(&identity.key)?.into());
        let certificate = CertificateDer::from(from_base64(&identity.certificate)?);
        let fingerprint = fingerprint(&certificate);
        let mut tls = rustls::ServerConfig::builder_with_provider(default_provider().into())
            .with_protocol_versions(&[&TLS13])
            .map_err(io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key)
            .map_err(io::Error::other)?;
        tls.alpn_protocols = vec![PROTOCOL.into()];
        let endpoint = listen(address, tls)?;
        Ok(Listener { endpoint, fingerprint })
    }

    pub async fn stop(self) {
        self.endpoint.close(CLOSED, SHARING_STOPPED.as_bytes());
        // A client that is gone doesn't answer, and then it doesn't have to know.
        let _ = timeout(STOP_TIMEOUT, self.endpoint.wait_idle()).await;
    }
}

fn listen(address: &str, tls: rustls::ServerConfig) -> io::Result<Endpoint> {
    let tls = QuicServerConfig::try_from(tls).map_err(io::Error::other)?;
    let mut config = quinn::ServerConfig::with_crypto(Arc::new(tls));
    config.transport_config(transport()?);
    let socket = UdpSocket::bind(address)?;
    let runtime = Arc::new(quinn::TokioRuntime);
    Endpoint::new(quinn::EndpointConfig::default(), Some(config), socket, runtime)
}

fn transport() -> io::Result<Arc<quinn::TransportConfig>> {
    let mut transport = quinn::TransportConfig::default();
    transport
        .max_idle_timeout(Some(SILENCE.try_into().map_err(io::Error::other)?))
        .keep_alive_interval(Some(KEEP_ALIVE))
        .max_concurrent_bidi_streams(1u8.into())
        .max_concurrent_uni_streams(0u8.into())
        .datagram_receive_buffer_size(None);
    Ok(Arc::new(transport))
}

pub(super) async fn accept(
    incoming: Incoming,
    max_packet: usize,
) -> Result<(Sender, Receiver), String> {
    let connection = incoming.await.map_err(|error| error.to_string())?;
    let (sender, receiver) = connection.accept_bi().await.map_err(|error| error.to_string())?;
    Ok(halves(connection, sender, receiver, max_packet))
}

/// Connects to the host whose certificate has this fingerprint.
pub(super) async fn connect(
    address: &str,
    fingerprint: &str,
    max_packet: usize,
) -> Result<(Sender, Receiver), String> {
    let config = client_config(fingerprint).map_err(|error| error.to_string())?;
    let addresses = tokio::net::lookup_host(address).await.map_err(|error| error.to_string())?;
    // UDP can't tell which address of a computer works, and links have IPv4 ones.
    let address =
        addresses.min_by_key(|address| address.is_ipv6()).ok_or("this computer has no address")?;
    let any = if address.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
    let any = any.parse().map_err(|_| "no free port")?;
    let endpoint = Endpoint::client(any).map_err(|error| error.to_string())?;
    let connecting = endpoint.connect_with(config, address, HOST_NAME);
    let connection = connecting.map_err(|error| error.to_string())?.await.map_err(in_words)?;
    let (sender, receiver) = connection.open_bi().await.map_err(|error| error.to_string())?;
    Ok(halves(connection, sender, receiver, max_packet))
}

fn client_config(fingerprint: &str) -> io::Result<quinn::ClientConfig> {
    let provider = Arc::new(default_provider());
    let only_the_host = OnlyTheHost { fingerprint: fingerprint.into(), provider: provider.clone() };
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&TLS13])
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(only_the_host))
        .with_no_client_auth();
    tls.alpn_protocols = vec![PROTOCOL.into()];
    let tls = QuicClientConfig::try_from(tls).map_err(io::Error::other)?;
    let mut config = quinn::ClientConfig::new(Arc::new(tls));
    config.transport_config(transport()?);
    Ok(config)
}

/// Why connecting failed, without the numbers of TLS where the reason is known.
fn in_words(error: ConnectionError) -> String {
    match error {
        ConnectionError::TransportError(error) if error.reason.contains(NOT_THE_HOST) => {
            NOT_THE_HOST.into()
        }
        ConnectionError::TimedOut => "no answer".into(),
        error => error.to_string(),
    }
}

fn halves(
    connection: Connection,
    sender: SendStream,
    receiver: RecvStream,
    max_packet: usize,
) -> (Sender, Receiver) {
    let lines = LinesCodec::new_with_max_length(max_packet);
    let sender =
        Sender { lines: FramedWrite::new(sender, lines.clone()), connection: connection.clone() };
    (sender, Receiver { lines: FramedRead::new(receiver, lines), connection })
}

impl Receiver {
    /// Where the other computer is.
    pub fn place(&self) -> std::net::IpAddr {
        self.connection.remote_address().ip()
    }
}

impl Sender {
    /// A packet is one line: `serde_json` adds no line breaks, and writes those in a text as `\n`.
    pub async fn send(&mut self, packet: Utf8Bytes) -> Result<(), ()> {
        self.lines.send(packet).await.map_err(|_| ())
    }

    pub fn say_goodbye(self, reason: &'static str) {
        self.connection.close(CLOSED, reason.as_bytes());
    }

    /// Ends the stream. The host reads up to there and closes the connection.
    pub async fn leave(mut self) {
        // The program doesn't listen any more, so it doesn't matter whether this works.
        let _ = SinkExt::<Utf8Bytes>::close(&mut self.lines).await;
        self.connection.closed().await;
    }
}

impl Receiver {
    pub async fn next(&mut self) -> Result<Utf8Bytes, Ended> {
        let problem = match self.lines.next().await {
            Some(Ok(packet)) => return Ok(packet.into()),
            Some(Err(error)) => Ended::Failed(error.to_string()),
            None => Ended::Closed(String::new()),
        };
        Err(match self.connection.close_reason() {
            Some(ConnectionError::ApplicationClosed(close)) => {
                Ended::Closed(String::from_utf8_lossy(&close.reason).into())
            }
            _ => problem,
        })
    }
}

/// A new certificate for a host.
pub(super) fn new_identity() -> io::Result<Identity> {
    let made = rcgen::generate_simple_self_signed([HOST_NAME.to_string()]);
    let made = made.map_err(io::Error::other)?;
    let key = BASE64.encode(made.signing_key.serialize_der());
    Ok(Identity { certificate: BASE64.encode(made.cert.der()), key })
}

pub(super) fn fingerprint_of(identity: &Identity) -> io::Result<String> {
    Ok(fingerprint(&from_base64(&identity.certificate)?.into()))
}

fn from_base64(text: &str) -> io::Result<Vec<u8>> {
    BASE64.decode(text).map_err(io::Error::other)
}

/// The SHA-256 of the certificate.
fn fingerprint(certificate: &CertificateDer<'_>) -> String {
    let hash = digest(&SHA256, certificate);
    hash.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

const NOT_THE_HOST: &str = "another computer answered than the one that made this link";

/// Accepts one certificate. The usual checks ask an authority who owns a name, but the link
/// already says exactly which certificate is right. TLS also checks that the host has its key.
#[derive(Debug)]
struct OnlyTheHost {
    fingerprint: String,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for OnlyTheHost {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if fingerprint(certificate) == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(NOT_THE_HOST.into()))
        }
    }

    /// Anybody can get a copy of the certificate. Only the host can sign with its key.
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signature, algorithms)
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("QUIC needs TLS 1.3".into()))
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}
