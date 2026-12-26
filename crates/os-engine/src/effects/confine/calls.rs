//! The system calls that a confined command can't make. Linux answers "permission denied" to them.
//!
//! Landlock has no say about sockets of other programs, and on an older Linux none about emptying a
//! file. A filter sees only the numbers in a call, never a path. So it closes whole kinds of calls.

use std::collections::BTreeMap;
use std::env::consts::ARCH;

use seccompiler::{
    BpfProgram, Error, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition,
    SeccompFilter, SeccompRule,
};

/// No command needs these, and each is a way around the rules: the first can open a connection without
/// `socket`, the others reach the keys that Linux keeps for the person.
const FORBIDDEN: [i64; 4] =
    [libc::SYS_io_uring_setup, libc::SYS_keyctl, libc::SYS_add_key, libc::SYS_request_key];
/// What a program needs for the internet. All others stay closed, above all Unix sockets: other
/// programs of the person listen there and do what they are told, such as Docker or systemd.
const INTERNET: [i32; 3] = [libc::AF_INET, libc::AF_INET6, libc::AF_NETLINK];
/// Two connected sockets are fine, but not of these kinds: they can also write to the socket of any
/// other program.
const NOT_IN_PAIRS: [i32; 2] = [libc::SOCK_DGRAM, libc::SOCK_RAW];
/// The part of the kind of a socket that is not an option.
const KIND: i32 = 0xf;
/// Added to the number of a call, it is the same call for the few Linux systems that know x32.
const X32: i64 = 0x4000_0000;

/// A filter for one command. `guards_emptying` is for a Linux whose Landlock doesn't.
pub fn forbidden(network: bool, guards_emptying: bool) -> Result<BpfProgram, Error> {
    // Without a rule it is the whole call.
    let mut calls: BTreeMap<i64, Vec<SeccompRule>> =
        FORBIDDEN.into_iter().map(|call| (call, Vec::new())).collect();
    let sockets = if network { vec![other_than_internet()?] } else { Vec::new() };
    calls.insert(libc::SYS_socket, sockets);
    calls.insert(libc::SYS_socketpair, one_of(1, KIND, NOT_IN_PAIRS)?);
    if guards_emptying {
        // The options of `openat2` are out of sight for a filter.
        calls.extend([(libc::SYS_truncate, Vec::new()), (libc::SYS_openat2, Vec::new())]);
        calls.insert(libc::SYS_openat, emptying(2)?);
        #[cfg(target_arch = "x86_64")]
        calls.insert(libc::SYS_open, emptying(1)?);
    }
    if cfg!(target_arch = "x86_64") {
        let again: Vec<_> = calls.iter().map(|(call, rules)| (call | X32, rules.clone())).collect();
        calls.extend(again);
    }
    let denied = SeccompAction::Errno(libc::EACCES.unsigned_abs());
    let filter = SeccompFilter::new(calls, SeccompAction::Allow, denied, ARCH.try_into()?)?;
    Ok(filter.try_into()?)
}

fn other_than_internet() -> Result<SeccompRule, Error> {
    let is_other = |family| condition(0, SeccompCmpOp::Ne, family);
    let conditions: Result<Vec<_>, _> = INTERNET.into_iter().map(is_other).collect();
    Ok(SeccompRule::new(conditions?)?)
}

/// Opening a file to empty it without a wish to write, which Landlock sees as reading or as nothing.
/// Whoever does wish to write needs its permission.
fn emptying(argument: u8) -> Result<Vec<SeccompRule>, Error> {
    let options = [libc::O_RDONLY | libc::O_TRUNC, libc::O_ACCMODE | libc::O_TRUNC];
    one_of(argument, libc::O_ACCMODE | libc::O_TRUNC, options)
}

/// Matches when this part of an argument has one of the values.
fn one_of(argument: u8, part: i32, values: [i32; 2]) -> Result<Vec<SeccompRule>, Error> {
    let part = SeccompCmpOp::MaskedEq(u64::from(part.unsigned_abs()));
    let rule = |value| Ok(SeccompRule::new(vec![condition(argument, part.clone(), value)?])?);
    values.into_iter().map(rule).collect()
}

fn condition(argument: u8, is: SeccompCmpOp, value: i32) -> Result<SeccompCondition, Error> {
    let value = u64::from(value.unsigned_abs());
    Ok(SeccompCondition::new(argument, SeccompCmpArgLen::Dword, is, value)?)
}
