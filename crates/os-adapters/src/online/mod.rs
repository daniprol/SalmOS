//! The way to the small server of SalmOS, see [`os_core::online`]. The person says in the settings which one
//! it is, and without that nothing here ever runs.
//!
//! - `identity`: the keys of the person. They sign, seal and open, and never leave that file.

mod identity;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use os_core::online::{Arrived, Envelope, Got, KEPT_DAYS, OpenBox, Problem, Publish, Signed};
use os_core::{Card, Listing, Online, OnlineSettings, OsError, Outgoing, Search, tr, tr_with};
use serde::Serialize;
use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::http::{Request, Response};
use ureq::{AsSendBody, Body};
use url::Url;

use crate::http::{certificates, is_this_computer, no_answer};
use crate::secrets::Keys;
use identity::Identity;

/// How long a letter or a question takes at most.
const PATIENCE: Duration = Duration::from_secs(10);
/// The server asks GitHub before it answers.
const PATIENCE_TO_PUBLISH: Duration = Duration::from_secs(30);
/// Twenty letters at once are the most that comes.
const MAX_ANSWER: u64 = 24 * 1024 * 1024;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// Makes the way to the server that the settings name. It waits for nothing: whether the server is there is
/// only clear with the first question.
pub fn connect(keys: Arc<Keys>, clock: Clock) -> impl Fn(&OnlineSettings) -> Option<Online> {
    // One for all servers, because the person stays the same.
    let identity = Arc::new(Mutex::new(None));
    move |settings| {
        let server = address(&settings.server)?;
        let (keys, identity) = (keys.clone(), identity.clone());
        Some(online(Arc::new(Way { server, keys, identity, clock: clock.clone() })))
    }
}

/// Only a safe address, because others could read along otherwise.
fn address(text: &str) -> Option<Url> {
    let text = text.trim();
    let whole = if text.contains("://") { text.into() } else { format!("https://{text}") };
    let address = Url::parse(&whole).ok()?;
    let is_safe = address.scheme() == "https" || is_this_computer(address.as_str());
    (is_safe && address.has_host()).then_some(address)
}

struct Way {
    server: Url,
    keys: Arc<Keys>,
    identity: Arc<Mutex<Option<Arc<Identity>>>>,
    clock: Clock,
}

fn online(way: Arc<Way>) -> Online {
    let arrived = Mutex::new(Vec::new());
    let [find_apps, publish, got] = [way.clone(), way.clone(), way.clone()];
    let [find_card, keep_card, send] = [way.clone(), way.clone(), way.clone()];
    Online {
        find_apps: Arc::new(move |search| find_apps.find_apps(&search)),
        publish: Arc::new(move |repo| publish.publish(repo)),
        got: Arc::new(move |repo| got.got(repo)),
        find_card: Arc::new(move |handle| find_card.find_card(&handle)),
        keep_card: Arc::new(move |card| keep_card.keep_card(card)),
        send: Arc::new(move |letter| send.send(letter)),
        receive: Arc::new(move || {
            // Two at the same time would get the same letters.
            let mut arrived = arrived.lock().unwrap_or_else(PoisonError::into_inner);
            way.receive(&mut arrived)
        }),
    }
}

impl Way {
    fn find_apps(&self, search: &Search) -> Result<Vec<Listing>, OsError> {
        let mut address = self.address(&["api", "apps"]);
        // Every field has a simple value, so that JSON says how each is written.
        if let serde_json::Value::Object(fields) = serde_json::to_value(search)? {
            let mut query = address.query_pairs_mut();
            for (name, value) in &fields {
                let value = value.as_str().map_or_else(|| value.to_string(), String::from);
                query.append_pair(name, &value);
            }
        }
        self.get(address)?.ok_or_else(|| OsError::Web(self.no_server()))
    }

    fn publish(&self, repo: String) -> Result<Listing, OsError> {
        let address = self.address(&["api", "apps"]);
        self.post(address, &Publish { repo }, PATIENCE_TO_PUBLISH)
    }

    fn got(&self, repo: String) -> Result<(), OsError> {
        let who = self.identity()?.name_for(&repo.to_lowercase());
        self.post(self.address(&["api", "apps", "got"]), &Got { repo, who }, PATIENCE)
    }

    /// The server could lie, so only a card with the right signature counts.
    fn find_card(&self, handle: &str) -> Result<Option<Card>, OsError> {
        let handle = handle.trim().trim_start_matches('@').to_lowercase();
        let found: Option<Signed> = self.get(self.address(&["api", "people", &handle]))?;
        let Some(signed) = found else { return Ok(None) };
        let card: Card = identity::content(&signed)?;
        if card.key != signed.key || card.handle != handle {
            return Err(OsError::Web(tr("the server gave the card of somebody else").into()));
        }
        Ok(Some(card))
    }

    fn keep_card(&self, card: Card) -> Result<Card, OsError> {
        let identity = self.identity()?;
        let (key, seal_key) = (identity.key(), identity.seal_key());
        let card = Card { key, seal_key, at_ms: (self.clock)(), ..card };
        let request = Request::put(self.address(&["api", "people", &card.handle]).as_str());
        let () = self.ask(request.body(json(&identity.sign(&card)?)?), PATIENCE)?;
        Ok(card)
    }

    fn send(&self, letter: Outgoing) -> Result<(), OsError> {
        let identity = self.identity()?;
        let envelope = identity.seal(&letter.to, &letter.text, (self.clock)())?;
        self.post(self.address(&["api", "box"]), &identity.sign(&envelope)?, PATIENCE)
    }

    /// `arrived` are the ids of the last time. Only now the server may forget them: nothing gets lost when
    /// its answer doesn't arrive.
    fn receive(&self, arrived: &mut Vec<String>) -> Result<Vec<Arrived>, OsError> {
        let identity = self.identity()?;
        let now = (self.clock)();
        let order = identity.sign(&OpenBox { at_ms: now, arrived: arrived.clone() })?;
        let letters: Vec<Signed> =
            self.post(self.address(&["api", "box", "open"]), &order, PATIENCE)?;
        arrived.clear();
        let mut opened = Vec::new();
        for signed in &letters {
            let Ok(envelope) = identity::content::<Envelope>(signed) else { continue };
            arrived.push(envelope.id.clone());
            // The server could keep an old one and bring it again.
            let is_old = envelope.at_ms + (KEPT_DAYS + 1) * DAY_MS < now;
            // What nobody can open is of no use the next time either.
            if let Some(text) = identity.open(&signed.key, &envelope).filter(|_| !is_old) {
                let (id, at_ms) = (envelope.id, envelope.at_ms);
                opened.push(Arrived { id, from: signed.key.clone(), at_ms, text });
            }
        }
        Ok(opened)
    }

    /// The keys of the person. They are made when somebody needs them for the first time.
    fn identity(&self) -> Result<Arc<Identity>, OsError> {
        let mut known = self.identity.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(identity) = known.as_ref() {
            return Ok(identity.clone());
        }
        let identity = Arc::new(Identity::of(&self.keys)?);
        *known = Some(identity.clone());
        Ok(identity)
    }

    fn address(&self, path: &[&str]) -> Url {
        let mut address = self.server.clone();
        if let Ok(mut parts) = address.path_segments_mut() {
            parts.pop_if_empty().extend(path);
        }
        address
    }

    /// `None` when there is nothing at this address.
    fn get<T: DeserializeOwned>(&self, address: Url) -> Result<Option<T>, OsError> {
        let answer = self.call(Request::get(address.as_str()).body(()), PATIENCE)?;
        if answer.status().as_u16() == 404 {
            return Ok(None);
        }
        self.read(answer).map(Some)
    }

    fn post<T: DeserializeOwned>(
        &self,
        address: Url,
        content: &impl Serialize,
        patience: Duration,
    ) -> Result<T, OsError> {
        self.ask(Request::post(address.as_str()).body(json(content)?), patience)
    }

    fn ask<T: DeserializeOwned>(
        &self,
        request: Result<Request<String>, ureq::http::Error>,
        patience: Duration,
    ) -> Result<T, OsError> {
        self.read(self.call(request, patience)?)
    }

    fn call<S: AsSendBody>(
        &self,
        request: Result<Request<S>, ureq::http::Error>,
        patience: Duration,
    ) -> Result<Response<Body>, OsError> {
        let mut settings = Agent::config_builder()
            .tls_config(certificates())
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(patience));
        if is_this_computer(self.server.as_str()) {
            settings = settings.proxy(None);
        }
        let request = request.map_err(|error| OsError::Web(error.to_string()))?;
        let answer = settings.build().new_agent().run(request);
        answer.map_err(|error| OsError::Web(no_answer(self.server.as_str(), &error)))
    }

    fn read<T: DeserializeOwned>(&self, mut answer: Response<Body>) -> Result<T, OsError> {
        let status = answer.status();
        let body = answer.body_mut().with_config().limit(MAX_ANSWER).read_to_vec();
        let body = body.map_err(|error| OsError::Web(no_answer(self.server.as_str(), &error)))?;
        if !status.is_success() {
            let problem = serde_json::from_slice(&body).map(|it: Problem| it.problem);
            let words = match status.as_u16() {
                409 => Some(tr("somebody else has this handle")),
                413 => Some(tr("it is too large for the server. Send it as a file")),
                429 => Some(tr("too many requests. Wait a minute")),
                502 => Some(tr("GitHub doesn't answer now. Try it later")),
                507 => Some(tr("the box of this person is full")),
                _ => None,
            };
            let problem = words.map(String::from).or(problem.ok());
            return Err(OsError::Web(problem.unwrap_or_else(|| self.no_server())));
        }
        serde_json::from_slice(&body).map_err(|_| OsError::Web(self.no_server()))
    }

    fn no_server(&self) -> String {
        tr_with("{server} is no server of SalmOS", &[("server", &self.server)])
    }
}

fn json(content: &impl Serialize) -> Result<String, OsError> {
    Ok(serde_json::to_string(content)?)
}
