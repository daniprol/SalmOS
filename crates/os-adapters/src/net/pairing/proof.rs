//! The cryptography of pairing. SPAKE2 makes the same long key on both sides out of the short words, and an HMAC
//! with that key shows that a side has it, and which certificate it sees.

use aws_lc_rs::hmac::{self, HMAC_SHA256};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use spake2::{Ed25519Group, Identity as Side, Password, Spake2};

/// The start for the computer that shows the words: what it keeps, and what it sends, in base64.
pub(super) fn start_showing(words: &str) -> (Spake2<Ed25519Group>, String) {
    let (state, own) = Spake2::<Ed25519Group>::start_b(&password(words), &new_one(), &old_one());
    (state, BASE64.encode(own))
}

/// The same for the computer where the person types the words.
pub(super) fn start_typing(words: &str) -> (Spake2<Ed25519Group>, String) {
    let (state, own) = Spake2::<Ed25519Group>::start_a(&password(words), &new_one(), &old_one());
    (state, BASE64.encode(own))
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

/// The key, from what this side kept and what the other one sent. With other words, both sides get different
/// keys, and only the proofs show it.
pub(super) fn finish(state: Spake2<Ed25519Group>, theirs: &str) -> Option<hmac::Key> {
    let key = state.finish(&BASE64.decode(theirs).ok()?).ok()?;
    Some(hmac::Key::new(HMAC_SHA256, &key))
}

/// Shows that this side has the key, and which certificate it sees.
pub(super) fn sign(key: &hmac::Key, side: &str, certificate: &str) -> String {
    let tag = hmac::sign(key, format!("{side} {certificate}").as_bytes());
    tag.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn is_signed(key: &hmac::Key, side: &str, certificate: &str, proof: &str) -> bool {
    super::super::hub::same_secret(proof, &sign(key, side, certificate))
}
