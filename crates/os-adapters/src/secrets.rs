//! Keeps the keys for the providers of language models, so that nothing else has to.
//!
//! They go in the keyring of the computer: the Keychain on macOS, the Credential Manager on Windows,
//! the Secret Service (GNOME Keyring, KWallet) on Linux. Many Linux computers have none, such as a
//! server or a container. There they go in a file that only the person's own account can read, as
//! most command line tools do it, and [`Keys::place`] says so before anybody enters one.
//!
//! The file exists in both cases, because it also says which keys are in the keyring. Asking the
//! keyring for that could make it ask the person for a password at every start.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::Duration;

use keyring::Entry;
use os_core::{OsError, tr, tr_with};
use serde::{Deserialize, Serialize};

use crate::lock::lock;

/// The name of the program in the keyring.
const SERVICE: &str = "SalmOS";

/// A keyring that doesn't answer sooner counts as missing.
const PATIENCE: Duration = Duration::from_secs(3);

pub struct Keys {
    path: PathBuf,
    has_keyring: bool,
    /// The keys that were used since the start, so that the keyring asks only once.
    known: Mutex<BTreeMap<String, String>>,
}

/// What is in the file.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Contents {
    /// The names of the keys in the keyring.
    in_keyring: Vec<String>,
    /// The keys themselves, when there was no keyring for them.
    keys: BTreeMap<String, String>,
}

impl Keys {
    /// Uses the keyring if this computer has one, and the file at `path` if not.
    pub fn open(path: PathBuf) -> Self {
        Keys { has_keyring: has_keyring(), ..Keys::in_file(path) }
    }

    /// Uses only the file at `path`, also when there is a keyring.
    pub fn in_file(path: PathBuf) -> Self {
        Keys { path, has_keyring: false, known: Mutex::default() }
    }

    /// The folder of the file. Other things about the same connections can be there too.
    pub fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    /// Where a new key goes, to go after `The key is kept in`.
    pub fn place(&self) -> String {
        if self.has_keyring {
            return tr("the keyring of this computer").into();
        }
        tr_with("{path}, a file that only your account can read", &[("path", &self.path.display())])
    }

    /// The names of all keys. Does not touch the keyring.
    pub fn names(&self) -> Result<Vec<String>, OsError> {
        let contents = self.load()?;
        let mut names: Vec<String> = contents.keys.into_keys().chain(contents.in_keyring).collect();
        names.sort();
        names.dedup();
        Ok(names)
    }

    /// Keeps a key in the place of an older one with this name. An empty key only removes that.
    pub fn keep(&self, name: &str, key: &str) -> Result<(), OsError> {
        let mut known = self.lock();
        let mut contents = self.load()?;
        if self.has_keyring && !key.is_empty() {
            entry(name)?.set_password(key).map_err(keyring_error)?;
        } else if contents.in_keyring.iter().any(|it| it == name) {
            match entry(name)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(error) => return Err(keyring_error(error)),
            }
        }
        contents.keys.remove(name);
        contents.in_keyring.retain(|it| it != name);
        known.remove(name);
        if !key.is_empty() {
            if self.has_keyring {
                contents.in_keyring.push(name.into());
            } else {
                contents.keys.insert(name.into(), key.into());
            }
        }
        self.save(&contents)?;
        if !key.is_empty() {
            known.insert(name.into(), key.into());
        }
        Ok(())
    }

    /// The key with this name. The keyring may ask the person to unlock it, so this can take long.
    pub fn read(&self, name: &str) -> Result<Option<String>, OsError> {
        let mut known = self.lock();
        if let Some(key) = known.get(name) {
            return Ok(Some(key.clone()));
        }
        let mut contents = self.load()?;
        let key = match contents.keys.remove(name) {
            Some(key) => key,
            None if contents.in_keyring.iter().any(|it| it == name) => {
                entry(name)?.get_password().map_err(keyring_error)?
            }
            None => return Ok(None),
        };
        known.insert(name.into(), key.clone());
        Ok(Some(key))
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        lock(&self.known)
    }

    fn load(&self) -> Result<Contents, OsError> {
        match fs::read_to_string(&self.path) {
            // The error of the JSON reader could repeat a part of a key.
            Ok(text) => serde_json::from_str(&text).map_err(|_| {
                file_error(&self.path, tr("it is damaged. Delete it and enter the keys again"))
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Contents::default()),
            Err(error) => Err(file_error(&self.path, error)),
        }
    }

    fn save(&self, contents: &Contents) -> Result<(), OsError> {
        let write = || write_private(&self.path, &serde_json::to_vec_pretty(contents)?);
        write().map_err(|error| file_error(&self.path, error))
    }
}

/// Writes a new file that only the person's account can read, and then puts it in the place of the old one, so
/// that a crash loses nothing.
pub(crate) fn write_private(path: &Path, content: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // An older file could have other permissions, and would keep them.
    fs::remove_file(&new).or_else(|error| match error.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })?;
    let mut file = only_for_owner().write(true).create_new(true).open(&new)?;
    file.write_all(content)?;
    file.sync_all()?;
    fs::rename(&new, path)
}

/// On Windows, the folder for the settings of a person belongs to that person already.
fn only_for_owner() -> OpenOptions {
    #[cfg_attr(not(unix), expect(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

/// Whether there is a keyring that answers. Does not unlock it.
fn has_keyring() -> bool {
    let (sender, answer) = mpsc::channel();
    thread::spawn(move || sender.send(Entry::store_status().is_ok()));
    answer.recv_timeout(PATIENCE).unwrap_or(false)
}

fn entry(name: &str) -> Result<Entry, OsError> {
    Entry::new(SERVICE, name).map_err(keyring_error)
}

/// Some errors of the keyring carry what it holds, so only their kind is told.
fn keyring_error(error: keyring::Error) -> OsError {
    let text = match error {
        keyring::Error::NoStorageAccess(_) => tr("it is locked. Unlock it and try again").into(),
        keyring::Error::NoDefaultStore => tr("it is not there anymore").into(),
        keyring::Error::NoEntry => tr("it has no such key. Enter it again in Settings").into(),
        keyring::Error::PlatformFailure(error) => error.to_string(),
        _ => tr("it does not work").to_string(),
    };
    OsError::Store(format!("{}: {text}", tr("the keyring of this computer")))
}

fn file_error(path: &Path, error: impl ToString) -> OsError {
    OsError::Store(format!("{}: {}", path.display(), error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(folder: &Path) -> Keys {
        Keys::in_file(folder.join("salmos/keys.json"))
    }

    #[test]
    fn keys_survive_a_restart_and_can_be_replaced_and_removed() {
        let folder = tempfile::tempdir().unwrap();
        let first = keys(folder.path());
        assert_eq!(first.read("openai"), Ok(None));
        first.keep("openai", "sk-old").unwrap();
        first.keep("openai", "sk-new").unwrap();
        first.keep("gemini", "sk-other").unwrap();
        assert_eq!(first.read("openai"), Ok(Some("sk-new".into())));

        let second = keys(folder.path());
        assert_eq!(second.names(), Ok(vec!["gemini".into(), "openai".into()]));
        assert_eq!(second.read("openai"), Ok(Some("sk-new".into())));
        second.keep("openai", "").unwrap();
        assert_eq!(second.read("openai"), Ok(None));
        assert_eq!(second.names(), Ok(vec!["gemini".into()]));
    }

    #[test]
    #[cfg(unix)]
    fn only_the_owner_can_read_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let keys = keys(folder.path());
        keys.keep("openai", "sk-secret").unwrap();
        fs::set_permissions(&keys.path, fs::Permissions::from_mode(0o644)).unwrap();
        keys.keep("openai", "sk-secret-2").unwrap();
        let mode = fs::metadata(&keys.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_dir(folder.path().join("salmos")).unwrap().count(), 1);
    }

    #[test]
    fn a_damaged_file_is_an_error_without_its_content() {
        let folder = tempfile::tempdir().unwrap();
        let keys = keys(folder.path());
        fs::create_dir_all(keys.path.parent().unwrap()).unwrap();
        fs::write(&keys.path, "{ \"keys\": { \"openai\": \"sk-secret").unwrap();
        for error in [keys.names().unwrap_err(), keys.keep("openai", "sk-1").unwrap_err()] {
            let text = error.to_string();
            assert!(text.contains("damaged") && !text.contains("sk-secret"), "{text}");
        }
    }

    #[test]
    fn people_hear_where_a_key_goes() {
        let place = keys(Path::new("/home/ana/.config")).place();
        assert!(place.contains("keys.json, a file that only your account can read"), "{place}");
    }
}
