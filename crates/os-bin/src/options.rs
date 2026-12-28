//! The flags of the program, their help, and which ones go together.

use std::path::PathBuf;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};

use crate::folders::Folders;
use crate::mcp::McpJob;
use crate::packages::AppJob;
use crate::skills::SkillOptions;

const EXAMPLES: &str = "\
Examples:
  salmos                                    Open the desktop
  salmos --brain demo                       Try the agent without a language model
  salmos --server 0.0.0.0:7070              Share the desktop. Prints two links
  salmos --server quic://0.0.0.0:7070       The same, encrypted
  salmos --connect 'ws://host:7070/?token=...'
                                            Use the desktop that is shared there
  salmos --env-file azure.env               Take the model and its key from a file
  salmos --headless --run 'open notes' --run tree
  salmos app new coffee-list                Start an app that you can share
  salmos skill add ana/skills/weekly-report Teach your agent something. Shows it first
  salmos update                             Look for a new version, and install it after a yes
  salmos uninstall                          Remove SalmOS. It asks if your files should stay

Without quic:// sharing is not encrypted. Then use it only in a network that you trust, or through
an SSH tunnel.

Without --brain, choose the agent in Settings, on the page Agent, and enter its key there.
--brain http takes it from environment variables, and --env-file from a file with lines such as
SALMOS_MODEL=gpt-6-luna. A variable of the environment wins over the same one in the file.
  ANTHROPIC_API_KEY     Your key for Claude
  OPENAI_API_KEY        Your key for OpenAI
  GEMINI_API_KEY        Your key for Gemini
  SALMOS_PROVIDER       anthropic, openai, gemini, or own for any server with the OpenAI chat
                        format. Without it, the address or the first of the keys above decides
  SALMOS_BRAIN_URL      The address of another server, such as http://localhost:11434/v1 for
                        Ollama, or https://<resource>.openai.azure.com/openai/v1 for Azure
  SALMOS_BRAIN_KEY      The key for SALMOS_BRAIN_URL, if it needs one
  SALMOS_MODEL          The large model, which works on requests. At Azure, the deployment
  SALMOS_EFFORT         How much it thinks, such as low, medium or high
  SALMOS_BOUNCER_MODEL  The small model, for new mail and to save money
  SALMOS_BOUNCER_EFFORT How much that one thinks

The stdio brain is for a model that plays both sides over one pipe. Every line on stdout is JSON:
  {\"id\":1,\"tier\":\"architect\",\"request\":{...}}   a question. Answer {\"id\":1,\"tools\":[...]}.
                                              `reply` or an empty list ends the task
  {\"id\":2,\"tier\":\"ideas\",\"state\":{...}}        a question. Answer {\"id\":2,\"ideas\":[...]}
  {\"id\":2,\"error\":\"...\"}                     your answer was no use. Send it again
  {\"output\":\"...\"}                           what a command printed
The command `instructions` prints everything that a model has to know to answer. Every other line on stdin is a command. A command ends when the questions that it caused are
answered. The commands count as those of a remote guest, not of the person at this computer: a
guest can use every app, but `permit` and `deny` don't work, and shell commands need permission.
--allow-permit makes them count as the person's.";

/// SalmOS: a desktop where every window is live data, for people and AI agents.
#[derive(Debug, Parser)]
#[command(name = "salmos", version, after_help = EXAMPLES, next_line_help = true)]
#[command(args_conflicts_with_subcommands = true, disable_help_subcommand = true)]
pub struct Options {
    #[command(subcommand)]
    pub job: Option<Job>,

    /// Run without a window, with commands from stdin. The command `help` lists them
    #[arg(long)]
    pub headless: bool,

    /// With --headless: run this command, then exit. Can be repeated
    #[arg(long, value_name = "COMMAND")]
    pub run: Vec<String>,

    /// With --headless: save a picture in this folder each time the screen changes
    #[arg(long, value_name = "FOLDER")]
    pub film: Option<PathBuf>,

    /// The agent: settings (choose it on the screen), none, demo (knows a few requests), http,
    /// stdio or replay:<PATH>. The default is settings, and http with --env-file
    #[arg(long, value_name = "BRAIN", value_parser = parse_brain)]
    pub brain: Option<BrainChoice>,

    /// Read the variables for --brain http, which are listed below, from this file
    #[arg(long, value_name = "FILE")]
    pub env_file: Option<PathBuf>,

    /// Keep the keys for language models in this file, and not in the keyring of the computer
    #[arg(long, value_name = "FILE")]
    pub keys: Option<PathBuf>,

    /// Write everything the brain sees and says to a file for replay:<PATH>
    #[arg(long, value_name = "PATH")]
    pub record_brain: Option<PathBuf>,

    /// With --brain stdio: the commands have the rights of the person here
    #[arg(long)]
    pub allow_permit: bool,

    /// Does nothing. Scripts for SalmOS 0.5 and older have it, when suggestions came without a question
    #[arg(long, hide = true)]
    pub no_suggestions: bool,

    /// Share this desktop, for example on 0.0.0.0:7070, or encrypted on
    /// quic://0.0.0.0:7070. Prints two links
    #[arg(long, value_name = "ADDRESS")]
    pub server: Option<String>,

    /// Show the desktop of another computer. Takes a link from --server
    #[cfg(feature = "gui")]
    #[arg(long, value_name = "LINK", conflicts_with_all = [
        "headless", "run", "brain", "record_brain", "server", "workspace",
        "data", "apps", "drawer", "builds", "skills", "browser", "keys", "env_file",
    ])]
    pub connect: Option<String>,

    /// With --connect: the name that the others see
    #[cfg(feature = "gui")]
    #[arg(long, requires = "connect", default_value = "guest")]
    pub name: String,

    /// A theme, such as macos or win95. With --connect only you see it
    #[arg(long, value_name = "ID")]
    pub theme: Option<String>,

    /// How large everything is, from 1 to 8, such as 1.5. It stays in the settings. With --connect it is
    /// only for this window
    #[arg(long, value_name = "N", value_parser = read_scale)]
    pub scale: Option<u16>,

    /// With --headless: the size of the screen in pixels
    #[arg(long, value_name = "WxH", requires = "headless", value_parser = read_size)]
    pub size: Option<(u32, u32)>,

    /// The Chromium or Chrome for the Browser app. It is found by itself in the usual places
    #[arg(long, value_name = "PROGRAM")]
    pub browser: Option<PathBuf>,

    /// The only folder that apps and agents can read and write
    #[arg(long, value_name = "FOLDER", default_value_os_t = Folders::new().workspace)]
    pub workspace: PathBuf,

    /// The file with the open windows, the history and all events
    #[arg(long, value_name = "FILE", default_value_os_t = Folders::new().data)]
    pub data: PathBuf,

    /// The folder with your apps: Lua files, and WebAssembly programs
    #[arg(long, value_name = "FOLDER", default_value_os_t = Folders::new().apps)]
    pub apps: PathBuf,

    /// The folder with the apps that you saved in the drawer
    #[arg(long, value_name = "FOLDER", default_value_os_t = Folders::new().drawer)]
    pub drawer: PathBuf,

    /// The folder with the apps that an agent is making for you
    #[arg(long, value_name = "FOLDER", default_value_os_t = Folders::new().builds)]
    pub builds: PathBuf,

    /// The folder with the skills of your agent, one folder with SKILL.md each
    #[arg(long, value_name = "FOLDER", default_value_os_t = Folders::new().skills)]
    pub skills: PathBuf,

    /// A folder with your own themes, one JSON file each
    #[arg(long, value_name = "FOLDER", default_value_os_t = Folders::new().themes)]
    pub themes: PathBuf,
}

/// What the program can do besides showing a desktop.
#[derive(Debug, Clone, PartialEq, Subcommand)]
pub enum Job {
    /// Look for a new version of SalmOS, and install it after your yes. Your files stay
    #[command(visible_alias = "upgrade")]
    Update {
        /// Such as 0.2.0. It can also be an older one
        #[arg(value_name = "VERSION", default_value = "latest")]
        version: String,

        /// Install it without a question
        #[arg(long, short)]
        yes: bool,
    },

    /// Remove SalmOS from this computer. It asks if your files should stay
    #[command(visible_alias = "remove")]
    Uninstall {
        /// Remove only the program, without a question
        #[arg(long)]
        keep_files: bool,

        /// Also delete the workspace, the bin, the settings, the history, the mail and the keys, without
        /// a question. They can't come back
        #[arg(long, conflicts_with = "keep_files")]
        delete_files: bool,
    },

    /// Make an app for others: start a package, check it, and put it in one file
    #[command(subcommand)]
    App(AppJob),

    /// Add services and programs for your agent and your apps, with their MCP servers
    Mcp {
        /// The file with the keys, when SalmOS starts with --keys too
        #[arg(long, value_name = "FILE")]
        keys: Option<PathBuf>,

        #[command(subcommand)]
        job: McpJob,
    },
    /// The skills of your agent: add one from a folder or an address, list them, or make one for others
    Skill(SkillOptions),

    /// For the install script: removes the keys from the keyring
    #[command(hide = true)]
    ForgetKeys,
}

/// `1.5` is 150 percent.
fn read_scale(text: &str) -> Result<u16, String> {
    let scale = text.parse::<f64>().ok().filter(|scale| (1.0..=8.0).contains(scale));
    scale.map(|scale| (scale * 100.0).round() as u16).ok_or("a number from 1 to 8".into())
}

/// `3840x2160`.
fn read_size(text: &str) -> Result<(u32, u32), String> {
    let (width, height) = text.split_once('x').unwrap_or_default();
    let read = |length: &str| length.parse().ok().filter(|length| (320..=8192).contains(length));
    read(width).zip(read(height)).ok_or("two numbers from 320 to 8192, such as 1920x1080".into())
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrainChoice {
    Settings,
    None,
    Demo,
    Stdio,
    Http,
    Replay(PathBuf),
}

impl Options {
    /// Reads the flags. Explains what is wrong and ends the program when they make no sense.
    pub fn from_command_line() -> Self {
        let options = Options::parse();
        if let Err(problem) = options.check() {
            Options::command().error(ErrorKind::ArgumentConflict, problem).exit();
        }
        options
    }

    /// The agent that the flags ask for.
    pub fn brain(&self) -> BrainChoice {
        let usual = if self.env_file.is_some() { BrainChoice::Http } else { BrainChoice::Settings };
        self.brain.clone().unwrap_or(usual)
    }

    fn check(&self) -> Result<(), &'static str> {
        let brain = self.brain();
        let uses_stdio = brain == BrainChoice::Stdio;
        if !self.run.is_empty() && !self.headless {
            return Err("--run needs --headless");
        }
        if self.film.is_some() && !self.headless {
            return Err("--film needs --headless");
        }
        if uses_stdio && !self.headless {
            return Err("--brain stdio needs --headless");
        }
        if self.allow_permit && !uses_stdio {
            return Err("--allow-permit is only for --brain stdio");
        }
        if self.record_brain.is_some() && matches!(brain, BrainChoice::Settings | BrainChoice::None)
        {
            return Err("--record-brain needs a --brain to record");
        }
        if self.env_file.is_some() && !matches!(brain, BrainChoice::Settings | BrainChoice::Http) {
            return Err("--env-file is only for --brain http or settings");
        }
        Ok(())
    }
}

fn parse_brain(text: &str) -> Result<BrainChoice, String> {
    match text {
        "settings" => Ok(BrainChoice::Settings),
        "none" => Ok(BrainChoice::None),
        "demo" | "mock" => Ok(BrainChoice::Demo),
        "stdio" => Ok(BrainChoice::Stdio),
        "http" => Ok(BrainChoice::Http),
        _ => match text.strip_prefix("replay:") {
            Some(path) if !path.is_empty() => Ok(BrainChoice::Replay(path.into())),
            _ => Err("choose settings, none, demo, stdio, http or replay:<PATH>".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(flags: &[&str]) -> Option<String> {
        let line = ["salmos"].iter().chain(flags);
        match Options::try_parse_from(line) {
            Ok(options) => options.check().err().map(String::from),
            Err(error) => Some(error.to_string()),
        }
    }

    #[test]
    fn flags_that_need_each_other_say_so() {
        assert_eq!(problem(&[]), None);
        assert_eq!(problem(&["--headless", "--brain", "stdio", "--allow-permit"]), None);
        assert_eq!(problem(&["--brain", "replay:a.jsonl", "--record-brain", "b.jsonl"]), None);
        assert_eq!(problem(&["--env-file", "a.env", "--record-brain", "b.jsonl"]), None);
        for (flags, reason) in [
            (vec!["--run", "tree"], "--run needs --headless"),
            (vec!["--film", "shots"], "--film needs --headless"),
            (vec!["--brain", "stdio"], "--brain stdio needs --headless"),
            (vec!["--headless", "--allow-permit"], "only for --brain stdio"),
            (vec!["--record-brain", "a.jsonl"], "needs a --brain"),
            (vec!["--env-file", "a.env", "--brain", "demo"], "only for --brain http"),
            (vec!["--brain", "gpt"], "choose settings, none, demo"),
            (vec!["--brain", "replay:"], "choose settings, none"),
        ] {
            let problem = problem(&flags).unwrap_or_default();
            assert!(problem.contains(reason), "{flags:?}: {problem}");
        }
    }

    #[test]
    fn an_update_has_two_names_and_takes_no_other_flags() {
        for (line, wanted) in
            [("update", "latest"), ("upgrade", "latest"), ("update 0.2.0", "0.2.0")]
        {
            let words = ["salmos"].into_iter().chain(line.split(' '));
            let version = wanted.to_string();
            assert_eq!(Options::parse_from(words).job, Some(Job::Update { version, yes: false }));
        }
        assert!(problem(&["--headless", "update"]).is_some());
    }

    #[test]
    fn an_uninstall_deletes_files_only_when_you_say_it() {
        let job = Options::parse_from(["salmos", "uninstall"]).job;
        assert_eq!(job, Some(Job::Uninstall { keep_files: false, delete_files: false }));
        assert!(problem(&["uninstall", "--keep-files", "--delete-files"]).is_some());
    }

    #[test]
    fn a_file_with_variables_is_enough_to_choose_the_agent() {
        let brain = |flags: &[&str]| Options::parse_from([&["salmos"], flags].concat()).brain();
        assert_eq!(brain(&[]), BrainChoice::Settings);
        assert_eq!(brain(&["--env-file", "a.env"]), BrainChoice::Http);
        assert_eq!(brain(&["--env-file", "a.env", "--brain", "settings"]), BrainChoice::Settings);
    }

    #[test]
    fn the_demo_brain_has_two_names() {
        assert_eq!(parse_brain("demo"), Ok(BrainChoice::Demo));
        assert_eq!(parse_brain("mock"), parse_brain("demo"));
    }

    #[test]
    #[cfg(feature = "gui")]
    fn a_viewer_has_no_desktop_of_its_own() {
        let link = "ws://localhost:1/?token=x";
        assert_eq!(problem(&["--connect", link, "--name", "ana", "--theme", "win95"]), None);
        assert!(problem(&["--connect", link, "--brain", "demo"]).is_some());
        assert!(problem(&["--connect", link, "--headless"]).is_some());
        assert!(problem(&["--name", "ana"]).is_some());
    }
}
