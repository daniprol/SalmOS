//! Whose account on GitHub is whose. A person gets a code from GitHub, types it there, and GitHub tells this
//! server which account that was: <https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps#device-flow>.
//!
//! This way needs no secret. The server asks for no rights, so it can only read what everybody can see, and it
//! throws the token away after one question.

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::StatusCode;
use axum::response::Json;
use os_core::online::{GITHUB, GitHubState, GitHubStep, GitHubWish, Signed};
use serde_json::{Value, json};

use crate::checks::can_check;
use crate::signed::content;
use crate::{Answer, Ask, Outside, Refusal, column, is_fresh, read};

/// The client id of the OAuth app SalmOS at GitHub. Everybody may know it. How to make another one is in
/// `docs/reference/server.md`.
pub const GITHUB_APP: &str = "Ov23liR6PUg0i2KYGNHM";

const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// GitHub wants this much more time after each question that came too early.
const SLOWER_MS: u64 = 5_000;

pub async fn step(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<GitHubState> {
    let signed: Signed = read(body)?;
    let wish: GitHubWish = content(&signed)?;
    if !is_fresh(wish.at_ms, outside.now()) {
        return Err(Refusal::wrong("the clock of this computer is wrong"));
    }
    let key = &signed.key;
    Ok(Json(match wish.step {
        GitHubStep::Begin => begin(&outside, key).await?,
        GitHubStep::Look => look(&outside, key).await?,
        GitHubStep::Forget => {
            end_sign_in(&outside, key).await?;
            outside.sql("delete from accounts where key = ?1", vec![json!(key)]).await?;
            GitHubState::Nobody
        }
    }))
}

/// The account of whoever has this key.
pub async fn account_of(outside: &Outside, key: &str) -> Result<Option<String>, Refusal> {
    let rows = outside.sql("select login from accounts where key = ?1", vec![json!(key)]).await?;
    Ok(rows.first().and_then(|row| row["login"].as_str()).map(String::from))
}

async fn begin(outside: &Outside, key: &str) -> Result<GitHubState, Refusal> {
    let app = &outside.github_app;
    if app.is_empty() {
        return Err(no_app());
    }
    let form = format!("client_id={app}");
    let ask = Ask { form: Some(form), ..Ask::new(format!("{GITHUB}login/device/code")) };
    let answer = json_from(outside, ask).await?;
    let text = |name: &str| answer[name].as_str().map(String::from);
    let (Some(device), Some(code), Some(address)) =
        (text("device_code"), text("user_code"), text("verification_uri"))
    else {
        eprintln!("github: {}", answer["error"]);
        return Err(no_app());
    };
    let seconds = |name: &str, usual| answer[name].as_u64().unwrap_or(usual) * 1000;
    let state = GitHubState::Waits { code, address, pause_ms: seconds("interval", 5) };
    let now = outside.now();
    outside.sql("delete from sign_ins where until_ms < ?1", vec![json!(now)]).await?;
    let keep =
        "insert or replace into sign_ins (key, device, state, until_ms) values (?1, ?2, ?3, ?4)";
    let until = now + seconds("expires_in", 900);
    let values = vec![json!(key), json!(device), json!(json!(state).to_string()), json!(until)];
    outside.sql(keep, values).await?;
    Ok(state)
}

async fn look(outside: &Outside, key: &str) -> Result<GitHubState, Refusal> {
    let find = "select device, state from sign_ins where key = ?1";
    let rows = outside.sql(find, vec![json!(key)]).await?;
    let open = rows.first().and_then(|row| {
        let state: GitHubState = column(row, "state")?;
        Some((row["device"].as_str()?, state))
    });
    let Some((device, state)) = open else {
        return match account_of(outside, key).await? {
            Some(login) => known(outside, key, login).await,
            None => Ok(GitHubState::Nobody),
        };
    };
    let form = format!(
        "client_id={}&device_code={}&grant_type={}",
        outside.github_app,
        encoded(device),
        encoded(GRANT)
    );
    let ask = Ask { form: Some(form), ..Ask::new(format!("{GITHUB}login/oauth/access_token")) };
    let answer = json_from(outside, ask).await?;
    if let Some(token) = answer["access_token"].as_str() {
        let login = keep_account(outside, key, token).await?;
        end_sign_in(outside, key).await?;
        return known(outside, key, login).await;
    }
    match answer["error"].as_str().unwrap_or_default() {
        "authorization_pending" => Ok(state),
        "slow_down" => {
            let GitHubState::Waits { code, address, pause_ms } = state else { return Ok(state) };
            let state = GitHubState::Waits { code, address, pause_ms: pause_ms + SLOWER_MS };
            let slower = "update sign_ins set state = ?2 where key = ?1";
            outside.sql(slower, vec![json!(key), json!(json!(state).to_string())]).await?;
            Ok(state)
        }
        error => {
            eprintln!("github: {error}");
            end_sign_in(outside, key).await?;
            let problem = "GitHub gave no access. Sign in again";
            Err(Refusal::new(StatusCode::FAILED_DEPENDENCY, problem))
        }
    }
}

async fn known(outside: &Outside, key: &str, login: String) -> Result<GitHubState, Refusal> {
    Ok(GitHubState::Known { login, can_check: can_check(outside, key).await? })
}

/// Asks GitHub who this is, and remembers it.
async fn keep_account(outside: &Outside, key: &str, token: &str) -> Result<String, Refusal> {
    let ask = Ask { token: Some(token.into()), ..Ask::new("https://api.github.com/user".into()) };
    let user = json_from(outside, ask).await?;
    let (Some(id), Some(login)) = (user["id"].as_u64(), user["login"].as_str()) else {
        return Err(no_answer());
    };
    // This also takes away the same account from an older key of the person, and the name from an account that
    // had it before.
    let keep = "insert or replace into accounts (key, id, login) values (?1, ?2, ?3)";
    outside.sql(keep, vec![json!(key), json!(id), json!(login)]).await?;
    Ok(login.into())
}

async fn end_sign_in(outside: &Outside, key: &str) -> Result<(), Refusal> {
    outside.sql("delete from sign_ins where key = ?1", vec![json!(key)]).await.map(|_| ())
}

async fn json_from(outside: &Outside, ask: Ask) -> Result<Value, Refusal> {
    // GitHub has no such page for an app that it doesn't know.
    let text = crate::repository::web(outside, ask).await?.ok_or_else(no_app)?;
    serde_json::from_str(&text).map_err(|_| no_answer())
}

fn no_app() -> Refusal {
    Refusal::new(StatusCode::NOT_IMPLEMENTED, "nobody can sign in with GitHub on this server")
}

fn no_answer() -> Refusal {
    Refusal::new(StatusCode::BAD_GATEWAY, "GitHub doesn't answer now. Try it later")
}

/// A value in a form.
fn encoded(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
            char::from(byte).to_string()
        }
        other => format!("%{other:02X}"),
    };
    text.bytes().map(one).collect()
}
