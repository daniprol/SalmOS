//! Gets a package that somebody shares: from a repository on GitHub, or from a link to one file. `skill` reads the
//! packages that are a whole folder. There is
//! no server of SalmOS in between.
//!
//! It is only data here. Nothing in it runs, and the person sees it before they keep it. [`fetch`] gets the
//! data that an app asks for later, in the same way.

mod fetch;
pub(crate) mod github;
mod link;
mod skill;
#[cfg(test)]
pub(crate) mod website;

pub use fetch::fetch;
pub use github::packed;
pub use skill::{pack, unpack};

use std::io::Read;
use std::time::Duration;

use os_core::package::{Address, MAX_BYTES};
use os_core::{OsError, Package, PackageSource, tr, tr_with};
use ureq::http::Response;
use ureq::{Agent, Body, ResponseExt};

use crate::http::{certificates, is_this_computer, no_answer};

/// How often an address can lead to another one.
const MAX_REDIRECTS: u32 = 5;
const PATIENCE: Duration = Duration::from_secs(20);

/// A [`os_core::PackageReader`]. The words are an [`Address`] or a link.
pub fn read(words: &str) -> Result<(Package, PackageSource), OsError> {
    match Address::read(words) {
        Some(address) => github::read(&address, &github::Places::default()),
        None => link::read(words),
    }
}

/// Goes wherever the address leads, but only over a safe connection. It has no key with it. An answer
/// with an error is an answer too.
pub(crate) fn ask(address: &str) -> Result<Response<Body>, OsError> {
    ask_through(address, MAX_REDIRECTS)
}

fn ask_through(address: &str, redirects: u32) -> Result<Response<Body>, OsError> {
    let is_local = is_this_computer(address);
    let mut settings = Agent::config_builder()
        .tls_config(certificates())
        .http_status_as_error(false)
        .https_only(!is_local)
        .max_redirects(redirects)
        .timeout_global(Some(PATIENCE));
    if is_local {
        settings = settings.proxy(None);
    }
    settings.build().new_agent().get(address).call().map_err(|error| {
        OsError::Web(match error {
            ureq::Error::RequireHttpsOnly(_) => tr("the link leads to a page without https").into(),
            error => no_answer(address, &error),
        })
    })
}

/// The website that answered. It can be another one than the link says.
fn site_of(answer: &Response<Body>) -> String {
    answer.get_uri().host().unwrap_or_default().into()
}

/// What an address gives, or why it gives nothing.
pub(crate) fn content(mut answer: Response<Body>, max_bytes: u64) -> Result<Vec<u8>, OsError> {
    let site = site_of(&answer);
    if !answer.status().is_success() {
        let code = answer.status().as_u16();
        return Err(OsError::Web(tr_with(
            "{site} doesn't give that file (error {code})",
            &[("site", &site), ("code", &code)],
        )));
    }
    answer.body_mut().with_config().limit(max_bytes).read_to_vec().map_err(|error| match error {
        ureq::Error::BodyExceedsLimit(_) => {
            OsError::Web(tr("that file is too large for an app").into())
        }
        error => OsError::Web(no_answer(&site, &error)),
    })
}

/// Only the beginning of an answer that can be long.
fn beginning(mut answer: Response<Body>, bytes: u64) -> Result<String, OsError> {
    let site = site_of(&answer);
    let mut text = Vec::new();
    let reader = answer.body_mut().as_reader();
    let failed = |error| OsError::Web(no_answer(&site, &ureq::Error::Io(error)));
    reader.take(bytes).read_to_end(&mut text).map_err(failed)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}
