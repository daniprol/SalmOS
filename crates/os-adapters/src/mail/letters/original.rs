//! A letter as its sender designed it: a web page without anything that could run or tell somebody that it
//! was read, for a browser that draws it.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use base64::prelude::{BASE64_STANDARD, Engine};
use mail_parser::{Message, PartKind};
use os_core::mail::OriginalLink;
use os_core::picture::Picture;
use os_core::{OsError, tr};

use super::body;
use super::dom::Dom;
use super::escape::escape;
use super::page::{Written, write};
use crate::browser;

/// What the browser itself keeps to, in case something gets through.
const RULES: &str = "default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; \
    form-action 'none'; base-uri 'none'; img-src data:";

/// Longer letters end here.
const TALLEST: u32 = 12_000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OriginalPage {
    pub html: String,
    pub links: Vec<OriginalLink>,
}

/// `None` when the letter is only text. `outside` are its pictures from the network, as `data:` addresses
/// by their real ones. The page itself loads nothing.
pub fn original_page(raw: &[u8], outside: HashMap<String, String>) -> Option<OriginalPage> {
    let message = body::parse(raw)?;
    let parts = body::pages(&message)?;
    let mut known = outside;
    known.extend(inner_pictures(&message));
    let mut html = String::from("<!doctype html><html><head><meta charset=\"utf-8\">");
    html += &format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{RULES}\">");
    html += "<meta name=\"referrer\" content=\"no-referrer\">";
    html += "<style>body { margin: 8px; background: #fff; color: #000; overflow-wrap: anywhere }";
    html += " .salmos-text { white-space: pre-wrap }</style></head><body>";
    let mut links = Vec::new();
    for part in parts {
        let text = part.text().unwrap_or_default();
        if matches!(part.kind(), PartKind::Html) {
            let written = write(&Dom::read(&text), &known);
            html += &written.html;
            links.extend(written.links);
        } else {
            html += "<div class=\"salmos-text\">";
            escape(&text, &mut html);
            html += "</div>";
        }
    }
    html += "</body></html>";
    Some(OriginalPage { html, links })
}

/// The addresses of all pictures in the network that a letter can show.
pub fn outside_pictures(raw: &[u8]) -> HashSet<String> {
    let Some(message) = body::parse(raw) else { return HashSet::new() };
    let pages = body::pages(&message).unwrap_or_default();
    let pages = pages.iter().filter(|it| matches!(it.kind(), PartKind::Html));
    let doms: Vec<Dom> = pages.map(|it| Dom::read(&it.text().unwrap_or_default())).collect();
    look_at(&doms).outside
}

/// What the page of a letter needs, without its pictures.
pub fn look_at(parts: &[Dom]) -> Written {
    let mut all = Written::default();
    for dom in parts {
        let written = write(dom, &HashMap::new());
        all.outside.extend(written.outside);
        all.shown.extend(written.shown);
    }
    all
}

/// The pictures that came with the letter, by their id and by the address that they were saved from.
fn inner_pictures(message: &Message) -> HashMap<String, String> {
    let mut pictures = HashMap::new();
    for part in message.root().parts() {
        let names = [part.content_id(), part.content_location()].into_iter().flatten();
        let names: Vec<&str> = names.collect();
        if names.is_empty() || part.is_multipart() || part.is_message() {
            continue;
        }
        if let Some(data) = picture_data(&part.decoded()) {
            pictures.extend(names.iter().map(|it| (it.to_string(), data.clone())));
        }
    }
    pictures
}

/// A picture as a `data:` address. `None` for anything else, whatever the letter or a website says about
/// it. Many of them say nothing.
pub fn picture_data(bytes: &[u8]) -> Option<String> {
    let kind = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'B', b'M', ..] => "image/bmp",
        _ => return None,
    };
    Some(format!("data:{kind};base64,{}", BASE64_STANDARD.encode(bytes)))
}

/// Draws a page, `width` pixels wide, with the browser of this computer, which has no network for that.
pub fn draw(program: Option<&Path>, page: &OriginalPage, width: u32) -> Result<Picture, OsError> {
    let size = (width.clamp(200, 2000), TALLEST);
    let drawn = browser::draw(program, &page.html, size, None)?;
    drawn.ok_or_else(|| OsError::Web(tr("The browser needs Chromium or Chrome").into()))
}
