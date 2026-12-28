//! The mark "Checked by SalmOS", see [`os_core::checks`]. Only one account on GitHub can give it or take it back.
//!
//! Nobody asks about a single app here. Every SalmOS gets the whole list, so this server never learns which apps
//! somebody has or looks at.

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::StatusCode;
use axum::response::Json;
use os_core::checks::is_fingerprint;
use os_core::online::Signed;
use os_core::package::Address;
use os_core::{Check, CheckWish};
use serde_json::{Value, json};

use crate::signed::content;
use crate::{Answer, Outside, Refusal, is_fresh, nothing, read};

/// The number of the account <https://github.com/daniprol>. A name could belong to somebody else one day, and a
/// number can't.
pub const CHECKER: u64 = 53005877;
const MAX_VERSION: usize = 20;

/// All marks, the newest first.
pub async fn list(State(outside): State<Outside>) -> Answer<Vec<Check>> {
    let find = "select app, fingerprint, version, at_ms from checks order by at_ms desc limit 5000";
    let rows = outside.sql(find, Vec::new()).await?;
    Ok(Json(rows.into_iter().filter_map(|row| serde_json::from_value(row).ok()).collect()))
}

pub async fn change(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Value> {
    let signed: Signed = read(body)?;
    let wish: CheckWish = content(&signed)?;
    if !is_fresh(wish.at_ms, outside.now()) {
        return Err(Refusal::wrong("the clock of this computer is wrong"));
    }
    if !can_check(&outside, &signed.key).await? {
        let problem = "only the maker of SalmOS can say that an app is checked";
        return Err(Refusal::new(StatusCode::FORBIDDEN, problem));
    }
    let Some(address) = Address::read(&wish.repo).filter(|_| is_fingerprint(&wish.fingerprint))
    else {
        return Err(Refusal::wrong("that is no app from a repository"));
    };
    let mut values = vec![json!(address.id()), json!(wish.fingerprint)];
    if wish.is_checked {
        let version: String = wish.version.chars().take(MAX_VERSION).collect();
        values.extend([json!(version), json!(outside.now())]);
        let keep = "insert or replace into checks (app, fingerprint, version, at_ms) values (?1, ?2, ?3, ?4)";
        outside.sql(keep, values).await?;
    } else {
        outside.sql("delete from checks where app = ?1 and fingerprint = ?2", values).await?;
    }
    Ok(nothing())
}

/// Whether the account of whoever has this key may do it.
pub async fn can_check(outside: &Outside, key: &str) -> Result<bool, Refusal> {
    let find = "select 1 from accounts where key = ?1 and id = ?2";
    let rows = outside.sql(find, vec![json!(key), json!(outside.checker)]).await?;
    Ok(!rows.is_empty())
}
