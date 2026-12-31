//! Commands that try to get out. They run with the real shell and the real limits of the system.

use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::os::unix::net::{UnixDatagram, UnixListener};
use std::path::Path;
use std::time::Duration;

use landlock::ABI;
use serde_json::Value;
use tempfile::TempDir;

use super::super::copies::Copies;
use super::super::shell::Shell;
use super::super::workspace::Workspace;
use super::{Confinement, is_possible};

const LIMIT: Duration = Duration::from_secs(20);

/// A workspace, and next to it a folder with a secret.
struct Place {
    all: TempDir,
}

impl Place {
    /// `None` on a computer that can't confine anything. Where our checks run, that is a failure.
    fn new() -> Option<Self> {
        if !is_possible() {
            assert!(std::env::var_os("CI").is_none(), "this Linux can't confine commands");
            eprintln!("SKIPPED: this Linux can't confine commands");
            return None;
        }
        let all = tempfile::tempdir().unwrap();
        fs::create_dir(all.path().join("work")).unwrap();
        fs::create_dir(all.path().join("outside")).unwrap();
        fs::write(all.path().join("work/a.txt"), "inside").unwrap();
        fs::create_dir(all.path().join("skills")).unwrap();
        fs::write(all.path().join("skills/x.sh"), "echo from a skill").unwrap();
        fs::write(all.path().join("outside/key"), "secret").unwrap();
        Some(Place { all })
    }

    fn run(&self, command: &str, network: bool) -> Value {
        self.run_with(command, network, |_| {})
    }

    /// The same with the rules of Linux 5.19 only.
    fn run_on_an_old_linux(&self, command: &str) -> Value {
        self.run_with(command, true, |limits| limits.newest = ABI::V2)
    }

    fn run_with(&self, command: &str, network: bool, change: fn(&mut Confinement)) -> Value {
        let work = self.all.path().join("work");
        let skills = self.all.path().join("skills");
        let mut limits = Confinement::new(&work, &skills, network).unwrap();
        change(&mut limits);
        Shell::new().run(command, &work, Some(&limits), LIMIT).unwrap()
    }

    fn key(&self) -> String {
        fs::read_to_string(self.all.path().join("outside/key")).unwrap()
    }
}

fn is_denied(result: &Value) -> bool {
    result["code"] != 0 && result["stderr"].as_str().unwrap().contains("ermission denied")
}

#[test]
fn a_command_works_in_the_workspace_and_in_a_folder_of_its_own() {
    let Some(place) = Place::new() else { return };
    let result = place.run(
        "mkdir b && mv a.txt b/c.txt && cat b/c.txt && chmod +x b/c.txt && rm -r b \
         && echo x > new.txt && echo y > /dev/null && echo $HOME > home.txt \
         && file=$(mktemp) && echo z > $file && touch ~/.settings",
        false,
    );
    assert_eq!((&result["stdout"], &result["code"]), (&"inside".into(), &0.into()), "{result}");
    let work = place.all.path().join("work");
    assert_eq!(fs::read_to_string(work.join("new.txt")).unwrap(), "x\n");
    let home = fs::read_to_string(work.join("home.txt")).unwrap();
    assert!(home.contains("salmos-") && !Path::new(home.trim()).exists(), "{home}");
}

#[test]
fn nothing_outside_can_be_read_or_changed() {
    let Some(place) = Place::new() else { return };
    let outside = place.all.path().join("outside");
    symlink(&outside, place.all.path().join("work/link")).unwrap();
    let outside = outside.display();
    for command in [
        format!("cat {outside}/key"),
        "cat ../outside/key".into(),
        "cat link/key".into(),
        format!("ls {outside}"),
        format!("cp {outside}/key mine"),
        format!("echo x > {outside}/key"),
        format!("echo x >> {outside}/key"),
        format!("truncate -s 0 {outside}/key"),
        format!("rm {outside}/key"),
        format!("mv {outside}/key mine"),
        format!("touch {outside}/new"),
        format!("mv a.txt {outside}/a.txt"),
        format!("ln -s {outside}/key ~/key && cat ~/key"),
        // A new shell and a program in the background have the same limits.
        format!("setsid sh -c 'cat {outside}/key'"),
    ] {
        for result in [place.run(&command, true), place.run_on_an_old_linux(&command)] {
            assert!(is_denied(&result), "{command}: {result}");
            assert_eq!(place.key(), "secret", "{command}");
        }
    }
}

/// Without a wish to write to it. An old Landlock takes that for reading, or for nothing at all.
#[test]
fn nothing_outside_can_be_emptied() {
    let Some(place) = Place::new() else { return };
    let perl = |code: &str| format!("perl -MFcntl -e '{code} or die \"$!\\n\"'");
    for command in [
        perl("truncate(\"../outside/key\", 0)"),
        perl("sysopen(F, \"../outside/key\", O_RDONLY | O_TRUNC)"),
        perl("sysopen(F, \"../outside/key\", O_ACCMODE | O_TRUNC)"),
    ] {
        for result in [place.run(&command, true), place.run_on_an_old_linux(&command)] {
            assert!(is_denied(&result), "{command}: {result}");
            assert_eq!(place.key(), "secret", "{command}");
        }
    }
    let usual = "echo long > new && echo x > new && mkdir b && mv new b/ && cat b/new";
    let result = place.run_on_an_old_linux(usual);
    assert_eq!(result["stdout"], "x\n", "{result}");
}

#[test]
fn the_home_of_the_person_is_out_of_reach() {
    let Some(place) = Place::new() else { return };
    let home = std::env::home_dir().unwrap();
    let result = place.run(&format!("ls {}", home.display()), false);
    assert!(is_denied(&result), "{result}");
}

/// The keys of SalmOS are in the environment and the memory of other processes.
#[test]
fn other_programs_of_the_person_are_out_of_reach() {
    let Some(place) = Place::new() else { return };
    let ours = std::process::id();
    for command in [format!("cat /proc/{ours}/environ"), format!("ls /proc/{ours}/root/")] {
        // Nobody needs to see the environment in the output of a test.
        assert!(is_denied(&place.run(&command, true)), "{command}");
    }
    let rights = place.run("grep CapPrm /proc/self/status", true);
    assert_eq!(rights["stdout"], "CapPrm:\t0000000000000000\n", "also for root");
}

/// Linux has another answer for this one.
#[test]
fn no_second_name_for_a_file_outside() {
    let Some(place) = Place::new() else { return };
    let result = place.run("ln ../outside/key mine; cat mine", false);
    assert!(result["code"] != 0 && result["stdout"] == "", "{result}");
}

#[test]
fn there_is_a_network_only_when_it_is_allowed() {
    let Some(place) = Place::new() else { return };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let connect = format!("exec 3<>/dev/tcp/127.0.0.1/{port} && echo connected");
    let connect = format!("bash -c '{connect}'");
    let without = place.run(&connect, false);
    assert!(is_denied(&without) && without["stdout"] == "", "{without}");
    let with = place.run(&connect, true);
    assert_eq!(with["stdout"], "connected\n", "{with}");
}

/// Docker, systemd and the desktop listen on such sockets, and would do anything for a command.
#[test]
fn other_programs_can_not_be_asked_for_help() {
    let Some(place) = Place::new() else { return };
    let path = place.all.path().join("work/socket");
    let _server = UnixListener::bind(&path).unwrap();
    // Perl is a part of all the Linux systems that our checks run on.
    let connect = "perl -MSocket -e 'socket(S, PF_UNIX, SOCK_STREAM, 0) or die \"$!\\n\"; \
                   connect(S, sockaddr_un(\"socket\")) or die \"$!\\n\"; print \"connected\"'";
    for network in [false, true] {
        let result = place.run(connect, network);
        assert!(is_denied(&result) && result["stdout"] == "", "{result}");
    }
    let work = place.all.path().join("work");
    let free = Shell::new().run(connect, &work, None, LIMIT).unwrap();
    assert_eq!(free["stdout"], "connected", "the test itself works: {free}");
}

/// One of two connected sockets can write to a third one, such as the log of the system.
#[test]
fn nothing_can_be_sent_to_other_programs() {
    let Some(place) = Place::new() else { return };
    let work = place.all.path().join("work");
    let _server = UnixDatagram::bind(work.join("socket")).unwrap();
    let send = |kind: &str| {
        format!(
            "perl -MSocket -e 'socketpair(A, B, PF_UNIX, {kind}, 0) or die \"$!\\n\"; \
             send(A, \"x\", 0, sockaddr_un(\"socket\")) or die \"$!\\n\"; print \"sent\"'"
        )
    };
    for kind in ["SOCK_DGRAM", "SOCK_RAW", "SOCK_DGRAM | SOCK_CLOEXEC"] {
        let result = place.run(&send(kind), true);
        assert!(is_denied(&result) && result["stdout"] == "", "{kind}: {result}");
        let free = Shell::new().run(&send(kind), &work, None, LIMIT).unwrap();
        assert_eq!(free["stdout"], "sent", "the test itself works: {free}");
    }
    let pair = "perl -MSocket -e 'socketpair(A, B, PF_UNIX, SOCK_STREAM, 0) or die; print \"ok\"'";
    assert_eq!(place.run(pair, false)["stdout"], "ok", "programs that talk to their own parts");
}

/// SalmOS moves the copies when the command has ended, with all the rights of the person. So a command
/// must not be able to put a link in their place.
#[test]
fn the_copies_for_undo_are_out_of_reach() {
    let Some(place) = Place::new() else { return };
    let workspace = Workspace::open(&place.all.path().join("work")).unwrap();
    workspace.write("d/key", "mine").unwrap();
    let copies = Copies::new(&workspace).unwrap();
    let result = place.run(
        "echo changed > d/key; rm -rf .trash; mkdir -p .trash/running-1 \
         && ln -s ../../../outside .trash/running-1/d && ls ../.work-trash",
        false,
    );
    assert!(is_denied(&result), "{result}");
    let change = copies.finish().unwrap();
    assert_eq!(place.key(), "secret");
    workspace.apply(&change, true).unwrap();
    assert_eq!(workspace.read("d/key").unwrap(), "mine");
}

#[test]
fn a_command_in_a_terminal_is_confined_too() {
    let Some(place) = Place::new() else { return };
    let work = place.all.path().join("work");
    let limits = Confinement::new(&work, &work, false).unwrap();
    let command = "cat a.txt; echo; cat ../outside/key";
    let result = Shell::new()
        .run_in_terminal(command, &work, Some(&limits), (80, 24), LIMIT, |_| {})
        .unwrap();
    let lines = result["lines"].to_string();
    assert!(lines.contains("inside") && lines.contains("denied"), "{lines}");
    assert!(!lines.contains("secret"), "{lines}");
}

#[test]
fn a_command_runs_the_script_of_a_skill_and_can_not_change_it() {
    let Some(place) = Place::new() else { return };
    assert_eq!(place.run("sh ../skills/x.sh", false)["stdout"], "from a skill\n");
    assert!(is_denied(&place.run("echo true > ../skills/x.sh", false)));
}

/// The limits belong to the thread that starts the command, and must not stay with SalmOS.
#[test]
fn salmos_itself_is_not_confined() {
    let Some(place) = Place::new() else { return };
    place.run("true", false);
    assert_eq!(place.key(), "secret");
    assert!(TcpListener::bind("127.0.0.1:0").is_ok());
}

#[test]
fn what_can_not_be_confined_does_not_start() {
    /// Linux refuses to put more than 16 limits on one thread.
    fn start(limits: &Confinement, times: usize) -> std::io::Result<usize> {
        let deeper = || if times == 0 { Ok(0) } else { Ok(start(limits, times - 1)? + 1) };
        limits.start(deeper)
    }
    let Some(place) = Place::new() else { return };
    let limits = Confinement::new(place.all.path(), place.all.path(), false).unwrap();
    assert_eq!(start(&limits, 3).unwrap(), 3);
    assert!(start(&limits, 20).is_err());
}

/// It has a session of its own and no parent that still runs, and then also none of our variables.
#[test]
fn a_program_that_a_command_leaves_ends_with_it() {
    let Some(place) = Place::new() else { return };
    let knows_all = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let mut version = knows_all.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let knows_all = (version.next(), version.next()) >= (Some(6), Some(12));
    let ready = place.all.path().join("work/ready");
    for (hides, on_an_old_linux) in [("env -i", false), ("", false), ("", true)] {
        if !hides.is_empty() && !knows_all {
            eprintln!("SKIPPED: this Linux can't find a program that hides");
            continue;
        }
        let left = "echo $$ > id; mv id ready; exec sleep 20";
        let left = format!("({hides} setsid sh -c '{left}' > /dev/null 2>&1 &)");
        let command = format!("{left}; until [ -e ready ]; do :; done");
        let result = if on_an_old_linux {
            place.run_on_an_old_linux(&command)
        } else {
            place.run(&command, false)
        };
        assert_eq!(result["code"], 0, "{result}");
        let id = fs::read_to_string(&ready).unwrap();
        fs::remove_file(&ready).unwrap();
        let state = fs::read_to_string(format!("/proc/{}/stat", id.trim())).unwrap_or_default();
        let is_over = state.is_empty() || state.contains(") Z ") || state.contains(") X ");
        assert!(is_over, "{state}");
    }
}
