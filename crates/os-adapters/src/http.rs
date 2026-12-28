//! What every connection to a server of somebody else shares: the providers of language models and the
//! outside services.

use os_core::tr_with;
use std::io::ErrorKind;
use std::net::IpAddr;

use ureq::Agent;
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig};

/// The longest text of a server that a person has to read. A proxy may answer with a whole web page.
const MAX_ERROR_CHARS: usize = 400;

/// The text of a server for a person: without the secrets first, because some servers repeat them, and then short.
pub fn without_secrets(text: &str, secrets: &[&str]) -> String {
    let mut text = text.to_string();
    for secret in secrets {
        if !secret.is_empty() {
            text = text.replace(secret, "(hidden)");
        }
    }
    text.chars().take(MAX_ERROR_CHARS).collect()
}

/// A client for the server at `url`. An answer with an error is an answer like any other.
pub fn client(url: &str) -> Agent {
    let mut settings = Agent::config_builder()
        .tls_config(certificates())
        .http_status_as_error(false)
        // A redirect could send the key to somebody else.
        .max_redirects(0);
    if is_this_computer(url) {
        settings = settings.proxy(None);
    }
    settings.build().new_agent()
}

/// The certificates of the computer, because a company can have its own.
pub fn certificates() -> TlsConfig {
    TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build()
}

/// A server on this computer is not reachable through the proxy of the company.
pub fn is_this_computer(url: &str) -> bool {
    let uri = url.parse::<Uri>().unwrap_or_default();
    matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// A server on this computer or in the same house, where many have no certificate.
pub fn is_near(url: &str) -> bool {
    let uri = url.parse::<Uri>().unwrap_or_default();
    let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
    is_this_computer(url)
        || host.ends_with(".local")
        || match host.parse() {
            Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
            Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
            Err(_) => false,
        }
}

/// Why there is no answer, in words for the person.
pub fn no_answer(url: &str, error: &ureq::Error) -> String {
    let uri = url.parse::<Uri>().unwrap_or_default();
    let server = uri.authority().map_or(url, |server| server.as_str());
    match error {
        ureq::Error::HostNotFound => {
            tr_with("{server} was not found. Is this computer online?", &[("server", &server)])
        }
        error if is_refused(error) => {
            tr_with("nothing answers at {server}. Is it running?", &[("server", &server)])
        }
        error => tr_with("no answer from {url}: {error}", &[("url", &url), ("error", &error)]),
    }
}

/// Whether the server certainly heard nothing.
pub fn is_unheard(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::HostNotFound) || is_refused(error)
}

/// Nobody listens at that address, so nobody got the question.
fn is_refused(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Io(error) if error.kind() == ErrorKind::ConnectionRefused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_servers_on_this_computer_skip_the_proxy() {
        for url in ["http://localhost:11434/v1", "http://127.0.0.1:1234", "http://[::1]:80"] {
            assert!(is_this_computer(url), "{url}");
        }
        for url in ["https://api.anthropic.com", "http://localhost.evil.com", "not a url"] {
            assert!(!is_this_computer(url), "{url}");
        }
    }
}
