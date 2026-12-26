//! Signs in at Microsoft, which takes no passwords from programs anymore: OAuth 2 in the web browser of the
//! person, with an OAuth client of their own. See
//! <https://learn.microsoft.com/exchange/client-developer/legacy-protocols/how-to-authenticate-an-imap-pop-smtp-application-by-using-oauth>.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use os_core::mail::MailAccount;
use os_core::{OsError, mail_key, tr, tr_with};
use serde_json::{Value, json};

use super::trouble::Trouble;
use crate::secrets::Keys;
use crate::services::sign_in::{Code, SignInPage, ask_person};
use crate::services::tokens::{Client, Refusal, access, ask_for_token};

/// For accounts of people, companies and schools.
pub const MICROSOFT: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";
/// `offline_access` is for more than an hour.
const SCOPES: &str = "offline_access https://outlook.office.com/IMAP.AccessAsUser.All \
                      https://outlook.office.com/SMTP.Send";
/// A token is renewed this long before its end, so that it lasts for the connection.
const RESERVE_MS: u64 = 5 * 60 * 1000;
/// The keyring of Windows takes 2560 bytes for a key, with two for each character.
const MOST_IN_A_KEY: usize = 1200;
const MOST_PIECES: usize = 9;

struct Access {
    /// The sign-in that it is from. After another one it is not good anymore.
    refresh: String,
    token: String,
    ends_ms: u64,
}

pub struct Tokens {
    keys: Arc<Keys>,
    /// Where Microsoft is. Tests have their own.
    server: String,
    /// By the id of the account.
    known: Mutex<BTreeMap<String, Access>>,
}

impl Tokens {
    pub fn new(keys: Arc<Keys>, server: String) -> Self {
        Tokens { keys, server, known: Mutex::default() }
    }

    /// A token for the servers of an account.
    pub fn token(&self, account: &MailAccount, now_ms: u64) -> Result<String, Trouble> {
        // Whoever comes second waits here, and then uses the token that the first one got.
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let again = || Trouble::Refused(tr("Microsoft wants you to sign in again").into());
        let name = mail_key(&account.id);
        let kept = read_long(&self.keys, &name)?.ok_or_else(again)?;
        let kept: Value = serde_json::from_str(&kept).unwrap_or_default();
        let refresh = kept["refresh_token"].as_str().ok_or_else(again)?;
        if let Some(access) = known.get(&account.id)
            && access.refresh == refresh
            && access.ends_ms > now_ms + RESERVE_MS
        {
            return Ok(access.token.clone());
        }
        let fields =
            [("grant_type", "refresh_token"), ("refresh_token", refresh), ("scope", SCOPES)];
        let answer = ask_for_token(&self.address("token"), &client(account)?, &fields);
        let answer = answer.map_err(|refusal| match refusal {
            Refusal::NoAnswer(why) => Trouble::Offline(why),
            Refusal::Ended => again(),
            Refusal::Other(why) => Trouble::Refused(refused(&why)),
        })?;
        // Each answer has a new one, and the old one ends some day.
        let refresh = answer["refresh_token"].as_str().unwrap_or(refresh).to_string();
        keep_long(&self.keys, &name, &json!({ "refresh_token": refresh }).to_string())?;
        let (token, lasts) = access(&answer).ok_or_else(again)?;
        let ends_ms = now_ms + lasts.as_millis() as u64;
        known.insert(account.id.clone(), Access { refresh, token: token.clone(), ends_ms });
        Ok(token)
    }

    /// The server refused a token before its time.
    pub fn forget(&self, account: &str) {
        self.known.lock().unwrap_or_else(PoisonError::into_inner).remove(account);
    }

    /// Opens the page of Microsoft and waits until the person has signed in there.
    pub fn sign_in(
        &self,
        account: &MailAccount,
        open: &dyn Fn(&str) -> Result<(), OsError>,
    ) -> Result<(), OsError> {
        let own = client(account).map_err(Trouble::into_error)?;
        let page = SignInPage {
            name: "Microsoft",
            authorize: &self.address("authorize"),
            client: &own.id,
            scopes: SCOPES,
            // Only with this name Microsoft lets a program choose its port.
            host: "localhost",
            more: &[("prompt", "select_account"), ("login_hint", &account.address)],
        };
        let Code { code, verifier, back } = ask_person(&page, open)?;
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("code_verifier", &verifier),
            ("redirect_uri", &back),
            ("scope", SCOPES),
        ];
        let answer = ask_for_token(&self.address("token"), &own, &fields);
        let answer = answer.map_err(|refusal| match refusal {
            Refusal::NoAnswer(why) => OsError::Web(why),
            Refusal::Ended => OsError::Web(tr("Microsoft wants you to sign in again").into()),
            Refusal::Other(why) => OsError::Web(refused(&why)),
        })?;
        let refresh = answer["refresh_token"].as_str().ok_or_else(|| {
            OsError::Web(tr("Microsoft gave no lasting access. Sign in again").into())
        })?;
        self.forget(&account.id);
        let kept = json!({ "refresh_token": refresh }).to_string();
        keep_long(&self.keys, &mail_key(&account.id), &kept)
    }

    fn address(&self, what: &str) -> String {
        format!("{}/{what}", self.server)
    }
}

fn refused(why: &str) -> String {
    let values: [(&str, &dyn std::fmt::Display); 2] = [("service", &"Microsoft"), ("why", &why)];
    tr_with("{service} refused the sign-in: {why}", &values)
}

fn client(account: &MailAccount) -> Result<Client, Trouble> {
    let id = account.client.trim();
    if id.is_empty() {
        let text = tr(
            "Microsoft only lets programs in that it knows. Enter the id of your own app: make one at \
             entra.microsoft.com, for all accounts, with http://localhost as an address for desktop \
             programs",
        );
        return Err(Trouble::Refused(text.into()));
    }
    Ok(Client { id: id.into(), secret: String::new() })
}

fn piece(name: &str, number: usize) -> String {
    if number == 1 { name.into() } else { format!("{name}.{number}") }
}

/// Keeps a long key in several pieces, because not every keyring takes it in one.
fn keep_long(keys: &Keys, name: &str, key: &str) -> Result<(), OsError> {
    let letters: Vec<char> = key.chars().collect();
    let pieces: Vec<String> = letters.chunks(MOST_IN_A_KEY).map(String::from_iter).collect();
    if pieces.len() > MOST_PIECES {
        return Err(OsError::Web(tr("Microsoft gave a sign-in that is too long to keep").into()));
    }
    for (number, text) in pieces.iter().enumerate() {
        keys.keep(&piece(name, number + 1), text)?;
    }
    drop_pieces(keys, name, pieces.len() + 1)
}

fn read_long(keys: &Keys, name: &str) -> Result<Option<String>, OsError> {
    let mut all = String::new();
    for number in 1..=MOST_PIECES {
        match keys.read(&piece(name, number))? {
            Some(text) => all += &text,
            None => break,
        }
    }
    Ok(Some(all).filter(|all| !all.is_empty()))
}

fn drop_pieces(keys: &Keys, name: &str, from: usize) -> Result<(), OsError> {
    let known = keys.names()?;
    let pieces = (from..=MOST_PIECES).map(|number| piece(name, number));
    pieces.filter(|name| known.contains(name)).try_for_each(|name| keys.keep(&name, ""))
}

/// Forgets the password or the sign-in of an account.
pub fn forget_key(keys: &Keys, account: &str) -> Result<(), OsError> {
    drop_pieces(keys, &mail_key(account), 1)
}
