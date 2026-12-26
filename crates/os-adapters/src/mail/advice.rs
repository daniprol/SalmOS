//! What the person can do when a server doesn't let them in.

use os_core::mail::{MailAccount, MailSignIn};
use os_core::{tr, tr_with};

use super::find::providers::for_server;
use super::trouble::Trouble;

/// Adds advice to a refusal. Other trouble stays as it is.
pub fn for_person(account: &MailAccount, trouble: Trouble) -> Trouble {
    let Trouble::Refused(why) = trouble else { return trouble };
    let known = for_server(&account.incoming);
    let page = known.map_or("", |provider| provider.key_page);
    let name = known.map_or(account.incoming.host.as_str(), |provider| provider.name);
    let advice = if account.sign_in == MailSignIn::Microsoft {
        // Before there is a token, the reason says it already.
        tr("Sign in again. In a company, its administrator may have to allow it").to_string()
    } else if page.is_empty() {
        tr_with(
            "Check the address and the password. With some providers, you first have to allow access \
             with IMAP in the settings of {name}",
            &[("name", &name)],
        )
    } else {
        tr_with(
            "{name} needs a password for this app, not your usual one. Make one at {page}",
            &[("name", &name), ("page", &page)],
        )
    };
    Trouble::Refused(format!("{advice}. ({why})"))
}
