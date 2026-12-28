//! The small server of SalmOS. It makes things findable and keeps letters until somebody fetches them. It never
//! runs an app, never sees a desktop and has no passwords. What it answers is in [`os_core::online`].
//!
//! - [`apps`]: Agora, the marketplace. The code of an app stays in its repository.
//! - [`checks`]: which apps have the mark "Checked by SalmOS".
//! - [`people`]: who has which handle.
//! - [`github`]: whose account on GitHub is whose.
//! - [`letters`]: sealed letters on their way.
//! - `site`: the pages for people who look around in a web browser.
//! - `signed`: who may do something is proved with a signature.
//! - `repository`: reads `salmos.json` from GitHub.
//! - `local`: storage and network on an ordinary computer. On Cloudflare they are in `server/cloudflare`.
//!
//! Everything from outside comes in through [`Outside`], so this is the same program in both places.

mod apps;
mod checks;
mod github;
mod letters;
#[cfg(not(target_family = "wasm"))]
pub mod local;
mod people;
mod repository;
mod signed;
mod site;
#[cfg(test)]
mod tests;

use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::extract::rejection::BytesRejection;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post, put};
pub use checks::CHECKER;
pub use github::GITHUB_APP;
use os_core::online::{MAX_BODY, Problem};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// The tables, as the files that made them, in their order. Each runs once on every database.
///
/// A change is a new file at the end, such as `0003_colors.sql`. For a moment the last version of the server works
/// with the new tables, so add things, and take something away only when no server uses it any more.
pub const TABLES: &[&str] =
    &[include_str!("tables/0001_start.sql"), include_str!("tables/0002_checks.sql")];

pub type Sql = dyn Fn(&'static str, Vec<Value>) -> Later<Vec<Value>> + Send + Sync;
/// What comes when the storage or another computer has answered.
pub type Later<T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send>>;

/// What the server needs from the computer that it is on. An error is for the log, not for visitors.
#[derive(Clone)]
pub struct Outside {
    /// Runs one statement of SQL with the values for `?1`, `?2` and so on, which are texts and whole numbers.
    /// Each row is an object with its columns.
    pub sql: Arc<Sql>,
    /// Gets a text from the web. `None` when there is no such page.
    pub web: Arc<dyn Fn(Ask) -> Later<Option<String>> + Send + Sync>,
    /// Usually [`GITHUB_APP`].
    pub github_app: String,
    /// The number of the account on GitHub that can mark apps as checked. Usually [`CHECKER`].
    pub checker: u64,
    /// Milliseconds since 1970.
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

/// A page of GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub address: String,
    /// The fields of a form to send, such as `a=1&b=2`. The answer has to be JSON then.
    pub form: Option<String>,
    /// Who asks, for the API of GitHub.
    pub token: Option<String>,
    /// Only the SHA-256 of the page is wanted, in hex, instead of its text. Cloudflare gives this program little
    /// time, and a compiled app is large, so whoever gets the page also does this.
    pub only_hash: bool,
}

impl Ask {
    /// GitHub answers nobody who doesn't say who they are.
    pub const NAME: &'static str = "salmos-server";

    pub fn new(address: String) -> Self {
        Ask { address, form: None, token: None, only_hash: false }
    }
}

pub fn server(outside: Outside) -> Router {
    Router::new()
        .route("/api/apps", get(apps::find).post(apps::publish))
        .route("/api/apps/got", post(apps::got))
        .route("/api/checks", get(checks::list).post(checks::change))
        .route("/api/people", get(people::find).post(people::leave))
        .route("/api/people/{handle}", put(people::keep))
        .route("/api/github", post(github::step))
        .route("/api/box", post(letters::send))
        .route("/api/box/open", post(letters::open))
        .merge(site::routes())
        .fallback(nothing_here)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(outside)
}

/// Programs get their usual answer, and people a page.
async fn nothing_here(address: Uri) -> Response {
    if address.path().starts_with("/api/") {
        return Refusal::new(StatusCode::NOT_FOUND, "there is nothing here").into_response();
    }
    site::missing("There is nothing at this address.")
}

/// Anything but a good answer. The reason is for the person.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refusal {
    pub status: StatusCode,
    pub problem: String,
}

pub(crate) type Answer<T> = Result<Json<T>, Refusal>;

impl Refusal {
    pub fn new(status: StatusCode, problem: impl Into<String>) -> Self {
        Refusal { status, problem: problem.into() }
    }

    pub fn wrong(problem: impl Into<String>) -> Self {
        Refusal::new(StatusCode::BAD_REQUEST, problem)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.status, Json(Problem { problem: self.problem })).into_response()
    }
}

impl Outside {
    pub(crate) async fn sql(
        &self,
        statement: &'static str,
        values: Vec<Value>,
    ) -> Result<Vec<Value>, Refusal> {
        (self.sql)(statement, values).await.map_err(|error| {
            // What went wrong inside is nobody else's business.
            eprintln!("sql: {error}");
            Refusal::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "the server has a problem. Try it later",
            )
        })
    }

    pub(crate) fn now(&self) -> u64 {
        (self.clock)()
    }
}

/// Reads the body of a request as JSON.
pub(crate) fn read<T: DeserializeOwned>(body: Result<Bytes, BytesRejection>) -> Result<T, Refusal> {
    let body = body.map_err(|_| {
        let most = MAX_BODY / 1024;
        Refusal::new(StatusCode::PAYLOAD_TOO_LARGE, format!("that is more than {most} KB"))
    })?;
    serde_json::from_slice(&body).map_err(|error| Refusal::wrong(error.to_string()))
}

/// Reads a column that has JSON. Only this server writes it.
pub(crate) fn column<T: DeserializeOwned>(row: &Value, name: &str) -> Option<T> {
    serde_json::from_str(row[name].as_str()?).ok()
}

/// The answer to something that has nothing to say.
pub(crate) fn nothing() -> Json<Value> {
    Json(json!(null))
}

/// Whether a time is close enough to now. The clocks of people are never quite right.
pub(crate) fn is_fresh(at_ms: u64, now_ms: u64) -> bool {
    at_ms.abs_diff(now_ms) <= os_core::online::MAX_AGE_MS
}
