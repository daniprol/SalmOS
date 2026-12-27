//! What a client does when the wrong computer answers.

use std::sync::Arc;

use quinn::rustls::crypto::aws_lc_rs::sign::any_supported_type;
use quinn::rustls::server::{ClientHello, ResolvesServerCert};
use quinn::rustls::sign::CertifiedKey;

use super::*;

/// Lets a client with this fingerprint try to connect, and returns why it can't.
async fn problem_with(listener: &Endpoint, fingerprint: &str) -> String {
    let address = listener.local_addr().unwrap().to_string();
    let host = async { accept(listener.accept().await.unwrap(), 1_000).await.is_err() };
    let (client, host_failed) = tokio::join!(connect(&address, fingerprint, 1_000), host);
    assert!(host_failed);
    client.err().expect("the client trusts the wrong host")
}

#[tokio::test]
async fn another_certificate_is_refused() {
    let listener = Listener::bind("127.0.0.1:0", &new_identity().unwrap()).unwrap();
    let problem = problem_with(&listener.endpoint, &"0a".repeat(32)).await;
    assert_eq!(problem, NOT_THE_HOST);
}

#[derive(Debug)]
struct Impostor(Arc<CertifiedKey>);

impl ResolvesServerCert for Impostor {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

#[tokio::test]
async fn a_copy_of_the_certificate_is_worth_nothing_without_its_key() {
    let real = rcgen::generate_simple_self_signed([HOST_NAME.to_string()]).unwrap();
    let other_key = rcgen::KeyPair::generate().unwrap().serialize_der();
    let other_key = any_supported_type(&PrivateKeyDer::Pkcs8(other_key.into())).unwrap();
    let copy = CertifiedKey::new(vec![real.cert.der().clone()], other_key);
    let mut tls = rustls::ServerConfig::builder_with_provider(default_provider().into())
        .with_protocol_versions(&[&TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Impostor(copy.into())));
    tls.alpn_protocols = vec![PROTOCOL.into()];
    let listener = listen("127.0.0.1:0", tls).unwrap();
    let problem = problem_with(&listener, &fingerprint(real.cert.der())).await;
    assert!(problem.contains("BadSignature"), "{problem}");
}
