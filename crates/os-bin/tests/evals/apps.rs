//! Apps that don't come with SalmOS. A task can have them beside the folder with the tasks, as in the repository
//! `salmos-apps`.

use std::fs;
use std::path::Path;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};

/// The command with which the person keeps the app in `folder`. With `data`, the app remembers what is in that
/// file, as when a friend sends an app with what is in it.
pub fn install(folder: &Path, data: Option<&Path>) -> Result<String, String> {
    let read = |path: &Path| fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let json_in = |path: &Path| -> Result<Value, String> {
        serde_json::from_slice(&read(path)?).map_err(|error| format!("{}: {error}", path.display()))
    };
    let mut package = json_in(&folder.join("salmos.json"))?;
    let entry = package["entry"].as_str().unwrap_or("app.lua").to_string();
    let program = read(&folder.join(&entry))?;
    package["files"][&entry] = match String::from_utf8(program) {
        Ok(code) => json!(code),
        Err(program) => json!({ "base64": BASE64_STANDARD.encode(program.as_bytes()) }),
    };
    package["entry"] = json!(entry);
    if let Some(data) = data {
        package["data"] = json_in(data)?;
    }
    let source = json!({ "from": "file", "path": format!("{}.salmos", package["id"].as_str().unwrap_or("app")) });
    Ok(format!("send desktop os.import_app {}", json!({ "package": package, "source": source })))
}
