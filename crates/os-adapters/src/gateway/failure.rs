//! Why there is no answer, in words for the person, and whether it makes sense to ask again.

use std::time::Duration;

use os_core::{OsError, tr_with};
use serde_json::Value;

use super::stream::Broken;
use crate::http::{self, is_unheard};

/// Why there is no answer.
#[derive(Debug)]
pub(super) struct Failure {
    pub text: String,
    /// The server got the question and may have worked on it, so it may cost something.
    pub maybe_billed: bool,
    pub can_retry: bool,
    /// The server rejected the question because of the stream, not because of what is in it.
    pub refuses_stream: bool,
    /// The pause that the server asked for.
    pub retry_after: Option<Duration>,
}

impl From<Failure> for OsError {
    fn from(failure: Failure) -> Self {
        OsError::Brain(failure.text)
    }
}

/// Who used too many tokens in a minute gets new ones little by little, and a stream doesn't say when.
const NEW_TOKENS: Duration = Duration::from_secs(10);

/// A stream without a good end. Once the person has seen a part of the answer, another try would
/// begin a different one.
pub(super) fn cut_off(url: &str, broken: Broken, has_begun: bool) -> Failure {
    let retry_after = match &broken {
        Broken::Server { text, .. } if text.contains("rate limit") => Some(NEW_TOKENS),
        _ => None,
    };
    let (text, can_retry) = match broken {
        Broken::Connection(error) => {
            let error = ureq::Error::from(error);
            if !has_begun {
                return Failure { maybe_billed: true, ..no_answer(url, &error) };
            }
            (
                tr_with(
                    "the answer from {url} was cut off: {error}",
                    &[("url", &url), ("error", &error)],
                ),
                false,
            )
        }
        Broken::NotJson(error) => (
            tr_with("{url} did not answer with JSON: {error}", &[("url", &url), ("error", &error)]),
            false,
        ),
        Broken::Server { text, is_passing } => {
            (tr_with("the server stopped the answer: {text}", &[("text", &text)]), is_passing)
        }
        Broken::NoEnd => (tr_with("the answer from {url} ended too early", &[("url", &url)]), true),
    };
    Failure {
        text,
        maybe_billed: true,
        can_retry: can_retry && !has_begun,
        refuses_stream: false,
        retry_after,
    }
}

/// The failure without the key, and short enough to read.
pub(super) fn presentable(failure: Failure, key: Option<&str>) -> Failure {
    Failure { text: http::without_secrets(&failure.text, key.as_slice()), ..failure }
}

/// After a timeout, trying again would only double the wait.
pub(super) fn no_answer(url: &str, error: &ureq::Error) -> Failure {
    Failure {
        text: http::no_answer(url, error),
        maybe_billed: !matches!(error, ureq::Error::ConnectionFailed) && !is_unheard(error),
        can_retry: matches!(error, ureq::Error::Io(_)),
        refuses_stream: false,
        retry_after: None,
    }
}

/// Most servers put the explanation in `error.message`. Gemini puts that into a list, and some own
/// servers have only a text in `error`, `message` or `detail`.
pub(super) fn error_message(body: &str) -> String {
    let json: Value = serde_json::from_str(body).unwrap_or_default();
    let json = json.get(0).unwrap_or(&json);
    let places = [&json["error"]["message"], &json["error"], &json["message"], &json["detail"]];
    places.into_iter().find_map(Value::as_str).unwrap_or(body).to_string()
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;

    use super::*;

    #[test]
    fn a_server_that_is_not_there_is_named_without_jargon() {
        let refused = ureq::Error::Io(ErrorKind::ConnectionRefused.into());
        let failure = no_answer("http://127.0.0.1:1/v1/models", &refused);
        assert_eq!(failure.text, "nothing answers at 127.0.0.1:1. Is it running?");
        let failure = no_answer("https://a.example/v1/models", &ureq::Error::HostNotFound);
        assert_eq!(failure.text, "a.example was not found. Is this computer online?");
        assert!(!failure.maybe_billed);
    }
}
