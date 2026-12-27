//! Finds other SalmOS computers in the same network, with one small packet to all of them.
//!
//! A computer only answers who knows its id already, and everybody while it shows the words for a new device.
//! An answer proves nothing: whoever gets it connects there and checks the certificate, or the words.

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Where every SalmOS listens for such questions.
pub const PORT: u16 = 7071;
/// How long to wait for answers. Computers in one network need some milliseconds.
pub(super) const PATIENCE: Duration = Duration::from_secs(2);
/// A packet can get lost, so the question goes out several times.
const AGAIN: Duration = Duration::from_millis(400);
const MAX_PACKET: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "salmos", rename_all = "snake_case")]
pub(super) enum Question {
    /// Who waits for a new device?
    WhoWaits,
    /// Where is the computer with this id?
    WhereIs { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
    id: String,
    /// Where it shares its desktop.
    port: u16,
}

/// A computer that answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    pub id: String,
    pub address: SocketAddr,
}

/// Answers for this computer until it is dropped. `is_waiting` says whether it waits for a new device now.
pub(super) async fn answer(
    socket: tokio::net::UdpSocket,
    id: &str,
    port: u16,
    is_waiting: impl Fn() -> bool,
) {
    let Ok(answer) = serde_json::to_vec(&Answer { id: id.into(), port }) else { return };
    let mut packet = [0; MAX_PACKET];
    loop {
        // On Windows, an answer to somebody who is gone comes back as an error.
        let Ok((length, from)) = socket.recv_from(&mut packet).await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let is_for_us = match serde_json::from_slice(&packet[..length]) {
            Ok(Question::WhoWaits) => is_waiting(),
            Ok(Question::WhereIs { id: wanted }) => wanted == id,
            Err(_) => false,
        };
        if is_for_us {
            // Whoever asked will ask again.
            let _ = socket.send_to(&answer, from).await;
        }
    }
}

/// Asks everybody in the network, or only the computer `at`, and waits for this long. Ends with the first
/// answer when there can be only one.
pub(super) fn ask(
    question: &Question,
    at: Option<SocketAddr>,
    patience: Duration,
) -> std::io::Result<Vec<Found>> {
    let any = if at.is_some_and(|at| at.is_ipv6()) { "[::]:0" } else { "0.0.0.0:0" };
    let socket = UdpSocket::bind(any)?;
    socket.set_broadcast(true)?;
    let packet = serde_json::to_vec(question)?;
    // The second one is for another SalmOS on this computer.
    let everybody = [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST];
    let everybody = everybody.map(|ip| SocketAddr::new(IpAddr::V4(ip), PORT)).to_vec();
    let targets = at.map_or(everybody, |at| vec![at]);
    let is_enough = at.is_some() || matches!(question, Question::WhereIs { .. });

    let (deadline, mut next) = (Instant::now() + patience, Instant::now());
    let mut found: Vec<Found> = Vec::new();
    let mut buffer = [0; MAX_PACKET];
    while Instant::now() < deadline && !(is_enough && !found.is_empty()) {
        if Instant::now() >= next {
            next += AGAIN;
            let sent = targets.iter().map(|target| socket.send_to(&packet, target));
            let results: Vec<_> = sent.collect();
            if let Some(Err(error)) = results.into_iter().reduce(|one, other| one.or(other)) {
                return Err(error);
            }
        }
        let wait = next.min(deadline).saturating_duration_since(Instant::now());
        socket.set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        let (length, from) = match socket.recv_from(&mut buffer) {
            Ok(received) => received,
            Err(error) if is_silence(error.kind()) => continue,
            Err(error) => return Err(error),
        };
        if let Ok(Answer { id, port }) = serde_json::from_slice(&buffer[..length])
            && !found.iter().any(|it| it.id == id)
        {
            found.push(Found { id, address: SocketAddr::new(from.ip(), port) });
        }
    }
    Ok(found)
}

/// Nothing came yet, or a computer without SalmOS said so.
fn is_silence(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::WouldBlock
            | ErrorKind::TimedOut
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionRefused
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[tokio::test]
    async fn a_computer_answers_who_knows_it_and_everybody_while_it_waits() {
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let place = socket.local_addr().unwrap();
        let waits = Arc::new(AtomicBool::new(true));
        let is_waiting = waits.clone();
        tokio::spawn(async move {
            answer(socket, "desk", 7070, move || is_waiting.load(Ordering::Relaxed)).await;
        });
        let ask = |question: Question, patience| async move {
            let work = move || ask(&question, Some(place), patience).unwrap();
            tokio::task::spawn_blocking(work).await.unwrap()
        };
        let desk = [Found { id: "desk".into(), address: "127.0.0.1:7070".parse().unwrap() }];
        assert_eq!(ask(Question::WhoWaits, PATIENCE).await, desk);
        waits.store(false, Ordering::Relaxed);
        assert_eq!(ask(Question::WhereIs { id: "desk".into() }, PATIENCE).await, desk);
        let stranger = Question::WhereIs { id: "x".into() };
        for question in [Question::WhoWaits, stranger] {
            assert_eq!(ask(question, Duration::from_millis(20)).await, []);
        }
    }
}
