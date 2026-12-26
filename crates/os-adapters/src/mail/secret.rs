//! What proves to a server who the person is. It is never shown: not in an error, not in a debug print.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;

pub enum Secret {
    Password(String),
    /// From a sign-in with OAuth, for about an hour.
    Token(String),
}

impl Secret {
    /// The words for the server: SASL PLAIN (RFC 4616) or XOAUTH2.
    pub fn proof(&self, login: &str) -> String {
        match self {
            Secret::Password(password) => format!("\0{login}\0{password}"),
            Secret::Token(token) => format!("user={login}\u{1}auth=Bearer {token}\u{1}\u{1}"),
        }
    }

    /// The text of a server for a person. Some servers repeat what they got.
    pub fn hidden_in(&self, text: &str) -> String {
        let (Secret::Password(secret) | Secret::Token(secret)) = self;
        if secret.is_empty() {
            return text.into();
        }
        let encoded = BASE64_STANDARD.encode(secret);
        text.replace(secret.as_str(), "(hidden)").replace(&encoded, "(hidden)")
    }
}
