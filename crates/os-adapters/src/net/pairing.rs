//! Two computers of one person get to know each other, with words that the person carries from one screen to the
//! other, such as `river otter 42`.
//!
//! ```text
//! new computer                             the one that shows the words
//! HI { spake }                     ──►     counts it as a try
//!                                  ◄──     PROOF { spake, proof }
//! ME { proof, who }                ──►     checks the proof, and asks the person if this is theirs
//!                                  ◄──     YOU { who, brings }
//! ```
//!
//! The words are short, so they are never sent, not even as a hash that somebody could try all words against.
//! SPAKE2 makes a long secret on both sides out of them, and somebody in between has exactly one guess for each
//! try. The proofs also say which certificate each side sees, so nobody can pass the packets on in secret. From
//! then on, both computers know each other's certificate and share a secret of their own.

use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

use aws_lc_rs::hmac::{self, HMAC_SHA256};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use os_core::{Baggage, OsError, tr, tr_with};
use serde::{Deserialize, Serialize};
use spake2::{Ed25519Group, Identity as Side, Password, Spake2};
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::link::{Link, Protocol};
use super::nearby::{self, Question};
use super::wire::{self, Ended, Receiver, Sender};

/// How long the words count.
pub const WORDS_LAST: Duration = Duration::from_secs(600);
/// How often somebody can be wrong before the words are over.
const TRIES: u8 = 3;
/// How long the other computer has for one packet.
const PACKET_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_PACKET: usize = 16 * 1024;
const MAX_NAME: usize = 40;

const WRONG_WORDS: &str = "wrong words";
const NOT_MINE: &str = "the person said no";
pub(super) const NOT_WAITING: &str = "this computer does not wait for a new device";

/// What a computer says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Introduction {
    /// The fingerprint of its certificate.
    pub id: String,
    pub name: String,
    /// Such as `Linux`.
    pub system: String,
    /// Where it shares its desktop.
    pub port: u16,
}

/// A computer that is a device of the person from now on.
#[derive(Clone)]
pub struct Paired {
    pub who: Introduction,
    /// Where it is now, with the port.
    pub address: String,
    /// The secret that only these two computers know.
    pub token: String,
    /// What the person wants to take along from it.
    pub brings: Baggage,
}

/// Somebody typed the right words. Dropping it says no.
pub struct Asking {
    pub who: Introduction,
    /// Where it is now, with the port.
    pub address: String,
    token: String,
    answer: oneshot::Sender<(Introduction, Baggage)>,
}

/// What a computer needs while it shows words.
pub(super) struct Offer {
    words: String,
    tries: u8,
    ends: Instant,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "pair", rename_all = "SCREAMING_SNAKE_CASE")]
enum Packet {
    Hi { spake: String },
    Proof { spake: String, proof: String },
    Me { proof: String, who: Introduction },
    You { who: Introduction, brings: Baggage },
}

impl Offer {
    pub fn new(words: &str) -> Self {
        Offer { words: clean(words), tries: TRIES, ends: Instant::now() + WORDS_LAST }
    }

    pub fn is_open(&self) -> bool {
        self.tries > 0 && Instant::now() < self.ends
    }

    /// The words for one try. Whoever goes away in the middle of it has used it up too.
    pub fn take_try(&mut self) -> Option<String> {
        let is_open = self.is_open();
        self.tries = self.tries.saturating_sub(1);
        is_open.then(|| self.words.clone())
    }
}

impl Asking {
    /// What this computer has to keep before it says yes with [`Asking::accept`]. Afterwards the other one
    /// comes at once.
    pub fn paired(&self) -> Paired {
        let (who, address, token) = (self.who.clone(), self.address.clone(), self.token.clone());
        Paired { who, address, token, brings: Baggage::default() }
    }

    /// The person says that it is theirs. `me` is what this computer says about itself, and `brings` what the
    /// other one takes along from here. Returns whether it is still there.
    pub fn accept(self, me: Introduction, brings: Baggage) -> bool {
        self.answer.send((me, brings)).is_ok()
    }

    /// The other computer went away, or waited for too long.
    pub fn is_over(&self) -> bool {
        self.answer.is_closed()
    }
}

/// Dropping it ends a [`join`].
pub type Cancel = oneshot::Sender<()>;

pub fn cancel() -> (Cancel, oneshot::Receiver<()>) {
    oneshot::channel()
}

/// `river otter 42`: about 20 bits, which is a lot for somebody with three tries.
pub fn new_words() -> Result<String, OsError> {
    let mut random = [0; 4];
    aws_lc_rs::rand::fill(&mut random)
        .map_err(|_| OsError::Network("this computer has no random numbers".into()))?;
    let [place, animal, high, low] = random.map(usize::from);
    let list: Vec<&str> = include_str!("words.txt").split_whitespace().collect();
    let (places, animals) = list.split_at(list.len() / 2);
    let number = 10 + (high * 256 + low) % 90;
    Ok(format!("{} {} {number}", places[place % places.len()], animals[animal % animals.len()]))
}

/// The same for everybody who types them.
fn clean(words: &str) -> String {
    let words = words.to_lowercase();
    let words = words.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// The side that shows the words. `hi` is the first packet, and `id` the fingerprint of this computer.
pub(super) async fn host(
    sender: &mut Sender,
    receiver: &mut Receiver,
    hi: &str,
    words: &str,
    id: &str,
    ask: impl FnOnce(Asking),
) -> Result<(), &'static str> {
    let Some(Packet::Hi { spake }) = read(hi) else { return Err(NOT_WAITING) };
    let (state, own) = Spake2::<Ed25519Group>::start_b(&password(words), &new_one(), &old_one());
    let key = finish(state, &spake).ok_or(WRONG_WORDS)?;
    let packet = Packet::Proof { spake: BASE64.encode(own), proof: sign(&key, "host", id) };
    send(sender, &packet).await?;

    let Ok(Some(Packet::Me { proof, who })) = next(receiver).await else { return Err(WRONG_WORDS) };
    if !is_signed(&key, "guest", id, &proof) {
        return Err(WRONG_WORDS);
    }
    let who = Introduction { name: super::connection::guest_name(&who.name), ..who };
    if !is_id(&who.id) || who.id == id {
        return Err("that computer has no id of its own");
    }
    let place = receiver.place().ok_or(NOT_WAITING)?;
    let address = SocketAddr::new(place, who.port).to_string();
    let (answer, answered) = oneshot::channel();
    ask(Asking { who, address, token: sign(&key, "token", ""), answer });
    let answered = tokio::select! {
        answered = timeout(WORDS_LAST, answered) => answered,
        // The other side has nothing more to say, so it went away.
        _ = receiver.next() => return Err("goodbye"),
    };
    let Ok(Ok((who, brings))) = answered else { return Err(NOT_MINE) };
    send(sender, &Packet::You { who, brings }).await?;
    // The other side closes the connection when it has read this.
    let _ = timeout(PACKET_TIMEOUT, receiver.next()).await;
    Ok(())
}

/// The side that types the words. Looks for the computer that shows them and waits until the person said yes
/// there. `typed` can end with `at` and an address, for a computer in another network.
///
/// Ends when the other end of `cancelled` is dropped.
pub fn join(
    typed: &str,
    me: &Introduction,
    cancelled: oneshot::Receiver<()>,
) -> Result<Paired, OsError> {
    let (words, at) = match typed.rsplit_once(" at ").or_else(|| typed.rsplit_once('@')) {
        Some((words, at)) => (words, Some(address(at.trim())?)),
        None => (typed, None),
    };
    let words = clean(words);
    let found = nearby::ask(&Question::WhoWaits, at, nearby::PATIENCE);
    let found = found.map_err(|error| OsError::Network(error.to_string()))?;
    if found.is_empty() {
        return Err(OsError::Network(tr("No computer in this network shows words now").into()));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| OsError::Network(error.to_string()))?;
    runtime.block_on(async {
        let try_all = async {
            let mut result = Err(String::new());
            for host in found.into_iter().filter(|host| host.id != me.id) {
                result = guest(&words, me, &host.id, host.address).await;
                // It was the right one. The person there said no, or it went away.
                if !matches!(&result, Err(reason) if reason == WRONG_WORDS) {
                    break;
                }
            }
            result
        };
        let result = tokio::select! {
            result = try_all => result,
            _ = cancelled => Err(String::new()),
        };
        result.map_err(|reason| OsError::Network(in_words(&reason)))
    })
}

async fn guest(words: &str, me: &Introduction, id: &str, at: SocketAddr) -> Result<Paired, String> {
    let address = at.to_string();
    let link = Link {
        protocol: Protocol::Quic,
        address: address.clone(),
        token: String::new(),
        certificate: id.into(),
    };
    let connecting = timeout(PACKET_TIMEOUT, wire::connect(&link, MAX_PACKET)).await;
    let (mut sender, mut receiver) = connecting.map_err(|_| "no answer")??;
    let (state, own) = Spake2::<Ed25519Group>::start_a(&password(words), &new_one(), &old_one());
    send(&mut sender, &Packet::Hi { spake: BASE64.encode(own) }).await?;
    let Some(Packet::Proof { spake, proof }) = next(&mut receiver).await? else {
        return Err(NOT_WAITING.into());
    };
    let key = finish(state, &spake).ok_or(WRONG_WORDS)?;
    if !is_signed(&key, "host", id, &proof) {
        return Err(WRONG_WORDS.into());
    }
    let proof = sign(&key, "guest", id);
    send(&mut sender, &Packet::Me { proof, who: me.clone() }).await?;
    let answer = timeout(WORDS_LAST, receiver.next()).await.map_err(|_| NOT_MINE)?;
    let answer = answer.map_err(reason)?;
    let Some(Packet::You { who, brings }) = read(&answer) else { return Err(NOT_WAITING.into()) };
    sender.leave().await;
    // The certificate says who it is, and the rest is only for the eyes.
    let who = Introduction { id: id.into(), name: super::connection::guest_name(&who.name), ..who };
    Ok(Paired { who, address, token: sign(&key, "token", ""), brings })
}

/// `desk.example`, `192.168.1.20` or one of them with a port.
fn address(text: &str) -> Result<SocketAddr, OsError> {
    let ip = text.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, nearby::PORT));
    if let Ok(address) = ip.or_else(|_| text.parse()) {
        return Ok(address);
    }
    let place = if text.contains(':') { text.into() } else { format!("{text}:{}", nearby::PORT) };
    let found = place.to_socket_addrs().ok();
    // UDP can't tell which address of a computer works, and SalmOS listens on the IPv4 ones.
    found.and_then(|all| all.min_by_key(SocketAddr::is_ipv6)).ok_or_else(|| {
        let text = text.chars().take(MAX_NAME).collect::<String>();
        OsError::Network(tr_with("There is no computer at {address}", &[("address", &text)]))
    })
}

fn password(words: &str) -> Password {
    Password::new(words.as_bytes())
}

fn new_one() -> Side {
    Side::new(b"salmos new device")
}

fn old_one() -> Side {
    Side::new(b"salmos shows words")
}

fn finish(state: Spake2<Ed25519Group>, theirs: &str) -> Option<hmac::Key> {
    let key = state.finish(&BASE64.decode(theirs).ok()?).ok()?;
    Some(hmac::Key::new(HMAC_SHA256, &key))
}

/// Shows that this side has the key, and which certificate it sees.
fn sign(key: &hmac::Key, side: &str, certificate: &str) -> String {
    let tag = hmac::sign(key, format!("{side} {certificate}").as_bytes());
    tag.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_signed(key: &hmac::Key, side: &str, certificate: &str, proof: &str) -> bool {
    super::server::same_secret(proof, &sign(key, side, certificate))
}

fn is_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Whether the first packet of a client is about this, and not `HELLO`.
pub(super) fn is_hi(text: &str) -> bool {
    matches!(read(text), Some(Packet::Hi { .. }))
}

fn read(text: &str) -> Option<Packet> {
    serde_json::from_str(text).ok()
}

async fn next(receiver: &mut Receiver) -> Result<Option<Packet>, String> {
    let packet = timeout(PACKET_TIMEOUT, receiver.next()).await.map_err(|_| "no answer")?;
    packet.map(|text| read(&text)).map_err(reason)
}

async fn send(sender: &mut Sender, packet: &Packet) -> Result<(), &'static str> {
    let text = serde_json::to_string(packet).map_err(|_| "a packet could not be written")?;
    sender.send(text.into()).await.map_err(|()| "the connection failed")
}

fn reason(ended: Ended) -> String {
    match ended {
        Ended::Closed(reason) | Ended::Failed(reason) => reason,
    }
}

/// Why it didn't work, for the person.
fn in_words(reason: &str) -> String {
    match reason {
        WRONG_WORDS => tr("These are not the words on the other computer").into(),
        NOT_MINE => tr("The other computer said no").into(),
        NOT_WAITING => tr("The words are over. The other computer can show new ones").into(),
        other => tr_with("The other computer is gone. {reason}", &[("reason", &other)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_easy_to_type() {
        let list: Vec<&str> = include_str!("words.txt").split_whitespace().collect();
        assert_eq!(list.len(), 256);
        let mut sorted = list.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), list.len());
        assert!(list.iter().all(|it| (3..=8).contains(&it.len()) && clean(it) == **it));
        assert_eq!(new_words().unwrap().split(' ').count(), 3);
        assert_eq!(clean("  River-OTTER,42 "), "river otter 42");
    }

    #[test]
    fn an_address_can_be_written_in_many_ways() {
        for (text, address) in [
            ("100.64.0.5", "100.64.0.5:7071"),
            ("100.64.0.5:9000", "100.64.0.5:9000"),
            ("::1", "[::1]:7071"),
        ] {
            assert_eq!(super::address(text).unwrap().to_string(), address);
        }
        assert!(address("no such place").is_err());
    }

    #[test]
    fn three_wrong_tries_end_the_words() {
        let mut offer = Offer::new("river otter 42");
        assert!((0..3).all(|_| offer.take_try().is_some()));
        assert!(offer.take_try().is_none() && !offer.is_open());
    }
}
