//! The network behind the invitations of the desktop, see [`Runtime::invites`]: `--server`, or the button Share
//! in a window. Here every invitation gets its secret, and its link.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;

use os_adapters::net::{Access, DesktopServer, Link, People, Wake};
use os_core::{Invite, Message, OsError, Role, Scope};
use os_engine::runtime::Runtime;

/// Where to share when no `--server` says it. The second one is for when somebody else has the port.
const ADDRESSES: [&str; 2] = ["quic://0.0.0.0:7070", "quic://0.0.0.0:0"];

pub struct Sharing {
    /// `None` while nobody is invited.
    server: Option<DesktopServer>,
    /// From `--server`. Then it goes on without any invitation.
    is_server: bool,
    /// The secrets of the invitations, by their ids.
    tokens: BTreeMap<String, String>,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Who was here the last time that somebody asked for [`Sharing::news`].
    people: People,
}

impl Sharing {
    /// Shares on `address` right away, or later when the person invites somebody. `wake` is called when
    /// somebody at another computer did something.
    pub fn new(address: Option<&str>, wake: Wake) -> Result<Self, OsError> {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::from(wake);
        let server = address.map(|address| start(&[address], &wake)).transpose()?;
        let (tokens, people) = (BTreeMap::new(), People::new());
        Ok(Sharing { is_server: server.is_some(), server, tokens, wake, people })
    }

    /// Whether it goes on until somebody stops the program.
    pub fn is_server(&self) -> bool {
        self.is_server
    }

    /// `--server` invites to the whole desktop. Returns the two links with an explanation. Whoever has one
    /// can use it, so show them only here.
    pub fn invite_all(&mut self, runtime: &mut Runtime) -> Option<String> {
        if !self.is_server {
            return None;
        }
        runtime.share(Scope::Desktop, Role::Viewer);
        runtime.share(Scope::Desktop, Role::Editor);
        let links = self.follow(runtime).join("\n");
        let how =
            "This desktop is shared. Open it on another computer with: salmos --connect '<link>'";
        Some(format!("{how}\n{links}"))
    }

    /// Lets in whom the desktop invites now, and nobody else. Returns a line for each new link.
    pub fn follow(&mut self, runtime: &mut Runtime) -> Vec<String> {
        runtime.set_guests(&self.people);
        let invites = runtime.invites().to_vec();
        if invites.iter().map(|it| &it.id).eq(self.tokens.keys()) {
            return Vec::new();
        }
        match self.let_in(&invites, runtime) {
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
                runtime.sharing_failed(&error);
                Vec::new()
            }
        }
    }

    /// Returns the links of the new ones.
    fn let_in(&mut self, invites: &[Invite], runtime: &Runtime) -> Result<Vec<Link>, OsError> {
        self.tokens.retain(|id, _| invites.iter().any(|it| it.id == *id));
        if invites.is_empty() && !self.is_server {
            self.server = None;
            return Ok(Vec::new());
        }
        let server = match &mut self.server {
            Some(server) => server,
            none => none.insert(start(&ADDRESSES, &self.wake)?),
        };
        server.set_host(&runtime.person_name());
        let address = reachable(server.address()).to_string();
        let (mut accesses, mut links) = (Vec::new(), Vec::new());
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
            accesses.push(Access { token, role: *role, scope, title, name: None });
        }
        server.let_in(accesses)?;
        Ok(links)
    }

    /// What remote people did since the last time.
    pub fn received(&mut self) -> Vec<Message> {
        self.server.as_mut().map(DesktopServer::poll).unwrap_or_default()
    }

    /// Shows everybody their part of the desktop as it is now.
    pub fn publish(&mut self, runtime: &mut Runtime) -> Result<(), OsError> {
        let server = self.server.as_mut();
        server.map_or(Ok(()), |server| server.publish(|scope| runtime.desktop_for(scope)))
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

/// Starts on the first of these addresses that is free.
fn start(addresses: &[&str], wake: &Arc<dyn Fn() + Send + Sync>) -> Result<DesktopServer, OsError> {
    let mut started = Err(OsError::Network("no address to share on".into()));
    for address in addresses {
        started = DesktopServer::start(address);
        if started.is_ok() {
            break;
        }
    }
    let server = started?;
    let wake = wake.clone();
    server.on_wake(Box::new(move || wake()));
    Ok(server)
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
    use os_adapters::net::{NetworkTransport, RemoteDesktop};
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

    #[test]
    fn the_links_have_different_secrets_and_a_real_address() {
        for address in ["0.0.0.0:0", "quic://0.0.0.0:0"] {
            let folder = tempfile::tempdir().unwrap();
            let mut sharing = Sharing::new(Some(address), Box::new(|| {})).unwrap();
            let invitation = sharing.invite_all(&mut desktop(&folder)).unwrap();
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
        let mut sharing = Sharing::new(None, Box::new(|| {})).unwrap();
        assert!(sharing.follow(&mut runtime).is_empty() && sharing.server.is_none());

        send(&mut runtime, "files", "os.share", json!({ "role": "viewer" })).unwrap();
        assert_eq!(sharing.follow(&mut runtime).len(), 1);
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
        sharing.follow(&mut runtime);
        assert!(sharing.server.is_none());
        while ana.poll().is_ok() {
            woke.recv_timeout(PATIENCE).unwrap();
        }
    }
}
