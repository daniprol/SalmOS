//! The programs that SalmOS knows: what is needed to get them, whether they are ready, and how they start.
//!
//! The person gets them with a command that SalmOS writes into the terminal, like a browser. They go into the folder
//! where SalmOS keeps its settings, in a version that was tried with it, and don't touch a Claude Code or Codex that
//! the person has already.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{env, fs};

use os_core::{AgentProgram, HowToStart, OsError, OtherAgent, OtherState, tr};
use serde_json::{Value, json};

use super::brain::{Manner, ProgramBrain, Teach};
use super::offer;
use crate::gateway::Provider;
use crate::secrets::Keys;

/// A question to the person can wait for an hour, and a tool call waits with it.
const PATIENCE: u64 = 3_600;
/// How programs find a proxy, which some offices have.
const PROXY: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"];
/// The certificates of such a proxy.
const CERTIFICATES: [&str; 2] = ["SSL_CERT_FILE", "NODE_EXTRA_CA_CERTS"];

/// What is different between the programs, besides their [`Manner`].
struct Known {
    id: &'static str,
    company: &'static str,
    /// What npm gets, and the script that starts it.
    packages: &'static str,
    script: &'static str,
    /// The command that signs the person in, a script too.
    sign_in: Option<&'static str>,
}

const CLAUDE: Known = Known {
    id: "claude",
    company: "Anthropic",
    packages: "@agentclientprotocol/claude-agent-acp@0.120.1",
    script: "@agentclientprotocol/claude-agent-acp/dist/index.js",
    // Anthropic leaves open whether a person's plan may be used by a program like SalmOS, so only a key works.
    sign_in: None,
};
const CODEX: Known = Known {
    id: "codex",
    company: "OpenAI",
    packages: "@agentclientprotocol/codex-acp@2.18.0 @openai/codex@0.180.0",
    script: "@agentclientprotocol/codex-acp/dist/index.js",
    sign_in: Some("@openai/codex/bin/codex.js"),
};

/// One of the programs on this computer.
#[derive(Clone)]
struct Place {
    known: &'static Known,
    provider: Provider,
    keys: Arc<Keys>,
    /// A key that other programs of the person use too.
    variable: Option<String>,
    /// Where it is, or would be.
    folder: PathBuf,
    /// Held by each request that it works on.
    in_use: Arc<()>,
}

/// All of them. `folder` is where SalmOS keeps its settings, and `variable` reads the environment.
pub fn programs(
    keys: &Arc<Keys>,
    folder: &Path,
    variable: impl Fn(Provider) -> Option<String>,
    teach: &Teach,
) -> Vec<AgentProgram> {
    let known = [(&CLAUDE, Provider::Anthropic), (&CODEX, Provider::OpenAi)];
    let program = |(known, provider): (&'static Known, Provider)| {
        let place = Place {
            known,
            provider,
            keys: keys.clone(),
            variable: variable(provider),
            folder: folder.join("programs").join(known.id),
            in_use: Arc::default(),
        };
        let (look, start, talk, teach) = (place.clone(), place.clone(), place, teach.clone());
        AgentProgram {
            look: Arc::new(move || look.look()),
            start: Arc::new(move || start.start()),
            talk: Arc::new(move |started| {
                let manner = talk.manner(teach.clone());
                Box::new(ProgramBrain::new(manner, started, talk.in_use.clone()))
            }),
        }
    };
    known.map(program).into()
}

impl Place {
    fn name(&self) -> &'static str {
        // Anthropic asks others to call it so in their own programs.
        if self.known.id == CLAUDE.id { "Claude Agent" } else { "Codex" }
    }

    fn script(&self, script: &str) -> PathBuf {
        self.folder.join("node_modules").join(script)
    }

    /// Where Codex keeps who the person is.
    fn home(&self) -> PathBuf {
        self.folder.join("home")
    }

    fn is_signed_in(&self) -> bool {
        self.known.sign_in.is_some() && self.home().join(ACCOUNT).is_file()
    }

    fn look(&self) -> OtherAgent {
        let id = self.provider.id();
        let has_key = || {
            self.variable.is_some()
                || self.keys.names().is_ok_and(|names| names.iter().any(|name| name == id))
        };
        let is_here = self.script(self.known.script).is_file() && node().is_some();
        let state = match () {
            () if !is_here => OtherState::Missing,
            () if self.is_signed_in() || has_key() => OtherState::Ready,
            () => OtherState::SignedOut,
        };
        let sign_in = self.known.sign_in.map(|script| {
            let (home, script) = (quoted(&self.home()), quoted(&self.script(script)));
            format!("mkdir -p {home} && CODEX_HOME={home} node {script} login")
        });
        OtherAgent {
            id: self.known.id.into(),
            name: self.name().into(),
            state,
            // No scripts of packages run on the person's computer.
            get: format!(
                "npm install --ignore-scripts --prefix {} {}",
                quoted(&self.folder),
                self.known.packages
            ),
            sign_in: sign_in.unwrap_or_default(),
            key: id.into(),
            key_from: self.known.company.into(),
        }
    }

    fn start(&self) -> Result<HowToStart, OsError> {
        let node = node().ok_or_else(|| OsError::Brain(tr("Node.js is missing").into()))?;
        let mut how = HowToStart {
            arguments: vec![self.script(self.known.script).to_string_lossy().into()],
            reads: vec![self.folder.join("node_modules"), node.clone()],
            program: node,
            ..HowToStart::default()
        };
        let mut set = |name: &str, value: &str| how.variables.push((name.into(), value.into()));
        for name in PROXY {
            if let Ok(value) = env::var(name) {
                set(name, &value);
            }
        }
        // The windows are on this computer.
        let direct = env::var("NO_PROXY").or_else(|_| env::var("no_proxy")).unwrap_or_default();
        set("NO_PROXY", &format!("127.0.0.1,localhost,{direct}"));
        for name in CERTIFICATES {
            if let Ok(file) = env::var(name) {
                set(name, &file);
                how.reads.push(file.into());
            }
        }
        if self.is_signed_in() {
            self.tidy_home()?;
            how.variables.push(("CODEX_HOME".into(), self.home().to_string_lossy().into()));
            how.changes.push(self.home());
        } else {
            let key = self.keys.read(self.provider.id())?.or_else(|| self.variable.clone());
            let name =
                if self.known.id == CLAUDE.id { "ANTHROPIC_API_KEY" } else { "CODEX_API_KEY" };
            how.variables.push((name.into(), key.unwrap_or_default()));
        }
        let own: Vec<_> =
            if self.known.id == CLAUDE.id { for_claude().into() } else { for_codex().into() };
        how.variables.extend(own.into_iter().map(|(name, value)| (name.into(), value)));
        Ok(how)
    }

    /// Only who the person is stays from one request to the next. A request that read something bad must not leave
    /// orders for the next one there.
    fn tidy_home(&self) -> Result<(), OsError> {
        if Arc::strong_count(&self.in_use) > OWN_COPIES {
            return Ok(());
        }
        let failed = |error: std::io::Error| OsError::Brain(error.to_string());
        for entry in fs::read_dir(self.home()).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let is_folder = entry.file_type().map_err(failed)?.is_dir();
            if entry.file_name() == ACCOUNT {
                continue;
            }
            let path = entry.path();
            if is_folder { fs::remove_dir_all(path) } else { fs::remove_file(path) }
                .map_err(failed)?;
        }
        Ok(())
    }

    fn manner(&self, teach: Teach) -> Manner {
        let has_plan = self.is_signed_in();
        let is_claude = self.known.id == CLAUDE.id;
        // The settings of a folder could start programs of others before anybody is asked.
        let options = json!({ "settingSources": [], "strictMcpConfig": true });
        Manner {
            name: self.name(),
            provider: self.provider,
            has_plan,
            sign_in: (!is_claude && !has_plan).then(|| json!({ "methodId": "api-key" })),
            mode: if is_claude { "acceptEdits" } else { SANDBOXED },
            session: if is_claude {
                json!({ "_meta": { "claudeCode": { "options": options } } })
            } else {
                Value::Null
            },
            teach,
        }
    }
}

/// The file of Codex with who the person is.
const ACCOUNT: &str = "auth.json";
/// The mode of Codex for when somebody else limits it: it asks before commands that are not known to be harmless.
const SANDBOXED: &str = "external-sandbox";
/// `look`, `start` and `talk` hold one each.
const OWN_COPIES: usize = 3;

/// Its commands can read the key: `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` needs a sandbox of its own, which can't start
/// inside of ours.
fn for_claude() -> [(&'static str, String); 3] {
    [
        ("MCP_TOOL_TIMEOUT", (PATIENCE * 1_000).to_string()),
        ("DISABLE_AUTOUPDATER", "1".into()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
    ]
}

fn for_codex() -> [(&'static str, String); 4] {
    let config = json!({
        // It tells a search in the web as if it were one in the files. It can still ask to fetch a page.
        "web_search": "disabled",
        // It works for SalmOS here, and nobody asked the person about reports.
        "analytics": { "enabled": false },
        "check_for_update_on_startup": false,
        // The gate of SalmOS asks about these.
        "mcp_servers": { offer::NAME: {
            "tool_timeout_sec": PATIENCE,
            "default_tools_approval_mode": "approve",
        } },
        // Its commands don't get the key.
        "shell_environment_policy": { "ignore_default_excludes": false },
    });
    [
        ("CODEX_ACP_EXTERNAL_SANDBOX", "true".into()),
        ("INITIAL_AGENT_MODE", SANDBOXED.into()),
        ("CODEX_CONFIG", config.to_string()),
        ("NO_BROWSER", "1".into()),
    ]
}

/// Both are written for Node.js. The real file, because the limits don't follow links.
fn node() -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    let mut places = env::split_paths(&path).map(|folder| folder.join("node"));
    fs::canonicalize(places.find(|file| file.is_file())?).ok()
}

/// A path as one word in a shell.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}
