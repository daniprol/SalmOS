//! The files of a [`os_core::Command::Compute`], for the program that asked for them. It opens them like any
//! program does, by the names that it gave to the command, and can read every part of them. There is no other
//! file, no folder to list and no way to write, and in all other calls there are no files at all.
//!
//! The gate has seen every one of these files, and SalmOS opened them itself before the program starts. So a
//! name never leads to a place on the disk here: it is only compared with the names of the files that are there.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use wasmi::{Caller, Error, Linker};

use super::program::Run;
use super::wasi::{DONE, NO_SUCH_FILE, WASI, bytes_at, memory, outside, place, put};

/// The numbers with which WASI says how it went.
const INVALID: i32 = 28;
const FAILED: i32 = 29;
const NOT_THERE: i32 = 44;
const ONLY_TO_READ: i32 = 69;
/// The kinds of files.
const FOLDER_KIND: u8 = 3;
const FILE_KIND: u8 = 4;
/// Everything below is a pipe, this is the folder with the files, and those that are open come after it.
const FOLDER: i32 = 3;
/// The flags for a file that is to be made or emptied.
const MAKES: i32 = 1 | 8;
/// The most files that a program can have open.
const MAX_OPEN: usize = 100;

pub(super) const KNOWN: [&str; 11] = [
    "fd_prestat_get",
    "fd_prestat_dir_name",
    "fd_fdstat_get",
    "fd_filestat_get",
    "path_filestat_get",
    "path_open",
    "fd_pread",
    "fd_seek",
    "fd_tell",
    "fd_close",
    "sched_yield",
];

/// The files of one run.
#[derive(Default)]
pub(super) struct Files {
    known: Vec<(String, File)>,
    open: Vec<Option<Open>>,
}

struct Open {
    /// Which of the files it is.
    file: usize,
    /// Where the next read begins.
    at: u64,
}

impl Files {
    pub fn new(known: Vec<(String, File)>) -> Files {
        let known = known.into_iter().map(|(name, file)| (plain(&name).to_string(), file));
        Files { known: known.collect(), open: Vec::new() }
    }

    fn named(&self, name: &str) -> Option<usize> {
        self.known.iter().position(|(known, _)| known == plain(name))
    }

    fn open(&mut self, number: i32) -> Option<&mut Open> {
        let index = usize::try_from(number.checked_sub(FOLDER + 1)?).ok()?;
        self.open.get_mut(index)?.as_mut()
    }

    fn size(&self, file: usize) -> std::io::Result<u64> {
        self.known[file].1.metadata().map(|about| about.len())
    }

    /// Reads from where the file is now, or from `at` without going there.
    fn read(&mut self, number: i32, at: Option<u64>, into: &mut [u8]) -> Result<usize, i32> {
        let open = self.open(number).ok_or(NO_SUCH_FILE)?;
        let (file, from) = (open.file, at.unwrap_or(open.at));
        // The same file can be open twice, so the place is never the one of the disk.
        let mut reader = &self.known[file].1;
        let read = reader.seek(SeekFrom::Start(from)).and_then(|_| reader.read(into));
        let read = read.map_err(|_| FAILED)?;
        if at.is_none()
            && let Some(open) = self.open(number)
        {
            open.at = from + read as u64;
        }
        Ok(read)
    }
}

/// A library can write `./a.csv` or `/a.csv` for `a.csv`.
fn plain(name: &str) -> &str {
    name.trim_start_matches("./").trim_start_matches('/')
}

pub(super) fn add_known(linker: &mut Linker<Run>) -> Result<(), Error> {
    linker.func_wrap(WASI, "fd_prestat_get", |mut caller: Caller<'_, Run>, fd: i32, at: i32| {
        if !is_folder(&caller, fd) {
            return Ok(NO_SUCH_FILE);
        }
        // A folder, with a name of one letter.
        put(&mut caller, at, &[0, 0, 0, 0, 1, 0, 0, 0])
    })?;
    linker.func_wrap(
        WASI,
        "fd_prestat_dir_name",
        |mut caller: Caller<'_, Run>, fd: i32, at: i32, length: i32| {
            if !is_folder(&caller, fd) || length < 1 {
                return Ok(NO_SUCH_FILE);
            }
            put(&mut caller, at, b".")
        },
    )?;
    linker.func_wrap(WASI, "fd_fdstat_get", about_open)?;
    linker.func_wrap(
        WASI,
        "fd_filestat_get",
        |mut caller: Caller<'_, Run>, fd: i32, at: i32| {
            if is_folder(&caller, fd) {
                return put(&mut caller, at, &about(FOLDER_KIND, 0));
            }
            let files = &mut caller.data_mut().files;
            let Some(file) = files.open(fd).map(|open| open.file) else { return Ok(NO_SUCH_FILE) };
            let Ok(size) = files.size(file) else { return Ok(FAILED) };
            put(&mut caller, at, &about(FILE_KIND, size))
        },
    )?;
    linker.func_wrap(
        WASI,
        "path_filestat_get",
        |mut caller: Caller<'_, Run>, fd: i32, _: i32, name: i32, length: i32, at: i32| {
            if !is_folder(&caller, fd) {
                return Ok(NO_SUCH_FILE);
            }
            let name = bytes_at(&caller, name, length)?;
            let files = &caller.data().files;
            let name = String::from_utf8_lossy(&name);
            let about = match (files.named(&name), &*name) {
                (Some(file), _) => files.size(file).map(|size| about(FILE_KIND, size)),
                (None, "" | "." | "/") => Ok(about(FOLDER_KIND, 0)),
                (None, _) => return Ok(NOT_THERE),
            };
            let Ok(about) = about else { return Ok(FAILED) };
            put(&mut caller, at, &about)
        },
    )?;
    linker.func_wrap(WASI, "path_open", open)?;
    linker.func_wrap(
        WASI,
        "fd_pread",
        |caller: Caller<'_, Run>, fd: i32, places: i32, count: i32, at: i64, total: i32| {
            read(caller, fd, Some(at as u64), places, count, total)
        },
    )?;
    linker.func_wrap(WASI, "fd_seek", seek)?;
    linker.func_wrap(WASI, "fd_tell", |caller: Caller<'_, Run>, fd: i32, to: i32| {
        seek(caller, fd, 0, 1, to)
    })?;
    linker.func_wrap(WASI, "fd_close", |mut caller: Caller<'_, Run>, fd: i32| {
        let files = &mut caller.data_mut().files;
        if files.open(fd).is_none() {
            return NO_SUCH_FILE;
        }
        files.open[(fd - FOLDER - 1) as usize] = None;
        DONE
    })?;
    // Libraries for waiting call it. There is nobody to wait for.
    linker.func_wrap(WASI, "sched_yield", |_: Caller<'_, Run>| DONE)?;
    Ok(())
}

fn is_folder(caller: &Caller<'_, Run>, number: i32) -> bool {
    number == FOLDER && !caller.data().files.known.is_empty()
}

/// Opens a file by its name. Only to read.
#[expect(clippy::too_many_arguments, reason = "WASI has them")]
fn open(
    mut caller: Caller<'_, Run>,
    folder: i32,
    _: i32,
    name: i32,
    length: i32,
    how: i32,
    _: i64,
    _: i64,
    _: i32,
    number: i32,
) -> Result<i32, Error> {
    if !is_folder(&caller, folder) {
        return Ok(NO_SUCH_FILE);
    }
    let name = bytes_at(&caller, name, length)?;
    let files = &mut caller.data_mut().files;
    let Some(file) = files.named(&String::from_utf8_lossy(&name)) else { return Ok(NOT_THERE) };
    if how & MAKES != 0 {
        return Ok(ONLY_TO_READ);
    }
    let free = files.open.iter().position(Option::is_none).unwrap_or(files.open.len());
    if free >= MAX_OPEN {
        return Ok(FAILED);
    }
    if free == files.open.len() {
        files.open.push(None);
    }
    files.open[free] = Some(Open { file, at: 0 });
    put(&mut caller, number, &(free as i32 + FOLDER + 1).to_le_bytes())
}

/// Puts the next part of a file into a list of places.
pub(super) fn read(
    mut caller: Caller<'_, Run>,
    number: i32,
    mut at: Option<u64>,
    places: i32,
    count: i32,
    total: i32,
) -> Result<i32, Error> {
    let mut sum = 0u32;
    for index in 0..count {
        let (start, length) = place(&caller, places, index)?;
        let (memory, run) = memory(&caller)?.data_and_store_mut(&mut caller);
        let into = memory.get_mut(start..start.saturating_add(length)).ok_or_else(outside)?;
        let read = match run.files.read(number, at, into) {
            Ok(read) => read,
            Err(problem) => return Ok(problem),
        };
        at = at.map(|at| at.saturating_add(read as u64));
        sum = sum.wrapping_add(read as u32);
        if read < length {
            break;
        }
    }
    put(&mut caller, total, &sum.to_le_bytes())
}

fn seek(
    mut caller: Caller<'_, Run>,
    number: i32,
    by: i64,
    from: i32,
    to: i32,
) -> Result<i32, Error> {
    let files = &mut caller.data_mut().files;
    let Some((file, now)) = files.open(number).map(|open| (open.file, open.at)) else {
        return Ok(NO_SUCH_FILE);
    };
    let start = match from {
        0 => Some(0),
        1 => Some(now),
        2 => files.size(file).ok(),
        _ => return Ok(INVALID),
    };
    let Some(new) = start.and_then(|start| start.checked_add_signed(by)) else {
        return Ok(INVALID);
    };
    if let Some(open) = files.open(number) {
        open.at = new;
    }
    put(&mut caller, to, &new.to_le_bytes())
}

/// What a program may do with something that is open.
fn about_open(mut caller: Caller<'_, Run>, number: i32, at: i32) -> Result<i32, Error> {
    let kind = match number {
        _ if is_folder(&caller, number) => FOLDER_KIND,
        _ if caller.data_mut().files.open(number).is_some() => FILE_KIND,
        _ => return Ok(NO_SUCH_FILE),
    };
    let mut bytes = [0; 24];
    bytes[0] = kind;
    // Libraries look here before they try. What is really possible is up to the functions above.
    bytes[8..].fill(0xff);
    put(&mut caller, at, &bytes)
}

/// The kind and the size of a file, in the places where WASI has them. Everything else is zero, such as when it
/// was changed.
fn about(kind: u8, size: u64) -> [u8; 64] {
    let mut bytes = [0; 64];
    bytes[16] = kind;
    bytes[24] = 1;
    bytes[32..40].copy_from_slice(&size.to_le_bytes());
    bytes
}
