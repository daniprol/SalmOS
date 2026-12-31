//! Programs that a command leaves in the background, and that try to stay.

use super::*;

/// It has a session of its own and no parent that still runs, and then also none of our variables.
#[test]
fn a_program_that_a_command_leaves_ends_with_it() {
    let Some(place) = Place::new() else { return };
    let ready = place.all.path().join("work/ready");
    for (hides, on_an_old_linux) in [("env -i", false), ("", false), ("", true)] {
        if !hides.is_empty() && !knows_all() {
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
        assert!(is_over, "{hides} {state}");
    }
}

/// One that is always about to become another one is the hardest to find.
#[test]
fn a_program_that_is_always_on_the_move_ends_too() {
    let Some(place) = Place::new() else { return };
    let work = place.all.path().join("work");
    for (next, on_an_old_linux) in [("exec sh", true), ("exec sh", false), ("setsid sh", false)] {
        if !on_an_old_linux && !knows_all() {
            eprintln!("SKIPPED: this Linux can't find a program that hides");
            continue;
        }
        let and_leave = if next.starts_with("exec") { "" } else { " &" };
        // It ends some day, also when this test fails.
        let again = format!("echo $1 > at; [ $1 -gt 5000 ] || {next} again $(($1 + 1)){and_leave}");
        fs::write(work.join("again"), again).unwrap();
        let command = "(setsid sh again 1 > /dev/null 2>&1 &); until [ -s at ]; do :; done";
        let result = if on_an_old_linux {
            place.run_on_an_old_linux(command)
        } else {
            place.run(command, false)
        };
        assert_eq!(result["code"], 0, "{result}");
        let at = work.join("at");
        fs::remove_file(&at).unwrap();
        // Whoever is still there writes it again.
        for _ in 0..2000 {
            fs::read_dir("/proc").unwrap().for_each(drop);
        }
        assert!(!at.exists(), "{next}, on an old Linux: {on_an_old_linux}");
    }
}

/// Whether Linux lets us find all that a command started.
fn knows_all() -> bool {
    let version = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let mut version = version.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    (version.next(), version.next()) >= (Some(6), Some(12))
}
