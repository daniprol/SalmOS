//! The way to outside services such as GitHub, see [`os_core::Services`]. What may be used there is
//! decided in `os-engine`. This only does what it is told, once.
//!
//! - `mcp`: one call of a tool, in the Model Context Protocol.
//! - `sign_in`: OAuth, for services where the person signs in with their web browser. The mail uses it too.
//! - `tokens`: finds the key for a call. No key ever leaves this folder but to its own service.

pub(crate) mod mcp;
pub(crate) mod sign_in;
#[cfg(test)]
mod tests;
pub(crate) mod tokens;

use std::path::PathBuf;
use std::sync::Arc;

use os_core::{OsError, Services, tr};

use crate::secrets::Keys;
use crate::servers::{self, Open, Place};
pub(crate) use sign_in::open_browser;
use sign_in::{show_page, sign_in};
use tokens::Tokens;

/// The services with the keys that the person entered.
///
/// `workspace` is the folder where agents work.
pub fn connect(keys: Arc<Keys>, workspace: PathBuf) -> Services {
    with_browser(keys, workspace, open_browser)
}

pub(crate) fn with_browser(
    keys: Arc<Keys>,
    workspace: PathBuf,
    open: impl Fn(&str) -> Result<(), OsError> + Send + Sync + 'static,
) -> Services {
    let tokens = Tokens::new(keys.clone());
    let open = Arc::new(open);
    let place = Arc::new(Place::new(keys.clone(), open.clone(), workspace));
    // Without a thread for them there are no added servers, and all else works.
    let added = Open::new(place.clone()).ok();
    let (to_call, to_sign_in) = (added.clone(), added.clone());
    let nowhere = || OsError::Web(tr("this computer can't connect to added servers").into());
    Services {
        call: Arc::new(move |service, tool, arguments| {
            if service.added().is_some() {
                return to_call.as_ref().ok_or_else(nowhere)?.call(service, tool, arguments);
            }
            let key = tokens.key(service)?;
            match mcp::call(service, tool, arguments, &key) {
                // It may have been taken back before its time. The service did nothing with this call,
                // so it is safe to repeat it once.
                Err(mcp::Problem::KeyRefused) if tokens.forget(service) => {
                    mcp::call(service, tool, arguments, &tokens.key(service)?)
                }
                result => result,
            }
            .map_err(|problem| problem.in_words(service))
        }),
        sign_in: Arc::new(move |service, scopes, tell| {
            if service.added().is_some() {
                return to_sign_in.as_ref().ok_or_else(nowhere)?.connect(&service.id, tell);
            }
            let show = |page: &str| {
                show_page(page, &*open, &tell);
                Ok(())
            };
            sign_in(&keys, service, scopes, &show)
        }),
        servers: added.map(|open| servers::connect(&place, open)),
    }
}
