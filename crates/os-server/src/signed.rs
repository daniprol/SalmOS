//! Reads what somebody signed. Whoever has the private key is the person: there is nothing else to prove it.

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use os_core::online::Signed;
use serde::de::DeserializeOwned;

use crate::Refusal;

/// What the owner of [`Signed::key`] certainly said.
pub fn content<T: DeserializeOwned>(signed: &Signed) -> Result<T, Refusal> {
    if !is_right(signed) {
        return Err(Refusal::new(StatusCode::UNAUTHORIZED, "the signature is wrong"));
    }
    serde_json::from_str(&signed.text).map_err(|error| Refusal::wrong(error.to_string()))
}

fn is_right(signed: &Signed) -> bool {
    let check = || {
        let key = VerifyingKey::from_bytes(&bytes(&signed.key)?).ok()?;
        let signature = Signature::from_bytes(&bytes(&signed.signature)?);
        key.verify_strict(signed.text.as_bytes(), &signature).ok()
    };
    check().is_some()
}

/// Whether a text can be a public key.
pub fn is_key(text: &str) -> bool {
    bytes::<32>(text).is_some()
}

fn bytes<const LENGTH: usize>(text: &str) -> Option<[u8; LENGTH]> {
    STANDARD.decode(text).ok()?.try_into().ok()
}
