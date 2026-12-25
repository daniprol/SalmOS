//! Sends one request and returns the JSON of the answer. Tries again when the server is busy.

use std::thread;
use std::time::Duration;

use os_core::OsError;
use serde_json::Value;
use ureq::Agent;
use ureq::http::Uri;

use super::HttpBrainConfig;

const MAX_RETRIES: u32 = 3;

/// The first pause. Each next one is twice as long.
const FIRST_PAUSE: Duration = Duration::from_secs(1);

/// When the server asks for more patience than this, a person should know.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// A proxy may answer with a whole web page.
const MAX_ERROR_CHARS: usize = 400;

pub(super) struct Transport {
    http: Agent,
    url: String,
    headers: Vec<(&'static str, String)>,
    /// Only to keep it out of errors.
    api_key: Option<String>,
    pub first_pause: Duration,
}

struct Failure {
    text: String,
    can_retry: bool,
    /// The pause that the server asked for.
    retry_after: Option<Duration>,
}

impl Transport {
    pub fn new(config: &HttpBrainConfig) -> Self {
        let mut settings = Agent::config_builder()
            .http_status_as_error(false)
            // A redirect could send the key to somebody else.
            .max_redirects(0);
        if is_this_computer(&config.base_url) {
            settings = settings.proxy(None);
        }
        let api_key = config.api_key.clone().filter(|key| !key.is_empty());
        Transport {
            http: settings.build().new_agent(),
            url: config.provider.url(&config.base_url),
            headers: config.provider.headers(api_key.as_deref()),
            api_key,
            first_pause: FIRST_PAUSE,
        }
    }

    pub fn post_once(&self, body: &Value, timeout: Duration) -> Result<Value, OsError> {
        self.send(body, timeout).map_err(|failure| self.error(failure))
    }

    pub fn post(&self, body: &Value, timeout: Duration) -> Result<Value, OsError> {
        let mut retries = 0;
        loop {
            let failure = match self.send(body, timeout) {
                Ok(answer) => return Ok(answer),
                Err(failure) => failure,
            };
            let pause = failure.retry_after.unwrap_or(self.first_pause * 2_u32.pow(retries));
            if !failure.can_retry || retries == MAX_RETRIES || pause > LONGEST_PAUSE {
                return Err(self.error(failure));
            }
            thread::sleep(pause);
            retries += 1;
        }
    }

    fn send(&self, body: &Value, timeout: Duration) -> Result<Value, Failure> {
        let mut request = self.http.post(&self.url).config().timeout_global(Some(timeout)).build();
        for (name, value) in &self.headers {
            request = request.header(*name, value);
        }
        let mut response = request.send_json(body).map_err(|error| no_answer(&self.url, &error))?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok()?.parse().ok())
            .map(Duration::from_secs);
        let text =
            response.body_mut().read_to_string().map_err(|error| no_answer(&self.url, &error))?;

        if !response.status().is_success() {
            return Err(Failure {
                text: format!("HTTP {status}: {}", error_message(&text)),
                can_retry: status == 429 || status >= 500,
                retry_after,
            });
        }
        serde_json::from_str(&text).map_err(|error| Failure {
            text: format!("{} did not answer with JSON: {error}", self.url),
            can_retry: false,
            retry_after: None,
        })
    }

    /// Removes the key first, because some servers repeat it, and then makes the text short.
    fn error(&self, failure: Failure) -> OsError {
        let text = match &self.api_key {
            Some(key) => failure.text.replace(key.as_str(), "(hidden)"),
            None => failure.text,
        };
        OsError::Brain(text.chars().take(MAX_ERROR_CHARS).collect())
    }
}

/// After a timeout, trying again would only double the wait.
fn no_answer(url: &str, error: &ureq::Error) -> Failure {
    Failure {
        text: format!("no answer from {url}: {error}"),
        can_retry: matches!(error, ureq::Error::Io(_)),
        retry_after: None,
    }
}

/// Both providers put the explanation in `error.message`.
fn error_message(body: &str) -> String {
    let json: Value = serde_json::from_str(body).unwrap_or_default();
    json["error"]["message"].as_str().unwrap_or(body).to_string()
}

/// A model on this computer is not reachable through the proxy of the company.
fn is_this_computer(base_url: &str) -> bool {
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
}
