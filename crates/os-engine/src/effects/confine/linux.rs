//! Confines commands on Linux with two parts of the kernel. Landlock decides which files a program can
//! open, and seccomp which system calls it can make. Neither needs root or another program, and nobody
//! can take them off again.
//!
//! Both count for one thread and all that it starts. So a thread of its own puts them on, starts the
//! shell and ends.

use std::collections::BTreeMap;
use std::env::{self, consts::ARCH};
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;

use landlock::{
    ABI, Access, AccessFs, CompatLevel, Compatible, Ruleset, RulesetAttr, RulesetCreatedAttr,
    RulesetStatus, Scope, path_beneath_rules,
};
use rustix::thread::{CapabilitySet, CapabilitySets, set_capabilities};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule, apply_filter,
};
use tempfile::TempDir;

use super::places;

/// Linux 6.2. Older ones let a command empty files that it can't write to, so there we don't say that
/// it is confined.
const OLDEST: ABI = ABI::V3;
/// The newest rules that the library knows. A Linux that is older leaves out what it doesn't know, such
/// as the one that a command can only stop its own programs (6.12).
const NEWEST: ABI = ABI::V10;
/// No command needs these, and each is a way around the rules: the first can open a connection without
/// `socket`, the others reach the keys that Linux keeps for the person.
const FORBIDDEN: [i64; 4] =
    [libc::SYS_io_uring_setup, libc::SYS_keyctl, libc::SYS_add_key, libc::SYS_request_key];
/// What a program needs for the internet. All others stay closed, above all Unix sockets: other
/// programs of the person listen there and do what they are told, such as Docker or systemd.
const INTERNET: [i32; 3] = [libc::AF_INET, libc::AF_INET6, libc::AF_NETLINK];
/// Added to the number of a call, it is the same call for the few Linux systems that know x32.
const X32: i64 = 0x4000_0000;

/// Whether this Linux can do it. Tries it once.
pub fn is_possible() -> bool {
    static IS_POSSIBLE: OnceLock<bool> = OnceLock::new();
    *IS_POSSIBLE.get_or_init(|| {
        Confinement::new(Path::new("/"), false).and_then(|it| it.start(|| Ok(()))).is_ok()
    })
}

/// The limits of one command. Its private folder is gone when this is.
pub struct Confinement {
    workspace: PathBuf,
    network: bool,
    /// Its home and the place for its temporary files.
    private: TempDir,
}

impl Confinement {
    pub fn new(workspace: &Path, network: bool) -> io::Result<Self> {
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
        Ok(Confinement { workspace: workspace.into(), network, private })
    }

    /// The variables that are different for this command.
    pub fn environment(&self) -> [(&'static str, &Path); 2] {
        ["HOME", "TMPDIR"].map(|name| (name, self.private.path()))
    }

    /// Whatever `start` starts is confined for ever. It fails when that is not possible.
    pub fn start<T: Send>(&self, start: impl FnOnce() -> io::Result<T> + Send) -> io::Result<T> {
        let confined = || {
            self.limit_files().map_err(io::Error::other)?;
            let calls = self.forbidden_calls().map_err(io::Error::other)?;
            apply_filter(&calls).map_err(io::Error::other)?;
            // For somebody who works as root, such as in a container: root could read the memory of
            // every program. Everybody else has none of these rights anyway.
            let none = CapabilitySet::empty();
            set_capabilities(
                None,
                CapabilitySets { effective: none, permitted: none, inheritable: none },
            )?;
            start()
        };
        let failed = |_| Err(io::Error::other("the thread that confines it failed"));
        thread::scope(|scope| scope.spawn(confined).join().unwrap_or_else(failed))
    }

    /// From now on this thread can open only what is listed here.
    fn limit_files(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut readable = places::system(&self.workspace);
        if let Some(home) = env::home_dir() {
            readable.extend(places::programs(&home));
            readable.extend(places::in_home(self.network).map(|folder| home.join(folder)));
        }
        let writable = [self.workspace.as_path(), self.private.path()];
        let (read, all) = (AccessFs::from_read(NEWEST), AccessFs::from_all(NEWEST));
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
        match status.ruleset {
            RulesetStatus::NotEnforced => Err("this Linux has no Landlock".into()),
            _ => Ok(()),
        }
    }

    /// A filter for the system calls that answers "permission denied" to some.
    fn forbidden_calls(&self) -> Result<BpfProgram, seccompiler::Error> {
        let mut calls: BTreeMap<i64, Vec<SeccompRule>> =
            FORBIDDEN.into_iter().map(|call| (call, Vec::new())).collect();
        let is_other = |family: i32| {
            let family = u64::from(family.unsigned_abs());
            SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Ne, family)
        };
        let no_internet: Result<Vec<_>, _> = INTERNET.into_iter().map(is_other).collect();
        // Without a rule it is the whole call.
        let sockets = if self.network { vec![SeccompRule::new(no_internet?)?] } else { Vec::new() };
        calls.insert(libc::SYS_socket, sockets);
        if cfg!(target_arch = "x86_64") {
            let again: Vec<_> =
                calls.iter().map(|(call, rules)| (call | X32, rules.clone())).collect();
            calls.extend(again);
        }
        let denied = SeccompAction::Errno(libc::EACCES.unsigned_abs());
        let filter = SeccompFilter::new(calls, SeccompAction::Allow, denied, ARCH.try_into()?)?;
        Ok(filter.try_into()?)
    }
}
