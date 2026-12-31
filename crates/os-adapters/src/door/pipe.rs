//! `salmos mcp serve`: passes on what an agent and the SalmOS that runs say to each other.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::time::Duration;
use std::{fs, thread};

use aws_lc_rs::constant_time::verify_slices_are_equal;
use os_core::OsError;

use super::Address;

const PATIENCE: Duration = Duration::from_secs(5);
/// The program that started the pipe shows this, or keeps it in its log.
const NOBODY: &str = "SalmOS is not open, or it lets no agents in. Open SalmOS, then Settings, the page Agent, and switch on \
                      \"Agents outside of SalmOS may ask for my windows\". Then connect again";

/// Works until one of the two has nothing more to say. `file` is the one of [`super::door`].
pub fn pass_on(
    file: &Path,
    mut input: impl Read + Send + 'static,
    mut output: impl Write,
) -> Result<(), OsError> {
    let mut stream = connect(file).map_err(|_| OsError::Denied(NOBODY.into()))?;
    let failed = |error: io::Error| OsError::Network(error.to_string());
    let mut to_salmos = stream.try_clone().map_err(failed)?;
    // It ends with this program when SalmOS goes first.
    thread::spawn(move || {
        let _ = io::copy(&mut input, &mut to_salmos);
        let _ = to_salmos.shutdown(Shutdown::Write);
    });
    io::copy(&mut stream, &mut output).and_then(|_| output.flush()).map_err(failed)
}

/// Nothing of the agent goes there before it is clear that it is SalmOS.
fn connect(file: &Path) -> io::Result<TcpStream> {
    let address: Address = serde_json::from_slice(&fs::read(file)?)?;
    let mut stream = TcpStream::connect_timeout(&address.address, PATIENCE)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.write_all(address.key.as_bytes())?;
    let mut proof = vec![0; address.proof.len()];
    stream.read_exact(&mut proof)?;
    verify_slices_are_equal(&proof, address.proof.as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?;
    stream.set_read_timeout(None)?;
    Ok(stream)
}
