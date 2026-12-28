//! Opens a connection to a server when somebody needs it, keeps it for a while, and closes it.
//!
//! SalmOS waits for answers in threads of its own, and the library for the protocol wants an async runtime. That
//! one lives in one thread here, and nothing else sees it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use os_core::{OsError, Service, ServiceTool, TellPage, tr, tr_with};
use serde_json::Value;
use tokio::runtime::{Builder, Handle};
use tokio::sync::oneshot;

use super::Place;
use super::saved::{Server, Way};
use super::session::Session;
use super::signing_in::sign_in;
use super::trouble::Trouble;
use crate::lock::lock;
use crate::services::mcp::read_result;

/// A connection that nobody uses for this long is closed, and a program ends.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// How often to look for those.
const LOOK: Duration = Duration::from_secs(60);
/// Programs get this long to end when SalmOS does.
const GOODBYE: Duration = Duration::from_millis(300);

/// One connection at most. Whoever wants the same one waits here until it is open.
type Slot = Arc<tokio::sync::Mutex<Option<Arc<Session>>>>;

struct Used {
    slot: Slot,
    last: Instant,
}

pub(crate) struct Open {
    place: Arc<Place>,
    runtime: Handle,
    slots: Mutex<BTreeMap<String, Used>>,
    /// The runtime ends with this.
    _alive: oneshot::Sender<()>,
}

impl Open {
    pub fn new(place: Arc<Place>) -> std::io::Result<Arc<Self>> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let handle = runtime.handle().clone();
        let (alive, end) = oneshot::channel::<()>();
        thread::Builder::new().name("servers".into()).spawn(move || {
            runtime.block_on(async {
                let _ = end.await;
                tokio::time::sleep(GOODBYE).await;
            });
        })?;
        let open = Open { place, runtime: handle, slots: Mutex::default(), _alive: alive };
        let open = Arc::new(open);
        let weak = Arc::downgrade(&open);
        open.runtime.spawn(async move {
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(open) = weak.upgrade() else { break };
                lock(&open.slots).retain(|_, used| used.last.elapsed() < IDLE);
            }
        });
        Ok(open)
    }

    /// Runs `work` in the runtime, and waits for it.
    fn wait<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, OsError>> + Send + 'static,
    ) -> Result<T, OsError> {
        let (sender, answer) = mpsc::channel();
        self.runtime.spawn(async move {
            let _ = sender.send(work.await);
        });
        answer.recv().unwrap_or_else(|_| Err(OsError::Web(tr("the connection broke").into())))
    }

    fn slot(&self, id: &str) -> Slot {
        let mut slots = lock(&self.slots);
        let used = slots.entry(id.into());
        let used = used.or_insert_with(|| Used { slot: Slot::default(), last: Instant::now() });
        used.last = Instant::now();
        used.slot.clone()
    }

    /// Whoever uses it now can still finish.
    pub fn close(&self, id: &str) {
        let _runtime = self.runtime.enter();
        lock(&self.slots).remove(id);
    }

    /// The person wants to use this server: they press Start, Sign in or Try again, or have just added it. That is
    /// their yes to a program. Opens the page for a sign-in where there has to be one.
    pub fn connect(self: &Arc<Self>, id: &str, tell: TellPage) -> Result<(), OsError> {
        let (open, id) = (self.clone(), id.to_string());
        self.wait(async move {
            let server = open.place.change(&id, |server| server.may_start = true)?;
            let result = open.reach(&server, &tell).await;
            result.map_err(|trouble| in_words(&server, trouble))
        })
    }

    async fn reach(&self, server: &Server, tell: &TellPage) -> Result<(), Trouble> {
        self.close(&server.id);
        let result = self.session(server).await;
        let Err(Trouble::SignIn(challenge)) = result else { return result.map(drop) };
        if server.has_key() {
            return Err(Trouble::Other(tr("it doesn't accept the key").into()));
        }
        let server = self.place.change(&server.id, |server| server.signs_in = true)?;
        sign_in(&server, challenge, &self.place, tell).await?;
        if self.place.server(&server.id).is_err() {
            // Whoever removed it while the page was open wants nothing of it to stay.
            self.place.forget_keys(&server.id)?;
            return Ok(());
        }
        self.session(&server).await.map(drop)
    }

    /// The open connection, or a new one. A new one writes down which tools there are.
    async fn session(&self, server: &Server) -> Result<Arc<Session>, Trouble> {
        let slot = self.slot(&server.id);
        let mut slot = slot.lock().await;
        if let Some(session) = slot.as_ref().filter(|it| it.is_good(server, &self.place)) {
            if session.look_again(server).await? {
                self.write_down(server, session)?;
            }
            return Ok(session.clone());
        }
        // The old one ends first, because some programs can't run twice.
        *slot = None;
        let session = Arc::new(Session::open(server, &self.place).await?);
        self.write_down(server, &session)?;
        *slot = Some(session.clone());
        Ok(session)
    }

    fn write_down(&self, server: &Server, session: &Session) -> Result<(), OsError> {
        let tools = session.tools();
        self.place.change(&server.id, |server| server.tools = Some(tools)).map(drop)
    }

    /// Uses a tool once.
    pub fn call(
        self: &Arc<Self>,
        service: &Service,
        tool: &ServiceTool,
        arguments: &Value,
    ) -> Result<Value, OsError> {
        let open = self.clone();
        let (id, tool, arguments) = (service.id.clone(), tool.clone(), arguments.clone());
        self.wait(async move {
            let server = open.place.server(&id)?;
            if matches!(server.way, Way::Program { .. }) && !server.may_start {
                return Err(OsError::Denied(
                    tr("the person has not started this program yet").into(),
                ));
            }
            let result = match open.try_call(&server, &tool, &arguments).await {
                // Its access may have ended before its time. The server did nothing with this call, so it is safe
                // to repeat it once, with a connection that renews the access.
                Err(Trouble::SignIn(_)) if server.signs_in => {
                    open.close(&id);
                    open.try_call(&server, &tool, &arguments).await
                }
                result => result,
            };
            if let Err(Trouble::SignIn(_)) = &result {
                open.close(&id);
                open.place.keys.keep(&server.sign_in_key(), "")?;
                open.place.change(&id, |server| server.signs_in = true)?;
            }
            let result = result.map_err(|trouble| in_words(&server, trouble))?;
            read_result(&server.name, &result).map_err(OsError::Web)
        })
    }

    async fn try_call(
        &self,
        server: &Server,
        tool: &ServiceTool,
        arguments: &Value,
    ) -> Result<Value, Trouble> {
        let session = self.session(server).await?;
        // The person decided about the tool as it was.
        let version = |tool: &ServiceTool| tool.said.as_ref().map(|said| said.version.clone());
        let now = session.tools().into_iter().find(|it| it.id == tool.id);
        if now.as_ref().and_then(version) != version(tool) {
            let text = tr_with(
                "the server has changed its tool {tool}. Nothing was done. Read again what it does now",
                &[("tool", &tool.name())],
            );
            return Err(Trouble::Other(text));
        }
        let result = session.call(tool, arguments).await;
        // After no answer, nobody knows in which state the connection is.
        if session.is_over() || matches!(result, Err(Trouble::Unsure(_))) {
            self.close(&server.id);
        }
        result
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // Programs end in the runtime.
        let _runtime = self.runtime.enter();
        lock(&self.slots).clear();
    }
}

fn in_words(server: &Server, trouble: Trouble) -> OsError {
    let name = &server.name;
    OsError::Web(match trouble {
        Trouble::SignIn(_) => tr_with("{service} wants you to sign in again", &[("service", name)]),
        Trouble::Unsure(why) => tr_with(
            "{problem}. Look at {service} whether it worked",
            &[("problem", &format!("{name}: {why}")), ("service", name)],
        ),
        Trouble::Other(why) => format!("{name}: {why}"),
    })
}
