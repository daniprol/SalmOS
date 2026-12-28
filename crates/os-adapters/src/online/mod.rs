//! The way to the small server of SalmOS, see [`os_core::online`]. The person says in the settings which one
//! it is, and without that nothing here ever runs.
//!
//! - `identity`: the keys of the person. They sign, seal and open, and never leave that file.

mod identity;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::online::{
    Arrived, Envelope, Found, GITHUB, GitHubWish, Got, KEPT_DAYS, Leave, OpenBox, Problem, Publish,
    Signed,
};
use os_core::package::Address;
use os_core::{
    Card, Check, CheckWish, GitHubState, GitHubStep, Listing, Online, OnlineSettings, OsError,
    Outgoing, Person, Search, tr, tr_with,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ureq::Agent;
use ureq::http::{Request, Response};
use ureq::{AsSendBody, Body};
use url::Url;

use crate::http::{certificates, is_this_computer, no_answer};
use crate::lock::lock;
use crate::secrets::Keys;
use crate::services::open_browser;
use identity::Identity;

/// How long a letter or a question takes at most.
const PATIENCE: Duration = Duration::from_secs(10);
/// The server asks GitHub before it answers.
const PATIENCE_TO_PUBLISH: Duration = Duration::from_secs(30);
/// Twenty letters at once are the most that comes.
const MAX_ANSWER: u64 = 24 * 1024 * 1024;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
/// Shows a page in the web browser of this computer.
type OpenPage = Arc<dyn Fn(&str) -> Result<(), OsError> + Send + Sync>;

/// Makes the way to the server that the settings name. It waits for nothing: whether the server is there is
/// only clear with the first question.
pub fn connect(keys: Arc<Keys>, clock: Clock) -> impl Fn(&OnlineSettings) -> Option<Online> {
    connect_with(keys, clock, Arc::new(open_browser))
}

fn connect_with(
    keys: Arc<Keys>,
    clock: Clock,
    open_page: OpenPage,
) -> impl Fn(&OnlineSettings) -> Option<Online> {
    // One for all servers, because the person stays the same.
    let identity = Arc::new(Mutex::new(None));
    move |settings| {
        let server = address(&settings.server)?;
        let (keys, identity) = (keys.clone(), identity.clone());
        let (clock, open_page) = (clock.clone(), open_page.clone());
        Some(online(Arc::new(Way { server, keys, identity, clock, open_page })))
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
    open_page: OpenPage,
}

fn online(way: Arc<Way>) -> Online {
    let arrived = Mutex::new(Vec::new());
    let [find_apps, publish, got] = [way.clone(), way.clone(), way.clone()];
    let [checks, check] = [way.clone(), way.clone()];
    let [find_people, keep_card, send] = [way.clone(), way.clone(), way.clone()];
    let (github, delete_card) = (way.clone(), way.clone());
    Online {
        find_apps: Arc::new(move |search| find_apps.find_apps(&search)),
        publish: Arc::new(move |order| publish.publish(order)),
        got: Arc::new(move |repo| got.got(repo)),
        checks: Arc::new(move |()| checks.checks()),
        check: Arc::new(move |wish| check.check(wish)),
        find_people: Arc::new(move |words| find_people.find_people(&words)),
        github: Arc::new(move |step| github.github(step)),
        keep_card: Arc::new(move |card| keep_card.keep_card(card)),
        delete_card: Arc::new(move |handle| delete_card.delete_card(handle)),
        send: Arc::new(move |letter| send.send(letter)),
        receive: Arc::new(move || {
            // Two at the same time would get the same letters.
            let mut arrived = lock(&arrived);
            way.receive(&mut arrived)
        }),
    }
}

impl Way {
    fn find_apps(&self, search: &Search) -> Result<Vec<Listing>, OsError> {
        let mut address = self.address(&["api", "apps"]);
        // Every field has a simple value, so that JSON says how each is written.
        let search = Search { folders: true, skills: true, ..search.clone() };
        if let Value::Object(fields) = serde_json::to_value(search)? {
            let mut query = address.query_pairs_mut();
            for (name, value) in &fields {
                let value = value.as_str().map_or_else(|| value.to_string(), String::from);
                query.append_pair(name, &value);
            }
        }
        let apps: Vec<Value> = self.get(address)?.ok_or_else(|| OsError::Web(self.no_server()))?;
        // An app for a newer SalmOS can want something that this one doesn't know. The others are still there.
        Ok(apps.into_iter().filter_map(|app| serde_json::from_value(app).ok()).collect())
    }

    fn publish(&self, order: Publish) -> Result<Listing, OsError> {
        let address = self.address(&["api", "apps"]);
        let order = Publish { at_ms: (self.clock)(), ..order };
        self.post(address, &self.identity()?.sign(&order)?, PATIENCE_TO_PUBLISH)
    }

    fn got(&self, repo: String) -> Result<(), OsError> {
        // Whoever has two versions of an app is still one person.
        let app = Address::read(&repo).map_or_else(|| repo.to_lowercase(), |it| it.id());
        let who = self.identity()?.name_for(&app);
        self.post(self.address(&["api", "apps", "got"]), &Got { repo, who }, PATIENCE)
    }

    fn checks(&self) -> Result<Vec<Check>, OsError> {
        // A server from before there were marks has none.
        Ok(self.get(self.address(&["api", "checks"]))?.unwrap_or_default())
    }

    fn check(&self, wish: CheckWish) -> Result<(), OsError> {
        let wish = CheckWish { at_ms: (self.clock)(), ..wish };
        self.post(self.address(&["api", "checks"]), &self.identity()?.sign(&wish)?, PATIENCE)
    }

    /// The server could lie, so only a card with the right signature counts. Who has which account on GitHub is
    /// something that only the server knows.
    fn find_people(&self, words: &str) -> Result<Vec<Person>, OsError> {
        let mut address = self.address(&["api", "people"]);
        address.query_pairs_mut().append_pair("words", words);
        let found: Vec<Found> = self.get(address)?.ok_or_else(|| OsError::Web(self.no_server()))?;
        let person = |it: Found| {
            let card: Card = identity::content(&it.card).ok()?;
            (card.key == it.card.key).then_some(Person { card, github: it.github })
        };
        Ok(found.into_iter().filter_map(person).collect())
    }

    fn github(&self, step: GitHubStep) -> Result<GitHubState, OsError> {
        let wish = GitHubWish { step, at_ms: (self.clock)() };
        let signed = self.identity()?.sign(&wish)?;
        let state = self.post(self.address(&["api", "github"]), &signed, PATIENCE_TO_PUBLISH)?;
        if let GitHubState::Waits { address, .. } = &state {
            // A server could lead the person to a page that only looks like GitHub.
            if !address.starts_with(GITHUB) {
                return Err(OsError::Web(self.no_server()));
            }
            // Without a web browser here, the person still sees the address.
            if step == GitHubStep::Begin {
                let _ = (self.open_page)(address);
            }
        }
        Ok(state)
    }

    fn keep_card(&self, card: Card) -> Result<Card, OsError> {
        let identity = self.identity()?;
        let (key, seal_key) = (identity.key(), identity.seal_key());
        let card = Card { key, seal_key, at_ms: (self.clock)(), ..card };
        let request = Request::put(self.address(&["api", "people", &card.handle]).as_str());
        let () = self.ask(request.body(json(&identity.sign(&card)?)?), PATIENCE)?;
        Ok(card)
    }

    fn delete_card(&self, handle: String) -> Result<(), OsError> {
        let wish = Leave { leaves: handle, at_ms: (self.clock)() };
        self.post(self.address(&["api", "people"]), &self.identity()?.sign(&wish)?, PATIENCE)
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
        let mut known = lock(&self.identity);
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
                424 => Some(tr("GitHub gave no access. Sign in again")),
                428 => Some(tr("sign in with GitHub first")),
                501 => Some(tr("nobody can sign in with GitHub on this server")),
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
