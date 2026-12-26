//! Chat over IRC, see [`os_core::ChatConnect`]. What the lines mean is decided in `os-engine`. This
//! keeps one connection for each network, on a thread of its own.
//!
//! - `wire`: the socket, with or without encryption, and bytes as text.
//! - `register`: what is said until the server lets somebody in, with the password.
//! - `visit`: one connection from its beginning to its end.
//! - `queue`: sends slowly enough, because servers throw out who is too fast.
//!
//! The password never leaves this folder but to its own network. A server that repeats it is not heard.

mod queue;
mod register;
#[cfg(test)]
mod tests;
mod visit;
mod wire;

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use os_core::language::{speak, spoken};
use os_core::{ChatConnect, ChatLink, ChatNews, ChatOrder, ChatSignIn, HearChat, Network, tr_with};
use tokio::runtime::Builder;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::{Instant, sleep_until};
use tokio_rustls::rustls::ClientConfig;

use crate::secrets::Keys;
use visit::{Ended, Visit};

/// How long to wait after the first break, and at most.
const FIRST_WAIT_S: u64 = 5;
const LONGEST_WAIT_S: u64 = 300;
/// Who was in for so long begins with the first wait again.
const STABLE: Duration = Duration::from_secs(60);

/// The networks, with the passwords that the person entered.
pub fn connect(keys: Arc<Keys>) -> ChatConnect {
    with_tls(keys, wire::trusted_by_computer)
}

fn with_tls(keys: Arc<Keys>, tls: fn() -> Result<ClientConfig, String>) -> ChatConnect {
    Arc::new(move |network, hear| {
        let (sender, orders) = unbounded_channel();
        let (keys, language) = (keys.clone(), spoken());
        thread::spawn(move || {
            speak(language);
            let runtime = Builder::new_current_thread().enable_all().build();
            match runtime {
                Ok(runtime) => runtime.block_on(stay(&network, &keys, tls, &hear, orders)),
                Err(error) => hear(lost(error.to_string(), None)),
            }
        });
        // Fails only when the thread has given up, and then it has said so.
        ChatLink { order: Box::new(move |order| drop(sender.send(order))) }
    })
}

/// Connects again and again, until somebody leaves or the server refuses.
async fn stay(
    network: &Network,
    keys: &Keys,
    tls: fn() -> Result<ClientConfig, String>,
    hear: &HearChat,
    mut orders: UnboundedReceiver<ChatOrder>,
) {
    let mut wait_s = FIRST_WAIT_S;
    loop {
        hear(ChatNews::Connecting);
        let began = Instant::now();
        let password = match password(network, keys) {
            Ok(password) => password,
            Err(reason) => return hear(lost(reason, None)),
        };
        let visit = Visit { network, password: password.as_deref(), hear };
        match visit.go(tls, &mut orders).await {
            Ended::Left => return,
            Ended::Refused(reason) => return hear(lost(reason, None)),
            Ended::Broke(reason) => {
                if began.elapsed() > STABLE {
                    wait_s = FIRST_WAIT_S;
                }
                hear(lost(reason, Some(wait_s)));
            }
        }
        if left_while_waiting(&mut orders, Duration::from_secs(wait_s)).await {
            return;
        }
        wait_s = (wait_s * 2).min(LONGEST_WAIT_S);
    }
}

fn password(network: &Network, keys: &Keys) -> Result<Option<String>, String> {
    if network.sign_in == ChatSignIn::None {
        return Ok(None);
    }
    let password = keys.read(&network.key_name()).map_err(|error| error.to_string())?;
    // A line break would begin a line of its own.
    let password = password.filter(|it| !it.contains(['\r', '\n', '\0']));
    password.map(Some).ok_or_else(|| {
        tr_with("there is no password for {network} yet", &[("network", &network.name)])
    })
}

/// Lines for a connection that is gone are dropped: later, nobody would expect them any more.
async fn left_while_waiting(orders: &mut UnboundedReceiver<ChatOrder>, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        tokio::select! {
            () = sleep_until(until) => return false,
            order = orders.recv() => match order {
                Some(ChatOrder::Line(_)) => {}
                Some(ChatOrder::Leave(_)) | None => return true,
            },
        }
    }
}

fn lost(reason: String, again_in_s: Option<u64>) -> ChatNews {
    ChatNews::Lost { reason, again_in_s }
}
