//! Who the person is for others: a secret that only this computer has. All keys come from it.
//!
//! - One key signs (Ed25519). Its public half is who the person is.
//! - One key opens letters (X25519). To seal one, the sender makes a new key for this letter alone. What both
//!   of them can calculate is the key of the letter (HKDF, then ChaCha20-Poly1305). So nobody else can read
//!   it, and also the sender can't anymore.
//! - The letter says inside of the seal who sent it, so nobody can pass on a letter as their own.

use aws_lc_rs::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{PrivateKey, UnparsedPublicKey, X25519, agree};
use aws_lc_rs::hkdf::{HKDF_SHA256, KeyType, Salt};
use aws_lc_rs::rand;
use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey as SignedBy};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use os_core::online::{Envelope, Signed};
use os_core::{Card, OsError, tr};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::secrets::Keys;

/// The name of the secret among the keys of the person.
const NAME: &str = "online";
const LETTER: &[u8] = b"salmos letter 1";

type Secret = [u8; 32];

pub struct Identity {
    signs: Ed25519KeyPair,
    opens: PrivateKey,
    /// Only for [`Identity::name_for`].
    counts: Secret,
}

impl Identity {
    /// The one of this computer. The first time, it makes one.
    pub fn of(keys: &Keys) -> Result<Identity, OsError> {
        if let Some(secret) = keys.read(NAME)? {
            let secret = bytes(&secret).ok_or_else(broken)?;
            return Identity::new(&secret);
        }
        let secret = random()?;
        keys.keep(NAME, &STANDARD.encode(secret))?;
        Identity::new(&secret)
    }

    pub fn new(secret: &Secret) -> Result<Identity, OsError> {
        let signs = Ed25519KeyPair::from_seed_unchecked(&derive(secret, &[b"salmos sign"])?);
        let opens = PrivateKey::from_private_key(&X25519, &derive(secret, &[b"salmos open"])?);
        let counts = derive(secret, &[b"salmos count"])?;
        Ok(Identity {
            signs: signs.map_err(|_| broken())?,
            opens: opens.map_err(|_| broken())?,
            counts,
        })
    }

    pub fn key(&self) -> String {
        STANDARD.encode(self.signs.public_key())
    }

    pub fn seal_key(&self) -> String {
        public(&self.opens).map(|key| STANDARD.encode(key)).unwrap_or_default()
    }

    /// A name that is always the same for one repository, and says nothing about any other.
    pub fn name_for(&self, repo: &str) -> String {
        let name = derive(&self.counts, &[repo.as_bytes()]).unwrap_or_default();
        name.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn sign(&self, content: &impl Serialize) -> Result<Signed, OsError> {
        let text = serde_json::to_string(content)?;
        let signature = STANDARD.encode(self.signs.sign(text.as_bytes()));
        Ok(Signed { text, key: self.key(), signature })
    }

    pub fn seal(&self, to: &Card, text: &str, at_ms: u64) -> Result<Envelope, OsError> {
        let id: String = random()?[..16].iter().map(|byte| format!("{byte:02x}")).collect();
        let receiver = bytes(&to.seal_key).ok_or_else(broken)?;
        let once = PrivateKey::from_private_key(&X25519, &random()?).map_err(|_| broken())?;
        let start = public(&once).ok_or_else(broken)?;
        let key = letter_key(&once, &receiver, &start, &receiver).ok_or_else(broken)?;
        let mut sealed = text.as_bytes().to_vec();
        let about = about(&id, &self.key(), &to.key);
        key.seal_in_place_append_tag(nonce(), Aad::from(about.as_bytes()), &mut sealed)
            .map_err(|_| broken())?;
        let sealed = STANDARD.encode([&start[..], &sealed].concat());
        Ok(Envelope { id, to: to.key.clone(), at_ms, sealed })
    }

    /// The text of a letter to this person from the owner of the key `from`.
    pub fn open(&self, from: &str, envelope: &Envelope) -> Option<String> {
        let sealed = STANDARD.decode(&envelope.sealed).ok()?;
        let (start, rest) = sealed.split_first_chunk::<32>()?;
        let key = letter_key(&self.opens, start, start, &public(&self.opens)?)?;
        let about = about(&envelope.id, from, &self.key());
        let mut rest = rest.to_vec();
        let text = key.open_in_place(nonce(), Aad::from(about.as_bytes()), &mut rest).ok()?;
        String::from_utf8(text.to_vec()).ok()
    }
}

/// What the owner of [`Signed::key`] certainly said.
pub fn content<T: DeserializeOwned>(signed: &Signed) -> Result<T, OsError> {
    let is_right = || {
        let signature = STANDARD.decode(&signed.signature).ok()?;
        let key = SignedBy::new(&ED25519, bytes(&signed.key)?);
        key.verify(signed.text.as_bytes(), &signature).ok()
    };
    if is_right().is_none() {
        return Err(OsError::Web(tr("the signature is wrong").into()));
    }
    Ok(serde_json::from_str(&signed.text)?)
}

/// The key of one letter. `own` is a private key at one end, and `other` the public one at the other end.
fn letter_key(
    own: &PrivateKey,
    other: &Secret,
    start: &Secret,
    receiver: &Secret,
) -> Option<LessSafeKey> {
    let other = UnparsedPublicKey::new(&X25519, other);
    let key =
        agree(own, other, (), |shared| derive(shared, &[LETTER, start, receiver]).map_err(|_| ()));
    Some(LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &key.ok()?).ok()?))
}

/// Each key seals one letter only, so this can always be the same.
fn nonce() -> Nonce {
    Nonce::assume_unique_for_key([0; 12])
}

/// What has to be right about a letter besides its text.
fn about(id: &str, from: &str, to: &str) -> String {
    format!("{id} {from} {to}")
}

fn public(key: &PrivateKey) -> Option<Secret> {
    key.compute_public_key().ok()?.as_ref().try_into().ok()
}

struct Length;

impl KeyType for Length {
    fn len(&self) -> usize {
        size_of::<Secret>()
    }
}

fn derive(secret: &[u8], purpose: &[&[u8]]) -> Result<Secret, OsError> {
    let mut derived = Secret::default();
    let secret = Salt::new(HKDF_SHA256, &[]).extract(secret);
    let filled = secret.expand(purpose, Length).and_then(|key| key.fill(&mut derived));
    filled.map(|()| derived).map_err(|_| broken())
}

fn random() -> Result<Secret, OsError> {
    let mut bytes = Secret::default();
    rand::fill(&mut bytes).map_err(|_| broken())?;
    Ok(bytes)
}

fn bytes(text: &str) -> Option<Secret> {
    STANDARD.decode(text).ok()?.try_into().ok()
}

fn broken() -> OsError {
    OsError::Store(tr("a key for letters doesn't work").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(number: u8) -> Identity {
        Identity::new(&[number; 32]).unwrap()
    }

    fn card(person: &Identity) -> Card {
        Card { key: person.key(), seal_key: person.seal_key(), ..Card::default() }
    }

    #[test]
    fn only_the_receiver_opens_a_letter() {
        let (ana, bob, eve) = (person(1), person(2), person(3));
        let letter = ana.seal(&card(&bob), "Friday? 🐟", 5).unwrap();
        assert_eq!(bob.open(&ana.key(), &letter).as_deref(), Some("Friday? 🐟"));
        for other in [&ana, &eve] {
            assert_eq!(other.open(&ana.key(), &letter), None);
        }
        // Eve can't say that it is hers, and nobody can give it another id.
        assert_eq!(bob.open(&eve.key(), &letter), None);
        assert_eq!(bob.open(&ana.key(), &Envelope { id: "other".into(), ..letter.clone() }), None);
        assert_eq!(
            bob.open(&ana.key(), &Envelope { sealed: "AAAA".into(), ..letter.clone() }),
            None
        );
        assert_ne!(ana.seal(&card(&bob), "Friday? 🐟", 5).unwrap().sealed, letter.sealed);
    }

    #[test]
    fn a_changed_text_has_no_signature() {
        let mut signed = person(1).sign(&"yes").unwrap();
        assert_eq!(content::<String>(&signed), Ok("yes".into()));
        signed.text = "\"no\"".into();
        assert!(content::<String>(&signed).is_err());
    }

    #[test]
    fn a_person_stays_the_same_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let keys = || Keys::in_file(folder.path().join("keys.json"));
        let first = Identity::of(&keys()).unwrap();
        let second = Identity::of(&keys()).unwrap();
        assert_eq!((first.key(), first.seal_key()), (second.key(), second.seal_key()));
        assert_eq!(first.name_for("ana/trips"), second.name_for("ana/trips"));
        assert_ne!(first.name_for("ana/trips"), first.name_for("ana/water"));
        assert_ne!(first.key(), person(1).key());
    }

    #[test]
    fn a_damaged_secret_is_no_reason_for_a_new_one() {
        let folder = tempfile::tempdir().unwrap();
        let keys = Keys::in_file(folder.path().join("keys.json"));
        keys.keep(NAME, "x").unwrap();
        assert!(Identity::of(&keys).is_err());
        assert_eq!(keys.read(NAME), Ok(Some("x".into())));
    }
}
