//! A letter as its sender designed it: a web page without anything that could run or tell somebody that it
//! was read, for a browser that draws it.

use std::collections::HashMap;
use std::path::Path;

use base64::prelude::{BASE64_STANDARD, Engine};
use mail_parser::{Message, MessagePart, PartKind};
use os_core::mail::OriginalLink;
use os_core::picture::Picture;
use os_core::{OsError, tr};

use super::dom::Dom;
use super::escape::escape;
use super::page::{Written, write};
use super::{body, links};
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

/// `None` when the letter is only text. Without `pictures` the page loads nothing from the network.
pub fn original_page(raw: &[u8], pictures: bool) -> Option<OriginalPage> {
    let message = body::parse(raw)?;
    let parts = body::pages(&message)?;
    let known = inner_pictures(&message);
    let mut html = String::from("<!doctype html><html><head><meta charset=\"utf-8\">");
    let outside = if pictures { " https: http:" } else { "" };
    html += &format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{RULES}{outside}\">");
    html += "<meta name=\"referrer\" content=\"no-referrer\">";
    html += "<style>body { margin: 8px; background: #fff; color: #000; overflow-wrap: anywhere }";
    html += " .salmos-text { white-space: pre-wrap }</style></head><body>";
    let mut links = Vec::new();
    for part in parts {
        let text = part.text().unwrap_or_default();
        if matches!(part.kind(), PartKind::Html) {
            let written = write(&Dom::read(&text), &known, pictures);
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

/// What the page of a letter needs, without its pictures.
pub fn look_at(parts: &[Dom]) -> Written {
    let mut all = Written::default();
    for dom in parts {
        let written = write(dom, &HashMap::new(), false);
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
        if let Some(kind) = names.first().and_then(|_| picture_kind(&part)) {
            let data = format!("data:{kind};base64,{}", BASE64_STANDARD.encode(part.decoded()));
            pictures.extend(names.iter().map(|it| (it.to_string(), data.clone())));
        }
    }
    pictures
}

/// What kind of picture it is, whatever the letter says. Many of them say nothing.
fn picture_kind(part: &MessagePart) -> Option<&'static str> {
    if part.is_multipart() || part.is_message() {
        return None;
    }
    Some(match part.decoded().as_ref() {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'B', b'M', ..] => "image/bmp",
        _ => return None,
    })
}

/// Draws a page, `width` pixels wide, with the browser of this computer.
pub fn draw(
    program: Option<&Path>,
    page: &OriginalPage,
    width: u32,
    pictures: bool,
) -> Result<Picture, OsError> {
    let may_load = |url: &str| pictures && is_public(url);
    draw_with(program, page, width, if pictures { Some(&may_load) } else { None })
}

pub(super) fn draw_with(
    program: Option<&Path>,
    page: &OriginalPage,
    width: u32,
    may_load: Option<&dyn Fn(&str) -> bool>,
) -> Result<Picture, OsError> {
    let size = (width.clamp(200, 2000), TALLEST);
    let drawn = browser::draw(program, &page.html, size, may_load)?;
    drawn.ok_or_else(|| OsError::Web(tr("The browser needs Chromium or Chrome").into()))
}

/// A picture in the network of the person's home is a trick to reach the devices there.
fn is_public(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else { return false };
    if links::allowed(url.as_str()).is_none() {
        return false;
    }
    match url.host() {
        Some(url::Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_lowercase();
            name.contains('.')
                && ![".localhost", ".local", ".internal", ".lan", ".home.arpa"]
                    .iter()
                    .any(|it| name.ends_with(it))
        }
        Some(url::Host::Ipv4(it)) => {
            let is_shared = it.octets()[0] == 100 && it.octets()[1] & 0xc0 == 64;
            !(it.is_private() || it.is_loopback() || it.is_link_local() || it.is_unspecified())
                && !(it.is_broadcast() || it.is_multicast() || it.octets()[0] == 0 || is_shared)
        }
        // Nobody has pictures there.
        Some(url::Host::Ipv6(_)) | None => false,
    }
}
