//! A compiled app in an [`os_core::Package`]. The file that such a package begins with has no text but
//! bytes, and that alone makes it a program.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::{OsError, Package, PackedFile};

use super::program::problem;

/// The usual name of the file, beside `app.lua` for the others.
pub(crate) const COMPILED_ENTRY: &str = "app.wasm";

/// The program that a package begins with. `None` when it begins with a text or has no such file.
pub(crate) fn program_in(package: &Package) -> Option<Result<Vec<u8>, OsError>> {
    unpacked(package.files.get(&package.entry)?)
}

/// The bytes of a program. `None` when the file is a text.
pub(crate) fn unpacked(file: &PackedFile) -> Option<Result<Vec<u8>, OsError>> {
    let PackedFile::Bytes { base64 } = file else { return None };
    Some(BASE64_STANDARD.decode(base64).map_err(problem))
}

pub(crate) fn packed(program: &[u8]) -> PackedFile {
    PackedFile::Bytes { base64: BASE64_STANDARD.encode(program) }
}
