//! A connection to another computer that comes back by itself: after a break, when that computer starts again, and
//! when it has another address in the same network.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use os_core::{Desktop, Message, OsError};

use super::nearby::{self, Question};
use super::{Link, NetworkTransport, RemoteDesktop};

/// How long to wait after a try that failed: longer each time, and then always the last one.
const PAUSES: [u64; 5] = [1, 2, 5, 10, 30];

/// The desktop of another computer, whenever that computer is there.
pub struct Stay {
    link: Link,
    name: String,
    wake: Arc<dyn Fn() + Send + Sync>,
    desktop: Option<RemoteDesktop>,
    /// While there is no connection. Dropping it ends the tries.
    search: Option<Search>,
    /// Whether the first desktop arrived over this connection.
    is_here: bool,
    /// Whether the person looks at that desktop. If not, it comes without its large pictures.
    is_watched: bool,
    /// The last connection ended because that computer said something that this SalmOS doesn't know.
    is_unreadable: bool,
}

struct Search {
    found: Receiver<(Link, NetworkTransport)>,
    try_now: Sender<()>,
}

impl Stay {
    /// Begins to connect in the background. `name` is ours, and `wake` is called when there is something to
    /// [`Stay::poll`].
    pub fn new(link: Link, name: &str, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let mut stay = Stay {
            link,
            name: name.into(),
            wake,
            desktop: None,
            search: None,
            is_here: false,
            is_watched: false,
            is_unreadable: false,
        };
        stay.search(0);
        stay
    }

    /// The link that works, or worked the last time.
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// The live desktop, or `None` while there is no connection.
    pub fn desktop(&self) -> Option<&Desktop> {
        self.desktop.as_ref().filter(|_| self.is_here).map(RemoteDesktop::desktop)
    }

    pub fn remote(&mut self) -> Option<&mut RemoteDesktop> {
        self.desktop.as_mut().filter(|_| self.is_here)
    }

    /// Whether the other computer has something that this SalmOS can't show.
    pub fn is_other_version(&self) -> bool {
        match self.desktop.as_ref().filter(|_| self.is_here) {
            Some(remote) => remote.is_partial(None),
            None => self.is_unreadable,
        }
    }

    /// Handles what arrived. Returns whether something is different now.
    pub fn poll(&mut self) -> bool {
        if let Some(search) = &self.search
            && let Ok((link, transport)) = search.found.try_recv()
        {
            let wake = self.wake.clone();
            transport.on_wake(Box::new(move || wake()));
            self.search = None;
            self.link = link;
            self.desktop = RemoteDesktop::subscribed(Box::new(transport), self.is_watched).ok();
        }
        let news = self.desktop.as_mut().map(RemoteDesktop::poll);
        match news {
            Some(Ok(is_new)) => {
                self.is_here |= is_new;
                self.is_unreadable &= !is_new;
                is_new
            }
            Some(Err(error)) => {
                self.desktop = None;
                self.is_unreadable = error == OsError::OtherVersion;
                let was_here = std::mem::take(&mut self.is_here);
                // A computer that sends us away at once has forgotten us, or will need a while.
                self.search(if was_here { 0 } else { PAUSES[PAUSES.len() - 1] });
                was_here
            }
            None => {
                if self.search.is_none() {
                    self.search(PAUSES[0]);
                }
                false
            }
        }
    }

    /// Says whether the person looks at that desktop now.
    pub fn watch(&mut self, is_watched: bool) {
        self.is_watched = is_watched;
        if let Some(remote) = &mut self.desktop {
            // It fails when the connection has just broken, and the next `poll` says so.
            let _ = remote.want_pictures(is_watched);
        }
    }

    /// Asks the other computer to do something. Nothing happens while it is not there.
    pub fn send(&mut self, message: Message) -> Result<(), OsError> {
        self.remote().map_or(Ok(()), |remote| remote.send(message))
    }

    /// There is a sign that the other computer is there, so the next try is now.
    pub fn try_now(&self) {
        if let Some(search) = &self.search {
            // It fails when the search has just ended.
            let _ = search.try_now.send(());
        }
    }

    /// Tries again and again, for the first time after so many seconds.
    fn search(&mut self, first: u64) {
        let (link, name, wake) = (self.link.clone(), self.name.clone(), self.wake.clone());
        let (sender, found) = channel();
        let (try_now, signal) = channel();
        let work = move || {
            let mut pause = first;
            for next in PAUSES.into_iter().chain(std::iter::repeat(PAUSES[PAUSES.len() - 1])) {
                let waited = signal.recv_timeout(Duration::from_secs(pause));
                if waited == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
                if let Some(connected) = connect(&link, &name) {
                    // Nobody listens when this computer has forgotten the other one.
                    let _ = sender.send(connected);
                    return wake();
                }
                pause = next;
            }
        };
        // Without a thread there is no connection, and `poll` tries again.
        let thread = thread::Builder::new().name("salmos-device".into()).spawn(work);
        self.search = thread.is_ok().then_some(Search { found, try_now });
    }
}

/// Tries the last address, and then looks for the computer in this network.
fn connect(link: &Link, name: &str) -> Option<(Link, NetworkTransport)> {
    let to = |link: Link| NetworkTransport::connect(&link, name).ok().map(|it| (link, it));
    to(link.clone()).or_else(|| {
        let question = Question::WhereIs { id: link.certificate.clone() };
        let found = nearby::ask(&question, None, nearby::PATIENCE).ok()?;
        let is_new = |address: &SocketAddr| address.to_string() != link.address;
        let address = found.into_iter().map(|it| it.address).find(is_new)?;
        to(Link { address: address.to_string(), ..link.clone() })
    })
}
