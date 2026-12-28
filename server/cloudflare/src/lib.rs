//! The server of SalmOS on Cloudflare: `crates/os-server` with D1 as its storage.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Response, StatusCode};
use os_server::{Ask, CHECKER, GITHUB_APP, Outside, server};
use serde_json::Value;
use tower_service::Service;
use worker::crypto::{DigestStream, DigestStreamAlgorithm};
use worker::send::{IntoSendFuture, SendWrapper};
use worker::wasm_bindgen::JsValue;
use worker::wasm_bindgen_futures::JsFuture;
use worker::{
    Context, D1Database, Date, Delay, Env, Fetch, Headers, HttpRequest, Method, Request,
    RequestInit, ResponseBody, Result, console_error, event,
};

/// GitHub sometimes refuses a request with 429, because it counts all programs on Cloudflare that share an address.
/// The next try often gets through. It is safe, because GitHub did nothing with the refused one.
const TRIES: u32 = 5;
const PAUSE: Duration = Duration::from_millis(300);

#[event(fetch)]
async fn fetch(request: HttpRequest, env: Env, _context: Context) -> Result<Response<Body>> {
    let visitor = request.headers().get("cf-connecting-ip").and_then(|it| it.to_str().ok());
    let visitor = visitor.unwrap_or_default().to_string();
    if !env.rate_limiter("PACE")?.limit(visitor).await?.success {
        let mut answer =
            Response::new(Body::from(r#"{"problem":"too many requests. Wait a minute"}"#));
        *answer.status_mut() = StatusCode::TOO_MANY_REQUESTS;
        return Ok(answer);
    }
    Ok(server(outside(env.d1("DB")?)).call(request).await?)
}

fn outside(database: D1Database) -> Outside {
    let database = Arc::new(SendWrapper::new(database));
    Outside {
        sql: Arc::new(move |statement, values| {
            let database = database.clone();
            Box::pin(
                async move { run(&database, statement, values).await.map_err(logged) }.into_send(),
            )
        }),
        web: Arc::new(|ask| Box::pin(async move { get(&ask).await.map_err(logged) }.into_send())),
        github_app: GITHUB_APP.into(),
        checker: CHECKER,
        clock: Arc::new(|| Date::now().as_millis()),
    }
}

/// So that `wrangler tail` shows it.
fn logged(error: worker::Error) -> String {
    console_error!("{error}");
    error.to_string()
}

async fn run(database: &D1Database, statement: &str, values: Vec<Value>) -> Result<Vec<Value>> {
    let values: Vec<JsValue> = values
        .iter()
        .map(|value| match value {
            Value::String(text) => JsValue::from_str(text),
            number => JsValue::from_f64(number.as_f64().unwrap_or_default()),
        })
        .collect();
    database.prepare(statement).bind(&values)?.all().await?.results()
}

async fn get(ask: &Ask) -> Result<Option<String>> {
    for _ in 1..TRIES {
        let answer = send(ask).await?;
        if answer.status_code() != 429 {
            return text(ask, answer).await;
        }
        console_error!("{}: 429, trying again", ask.address);
        Delay::from(PAUSE).await;
    }
    text(ask, send(ask).await?).await
}

async fn send(ask: &Ask) -> Result<worker::Response> {
    let address = &ask.address;
    let headers = Headers::new();
    headers.set("user-agent", Ask::NAME)?;
    let mut init = RequestInit::new();
    if let Some(form) = &ask.form {
        headers.set("accept", "application/json")?;
        headers.set("content-type", "application/x-www-form-urlencoded")?;
        init.with_method(Method::Post).with_body(Some(JsValue::from_str(form)));
    }
    if let Some(token) = &ask.token {
        headers.set("authorization", &format!("Bearer {token}"))?;
    }
    init.with_headers(headers);
    Fetch::Request(Request::new_with_init(address, &init)?).send().await
}

async fn text(ask: &Ask, mut answer: worker::Response) -> Result<Option<String>> {
    match answer.status_code() {
        200 if ask.only_hash => hash(answer).await.map(Some),
        200 => answer.text().await.map(Some),
        // GitHub answers 401 to git when a repository isn't there or isn't public.
        401 | 404 => Ok(None),
        status => Err(format!("{}: {status}", ask.address).into()),
    }
}

/// The SHA-256 of a page in hex. The pages go straight to Cloudflare's own hash and never through this program.
async fn hash(answer: worker::Response) -> Result<String> {
    let ResponseBody::Stream(page) = answer.body() else { return Ok(String::new()) };
    let digest = DigestStream::new(DigestStreamAlgorithm::Sha256);
    // Half a page has a hash too, so all of it has to be there first.
    JsFuture::from(page.pipe_to(digest.raw())).await?;
    let bytes = digest.digest().await?.to_vec();
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
