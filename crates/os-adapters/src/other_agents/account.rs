//! Who the person is for Codex, when they signed in with their plan.
//!
//! No request ever gets this file itself, because a request that read something bad could put the account of somebody
//! else there, and all later ones would go to that. It gets a copy without the part that gives new access. So SalmOS
//! has Codex renew the access here, before a request and with nothing of the person's in it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, SystemTime};
use std::{fs, thread};

use os_core::OsError;
use serde_json::{Value, json};

/// The file of Codex.
pub const FILE: &str = "auth.json";
/// Codex itself renews after eight days, which a request can't do.
const RENEW_AFTER: Duration = Duration::from_secs(5 * 24 * 60 * 60);
/// The request waits for it, and goes on with the old access when it takes longer.
const PATIENCE: Duration = Duration::from_secs(10);

/// The file for one request, from the folder where the person signed in. `codex` starts Codex.
pub fn for_request(home: &Path, codex: [PathBuf; 2]) -> Result<String, OsError> {
    let file = home.join(FILE);
    let failed = |error: std::io::Error| OsError::Brain(error.to_string());
    let changed = file.metadata().and_then(|it| it.modified()).map_err(failed)?;
    if SystemTime::now().duration_since(changed).is_ok_and(|age| age > RENEW_AFTER) {
        // Without the network the request itself says what is wrong.
        let _ = renew(home, codex);
    }
    let mut account: Value = serde_json::from_slice(&fs::read(file).map_err(failed)?)?;
    if let Some(renewal) = account.pointer_mut("/tokens/refresh_token") {
        *renewal = "".into();
    }
    Ok(account.to_string())
}

/// Codex writes the new access into its file before it answers.
fn renew(home: &Path, [node, script]: [PathBuf; 2]) -> std::io::Result<()> {
    let mut codex = Command::new(node)
        .arg(script)
        .arg("app-server")
        .current_dir(home)
        .env("CODEX_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let own = json!({ "name": "SalmOS", "version": env!("CARGO_PKG_VERSION") });
    let messages = [
        json!({ "id": 1, "method": "initialize", "params": { "clientInfo": own } }),
        json!({ "method": "initialized" }),
        json!({ "id": 2, "method": "account/read", "params": { "refreshToken": true } }),
    ];
    let mut input = codex.stdin.take();
    let sent = input
        .iter_mut()
        .try_for_each(|input| messages.iter().try_for_each(|message| writeln!(input, "{message}")));
    let (sender, answered) = channel();
    let output = codex.stdout.take();
    thread::spawn(move || {
        let lines =
            output.into_iter().flat_map(|it| BufReader::new(it).lines()).map_while(Result::ok);
        let is_answer = |line: &String| {
            serde_json::from_str::<Value>(line).is_ok_and(|message| message["id"] == 2)
        };
        let _ = sender.send(lines.into_iter().any(|line| is_answer(&line)));
    });
    if sent.is_ok() {
        let _ = answered.recv_timeout(PATIENCE);
    }
    // It ends when nobody writes to it anymore, and the script that starts it does too.
    drop(input);
    let ended = codex.kill();
    codex.wait()?;
    sent.and(ended)
}
