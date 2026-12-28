//! The whole server, asked like from outside. GitHub is a list of pages here, and the clock stands still.

mod apps;
mod checks;
mod github;
mod letters;
mod people;
mod site;
mod skills;
mod tables;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use os_core::Card;
use os_core::online::Signed;
use os_core::package::Address;
use serde::Serialize;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::repository::hash;
use crate::{Outside, local, server};
use github::GitHub;

const NOW: u64 = 1_800_000_000_000;

struct World {
    server: Router,
    pages: Arc<Mutex<BTreeMap<String, String>>>,
    clock: Arc<AtomicU64>,
    github: GitHub,
}

impl World {
    fn new() -> Self {
        let pages: Arc<Mutex<BTreeMap<String, String>>> = Arc::default();
        let clock = Arc::new(AtomicU64::new(NOW));
        let github = GitHub::default();
        let (web, now, signs_in) = (pages.clone(), clock.clone(), github.clone());
        let outside = Outside {
            web: Arc::new(move |ask| {
                let page = signs_in.answer(&ask);
                let page = page.or_else(|| web.lock().unwrap().get(&ask.address).cloned());
                let page = page.map(|it| if ask.only_hash { hash(it.as_bytes()) } else { it });
                Box::pin(async move { Ok(page) })
            }),
            github_app: "app-1".into(),
            checker: 99,
            clock: Arc::new(move || now.load(Ordering::Relaxed)),
            ..local::outside(None).unwrap()
        };
        World { server: server(outside), pages, clock, github }
    }

    fn wait(&self, ms: u64) {
        self.clock.fetch_add(ms, Ordering::Relaxed);
    }

    /// Puts an app at its address. The newest commit there is `commit` 40 times. A version that begins with `v` is
    /// a tag, and any other one is a branch.
    fn push(&self, address: &str, commit: char, manifest: Value) {
        let address = Address::read(address).unwrap();
        let commit = commit.to_string().repeat(40);
        let version = &address.version;
        let name = match version.is_empty() {
            true => "HEAD\0ofs-delta".into(),
            false if version.starts_with('v') => format!("refs/tags/{version}"),
            false => format!("refs/heads/{version}"),
        };
        let mut pages = self.pages.lock().unwrap();
        let refs = pages.entry(format!("https://github.com/{}", address.refs())).or_default();
        let others = refs.lines().filter(|line| !line.ends_with(&name));
        *refs = others.map(|line| format!("{line}\n")).collect();
        *refs += &format!("003f{commit} {name}\n");
        let folder = format!("https://raw.githubusercontent.com/{}/{commit}", address.repo);
        pages.insert(format!("{folder}/{}", address.manifest()), manifest.to_string());
        pages.insert(format!("{folder}/{}", address.beside("app.lua")), "app = {}".into());
    }

    fn ask(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            let answer = self.server.clone().oneshot(request.body(body).unwrap()).await.unwrap();
            let status = answer.status();
            let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap_or_default())
        })
    }

    /// What the server says when it refuses something.
    fn problem(&self, method: &str, path: &str, body: Value) -> (u16, String) {
        let (status, answer) = self.ask(method, path, body);
        (status.as_u16(), answer["problem"].as_str().unwrap_or_default().into())
    }
}

struct Person(SigningKey);

impl Person {
    fn new(number: u8) -> Self {
        Person(SigningKey::from_bytes(&[number; 32]))
    }

    fn key(&self) -> String {
        STANDARD.encode(self.0.verifying_key().as_bytes())
    }

    fn sign(&self, content: impl Serialize) -> Value {
        let text = json!(content).to_string();
        let signature = STANDARD.encode(self.0.sign(text.as_bytes()).to_bytes());
        json!(Signed { text, key: self.key(), signature })
    }

    fn card(&self, handle: &str) -> Card {
        let (key, seal_key) = (self.key(), STANDARD.encode([7; 32]));
        Card {
            handle: handle.into(),
            name: "Ana".into(),
            about: String::new(),
            key,
            seal_key,
            at_ms: NOW,
        }
    }
}

#[test]
fn what_is_not_there_is_an_error_with_words() {
    let world = World::new();
    assert_eq!(world.problem("GET", "/api/x", Value::Null), (404, "there is nothing here".into()));
    assert_eq!(world.problem("POST", "/api/apps", json!({ "x": 1 })).0, 400);
    assert_eq!(world.problem("POST", "/api/apps", json!("x".repeat(1024 * 1024))).0, 413);
}
