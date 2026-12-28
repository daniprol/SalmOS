//! The way to outside services such as GitHub, see [`os_core::Services`]. What may be used there is
//! decided in `os-engine`. This only does what it is told, once.
//!
//! - `mcp`: one call of a tool, in the Model Context Protocol.
//! - `sign_in`: OAuth, for services where the person signs in with their web browser. The mail uses it too.
//! - `tokens`: finds the key for a call. No key ever leaves this folder but to its own service.

mod mcp;
pub(crate) mod sign_in;
#[cfg(test)]
mod tests;
pub(crate) mod tokens;

use std::sync::Arc;

use os_core::{OsError, Services};

use crate::secrets::Keys;
pub(crate) use sign_in::open_browser;
use sign_in::sign_in;
use tokens::Tokens;

/// The services with the keys that the person entered.
pub fn connect(keys: Arc<Keys>) -> Services {
    with_browser(keys, open_browser)
}

fn with_browser(
    keys: Arc<Keys>,
    open: impl Fn(&str) -> Result<(), OsError> + Send + Sync + 'static,
) -> Services {
    let tokens = Tokens::new(keys.clone());
    Services {
        call: Arc::new(move |service, tool, arguments| {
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
        sign_in: Arc::new(move |service, scopes| sign_in(&keys, service, scopes, &open)),
    }
}
