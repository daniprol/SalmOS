//! The server of SalmOS on Cloudflare: `crates/os-server` with D1 as its storage.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Response, StatusCode};
use os_server::{Outside, server};
use serde_json::Value;
use tower_service::Service;
use worker::send::{IntoSendFuture, SendWrapper};
use worker::wasm_bindgen::JsValue;
use worker::{
    Context, D1Database, Date, Env, Fetch, HttpRequest, Result, Url, console_error, event,
};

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
        web: Arc::new(|address| {
            Box::pin(async move { get(&address).await.map_err(logged) }.into_send())
        }),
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

async fn get(address: &str) -> Result<Option<String>> {
    let mut answer = Fetch::Url(Url::parse(address)?).send().await?;
    match answer.status_code() {
        200 => answer.text().await.map(Some),
        // GitHub answers 401 to git when a repository isn't there or isn't public.
        401 | 404 => Ok(None),
        status => Err(format!("{address}: {status}").into()),
    }
}
