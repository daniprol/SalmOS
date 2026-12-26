//! Finds the servers for an address: in the own list first, then at the domain itself, then at Mozilla.
//! Nobody hears more than the domain.

mod autoconfig;
pub mod providers;

use std::io::Read;
use std::time::Duration;

use os_core::mail::{MailAccount, MailAnswer, MailSecurity, MailServer, MailSignIn};
use os_core::{OsError, tr};
use ureq::http::header::LOCATION;
use url::Url;

use crate::http::client;
use autoconfig::Config;
use providers::{Login, Provider, for_domain, for_server};

const PATIENCE: Duration = Duration::from_secs(8);
const MOST_BYTES: u64 = 200 * 1024;
const MOST_REDIRECTS: usize = 3;
/// What a new account keeps with the text: about the last year.
const DAYS: u32 = 365;

/// The servers for an address. `known` are the accounts that are there already.
pub fn servers(address: &str, known: &[MailAccount]) -> Result<MailAnswer, OsError> {
    servers_with(address, known, &fetch)
}

/// `get` loads a page.
pub fn servers_with(
    address: &str,
    known: &[MailAccount],
    get: &dyn Fn(&str) -> Option<String>,
) -> Result<MailAnswer, OsError> {
    let address = address.trim();
    let wrong =
        || OsError::Invalid(tr("this is no address. One looks like ana@example.com").into());
    let (name, domain) = address.rsplit_once('@').ok_or_else(wrong)?;
    let domain = domain.to_lowercase();
    let is_domain = domain.contains('.')
        && !domain.starts_with('.')
        && domain.chars().all(|it| it.is_alphanumeric() || it == '.' || it == '-');
    if name.is_empty() || !is_domain || address.contains(char::is_whitespace) {
        return Err(wrong());
    }
    let account = MailAccount {
        id: id_for(address, known),
        address: address.into(),
        login: address.into(),
        days: DAYS,
        ..MailAccount::default()
    };
    if let Some(provider) = for_domain(&domain) {
        return Ok(found(account, name, provider));
    }
    let places = [
        format!("https://autoconfig.{domain}/mail/config-v1.1.xml"),
        format!("https://{domain}/.well-known/autoconfig/mail/config-v1.1.xml"),
        format!("https://autoconfig.thunderbird.net/v1.1/{domain}"),
    ];
    let config = places.iter().find_map(|url| autoconfig::read(&get(url)?, address));
    Ok(match config {
        Some(config) => from_config(account, config),
        None => guess(account, &domain),
    })
}

fn found(account: MailAccount, name: &str, provider: &Provider) -> MailAnswer {
    let login = if provider.login == Login::Name { name.into() } else { account.address.clone() };
    MailAnswer::Found {
        account: MailAccount {
            login,
            incoming: provider.incoming(),
            outgoing: provider.outgoing(),
            sign_in: provider.sign_in(),
            ..account
        },
        provider: provider.name.into(),
        key_page: provider.key_page.into(),
        is_sure: true,
    }
}

fn from_config(account: MailAccount, config: Config) -> MailAnswer {
    // Many companies have their mail at Google or Microsoft.
    let provider = for_server(&config.incoming);
    let sign_in = provider.map_or(MailSignIn::Password, Provider::sign_in);
    let (login, incoming, outgoing) = (config.login, config.incoming, config.outgoing);
    MailAnswer::Found {
        account: MailAccount { login, incoming, outgoing, sign_in, ..account },
        provider: provider.map_or(config.name, |provider| provider.name.into()),
        key_page: provider.map_or("", |provider| provider.key_page).into(),
        is_sure: true,
    }
}

fn guess(account: MailAccount, domain: &str) -> MailAnswer {
    let server = |name: &str, port: u16| MailServer {
        host: format!("{name}.{domain}"),
        port,
        security: MailSecurity::Tls,
    };
    MailAnswer::Found {
        account: MailAccount {
            incoming: server("imap", 993),
            outgoing: server("smtp", 465),
            ..account
        },
        provider: String::new(),
        key_page: String::new(),
        is_sure: false,
    }
}

/// An id such as `ana-example-com`, which no account with another address has.
fn id_for(address: &str, known: &[MailAccount]) -> String {
    if let Some(same) = known.iter().find(|it| it.address.eq_ignore_ascii_case(address)) {
        return same.id.clone();
    }
    let letters = address.to_lowercase();
    let letters = letters.split(|it: char| !it.is_ascii_alphanumeric());
    let id = letters.filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let id = if id.is_empty() { "account".into() } else { id };
    let is_free = |id: &String| !known.iter().any(|account| account.id == *id);
    let others = (2..).map(|number| format!("{id}-{number}"));
    std::iter::once(id.clone()).chain(others).find(is_free).unwrap_or(id)
}

/// Many domains only point to the file of their provider.
fn fetch(url: &str) -> Option<String> {
    let mut url = Url::parse(url).ok()?;
    let mut answer = None;
    for _ in 0..=MOST_REDIRECTS {
        let request = client(url.as_str()).get(url.as_str());
        let given = request.config().timeout_global(Some(PATIENCE)).build().call().ok()?;
        if !given.status().is_redirection() {
            answer = Some(given).filter(|answer| answer.status().is_success());
            break;
        }
        let next = given.headers().get(LOCATION)?.to_str().ok()?;
        url = url.join(next).ok().filter(|next| next.scheme() == "https")?;
    }
    let mut answer = answer?;
    let mut text = String::new();
    answer.body_mut().as_reader().take(MOST_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn find(address: &str, get: &dyn Fn(&str) -> Option<String>) -> (MailAccount, bool) {
        match servers_with(address, &[], get) {
            Ok(MailAnswer::Found { account, is_sure, .. }) => (account, is_sure),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_unknown_domain_is_asked_itself_and_nobody_hears_the_address() {
        let asked = RefCell::new(Vec::new());
        let (account, is_sure) = find("Ana.B@Firm.example", &|url| {
            asked.borrow_mut().push(url.to_string());
            None
        });
        assert!(!is_sure);
        assert_eq!((account.id.as_str(), account.days), ("ana-b-firm-example", 365));
        assert_eq!(account.incoming.host, "imap.firm.example");
        let asked = asked.borrow();
        assert_eq!(asked.len(), 3);
        assert!(asked.iter().all(|url| url.starts_with("https://") && !url.contains("ana")));
        assert_eq!(asked[2], "https://autoconfig.thunderbird.net/v1.1/firm.example");
    }

    #[test]
    fn known_providers_need_no_network() {
        let never = |url: &str| panic!("{url}");
        let (account, is_sure) = find("ana@web.de", &never);
        assert_eq!((account.login.as_str(), is_sure), ("ana", true));
        let (account, _) = find("ana@hotmail.com", &never);
        assert_eq!(account.sign_in, MailSignIn::Microsoft);
        for wrong in ["", "ana", "ana@", "@web.de", "ana@web", "a b@web.de", "a@web.de/x"] {
            assert!(servers_with(wrong, &[], &never).is_err(), "{wrong}");
        }
    }

    #[test]
    fn two_addresses_never_share_an_id() {
        let ana = MailAccount {
            id: "a-b-c-example".into(),
            address: "a.b@c.example".into(),
            ..MailAccount::default()
        };
        assert_eq!(id_for("A.B@c.example", std::slice::from_ref(&ana)), "a-b-c-example");
        assert_eq!(id_for("a-b@c.example", &[ana]), "a-b-c-example-2");
    }
}
