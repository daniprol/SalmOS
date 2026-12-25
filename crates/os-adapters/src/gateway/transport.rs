//! Sends one request and returns the JSON of the answer. Tries again when the server is busy, but not
//! after the person has seen the beginning of an answer.

use std::io::BufReader;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use ureq::http::{Response, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body, RequestBuilder};

use super::failure::{Failure, cut_off, error_message, no_answer, presentable};
use super::stream::{self, Listener};
use super::{GatewayConfig, Provider};

const MAX_RETRIES: u32 = 3;

/// The first pause. Each next one is twice as long.
const FIRST_PAUSE: Duration = Duration::from_secs(1);

/// When the server asks for more patience than this, a person should know.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// Somebody looks at the settings and waits for this one.
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// Nobody writes such a long answer. A stream has much around each word.
const MAX_STREAM_BYTES: u64 = 64 * 1024 * 1024;

pub(super) struct Transport {
    http: Agent,
    provider: Provider,
    base_url: String,
    pub first_pause: Duration,
    /// Whether to ask for answers piece by piece. Not every server can do that.
    streams: bool,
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
            streams: true,
        }
    }

    /// Asks for the answer piece by piece, and tells the listener about each one. Some servers reject
    /// that, or want to know first who the person is. Then the answer comes in one piece, and also
    /// the next ones.
    pub fn post(
        &mut self,
        key: Option<&str>,
        body: &Value,
        timeout: Duration,
        listener: &mut Listener,
    ) -> Result<Value, Failure> {
        if self.streams {
            let streamed = self.provider.streamed(body);
            match self.post_patiently(key, &streamed, timeout, Some(listener)) {
                Err(failure) if failure.refuses_stream => {}
                result => return result,
            }
        }
        let result = self.post_patiently(key, body, timeout, None);
        if result.is_ok() {
            self.streams = false;
        }
        result
    }

    fn post_patiently(
        &self,
        key: Option<&str>,
        body: &Value,
        timeout: Duration,
        mut listener: Option<&mut Listener>,
    ) -> Result<Value, Failure> {
        let mut retries = 0;
        loop {
            let failure = match self.post_once(key, body, timeout, listener.as_deref_mut()) {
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

    /// Without a listener, the body must not ask for a stream.
    pub fn post_once(
        &self,
        key: Option<&str>,
        body: &Value,
        timeout: Duration,
        listener: Option<&mut Listener>,
    ) -> Result<Value, Failure> {
        let url = self.provider.url(&self.base_url);
        let mut settings = self.http.post(&url).config().timeout_global(Some(timeout));
        if listener.is_some() {
            settings = settings.timeout_per_read(self.provider.longest_silence());
        }
        let mut request = self.with_headers(settings.build(), key);
        if listener.is_some() {
            // Compression could hold the pieces back.
            request = request.header("accept-encoding", "identity");
        }
        let response = request.send_json(body);
        let answer = match listener {
            Some(listener) => self.read_stream(response, &url, listener),
            None => read(response, &url),
        };
        answer.map_err(|failure| presentable(failure, key))
    }

    /// A server that doesn't know streams just answers in one piece, and an error is never a stream.
    fn read_stream(
        &self,
        response: Result<Response<Body>, ureq::Error>,
        url: &str,
        listener: &mut Listener,
    ) -> Result<Value, Failure> {
        let mut response = response.map_err(|error| no_answer(url, &error))?;
        let is_stream = |kind: &str| kind.trim().eq_ignore_ascii_case("text/event-stream");
        if !response.status().is_success() || !response.body().mime_type().is_some_and(is_stream) {
            return read(Ok(response), url);
        }
        let body = response.body_mut().with_config().limit(MAX_STREAM_BYTES).reader();
        stream::collect(self.provider, BufReader::new(body), listener)
            .map_err(|broken| cut_off(url, broken, listener.first.is_some()))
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
            refuses_stream: matches!(status, 400 | 422) && text.contains("stream"),
            retry_after,
        });
    }
    serde_json::from_str(&text).map_err(|error| Failure {
        text: format!("{url} did not answer with JSON: {error}"),
        maybe_billed: true,
        can_retry: false,
        refuses_stream: false,
        retry_after: None,
    })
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
}
