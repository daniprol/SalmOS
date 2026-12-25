//! Sends one request and returns the JSON of the answer. Tries again when the server is busy.

use std::io::ErrorKind;
use std::thread;
use std::time::Duration;

use os_core::OsError;
use serde_json::Value;
use ureq::http::{Response, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body, RequestBuilder};

use super::{GatewayConfig, Provider};

const MAX_RETRIES: u32 = 3;

/// The first pause. Each next one is twice as long.
const FIRST_PAUSE: Duration = Duration::from_secs(1);

/// When the server asks for more patience than this, a person should know.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// Somebody looks at the settings and waits for this one.
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// A proxy may answer with a whole web page.
const MAX_ERROR_CHARS: usize = 400;

pub(super) struct Transport {
    http: Agent,
    provider: Provider,
    base_url: String,
    pub first_pause: Duration,
}

/// Why there is no answer.
#[derive(Debug)]
pub(super) struct Failure {
    pub text: String,
    /// The server got the question and may have worked on it, so it may cost something.
    pub maybe_billed: bool,
    can_retry: bool,
    /// The pause that the server asked for.
    retry_after: Option<Duration>,
}

impl From<Failure> for OsError {
    fn from(failure: Failure) -> Self {
        OsError::Brain(failure.text)
    }
}

impl Transport {
    pub fn new(config: &GatewayConfig) -> Self {
        // The certificates of the computer, because a company can have its own.
        let certificates = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        let mut settings = Agent::config_builder()
            .tls_config(certificates)
            .http_status_as_error(false)
            // A redirect could send the key to somebody else.
            .max_redirects(0);
        if is_this_computer(&config.base_url) {
            settings = settings.proxy(None);
        }
        Transport {
            http: settings.build().new_agent(),
            provider: config.provider,
            base_url: config.base_url.clone(),
            first_pause: FIRST_PAUSE,
        }
    }

    pub fn post_once(
        &self,
        key: Option<&str>,
        body: &Value,
        timeout: Duration,
    ) -> Result<Value, Failure> {
        let url = self.provider.url(&self.base_url);
        let request = self.http.post(&url).config().timeout_global(Some(timeout)).build();
        let response = self.with_headers(request, key).send_json(body);
        read(response, &url).map_err(|failure| presentable(failure, key))
    }

    pub fn post(
        &self,
        key: Option<&str>,
        body: &Value,
        timeout: Duration,
    ) -> Result<Value, Failure> {
        let mut retries = 0;
        loop {
            let failure = match self.post_once(key, body, timeout) {
                Ok(answer) => return Ok(answer),
                Err(failure) => failure,
            };
            let pause = failure.retry_after.unwrap_or(self.first_pause * 2_u32.pow(retries));
            if !failure.can_retry || retries == MAX_RETRIES || pause > LONGEST_PAUSE {
                return Err(failure);
            }
            thread::sleep(pause);
            retries += 1;
        }
    }

    /// Whether the server is there, accepts the key and has the model. Costs nothing.
    pub fn check(&self, key: Option<&str>, model: &str) -> Result<(), Failure> {
        let url = self.provider.check_url(&self.base_url, model);
        let request = self.http.get(&url).config().timeout_global(Some(CHECK_TIMEOUT)).build();
        let response = self.with_headers(request, key).call();
        read(response, &url).map(|_| ()).map_err(|failure| presentable(failure, key))
    }

    fn with_headers<B>(
        &self,
        mut request: RequestBuilder<B>,
        key: Option<&str>,
    ) -> RequestBuilder<B> {
        for (name, value) in self.provider.headers(key) {
            request = request.header(name, value);
        }
        request
    }
}

fn read(response: Result<Response<Body>, ureq::Error>, url: &str) -> Result<Value, Failure> {
    let mut response = response.map_err(|error| no_answer(url, &error))?;
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok()?.parse().ok())
        .map(Duration::from_secs);
    let text = response.body_mut().read_to_string().map_err(|error| no_answer(url, &error))?;

    if !response.status().is_success() {
        return Err(Failure {
            text: format!("HTTP {status}: {}", error_message(&text)),
            maybe_billed: false,
            can_retry: status == 429 || status >= 500,
            retry_after,
        });
    }
    serde_json::from_str(&text).map_err(|error| Failure {
        text: format!("{url} did not answer with JSON: {error}"),
        maybe_billed: true,
        can_retry: false,
        retry_after: None,
    })
}

/// Removes the key first, because some servers repeat it, and then makes the text short.
fn presentable(failure: Failure, key: Option<&str>) -> Failure {
    let text = match key {
        Some(key) => failure.text.replace(key, "(hidden)"),
        None => failure.text,
    };
    Failure { text: text.chars().take(MAX_ERROR_CHARS).collect(), ..failure }
}

/// After a timeout, trying again would only double the wait.
fn no_answer(url: &str, error: &ureq::Error) -> Failure {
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
        retry_after: None,
    }
}

/// Nobody listens at that address, so nobody got the question.
fn is_refused(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Io(error) if error.kind() == ErrorKind::ConnectionRefused)
}

/// All providers put the explanation in `error.message`.
fn error_message(body: &str) -> String {
    let json: Value = serde_json::from_str(body).unwrap_or_default();
    json["error"]["message"].as_str().unwrap_or(body).to_string()
}

/// A model on this computer is not reachable through the proxy of the company.
pub(super) fn is_this_computer(base_url: &str) -> bool {
    let uri = base_url.parse::<Uri>().unwrap_or_default();
    matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_models_on_this_computer_skip_the_proxy() {
        for url in ["http://localhost:11434/v1", "http://127.0.0.1:1234", "http://[::1]:80"] {
            assert!(is_this_computer(url), "{url}");
        }
        for url in ["https://api.anthropic.com", "http://localhost.evil.com", "not a url"] {
            assert!(!is_this_computer(url), "{url}");
        }
    }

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
