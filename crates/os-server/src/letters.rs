//! Letters that wait for their receiver. They are sealed, so the server only knows from whom to whom they go,
//! when, and how long they are.

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::StatusCode;
use axum::response::Json;
use os_core::online::{Envelope, KEPT_DAYS, OpenBox, Signed};
use serde_json::{Value, json};

use crate::signed::content;
use crate::{Answer, Outside, Refusal, column, is_fresh, nothing, read};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// How many letters can wait for one person, and how long they are together. Nobody can fill the server.
const MAX_WAITING: u64 = 200;
const MAX_LETTERS: u64 = 8 * 1024 * 1024;

pub async fn send(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Value> {
    let signed: Signed = read(body)?;
    let envelope: Envelope = content(&signed)?;
    let now = outside.now();
    if !is_fresh(envelope.at_ms, now) {
        return Err(Refusal::wrong("the clock of this computer is wrong"));
    }
    if envelope.id.is_empty() || envelope.id.len() > 64 {
        return Err(Refusal::wrong("the id of a letter has 1 to 64 letters"));
    }
    let too_old = now.saturating_sub(KEPT_DAYS * DAY_MS);
    outside.sql("delete from letters where at_ms < ?1", vec![json!(too_old)]).await?;
    let look = "select (select count(*) from cards where key = ?1) as known, \
        count(*) as waiting, coalesce(sum(length(signed)), 0) as size from letters where receiver = ?1";
    let rows = outside.sql(look, vec![json!(envelope.to)]).await?;
    let number = |name: &str| rows.first().and_then(|row| row[name].as_u64()).unwrap_or_default();
    if number("known") == 0 {
        return Err(Refusal::new(StatusCode::NOT_FOUND, "nobody here has this key"));
    }
    if number("waiting") >= MAX_WAITING || number("size") >= MAX_LETTERS {
        return Err(Refusal::new(
            StatusCode::INSUFFICIENT_STORAGE,
            "the box of this person is full",
        ));
    }
    // The same letter can come twice, when the first answer got lost.
    let keep =
        "insert or ignore into letters (receiver, id, at_ms, signed) values (?1, ?2, ?3, ?4)";
    let letter = json!(signed).to_string();
    // The time of the server decides about the order, and not that of the sender.
    outside
        .sql(keep, vec![json!(envelope.to), json!(envelope.id), json!(now), json!(letter)])
        .await?;
    Ok(nothing())
}

pub async fn open(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Vec<Signed>> {
    let signed: Signed = read(body)?;
    let order: OpenBox = content(&signed)?;
    if !is_fresh(order.at_ms, outside.now()) {
        return Err(Refusal::wrong("the clock of this computer is wrong"));
    }
    if !order.arrived.is_empty() {
        let forget =
            "delete from letters where receiver = ?1 and id in (select value from json_each(?2))";
        let arrived = json!(order.arrived).to_string();
        outside.sql(forget, vec![json!(signed.key), json!(arrived)]).await?;
    }
    // The rest comes the next time.
    let waiting = "select signed from letters where receiver = ?1 order by at_ms, rowid limit 20";
    let rows = outside.sql(waiting, vec![json!(signed.key)]).await?;
    Ok(Json(rows.iter().filter_map(|row| column(row, "signed")).collect()))
}
