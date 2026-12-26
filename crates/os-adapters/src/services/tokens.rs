//! Finds the key for a call: the one that the person entered, or a token that a sign-in gives for about
//! an hour. Such a token is only in memory.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use os_core::{OAuth, OsError, Service, SignIn, fill, tr, tr_with};
use serde_json::Value;

use super::presentable;
use crate::http::{client, no_answer};
use crate::secrets::Keys;

const TIMEOUT: Duration = Duration::from_secs(30);
/// A token is renewed this long before its end, so that it lasts for the call.
const RESERVE: Duration = Duration::from_secs(120);

/// The person's own OAuth client, which they made at the service.
pub struct Client {
    pub id: String,
    pub secret: String,
}

struct Access {
    /// The sign-in that it is from. After another one it is not good any more.
    refresh: String,
    token: String,
    ends: Instant,
}

pub struct Tokens {
    keys: Arc<Keys>,
    /// By the id of the service.
    known: Mutex<BTreeMap<String, Access>>,
}

impl Tokens {
    pub fn new(keys: Arc<Keys>) -> Self {
        Tokens { keys, known: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Access>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn key(&self, service: &Service) -> Result<String, OsError> {
        let saved = self.keys.read(&service.key_name())?;
        let saved = saved.ok_or_else(|| problem(service, tr("{service} is not connected")))?;
        let SignIn::Browser(oauth) = &service.sign_in else { return Ok(saved) };
        // Whoever comes second waits here, and then uses the token that the first one got.
        let mut known = self.lock();
        let is_good = |it: &&Access| it.refresh == saved && it.ends > Instant::now();
        if let Some(access) = known.get(&service.id).filter(is_good) {
            return Ok(access.token.clone());
        }
        let client = own_client(&self.keys, service, oauth)?;
        let fields = [("grant_type", "refresh_token"), ("refresh_token", &saved)];
        let answer = ask(service, oauth, &client, &fields)?;
        let access =
            access(&answer).ok_or_else(|| problem(service, tr("{service} gave no access")))?;
        let (token, lasts) = access;
        let ends = Instant::now() + lasts.saturating_sub(RESERVE);
        let access = Access { refresh: saved, token: token.clone(), ends };
        known.insert(service.id.clone(), access);
        Ok(token)
    }

    /// The service refused a token. Returns whether there can be another one.
    pub fn forget(&self, service: &Service) -> bool {
        self.lock().remove(&service.id).is_some()
    }
}

/// The token in an answer, and how long it lasts.
pub fn access(answer: &Value) -> Option<(String, Duration)> {
    let seconds = answer["expires_in"].as_u64().unwrap_or(0);
    Some((answer["access_token"].as_str()?.into(), Duration::from_secs(seconds)))
}

fn problem(service: &Service, what: &str) -> OsError {
    let what = fill(what, &[("service", &service.name)]);
    let place = tr("The person can connect it in Settings, on the page Connections");
    OsError::Web(format!("{what}. {place}"))
}

/// The client is there as the file that Google gives, or as its id and its secret with a space between.
pub fn own_client(keys: &Keys, service: &Service, oauth: &OAuth) -> Result<Client, OsError> {
    let saved = keys
        .read(&oauth.client)?
        .ok_or_else(|| problem(service, tr("{service} needs your client first")))?;
    read_client(&saved).ok_or_else(|| {
        OsError::Web(tr_with(
            "{service} can't read your client. Paste the whole JSON file, or the id and the secret",
            &[("service", &service.name)],
        ))
    })
}

fn read_client(text: &str) -> Option<Client> {
    if let Ok(json) = serde_json::from_str::<Value>(text) {
        let part = |name: &str| Some(json["installed"][name].as_str()?.to_string());
        return Some(Client { id: part("client_id")?, secret: part("client_secret")? });
    }
    let mut words = text.split_whitespace().map(String::from);
    let client = Client { id: words.next()?, secret: words.next()? };
    words.next().is_none().then_some(client)
}

/// Asks the service for tokens.
pub fn ask(
    service: &Service,
    oauth: &OAuth,
    own: &Client,
    fields: &[(&str, &str)],
) -> Result<Value, OsError> {
    ask_for_token(&oauth.token, own, fields).map_err(|refusal| match refusal {
        Refusal::NoAnswer(why) => OsError::Web(why),
        Refusal::Ended => problem(service, tr("{service} wants you to sign in again")),
        Refusal::Other(why) => OsError::Web(tr_with(
            "{service} refused the sign-in: {why}",
            &[("service", &service.name), ("why", &why)],
        )),
    })
}

/// Why there is no token.
pub enum Refusal {
    NoAnswer(String),
    /// The sign-in is not good anymore.
    Ended,
    Other(String),
}

/// Sends a form to the address for tokens. The fields have secrets in them, so no error repeats one. A
/// client for programs that everybody can read, as with Microsoft, has no secret.
pub fn ask_for_token(
    address: &str,
    own: &Client,
    fields: &[(&str, &str)],
) -> Result<Value, Refusal> {
    let mut form = fields.to_vec();
    form.push(("client_id", &own.id));
    if !own.secret.is_empty() {
        form.push(("client_secret", &own.secret));
    }
    let request = client(address).post(address);
    let request = request.config().timeout_global(Some(TIMEOUT)).build();
    let failed = |error: &ureq::Error| Refusal::NoAnswer(no_answer(address, error));
    let mut response = request.send_form(form).map_err(|error| failed(&error))?;
    let status = response.status();
    let text = response.body_mut().read_to_string().map_err(|error| failed(&error))?;
    let answer: Value = serde_json::from_str(&text).unwrap_or_default();
    if status.is_success() {
        return Ok(answer);
    }
    if answer["error"] == "invalid_grant" {
        return Err(Refusal::Ended);
    }
    let why = answer["error_description"].as_str().or_else(|| answer["error"].as_str());
    let secrets: Vec<&str> = fields.iter().map(|(_, value)| *value).chain([&*own.secret]).collect();
    Err(Refusal::Other(presentable(why.unwrap_or(tr("it gives no reason")), &secrets)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_is_a_file_or_two_words() {
        let read = |text: &str| read_client(text).map(|client| (client.id, client.secret));
        let expected = Some(("a.apps".to_string(), "s".to_string()));
        let file = r#"{ "installed": { "client_id": "a.apps", "client_secret": "s", "x": 1 } }"#;
        assert_eq!(read(file), expected);
        assert_eq!(read(" a.apps\n s "), expected);
        for broken in ["", "a.apps", "a b c", r#"{ "web": { "client_id": "a" } }"#] {
            assert_eq!(read(broken), None, "{broken}");
        }
    }
}
