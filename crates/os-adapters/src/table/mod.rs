//! Works out the formulas of tables with IronCalc.
//!
//! A formula can come from anywhere, and some of them take minutes, or all the memory. So a second `salmos` program
//! calculates, see [`apart`]. It gets the lines of the table and answers with what the cells show, both as
//! JSON.
//!
//! - this file: asks the program, and is the program.
//! - [`reading`] and [`writing`]: Excel files, for [`crate::office`].
//! - [`cells`]: from lines to cells, and from results to what shows.

#[cfg(test)]
mod book_tests;
mod cells;
pub(crate) mod reading;
#[cfg(test)]
mod tests;
pub(crate) mod writing;

use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use jiff::tz::TimeZone;
use os_core::document::results::Results;
use os_core::{Calculator, Line, OsError, tr};

use crate::apart;

/// The first argument of the program when it calculates. The second one is the time zone, for `TODAY()`.
pub const CALCULATOR: &str = "calculate";
const TIMEOUT: Duration = Duration::from_secs(10);
/// The answer can be longer than the lines, but not without an end.
const MOST_BYTES: u64 = 256 * 1024 * 1024;

/// `program` is the path of `salmos` itself.
pub fn connect(program: PathBuf) -> Calculator {
    Arc::new(move |lines| {
        let zone = TimeZone::system();
        let mut command = Command::new(&program);
        command.args([CALCULATOR, zone.iana_name().unwrap_or("UTC")]);
        ask(command, lines)
    })
}

fn ask(command: Command, lines: &[Line]) -> Result<Results, OsError> {
    let answer = apart::ask(command, serde_json::to_vec(lines)?, TIMEOUT, MOST_BYTES)?;
    // IronCalc sometimes prints something of its own, so only the last line is the answer.
    let last = answer.rsplit(|byte| *byte == b'\n').next().unwrap_or_default();
    let results: Option<Results> = serde_json::from_slice(last).ok();
    let results = results.filter(|results| results.len() == lines.len());
    results.ok_or_else(|| OsError::Invalid(tr("one of them is too much for this computer").into()))
}

/// The other side: reads the lines from stdin and writes the results to stdout.
pub fn calculate_from_stdin(timezone: &str) -> std::io::Result<()> {
    apart::limit_myself(TIMEOUT)?;
    let lines: Vec<Line> = serde_json::from_slice(&apart::input()?)?;
    let results = cells::calculate(&lines, timezone)
        .ok_or_else(|| std::io::Error::other("IronCalc has given up"))?;
    let mut stdout = std::io::stdout().lock();
    write!(stdout, "\n{}", serde_json::to_string(&results)?)?;
    stdout.flush()
}
