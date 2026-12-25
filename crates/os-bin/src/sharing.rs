//! `--server`: lets people on other computers see or use this desktop.

use std::fs::File;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use os_adapters::net::{DesktopServer, Link, People, Wake};
use os_core::{Desktop, Message, OsError, Role};

pub struct Sharing {
    server: DesktopServer,
    /// Who was here the last time that somebody asked for [`Sharing::news`].
    people: People,
}

impl Sharing {
    /// Shares the desktop on `address`, with new secret links.
    pub fn start(address: &str) -> Result<Self, OsError> {
        let server = DesktopServer::start(address, &random_token()?, &random_token()?)?;
        Ok(Sharing { server, people: People::new() })
    }

    /// The two links, with an explanation. Whoever has one can use it, so show them only here.
    pub fn invitation(&self) -> String {
        let address = reachable(self.server.address()).to_string();
        let link = |role| Link { address: address.clone(), ..self.server.link(role) };
        format!(
            "This desktop is shared. Open it on another computer with: salmos --connect '<link>'\n\
             To watch:  {}\nTo use it: {}",
            link(Role::Viewer),
            link(Role::Editor)
        )
    }

    pub fn on_wake(&self, wake: Wake) {
        self.server.on_wake(wake);
    }

    /// What remote people did since the last time.
    pub fn received(&mut self) -> Vec<Message> {
        self.server.poll()
    }

    pub fn publish(&mut self, desktop: &Desktop) -> Result<(), OsError> {
        self.server.publish(desktop)
    }

    /// One line for everybody who came or left since the last time.
    pub fn news(&mut self) -> Vec<String> {
        let people = self.server.people();
        let came = people.keys().filter(|name| !self.people.contains_key(*name));
        let left = self.people.keys().filter(|name| !people.contains_key(*name));
        let news = came.map(|name| format!("{name} is here"));
        let news = news.chain(left.map(|name| format!("{name} left"))).collect();
        self.people = people;
        news
    }

    /// The remote people, and the window that each of them looks at, as of the last news.
    #[cfg(feature = "gui")]
    pub fn people(&self) -> &People {
        &self.people
    }
}

/// 128 bits from the random number generator of the operating system.
fn random_token() -> Result<String, OsError> {
    let mut bytes = [0; 16];
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| OsError::File(format!("/dev/urandom: {error}")))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// `0.0.0.0` means all networks of this computer. A link needs a real address in one of them.
fn reachable(address: SocketAddr) -> SocketAddr {
    if !address.ip().is_unspecified() {
        return address;
    }
    let ip = local_ip().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    SocketAddr::new(ip, address.port())
}

/// Asks the system which of its addresses it would use to reach another network. Connecting a
/// UDP socket sends nothing.
fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_links_have_different_secrets_and_a_real_address() {
        for address in ["0.0.0.0:0", "quic://0.0.0.0:0"] {
            let invitation = Sharing::start(address).unwrap().invitation();
            let links: Vec<Link> =
                invitation.split_whitespace().filter_map(|word| word.parse().ok()).collect();
            let [to_watch, to_use] = &links[..] else { panic!("{invitation}") };
            assert_eq!(to_watch.token.len(), 32);
            assert_ne!(to_watch.token, to_use.token);
            assert!(!invitation.contains("0.0.0.0"), "{invitation}");
        }
    }
}
