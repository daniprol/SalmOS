//! For systems where SalmOS can't confine a command.

use std::io;
use std::path::{Path, PathBuf};

pub fn is_possible() -> bool {
    false
}

/// There is never one.
pub enum Confinement {}

impl Confinement {
    pub fn new(_: &Path, _: &Path, _: bool) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn with(self, _: &[PathBuf]) -> Self {
        self
    }

    pub fn put(&self, _: &str, _: &str) -> io::Result<()> {
        match *self {}
    }

    pub fn end_family(&self, _: u32) {
        match *self {}
    }

    pub fn environment(&self) -> [(&'static str, &Path); 2] {
        match *self {}
    }

    pub fn start<T>(&self, _: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        match *self {}
    }
}
