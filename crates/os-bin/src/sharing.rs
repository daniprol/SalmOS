//! Lets others into this desktop: the guests of its invitations, see [`Runtime::invites`], and the person's own
//! devices, see [`crate::devices`]. Every invitation gets its secret and its link here.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;

use os_adapters::net::{Access, Asking, DesktopServer, Fetch, Identity, Link, NEARBY_PORT, People};
use os_core::{Invite, Message, OsError, Role, Scope, tr};
use os_engine::runtime::Runtime;

use crate::devices::Devices;

/// Where to share when no `--server` says it. The second one is for when somebody else has the port.
const ADDRESSES: [&str; 2] = ["quic://0.0.0.0:7070", "quic://0.0.0.0:0"];

/// Where new devices look for this computer.
pub const NEARBY: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), NEARBY_PORT);

pub struct Sharing {
    /// `None` while nobody can come.
    server: Option<DesktopServer>,
    /// The certificate that the devices know.
    identity: Identity,
    /// Where new devices look for this computer.
    nearby: SocketAddr,
    /// From `--server`. Then it goes on without any invitation.
    is_server: bool,
    /// The secrets of the invitations, by their ids.
    tokens: BTreeMap<String, String>,
    /// Who may come in now.
    accesses: Vec<Access>,
    /// The words for a new device are on the screen, or the person typed those of another computer.
    is_adding: bool,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Who was here the last time that somebody asked for [`Sharing::news`].
    people: People,
}

impl Sharing {
    /// Shares on `address` right away, or later when the person invites somebody. `wake` is called when
    /// somebody at another computer did something.
    ///
    /// `nearby` is normally [`NEARBY`].
    pub fn new(
        address: Option<&str>,
        identity: Identity,
        nearby: SocketAddr,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, OsError> {
        let mut sharing = Sharing {
            server: None,
            identity,
            nearby,
            is_server: address.is_some(),
            tokens: BTreeMap::new(),
            accesses: Vec::new(),
            is_adding: false,
            wake,
            people: People::new(),
        };
        if let Some(address) = address {
            sharing.start(&[address])?;
        }
        Ok(sharing)
    }

    /// Starts on the first of these addresses that is free.
    fn start(&mut self, addresses: &[&str]) -> Result<&mut DesktopServer, OsError> {
        let mut started = Err(OsError::Network("no address to share on".into()));
        for address in addresses {
            started = DesktopServer::start_as(address, &self.identity, Some(self.nearby));
            if started.is_ok() {
                break;
            }
        }
        let server = started?;
        let wake = self.wake.clone();
        server.on_wake(Box::new(move || wake()));
        Ok(self.server.insert(server))
    }

    /// The server that devices can use. Starts it when there is none.
    fn server_for_devices(&mut self) -> Result<&mut DesktopServer, OsError> {
        if self.server.is_none() {
            self.start(&ADDRESSES)?;
        }
        let words = tr("Devices need an encrypted connection. Start SalmOS with a quic:// address");
        let server = self.server.as_mut().filter(|server| server.is_encrypted());
        server.ok_or_else(|| OsError::Network(words.into()))
    }

    /// Lets a new device in that knows these words. Returns where this computer is, for one in another network.
    pub fn offer(&mut self, words: &str) -> Result<String, OsError> {
        let server = self.server_for_devices()?;
        server.offer(Some(words));
        let nearby = server.nearby().unwrap_or(server.address());
        self.is_adding = true;
        let address = reachable(nearby);
        let is_usual = address.port() == NEARBY_PORT;
        Ok(if is_usual { address.ip().to_string() } else { address.to_string() })
    }

    pub fn end_offer(&mut self) {
        self.is_adding = false;
        if let Some(server) = &self.server {
            server.offer(None);
        }
    }

    pub fn is_offering(&self) -> bool {
        self.server.as_ref().is_some_and(DesktopServer::is_offering)
    }

    /// Where devices find the desktop of this computer.
    pub fn port(&mut self) -> Result<u16, OsError> {
        let port = self.server_for_devices()?.address().port();
        self.is_adding = true;
        Ok(port)
    }

    /// Somebody knew the words.
    pub fn asking(&mut self) -> Option<Asking> {
        self.server.as_mut()?.asking()
    }

    /// A device wants to take something along.
    pub fn fetch(&mut self) -> Option<Fetch> {
        self.server.as_mut()?.fetch()
    }

    /// The names of the devices that are connected to this one.
    pub fn devices(&self) -> BTreeSet<String> {
        self.server.as_ref().map(DesktopServer::devices).unwrap_or_default()
    }

    /// Whether it goes on until somebody stops the program.
    pub fn is_server(&self) -> bool {
        self.is_server
    }

    /// `--server` invites to the whole desktop. Returns the two links with an explanation. Whoever has one
    /// can use it, so show them only here.
    pub fn invite_all(&mut self, runtime: &mut Runtime, devices: &Devices) -> Option<String> {
        if !self.is_server {
            return None;
        }
        runtime.share(Scope::Desktop, Role::Viewer);
        runtime.share(Scope::Desktop, Role::Editor);
        let links = self.follow(runtime, devices).join("\n");
        let how =
            "This desktop is shared. Open it on another computer with: salmos --connect '<link>'";
        Some(format!("{how}\n{links}"))
    }

    /// Lets in whom the desktop invites now and the devices, and nobody else. Returns a line for each new link.
    pub fn follow(&mut self, runtime: &mut Runtime, devices: &Devices) -> Vec<String> {
        runtime.set_guests(&self.people);
        let invites = runtime.invites().to_vec();
        match self.let_in(&invites, devices.accesses(runtime), runtime) {
            Ok(links) => {
                let new = invites.iter().filter(|it| it.link.is_none()).zip(links);
                new.map(|(invite, link)| {
                    runtime.set_link(&invite.id, link.to_string());
                    line(invite, &link)
                })
                .collect()
            }
            Err(error) => {
                self.tokens.clear();
                if !invites.is_empty() {
                    runtime.sharing_failed(&error);
                }
                Vec::new()
            }
        }
    }

    /// Returns the links of the new ones.
    fn let_in(
        &mut self,
        invites: &[Invite],
        mut accesses: Vec<Access>,
        runtime: &Runtime,
    ) -> Result<Vec<Link>, OsError> {
        self.tokens.retain(|id, _| invites.iter().any(|it| it.id == *id));
        if invites.is_empty() && accesses.is_empty() && !self.is_server && !self.is_adding {
            (self.server, self.accesses) = (None, Vec::new());
            return Ok(Vec::new());
        }
        if self.server.is_none() {
            self.start(&ADDRESSES)?;
        }
        let Some(server) = &mut self.server else { return Ok(Vec::new()) };
        if !server.is_encrypted() {
            // The devices don't come over a connection that anybody can read.
            accesses.clear();
        }
        let address = reachable(server.address()).to_string();
        let mut links = Vec::new();
        for Invite { id, scope, role, .. } in invites {
            let token = match self.tokens.get(id) {
                Some(token) => token.clone(),
                None => {
                    let token = random_token()?;
                    links.push(Link { address: address.clone(), ..server.link(&token) });
                    self.tokens.insert(id.clone(), token.clone());
                    token
                }
            };
            let (scope, title) = (scope.clone(), runtime.title_of_part(scope));
            accesses.push(Access { token, role: *role, scope, title, name: None, screen: None });
        }
        if self.accesses != accesses {
            server.set_host(&runtime.person_name());
            server.let_in(accesses.clone())?;
            self.accesses = accesses;
        }
        Ok(links)
    }

    /// What remote people did since the last time.
    pub fn received(&mut self) -> Vec<Message> {
        self.server.as_mut().map(DesktopServer::poll).unwrap_or_default()
    }

    /// Shows everybody their part of the desktop as it is now.
    pub fn publish(&mut self, runtime: &mut Runtime) -> Result<(), OsError> {
        let server = self.server.as_mut();
        server.map_or(Ok(()), |server| {
            server.publish(|part| match &part.screen {
                Some(screen) => runtime.desktop_on(screen),
                None => runtime.desktop_for(&part.scope),
            })
        })
    }

    /// One line for everybody who came or left since the last time.
    pub fn news(&mut self) -> Vec<String> {
        let people = self.server.as_ref().map(DesktopServer::people).unwrap_or_default();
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

fn line(invite: &Invite, link: &Link) -> String {
    let what = match &invite.scope {
        Scope::Desktop => String::new(),
        Scope::Space { id } | Scope::Window { id } => format!(" ({id})"),
    };
    match invite.role {
        Role::Viewer => format!("To watch{what}:  {link}"),
        Role::Editor | Role::Owner => format!("To use it{what}: {link}"),
    }
}

/// 128 bits from the random number generator of the operating system.
fn random_token() -> Result<String, OsError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| OsError::Invalid(format!("no random numbers: {error}")))?;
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
    use std::path::Path;

    use os_adapters::net::{DeviceKeys, NetworkTransport, RemoteDesktop};
    use os_core::{Actor, InMemoryEventStore, OsError, UiNode};
    use os_engine::apps;
    use os_engine::registry::Registry;
    use os_engine::runtime::RuntimeConfig;
    use serde_json::json;

    use super::*;

    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

    fn desktop(folder: &tempfile::TempDir) -> Runtime {
        let mut registry = Registry::new();
        apps::add_built_in(&mut registry);
        let store = Box::new(InMemoryEventStore::default());
        let config = RuntimeConfig::bare(folder.path(), store, registry);
        let mut runtime = Runtime::new(config).unwrap();
        for app in ["files", "history"] {
            send(&mut runtime, "desktop", "os.open", json!({ "app": app })).unwrap();
        }
        runtime
    }

    fn send(
        runtime: &mut Runtime,
        window: &str,
        msg_type: &str,
        payload: serde_json::Value,
    ) -> Result<(), OsError> {
        runtime.dispatch(Message::new(Actor::Human, window, msg_type, payload))
    }

    const HERE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

    fn sharing(address: Option<&str>) -> (Sharing, Devices) {
        let keys = DeviceKeys::open(Path::new("no such folder/devices.json")).unwrap();
        let devices = Devices::new(keys, Arc::new(|| {})).unwrap();
        (Sharing::new(address, devices.identity(), HERE, Arc::new(|| {})).unwrap(), devices)
    }

    #[test]
    fn the_links_have_different_secrets_and_a_real_address() {
        for address in ["0.0.0.0:0", "quic://0.0.0.0:0"] {
            let folder = tempfile::tempdir().unwrap();
            let (mut sharing, devices) = sharing(Some(address));
            let invitation = sharing.invite_all(&mut desktop(&folder), &devices).unwrap();
            let links: Vec<Link> =
                invitation.split_whitespace().filter_map(|word| word.parse().ok()).collect();
            let [to_watch, to_use] = &links[..] else { panic!("{invitation}") };
            assert_eq!(to_watch.token.len(), 32);
            assert_ne!(to_watch.token, to_use.token);
            assert!(!invitation.contains("0.0.0.0"), "{invitation}");
        }
    }

    #[test]
    fn a_shared_window_starts_the_network_and_its_end_stops_it() {
        let folder = tempfile::tempdir().unwrap();
        let mut runtime = desktop(&folder);
        let (mut sharing, devices) = sharing(None);
        assert!(sharing.follow(&mut runtime, &devices).is_empty() && sharing.server.is_none());

        send(&mut runtime, "files", "os.share", json!({ "role": "viewer" })).unwrap();
        assert_eq!(sharing.follow(&mut runtime, &devices).len(), 1);
        sharing.publish(&mut runtime).unwrap();
        let link = runtime.invites()[0].link.clone().unwrap();
        // The address is one of this computer in its network, which a test may not have.
        let port = sharing.server.as_ref().unwrap().address().port();
        let link: Link = link.parse().unwrap();
        let link = Link { address: format!("127.0.0.1:{port}"), ..link };

        let transport = NetworkTransport::connect(&link, "ana").unwrap();
        let (sender, woke) = std::sync::mpsc::channel();
        transport.on_wake(Box::new(move || {
            let _ = sender.send(());
        }));
        let mut ana = RemoteDesktop::new(Box::new(transport)).unwrap();
        while !ana.poll().unwrap() {
            woke.recv_timeout(PATIENCE).unwrap();
        }
        let windows: Vec<_> = ana.desktop().windows.iter().filter_map(UiNode::id).collect();
        assert_eq!(windows, ["files"]);

        send(&mut runtime, "files", "os.close", json!({})).unwrap();
        assert!(runtime.invites().is_empty());
        sharing.follow(&mut runtime, &devices);
        assert!(sharing.server.is_none());
        while ana.poll().is_ok() {
            woke.recv_timeout(PATIENCE).unwrap();
        }
    }
}
