//! The way in for agents that the person started outside of SalmOS, such as a Claude Code in a terminal.
//!
//! Such a program starts `salmos mcp serve`, which is only a pipe, see [`pipe`]: it finds the SalmOS that runs, and passes on what
//! both say. SalmOS itself is the MCP server at the other end, see [`desk`], so there is one place that decides, and an agent
//! keeps no key in its settings.
//!
//! SalmOS listens only on this computer. Its address and two secrets are in a file that only the person's account can read, and
//! they are new each time the door opens. One secret lets the pipe in. With the other one SalmOS shows the pipe that it is SalmOS,
//! because another program could have the address by now.

mod desk;
mod pipe;
#[cfg(test)]
mod tests;

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::{fs, io, thread};

use aws_lc_rs::constant_time::verify_slices_are_equal;
use os_core::{CallerNews, Door, HearCaller, OsError, WayIn, tr_with};
use rmcp::ServiceExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::other_agents::offer::secret;
use crate::secrets::write_private;
use desk::Desk;
pub use pipe::pass_on;

/// How long a program has to say the secret.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long a call waits for the person. Codex gives up on a tool after 60 seconds.
const WAIT: Duration = Duration::from_secs(45);
const MAX_CONNECTIONS: usize = 16;

/// What is in the file.
#[derive(Serialize, Deserialize)]
struct Address {
    address: SocketAddr,
    /// From the pipe to SalmOS.
    key: String,
    /// The answer.
    proof: String,
}

/// `file` is where the address goes while it is open. `serve` is the command of the pipe, for the settings of a program.
/// `tools` are those of the harness, and `guide` is what their users have to know.
pub fn door(file: PathBuf, serve: &str, tools: Value, guide: String) -> Door {
    // One that crashed can have left it.
    let _ = fs::remove_file(&file);
    let guide: Arc<str> = guide.into();
    let way = |name: &str, command: String| WayIn { name: name.into(), command };
    Door {
        ways: vec![
            way("Claude Code", format!("claude mcp add --scope user salmos -- {serve}")),
            way("Codex", format!("codex mcp add salmos -- {serve}")),
        ],
        open: Arc::new(move |hear| {
            let open = Open::new(&file, Desk::new(&tools, guide.clone(), WAIT), hear)?;
            Ok(Box::new(open))
        }),
    }
}

/// The door is open until this is dropped.
struct Open {
    file: PathBuf,
    _runs: DropGuard,
}

impl Drop for Open {
    fn drop(&mut self) {
        // Without the file, the pipe says that nobody is there. It says the same when the address is old.
        let _ = fs::remove_file(&self.file);
    }
}

impl Open {
    fn new(file: &Path, desk: Desk, hear: HearCaller) -> Result<Open, OsError> {
        let failed = |error: io::Error| {
            OsError::Network(tr_with(
                "SalmOS can't offer its windows: {error}",
                &[("error", &error)],
            ))
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        let runtime = runtime.map_err(failed)?;
        let listener = runtime.block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)));
        let listener = listener.map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        let address = Address { address, key: secret()?, proof: secret()? };
        let written = serde_json::to_vec(&address).map_err(io::Error::from);
        written.and_then(|text| write_private(file, &text)).map_err(failed)?;
        let stop = CancellationToken::new();
        let stopped = stop.clone();
        thread::spawn(move || {
            runtime.block_on(async {
                tokio::select! {
                    () = stopped.cancelled() => {}
                    () = listen(listener, address, desk, hear) => {}
                }
            });
        });
        Ok(Open { file: file.into(), _runs: stop.drop_guard() })
    }
}

async fn listen(listener: TcpListener, address: Address, desk: Desk, hear: HearCaller) {
    let address = Arc::new(address);
    let numbers = Arc::new(AtomicU64::new(1));
    let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            // Such as too many open files. Without a pause this would keep the computer busy.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let Ok(place) = places.clone().try_acquire_owned() else { continue };
        let (address, desk, hear) = (address.clone(), desk.clone(), hear.clone());
        let number = numbers.fetch_add(1, Ordering::Relaxed);
        tokio::spawn(async move {
            let _place = place;
            let known = tokio::time::timeout(PATIENCE, greet(stream, &address)).await;
            let Ok(Ok(stream)) = known else { return };
            let desk = desk.for_caller(number, hear.clone());
            // It fails when the program goes away or speaks something else, and both are fine.
            if let Ok(service) = desk.serve(stream).await {
                let _ = service.waiting().await;
            }
            hear(CallerNews::Left { caller: number });
        });
    }
}

/// Lets a program in that knows the secret.
async fn greet(mut stream: TcpStream, address: &Address) -> io::Result<TcpStream> {
    let mut given = vec![0; address.key.len()];
    stream.read_exact(&mut given).await?;
    verify_slices_are_equal(&given, address.key.as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
    stream.write_all(address.proof.as_bytes()).await?;
    Ok(stream)
}
