//! The part of WASI that a program needs to read a call, write its answer and look at the clock, and in
//! [`super::files`] the part for the files of a `compute`. For every other function of WASI, such as making a
//! folder, the answer is that there is no such thing.
//!
//! A pointer of a program is only ever a place in its own memory, and one that is outside ends the run.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use os_core::OsError;
use wasmi::{Caller, Error, ExternType, Linker, Memory, Module, Val};

use super::files;
use super::program::{Run, problem};
use crate::runtime::now_ms;

pub(super) const WASI: &str = "wasi_snapshot_preview1";
/// The numbers with which WASI says how it went.
pub(super) const DONE: i32 = 0;
pub(super) const NO_SUCH_FILE: i32 = 8;

/// The most that a program can answer.
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
/// How much of what it says about a mistake is kept.
const MAX_ERRORS: usize = 2000;
/// The longest name of a file that is read.
const MAX_NAME: usize = 4096;
/// The most random bytes in one call.
const MAX_RANDOM: usize = 64 * 1024;

/// The standard input, output and error of one run.
pub(super) struct Pipes {
    input: Vec<u8>,
    /// How much of the input the program has read.
    read: usize,
    pub output: Vec<u8>,
    pub errors: Vec<u8>,
}

impl Pipes {
    pub fn new(input: Vec<u8>) -> Pipes {
        Pipes { input, read: 0, output: Vec::new(), errors: Vec::new() }
    }
}

/// Gives a program all the functions that it asks for. One that wants something else can't start.
pub(super) fn link(module: &Module) -> Result<Linker<Run>, OsError> {
    let mut linker = Linker::new(module.engine());
    add_known(&mut linker).and_then(|()| files::add_known(&mut linker)).map_err(problem)?;
    for import in module.imports() {
        let (from, name) = (import.module(), import.name());
        let ExternType::Func(kind) = import.ty() else {
            return Err(problem(format!("it wants `{from}.{name}`, which SalmOS doesn't have")));
        };
        let is_known = KNOWN.contains(&name) || files::KNOWN.contains(&name);
        match from {
            WASI if is_known => {}
            WASI => {
                let refuse = |_: Caller<'_, Run>, _: &[Val], results: &mut [Val]| {
                    results.iter_mut().for_each(|result| *result = Val::I32(NO_SUCH_FILE));
                    Ok(())
                };
                // A program can list the same function twice.
                linker.allow_shadowing(true);
                linker.func_new(WASI, name, kind.clone(), refuse).map_err(problem)?;
            }
            _ => {
                let text = format!("it wants `{from}.{name}`. SalmOS only has WASI, version 1");
                return Err(problem(text));
            }
        }
    }
    Ok(linker)
}

const KNOWN: [&str; 9] = [
    "fd_read",
    "fd_write",
    "args_get",
    "args_sizes_get",
    "environ_get",
    "environ_sizes_get",
    "clock_time_get",
    "random_get",
    "proc_exit",
];

fn add_known(linker: &mut Linker<Run>) -> Result<(), Error> {
    linker.func_wrap(WASI, "fd_read", read)?;
    linker.func_wrap(WASI, "fd_write", write)?;
    linker.func_wrap(WASI, "clock_time_get", clock)?;
    linker.func_wrap(WASI, "random_get", random)?;
    // Neither arguments nor variables.
    let nothing = |_: Caller<'_, Run>, _: i32, _: i32| DONE;
    for name in ["args_get", "environ_get"] {
        linker.func_wrap(WASI, name, nothing)?;
    }
    for name in ["args_sizes_get", "environ_sizes_get"] {
        linker.func_wrap(WASI, name, |mut caller: Caller<'_, Run>, count: i32, size: i32| {
            put(&mut caller, count, &0u32.to_le_bytes())?;
            put(&mut caller, size, &0u32.to_le_bytes())
        })?;
    }
    let exit = |code: i32| -> Result<(), Error> { Err(Error::i32_exit(code)) };
    linker.func_wrap(WASI, "proc_exit", exit)?;
    Ok(())
}

/// Puts the next part of the input, or of a file, into a list of places.
fn read(
    mut caller: Caller<'_, Run>,
    file: i32,
    places: i32,
    count: i32,
    total: i32,
) -> Result<i32, Error> {
    if file != 0 {
        return files::read(caller, file, None, places, count, total);
    }
    let mut sum = 0;
    for index in 0..count {
        let (start, length) = place(&caller, places, index)?;
        let (memory, run) = memory(&caller)?.data_and_store_mut(&mut caller);
        let input = &run.pipes.input[run.pipes.read..];
        let length = length.min(input.len());
        let end = start.saturating_add(length);
        memory.get_mut(start..end).ok_or_else(outside)?.copy_from_slice(&input[..length]);
        run.pipes.read += length;
        sum += length;
    }
    put(&mut caller, total, &(sum as u32).to_le_bytes())
}

/// Takes what is at a list of places as output, or as words about a mistake.
fn write(
    mut caller: Caller<'_, Run>,
    file: i32,
    places: i32,
    count: i32,
    total: i32,
) -> Result<i32, Error> {
    let mut sum = 0u32;
    for index in 0..count {
        let (start, length) = place(&caller, places, index)?;
        let (memory, run) = memory(&caller)?.data_and_store_mut(&mut caller);
        let words = memory.get(start..start.saturating_add(length)).ok_or_else(outside)?;
        match file {
            1 if run.pipes.output.len() + length > MAX_OUTPUT => {
                return Err(Error::new("its answer is larger than 32 MB"));
            }
            1 => run.pipes.output.extend(words),
            2 => {
                let room = MAX_ERRORS.saturating_sub(run.pipes.errors.len());
                run.pipes.errors.extend(&words[..length.min(room)]);
            }
            _ => return Ok(NO_SUCH_FILE),
        }
        sum = sum.wrapping_add(length as u32);
    }
    put(&mut caller, total, &sum.to_le_bytes())
}

/// Every clock is the one of the computer, in nanoseconds.
fn clock(mut caller: Caller<'_, Run>, _: i32, _: i64, time: i32) -> Result<i32, Error> {
    put(&mut caller, time, &(now_ms() * 1_000_000).to_le_bytes())
}

/// Good enough for a game, and not for a secret.
fn random(mut caller: Caller<'_, Run>, start: i32, length: i32) -> Result<i32, Error> {
    let length = length as u32 as usize;
    if length > MAX_RANDOM {
        return Err(Error::new("it wants too many random numbers at once"));
    }
    let source = RandomState::new();
    let bytes = (0..length.div_ceil(8) as u64).flat_map(|number| {
        let mut hasher = source.build_hasher();
        hasher.write_u64(number);
        hasher.finish().to_le_bytes()
    });
    let bytes: Vec<u8> = bytes.take(length).collect();
    put(&mut caller, start, &bytes)
}

pub(super) fn memory(caller: &Caller<'_, Run>) -> Result<Memory, Error> {
    let memory = caller.get_export("memory").and_then(|export| export.into_memory());
    memory.ok_or_else(|| Error::new("it doesn't export its memory"))
}

pub(super) fn put(caller: &mut Caller<'_, Run>, start: i32, bytes: &[u8]) -> Result<i32, Error> {
    let start = start as u32 as usize;
    memory(caller)?.write(caller, start, bytes).map_err(|_| outside())?;
    Ok(DONE)
}

/// A part of the memory that is not longer than a name.
pub(super) fn bytes_at(
    caller: &Caller<'_, Run>,
    start: i32,
    length: i32,
) -> Result<Vec<u8>, Error> {
    let mut bytes = vec![0; (length as u32 as usize).min(MAX_NAME)];
    memory(caller)?.read(caller, start as u32 as usize, &mut bytes).map_err(|_| outside())?;
    Ok(bytes)
}

/// The start and the length of a place in a list of them.
pub(super) fn place(
    caller: &Caller<'_, Run>,
    places: i32,
    index: i32,
) -> Result<(usize, usize), Error> {
    let entry = (places as u32 as usize).saturating_add(index as usize * 8);
    let mut numbers = [0; 8];
    memory(caller)?.read(caller, entry, &mut numbers).map_err(|_| outside())?;
    let [a, b, c, d, e, f, g, h] = numbers;
    Ok((u32::from_le_bytes([a, b, c, d]) as usize, u32::from_le_bytes([e, f, g, h]) as usize))
}

pub(super) fn outside() -> Error {
    Error::new("it uses a place outside of its memory")
}
