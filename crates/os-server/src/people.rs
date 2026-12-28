//! Who has which handle, and who fits the words of a search. The first key that asks for a handle gets it, and
//! only that key can change its card, or delete it.

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use os_core::Card;
use os_core::online::{Found, Leave, Signed, plain};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::signed::{content, is_key};
use crate::{Answer, Outside, Refusal, column, is_fresh, nothing, read};

const HANDLE: std::ops::RangeInclusive<usize> = 2..=30;

/// With fewer letters, somebody could easily get the list of everybody.
const MIN_LETTERS: usize = 2;

#[derive(Deserialize)]
pub struct Words {
    words: String,
}

/// By the name, the handle or the account on GitHub.
pub async fn find(
    State(outside): State<Outside>,
    words: Result<Query<Words>, QueryRejection>,
) -> Answer<Vec<Found>> {
    let Query(Words { words }) = words.map_err(|error| Refusal::wrong(error.body_text()))?;
    let words = plain(&words);
    let parts: Vec<&str> = words.split_whitespace().collect();
    if parts.iter().map(|it| it.chars().count()).sum::<usize>() < MIN_LETTERS {
        return Err(Refusal::wrong("a search needs at least 2 letters"));
    }
    let values = vec![json!(json!(parts).to_string()), json!(parts.join(" "))];
    let rows = outside.sql(include_str!("find_people.sql"), values).await?;
    let found = |row: &Value| {
        let github = row["login"].as_str().map(String::from);
        Some(Found { card: column(row, "signed")?, github })
    };
    Ok(Json(rows.iter().filter_map(found).collect()))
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
    let keep = "insert into cards (handle, key, at_ms, signed, words) values (?1, ?2, ?3, ?4, ?5) \
        on conflict (handle) do update set at_ms = ?3, signed = ?4, words = ?5 where key = ?2 and at_ms <= ?3 \
        returning handle";
    let values = vec![
        json!(card.handle),
        json!(card.key),
        json!(card.at_ms),
        json!(json!(signed).to_string()),
        json!(plain(&format!("{} {}", card.handle, card.name))),
    ];
    if outside.sql(keep, values).await?.is_empty() {
        Err(taken_by_another())
    } else {
        Ok(nothing())
    }
}

/// Deletes a card and the letters that wait for its owner. The handle is free then. It is no error when the card
/// is gone already, because the first answer could have got lost.
pub async fn leave(
    State(outside): State<Outside>,
    body: Result<Bytes, BytesRejection>,
) -> Answer<Value> {
    let signed: Signed = read(body)?;
    let wish: Leave = content(&signed)?;
    if !is_fresh(wish.at_ms, outside.now()) {
        return Err(Refusal::wrong("the clock of this computer is wrong"));
    }
    let own_card = "delete from cards where handle = ?1 and key = ?2 returning handle";
    let gone = outside.sql(own_card, vec![json!(wish.leaves), json!(signed.key)]).await?;
    if !gone.is_empty() {
        let letters = "delete from letters where receiver = ?1";
        outside.sql(letters, vec![json!(signed.key)]).await?;
    }
    Ok(nothing())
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
