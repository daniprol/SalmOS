//! The programs of the apps in the drawer. The drawer, the history and the session keep the code of an app
//! as text, and a program would be a very long one. So they have one line that names it:
//!
//! ```lua
//! -- wasm: 5f70bf18a086007016e948b04aed3b82103a36bea41755b6cddfaf10ace3c6ef
//! ```
//!
//! The program itself is beside the drawer, in a file with this name: the SHA-256 of what is in it. So a
//! line always means the same program, and Undo finds an older version again. Nothing here is ever deleted.

use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use os_core::{App, May, OsError};
use sha2::{Digest, Sha256};

use super::app::{WasmApp, look};
use super::program::Program;
use crate::lua::pin::{limit, unpin};
use crate::runtime::AppFromSource;
use crate::wall::walled;

const FOLDER: &str = "programs";
const WASM: &str = "-- wasm:";

/// Makes an app from its id and its code, whether that is Lua or the line of a program.
pub(crate) type MakeApp = Rc<dyn Fn(&str, &str) -> Result<Box<dyn App>, OsError>>;

#[derive(Clone)]
pub struct Programs {
    folder: PathBuf,
}

impl Programs {
    /// The programs of the apps in this drawer.
    pub fn open(drawer: &std::path::Path) -> Programs {
        Programs { folder: drawer.join(FOLDER) }
    }

    /// Keeps a program, and returns the code that stands for it.
    pub fn keep(&self, bytes: &[u8]) -> Result<String, OsError> {
        Program::new(bytes)?;
        let name = name_of(bytes);
        let path = self.path(&name);
        if self.bytes(&name).is_err() {
            let failed = |error| OsError::File(format!("{}: {error}", path.display()));
            fs::create_dir_all(&self.folder).map_err(failed)?;
            // A crash in the middle must not leave half a program.
            let new = path.with_extension("new");
            fs::write(&new, bytes).and_then(|()| fs::rename(&new, &path)).map_err(failed)?;
        }
        Ok(format!("{WASM} {name}\n"))
    }

    /// The program that this code stands for. `None` when it is Lua.
    pub fn read(&self, code: &str) -> Option<Result<Vec<u8>, OsError>> {
        name_in(code).map(|name| self.bytes(name))
    }

    /// Opens the app that this code stands for. It never gets more than its line `-- may:` allows.
    fn load(&self, id: &str, code: &str) -> Option<Result<WasmApp, OsError>> {
        let app = self.read(code)?.and_then(|bytes| look(id, &bytes));
        Some(app.map(|app| {
            let may = limit(code, May::of(&app));
            app.limited_to(&may)
        }))
    }

    /// Opens apps with a program, and leaves all others to `from_source`. Each gets a wall around it.
    pub(crate) fn or(self, from_source: AppFromSource) -> MakeApp {
        let programs = Rc::new(self);
        Rc::new(move |id, code| {
            let (programs, id, code) = (programs.clone(), id.to_string(), code.to_string());
            walled(Rc::new(move || match programs.load(&id, &code) {
                Some(app) => Ok(Box::new(app?)),
                None => from_source(&id, &code),
            }))
        })
    }

    /// Whoever changed the file, only the program with this name runs.
    fn bytes(&self, name: &str) -> Result<Vec<u8>, OsError> {
        let missing = |why: String| OsError::File(format!("the program of this app: {why}"));
        let is_hash = name.len() == 64 && name.chars().all(|it| it.is_ascii_hexdigit());
        if !is_hash {
            return Err(missing(format!("`{name}` is no SHA-256")));
        }
        let path = self.path(name);
        let bytes = fs::read(&path);
        let bytes = bytes.map_err(|error| missing(format!("{}: {error}", path.display())))?;
        if name_of(&bytes) == name {
            Ok(bytes)
        } else {
            Err(missing(format!("{} is not what it was", path.display())))
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.wasm"))
    }
}

/// Whether this code stands for a program.
pub fn is_program(code: &str) -> bool {
    name_in(code).is_some()
}

fn name_in(code: &str) -> Option<&str> {
    unpin(code).strip_prefix(WASM).map(str::trim)
}

pub(crate) fn name_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}
