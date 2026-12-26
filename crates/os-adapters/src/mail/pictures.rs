//! Gets the pictures of a letter that are on websites, when the person wants to see them. The browser that
//! draws the letter has no network, and gets them as a part of the page.
//!
//! A letter comes from anybody, so none of its addresses may lead into the network of the person: not by
//! its name, and not by the address that the name turns out to have when the connection opens.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ureq::Agent;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::http::header::{ACCEPT, LOCATION, USER_AGENT};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use url::{Host, Url};

use super::letters::original::picture_data;
use crate::http::certificates;

/// What isn't here by then is missing in the picture.
const PATIENCE: Duration = Duration::from_secs(15);
const AT_ONCE: usize = 8;
const MOST_PICTURES: usize = 300;
const MOST_BYTES: u64 = 10 << 20;
/// For all pictures of a letter.
const MOST_BYTES_OF_ALL: usize = 30 << 20;
const MOST_REDIRECTS: usize = 5;

/// The pictures at these addresses, as `data:` addresses. Those that can't be loaded are not in it.
pub fn load(wanted: HashSet<String>) -> HashMap<String, String> {
    load_with(&agent(Agent::config_builder().build()), wanted, &is_public)
}

pub(super) fn load_with(
    agent: &Agent,
    wanted: HashSet<String>,
    may_ask: &(dyn Fn(&Url) -> bool + Sync),
) -> HashMap<String, String> {
    let until = Instant::now() + PATIENCE;
    let wanted = Mutex::new(wanted.into_iter().take(MOST_PICTURES).collect::<Vec<String>>());
    let found: Mutex<(HashMap<String, String>, usize)> = Mutex::default();
    thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                loop {
                    let next = wanted.lock().unwrap_or_else(PoisonError::into_inner).pop();
                    let Some(address) = next else { return };
                    let Some(bytes) = get(agent, &address, until, may_ask) else { continue };
                    let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(data) = picture_data(&bytes)
                        && found.1 + bytes.len() <= MOST_BYTES_OF_ALL
                    {
                        found.1 += bytes.len();
                        found.0.insert(address, data);
                    }
                }
            });
        }
    });
    found.into_inner().unwrap_or_else(PoisonError::into_inner).0
}

/// A client that only connects to public addresses, whatever a name turns out to be.
fn agent(settings: Config) -> Agent {
    Agent::with_parts(settings, DefaultConnector::default(), PublicOnly::default())
}

/// The request says nothing about the person or this program. A picture that isn't there is no problem
/// worth a word.
fn get(
    agent: &Agent,
    address: &str,
    until: Instant,
    may_ask: &(dyn Fn(&Url) -> bool + Sync),
) -> Option<Vec<u8>> {
    let mut url = Url::parse(address).ok()?;
    for _ in 0..=MOST_REDIRECTS {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || !may_ask(&url) {
            return None;
        }
        let request = agent
            .get(url.as_str())
            .header(USER_AGENT, "Mozilla/5.0")
            .header(ACCEPT, "image/webp,image/png,image/jpeg,image/gif,image/*;q=0.5");
        let request = request.config().tls_config(certificates()).max_redirects(0);
        let mut answer = request.timeout_global(Some(left)).build().call().ok()?;
        if !answer.status().is_redirection() {
            return answer.body_mut().with_config().limit(MOST_BYTES).read_to_vec().ok();
        }
        let next = answer.headers().get(LOCATION)?.to_str().ok()?;
        url = url.join(next).ok()?;
    }
    None
}

/// Finds the address of a name, and forgets the ones in the network of the person.
#[derive(Debug, Default)]
struct PublicOnly(DefaultResolver);

impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        // The proxy of a company is in its own network. It finds the address of the others itself.
        if config.proxy().is_some_and(|proxy| proxy.uri() == uri) {
            return Ok(found);
        }
        let mut public = self.empty();
        for address in found.iter().filter(|it| is_public_address(it.ip())) {
            public.push(*address);
        }
        if public.is_empty() { Err(ureq::Error::HostNotFound) } else { Ok(public) }
    }
}

/// Whether the address of a picture looks like a website.
fn is_public(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_lowercase();
            name.contains('.')
                && ![".localhost", ".local", ".internal", ".lan", ".home.arpa"]
                    .iter()
                    .any(|it| name.ends_with(it))
        }
        Some(Host::Ipv4(address)) => is_public_address(address.into()),
        // Nobody has pictures there.
        Some(Host::Ipv6(_)) | None => false,
    }
}

fn is_public_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(it) => {
            let [first, second, third, _] = it.octets();
            let is_shared = first == 100 && second & 0xc0 == 64;
            let is_for_tests = first == 198 && second & 0xfe == 18;
            !(it.is_private() || it.is_loopback() || it.is_link_local() || it.is_unspecified())
                && !(is_shared || is_for_tests || (first, second, third) == (192, 0, 0))
                && (1..224).contains(&first)
        }
        IpAddr::V6(it) => {
            let parts = it.segments();
            let [.., high, low] = parts;
            let inner = Ipv4Addr::from((u32::from(high) << 16) | u32::from(low));
            match parts {
                // How a network without IPv4 reaches the old addresses.
                [0x64, 0xff9b, 0, 0, 0, 0, ..] => is_public_address(inner.into()),
                // Tunnels, which can lead to any old address.
                [0x2002, ..] | [0x2001, 0, ..] => false,
                [first, ..] => first & 0xe000 == 0x2000,
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A client for the servers of the tests, which are on this computer.
    pub fn any_address() -> Agent {
        Agent::config_builder().proxy(None).build().new_agent()
    }

    #[test]
    fn a_name_that_leads_into_the_own_network_is_not_asked() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let own = agent(Agent::config_builder().proxy(None).build());
        for name in ["localhost", "127.0.0.1"] {
            let wanted = HashSet::from([format!("http://{name}:{port}/a.png")]);
            assert_eq!(load_with(&own, wanted, &|_| true), HashMap::new());
        }
        assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }

    #[test]
    fn only_websites_have_pictures() {
        for (url, expected) in [
            ("https://a.example/x", true),
            ("http://93.184.215.14/x", true),
            ("https://router/x", false),
            ("https://nas.local/x", false),
            ("https://nas.lan./x", false),
            ("http://192.168.1.1/x", false),
            ("http://2130706433/x", false),
            ("http://[::1]/x", false),
            ("file:///etc/passwd", false),
        ] {
            assert_eq!(is_public(&Url::parse(url).unwrap()), expected, "{url}");
        }
        for (address, expected) in [
            ("8.8.8.8", true),
            ("0.0.0.0", false),
            ("10.1.2.3", false),
            ("100.64.0.1", false),
            ("127.0.0.53", false),
            ("169.254.169.254", false),
            ("172.31.0.1", false),
            ("192.168.0.1", false),
            ("255.255.255.255", false),
            ("2606:4700::1111", true),
            ("::1", false),
            ("::", false),
            ("::ffff:127.0.0.1", false),
            ("fe80::1", false),
            ("fd00::1", false),
            ("2002:7f00:1::", false),
            ("64:ff9b::7f00:1", false),
            ("64:ff9b::808:808", true),
        ] {
            assert_eq!(is_public_address(address.parse().unwrap()), expected, "{address}");
        }
    }
}
