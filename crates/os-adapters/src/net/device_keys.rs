//! What this computer needs so that the person's other ones find it and are let in: a certificate that stays the
//! same, and for each device its address and the secret that both of them know.
//!
//! It is a file that only the person's own account can read, next to the other data. The engine keeps the names
//! of the devices, and never sees any of this.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::{fs, io};

use os_core::OsError;
use serde::{Deserialize, Serialize};

use super::Link;
use super::link::Protocol;
use super::quic::fingerprint_of;
use crate::secrets::write_private;

/// Who this computer is for the others: a certificate and its private key, both as DER in base64.
#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    pub(super) certificate: String,
    pub(super) key: String,
}

/// How to reach a device, and how it recognizes us. It recognizes us by the same secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownDevice {
    /// Where it was the last time, such as `192.168.1.20:7070`.
    pub address: String,
    pub token: String,
}

/// The file, and what is in it.
pub struct DeviceKeys {
    path: PathBuf,
    contents: Contents,
}

#[derive(Serialize, Deserialize)]
struct Contents {
    identity: Identity,
    /// By the id of the device, which is the fingerprint of its certificate.
    #[serde(default)]
    known: BTreeMap<String, KnownDevice>,
}

impl DeviceKeys {
    /// Reads the file, or makes a new certificate when there is none. The file is written with the first
    /// device. A damaged file is an error, so that nothing is ever written over it.
    pub fn open(path: &Path) -> Result<Self, OsError> {
        let contents = match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|_| {
                problem(path, "it is damaged. Delete it and add your devices again")
            })?,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let identity = Identity::new().map_err(|error| problem(path, error))?;
                Contents { identity, known: BTreeMap::new() }
            }
            Err(error) => return Err(problem(path, error)),
        };
        Ok(DeviceKeys { path: path.into(), contents })
    }

    pub fn identity(&self) -> &Identity {
        &self.contents.identity
    }

    pub fn get(&self, id: &str) -> Option<&KnownDevice> {
        self.contents.known.get(id)
    }

    /// The link that opens the desktop of a device.
    pub fn link(&self, id: &str) -> Option<Link> {
        self.get(id).map(|known| Link {
            protocol: Protocol::Quic,
            address: known.address.clone(),
            token: known.token.clone(),
            certificate: id.into(),
        })
    }

    pub fn keep(&mut self, id: &str, known: KnownDevice) -> Result<(), OsError> {
        if self.get(id) == Some(&known) {
            return Ok(());
        }
        self.contents.known.insert(id.into(), known);
        self.save()
    }

    /// Forgets all devices but these.
    pub fn keep_only(&mut self, is_wanted: impl Fn(&str) -> bool) -> Result<(), OsError> {
        let count = self.contents.known.len();
        self.contents.known.retain(|id, _| is_wanted(id));
        if self.contents.known.len() == count { Ok(()) } else { self.save() }
    }

    fn save(&self) -> Result<(), OsError> {
        write_private(&self.path, &serde_json::to_vec_pretty(&self.contents)?)
            .map_err(|error| problem(&self.path, error))
    }
}

impl Identity {
    pub(super) fn new() -> io::Result<Self> {
        super::quic::new_identity()
    }

    /// The id of this computer for the others.
    pub fn id(&self) -> Result<String, OsError> {
        fingerprint_of(self).map_err(|error| OsError::Network(error.to_string()))
    }
}

fn problem(path: &Path, error: impl ToString) -> OsError {
    OsError::Store(format!("{}: {}", path.display(), error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_stays_the_same_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("salmos.devices.json");
        let mut keys = DeviceKeys::open(&path).unwrap();
        assert!(!path.exists());
        let desk = KnownDevice { address: "desk:7070".into(), token: "t".into() };
        let id = "0a".repeat(32);
        keys.keep(&id, desk).unwrap();
        let again = DeviceKeys::open(&path).unwrap();
        assert_eq!(again.identity().id(), keys.identity().id());
        assert_eq!(again.link(&id).unwrap().address, "desk:7070");

        keys.keep_only(|_| false).unwrap();
        assert!(DeviceKeys::open(&path).unwrap().get(&id).is_none());
        fs::write(&path, "{ \"identity\": secret").unwrap();
        let error = DeviceKeys::open(&path).err().unwrap().to_string();
        assert!(error.contains("damaged") && !error.contains("secret"), "{error}");
    }
}
