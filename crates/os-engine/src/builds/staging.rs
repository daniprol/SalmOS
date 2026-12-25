//! What the person does with a build, and what the desktop does when a check is over.

use super::Report;
use crate::runtime::Runtime;

impl Runtime {
    /// The checks of a build are done. The report of an old version says nothing about the new one.
    pub(crate) fn take_report(&mut self, _build: &str, _version: u64, _report: Report) {}
}
