//! Confines commands on Linux with two parts of the kernel. Landlock decides which files a program can
//! open, and seccomp which system calls it can make. Neither needs root or another program, and nobody
//! can take them off again.
//!
//! Both count for one thread and all that it starts. So a thread of its own puts them on, starts the
//! shell and ends.

use std::env;
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;

use landlock::{
    ABI, Access, AccessFs, CompatLevel, Compatible, LandlockStatus, Ruleset, RulesetAttr,
    RulesetCreatedAttr, Scope, path_beneath_rules,
};
use rustix::thread::{CapabilitySet, CapabilitySets, set_capabilities};
use seccompiler::apply_filter;
use tempfile::TempDir;

use super::family::{self, Family};
use super::{calls, places};

/// Linux 5.19. In older ones no file can move from one folder to another, which breaks many tools.
const OLDEST: ABI = ABI::V2;
/// Linux 6.2. In older ones Landlock has no rule for emptying a file.
const KNOWS_EMPTYING: ABI = ABI::V3;
/// Linux 6.12. In older ones a confined program can also end others of the person.
const HAS_BORDERS: ABI = ABI::V6;
/// The newest rules that the library knows. A Linux that is older leaves out what it doesn't know, such
/// as the one that a command can only stop its own programs (6.12).
const NEWEST: ABI = ABI::V10;
/// Whether this Linux can do it. Tries it once.
pub fn is_possible() -> bool {
    static IS_POSSIBLE: OnceLock<bool> = OnceLock::new();
    *IS_POSSIBLE.get_or_init(|| {
        Confinement::new(Path::new("/"), Path::new("/"), false)
            .and_then(|it| it.start(|| Ok(())))
            .is_ok()
    })
}

/// The limits of one command. Its private folder is gone when this is.
pub struct Confinement {
    workspace: PathBuf,
    /// A folder that it can only read.
    skills: PathBuf,
    network: bool,
    /// More places that it can read, for a program that the person chose.
    more: Vec<PathBuf>,
    /// The newest rules for files to use. Only the tests have others than `NEWEST`.
    pub(super) newest: ABI,
    /// Its home and the place for its temporary files.
    private: TempDir,
    family: Family,
}

impl Confinement {
    pub fn new(workspace: &Path, skills: &Path, network: bool) -> io::Result<Self> {
        let private = tempfile::Builder::new().prefix("salmos-").tempdir()?;
        // The tools find their files where they always look for them.
        for folder in places::in_home(network) {
            let Some(real) = env::home_dir().map(|home| home.join(folder)) else { continue };
            let link = private.path().join(folder);
            if real.is_dir() {
                fs::create_dir_all(link.parent().unwrap_or(&link))?;
                symlink(real, link)?;
            }
        }
        let (workspace, skills) = (workspace.into(), skills.into());
        let more = Vec::new();
        let family = Family::new(private.path());
        Ok(Confinement { workspace, skills, network, more, newest: NEWEST, private, family })
    }

    /// Lets it read these places too.
    pub fn with(mut self, reads: &[PathBuf]) -> Self {
        self.more = reads.into();
        self
    }

    /// Puts a file into its home, which nobody else can open and which is gone with it.
    pub fn put(&self, name: &str, content: &str) -> io::Result<()> {
        let path = self.private.path().join(name);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(path, content)
    }

    /// Everything that runs with these limits, for whoever has to end it.
    pub fn family(&self) -> Family {
        self.family.clone()
    }

    /// Ends the program with this number, which has these limits, and everything that it started.
    pub fn end(&self, first: u32) {
        self.family.end(first);
    }

    /// The variables that are different for this command.
    pub fn environment(&self) -> [(&'static str, &Path); 2] {
        ["HOME", "TMPDIR"].map(|name| (name, self.private.path()))
    }

    /// Whatever `start` starts is confined for ever. It fails when that is not possible.
    pub fn start<T: Send>(&self, start: impl FnOnce() -> io::Result<T> + Send) -> io::Result<T> {
        let confined = || {
            let since = family::now()?;
            let known = self.limit_files().map_err(io::Error::other)?;
            let calls = calls::forbidden(self.network, known < KNOWS_EMPTYING);
            let calls = calls.map_err(io::Error::other)?;
            apply_filter(&calls).map_err(io::Error::other)?;
            // For somebody who works as root, such as in a container: root could read the memory of
            // every program. Everybody else has none of these rights anyway.
            let none = CapabilitySet::empty();
            set_capabilities(
                None,
                CapabilitySets { effective: none, permitted: none, inheritable: none },
            )?;
            self.family.begin(since, known >= HAS_BORDERS)?;
            start()
        };
        let failed = |_| Err(io::Error::other("the thread that confines it failed"));
        thread::scope(|scope| scope.spawn(confined).join().unwrap_or_else(failed))
    }

    /// From now on this thread can open only what is listed here. Returns the newest rules that this
    /// Linux knows.
    fn limit_files(&self) -> Result<ABI, Box<dyn std::error::Error + Send + Sync>> {
        let mut readable = places::system(&self.workspace);
        if let Some(home) = env::home_dir() {
            readable.extend(places::programs(&home));
            readable.extend(places::in_home(self.network).map(|folder| home.join(folder)));
        }
        readable.push(self.skills.clone());
        readable.extend(self.more.iter().cloned());
        let writable = [self.workspace.as_path(), self.private.path()];
        let (read, all) = (AccessFs::from_read(self.newest), AccessFs::from_all(self.newest));
        let status = Ruleset::default()
            .set_compatibility(CompatLevel::HardRequirement)
            .handle_access(AccessFs::from_all(OLDEST))?
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(all)?
            .scope(Scope::from_all(NEWEST))?
            .create()?
            .add_rules(path_beneath_rules(readable, read))?
            .add_rules(path_beneath_rules(places::DEVICES, read | AccessFs::WriteFile))?
            .add_rules(path_beneath_rules(writable, all))?
            .restrict_self()?;
        match status.landlock {
            LandlockStatus::Available { effective_abi, .. } => Ok(effective_abi.min(self.newest)),
            _ => Err("this Linux has no Landlock".into()),
        }
    }
}
