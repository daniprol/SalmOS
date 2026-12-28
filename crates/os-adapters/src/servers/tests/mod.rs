//! The added servers against small ones on this computer. No network, no account.

mod answers;
mod at_address;
mod finding;
mod programs;
mod reading;
mod web;

use std::path::Path;
use std::sync::{Arc, Mutex};

use os_core::{Added, OsError, Service, ServiceTool, Services, SignInPage};
use serde_json::{Value, json};

use crate::secrets::Keys;
use crate::services::with_browser;

/// A computer with its services and a web browser.
struct Desk {
    keys: Arc<Keys>,
    services: Services,
    folder: tempfile::TempDir,
}

fn desk() -> Desk {
    desk_with(|_| Err(OsError::Web("nobody signs in here".into())))
}

fn desk_with(open: impl Fn(&str) -> Result<(), OsError> + Send + Sync + 'static) -> Desk {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("salmos/keys.json")));
    let workspace = folder.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    Desk { services: with_browser(keys.clone(), workspace, open), keys, folder }
}

impl Desk {
    fn add(&self, text: &str) -> Result<Vec<String>, String> {
        (self.services.servers.as_ref().unwrap().add)(text).map_err(|error| error.to_string())
    }

    fn list(&self) -> Vec<Service> {
        (self.services.servers.as_ref().unwrap().list)().unwrap()
    }

    fn server(&self, id: &str) -> Service {
        self.list().into_iter().find(|it| it.id == id).unwrap()
    }

    fn added(&self, id: &str) -> Added {
        self.server(id).added().unwrap().clone()
    }

    fn connect(&self, id: &str) -> Result<(), String> {
        let result = (self.services.sign_in)(&self.server(id), &[], Arc::new(|_| ()));
        result.map_err(|error| error.to_string())
    }

    fn call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let server = self.server(tool.split_once('.').unwrap().0);
        let tool = server.tool(tool).unwrap();
        (self.services.call)(&server, tool, &arguments).map_err(|error| error.to_string())
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.path().join("salmos/servers.json")).unwrap()
    }

    fn path(&self) -> &Path {
        self.folder.path()
    }
}
