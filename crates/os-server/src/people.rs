//! Who has which handle. The first key that asks for one gets it, and only that key can change its card.

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use os_core::Card;
use os_core::online::Signed;
use serde_json::{Value, json};

use crate::signed::{content, is_key};
use crate::{Answer, Outside, Refusal, column, is_fresh, nothing, read};

const HANDLE: std::ops::RangeInclusive<usize> = 2..=30;

pub async fn find(State(outside): State<Outside>, Path(handle): Path<String>) -> Answer<Signed> {
    let find = "select signed from cards where handle = ?1";
    let rows = outside.sql(find, vec![json!(handle.to_lowercase())]).await?;
    let card = rows.first().and_then(|row| column(row, "signed"));
    card.map(Json).ok_or_else(|| Refusal::new(StatusCode::NOT_FOUND, "nobody has this handle"))
}

pub async fn keep(
    State(outside): State<Outside>,
    Path(handle): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Value> {
    let signed: Signed = read(body)?;
    let card: Card = content(&signed)?;
    check(&card, &handle, &signed)?;
    if !is_fresh(card.at_ms, outside.now()) {
        return Err(Refusal::wrong(
            "the clock of this computer is wrong, or the card is an old one",
        ));
    }
    // A person has one handle. The unique `key` refuses a second one, so the old one goes first. But only when
    // the new one can be had.
    let taken = "select key from cards where handle = ?1 and key != ?2";
    let both = vec![json!(card.handle), json!(card.key)];
    if !outside.sql(taken, both.clone()).await?.is_empty() {
        return Err(taken_by_another());
    }
    outside.sql("delete from cards where key = ?2 and handle != ?1", both).await?;
    // Another request could have been faster, so the last word is with the database.
    let keep = "insert into cards (handle, key, at_ms, signed) values (?1, ?2, ?3, ?4) \
        on conflict (handle) do update set at_ms = ?3, signed = ?4 where key = ?2 and at_ms <= ?3 \
        returning handle";
    let values = vec![
        json!(card.handle),
        json!(card.key),
        json!(card.at_ms),
        json!(json!(signed).to_string()),
    ];
    match outside.sql(keep, values).await?.is_empty() {
        true => Err(taken_by_another()),
        false => Ok(nothing()),
    }
}

fn taken_by_another() -> Refusal {
    Refusal::new(StatusCode::CONFLICT, "somebody else has this handle")
}

fn check(card: &Card, handle: &str, signed: &Signed) -> Result<(), Refusal> {
    let is_letter = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-';
    let is_line =
        |text: &str, most| text.chars().count() <= most && !text.contains(char::is_control);
    let problem = match card {
        it if it.handle != handle || it.key != signed.key => "this is the card of somebody else",
        it if !HANDLE.contains(&it.handle.len()) || !it.handle.chars().all(is_letter) => {
            "a handle has 2 to 30 letters from a to z, digits and -"
        }
        it if !is_key(&it.seal_key) => "`seal_key` is no key",
        it if !is_line(&it.name, 60) || !is_line(&it.about, 200) => {
            "the name or the line about it is too long"
        }
        _ => return Ok(()),
    };
    Err(Refusal::wrong(problem))
}
