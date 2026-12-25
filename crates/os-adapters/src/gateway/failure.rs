//! Why there is no answer, in words for the person, and whether it makes sense to ask again.

use std::io::ErrorKind;
use std::time::Duration;

use os_core::OsError;
use serde_json::Value;
use ureq::http::Uri;

use super::stream::Broken;

/// A proxy may answer with a whole web page.
const MAX_ERROR_CHARS: usize = 400;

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

/// A stream without a good end. Once the person has seen a part of the answer, another try would
/// begin a different one.
pub(super) fn cut_off(url: &str, broken: Broken, has_begun: bool) -> Failure {
    let (text, can_retry) = match broken {
        Broken::Connection(error) => {
            let error = ureq::Error::from(error);
            if !has_begun {
                return Failure { maybe_billed: true, ..no_answer(url, &error) };
            }
            (format!("the answer from {url} was cut off: {error}"), false)
        }
        Broken::NotJson(error) => (format!("{url} did not answer with JSON: {error}"), false),
        Broken::Server { text, is_passing } => {
            (format!("the server stopped the answer: {text}"), is_passing)
        }
        Broken::NoEnd => (format!("the answer from {url} ended too early"), true),
    };
    Failure {
        text,
        maybe_billed: true,
        can_retry: can_retry && !has_begun,
        refuses_stream: false,
        retry_after: None,
    }
}

/// Removes the key first, because some servers repeat it, and then makes the text short.
pub(super) fn presentable(failure: Failure, key: Option<&str>) -> Failure {
    let text = match key {
        Some(key) => failure.text.replace(key, "(hidden)"),
        None => failure.text,
    };
    Failure { text: text.chars().take(MAX_ERROR_CHARS).collect(), ..failure }
}

/// After a timeout, trying again would only double the wait.
pub(super) fn no_answer(url: &str, error: &ureq::Error) -> Failure {
    let uri = url.parse::<Uri>().unwrap_or_default();
    let server = uri.authority().map_or(url, |server| server.as_str());
    let text = match error {
        ureq::Error::HostNotFound => format!("{server} was not found. Is this computer online?"),
        error if is_refused(error) => format!("nothing answers at {server}. Is it running?"),
        error => format!("no answer from {url}: {error}"),
    };
    Failure {
        text,
        maybe_billed: !matches!(error, ureq::Error::HostNotFound | ureq::Error::ConnectionFailed)
            && !is_refused(error),
        can_retry: matches!(error, ureq::Error::Io(_)),
        refuses_stream: false,
        retry_after: None,
    }
}

/// Nobody listens at that address, so nobody got the question.
fn is_refused(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Io(error) if error.kind() == ErrorKind::ConnectionRefused)
}

/// All providers put the explanation in `error.message`.
pub(super) fn error_message(body: &str) -> String {
    let json: Value = serde_json::from_str(body).unwrap_or_default();
    json["error"]["message"].as_str().unwrap_or(body).to_string()
}

#[cfg(test)]
mod tests {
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
