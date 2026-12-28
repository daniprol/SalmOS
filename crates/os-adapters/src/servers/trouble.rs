//! Why something with an added server failed, in words for the person.

use os_core::{OsError, tr, tr_with};
use rmcp::service::ClientInitializeError;

use super::programs::{self, LastWords};
use crate::http::without_secrets;

/// Why something with a server failed.
#[derive(Debug)]
pub enum Trouble {
    /// The person has to sign in first. With what the server said about it.
    SignIn(Option<String>),
    /// It could have worked all the same.
    Unsure(String),
    Other(String),
}

impl From<OsError> for Trouble {
    fn from(error: OsError) -> Self {
        Trouble::Other(match error {
            OsError::Web(text) | OsError::Denied(text) => text,
            error => error.to_string(),
        })
    }
}

pub fn bad(error: impl std::fmt::Display) -> Trouble {
    Trouble::Other(tr_with("a header is not right: {error}", &[("error", &error)]))
}

/// Why there is no connection.
pub fn refused(error: &ClientInitializeError, words: Option<&LastWords>) -> Trouble {
    let says_401 = || whole_reason(error).contains("HTTP 401");
    if error.auth_challenge().is_some() || error.is_authorization_required() || says_401() {
        return Trouble::SignIn(error.auth_challenge().map(String::from));
    }
    if let Some(words) = words
        && matches!(
            error,
            ClientInitializeError::ConnectionClosed(_)
                | ClientInitializeError::TransportError { .. }
        )
    {
        return Trouble::Other(programs::ended(words));
    }
    // The way before has the reason that counts, because nearly all servers know that one.
    if let ClientInitializeError::LegacyFallbackFailed { fallback, .. } = error {
        return refused(fallback, words);
    }
    Trouble::Other(in_words(error))
}

/// The library says much about itself and little for people, so the usual troubles have words of their own.
pub fn in_words(error: &dyn std::error::Error) -> String {
    let text = whole_reason(error);
    let text = text.rsplit_once("] error: ").map_or(text.as_str(), |(_, end)| end);
    let text = text.rsplit_once(", when send ").map_or(text, |(start, _)| start);
    let status = text.split_once("HTTP ").map(|(_, rest)| rest.chars().take(3).collect::<String>());
    match status.as_deref() {
        _ if text.contains("error sending request") => {
            tr("nothing answers there. Is the address right, and is this computer online?").into()
        }
        Some(status @ ("404" | "405" | "406" | "410")) => tr_with(
            "there is no MCP server at this address (HTTP {status}). Most addresses end with /mcp",
            &[("status", &status)],
        ),
        Some("403") => tr("it says that you have no right to do this (HTTP 403)").into(),
        Some(status) if status.starts_with('5') => tr_with(
            "it has a problem of its own (HTTP {status}). Try it again later",
            &[("status", &status)],
        ),
        _ if text.contains("could not parse") || text.contains("content type") => {
            tr("what answers there is not an MCP server. Most addresses end with /mcp").into()
        }
        _ => text.into(),
    }
}

/// An error with all that is behind it, which is often the part that says something.
pub fn whole_reason(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text = format!("{text}: {cause_text}");
        }
        source = cause.source();
    }
    text
}

pub fn without(trouble: Trouble, secrets: &[String]) -> Trouble {
    let secrets: Vec<&str> = secrets.iter().map(String::as_str).collect();
    match trouble {
        Trouble::Other(text) => Trouble::Other(without_secrets(&text, &secrets)),
        Trouble::Unsure(text) => Trouble::Unsure(without_secrets(&text, &secrets)),
        trouble => trouble,
    }
}
