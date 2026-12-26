//! Writes the page of a letter new, with only those tags and attributes that show something. Nothing in
//! it can run, load or send anything.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use os_core::mail::OriginalLink;

use super::clean::{clean_line, cut};
use super::dom::{Dom, ROOT};
use super::escape::{escape, percent_decoded};
use super::page_words::{GONE, KEPT, LOOKS, MORE_LOOKS, SINGLE};
use super::{css, links};

/// The pictures inside of a page may be of these kinds. They have no scripts.
const PICTURES: [&str; 6] = ["png", "jpeg", "jpg", "gif", "webp", "bmp"];
const MOST_LINKS: usize = 1000;
/// For all pictures that come with the letter.
const MOST_PICTURE_BYTES: usize = 40 << 20;

#[derive(Debug, Default)]
pub struct Written {
    /// What is in the body, with the styles.
    pub html: String,
    pub links: Vec<OriginalLink>,
    /// The addresses of the pictures in the network.
    pub outside: HashSet<String>,
    /// The ids of the pictures in the letter that it shows.
    pub shown: HashSet<String>,
}

struct Writer<'a> {
    dom: &'a Dom,
    written: Written,
    /// The pictures of the letter by their id, and those from the network by their address, all as
    /// `data:` addresses.
    pictures: &'a HashMap<String, String>,
    bytes: usize,
}

pub fn write(dom: &Dom, pictures: &HashMap<String, String>) -> Written {
    let mut writer = Writer { dom, written: Written::default(), pictures, bytes: 0 };
    writer.inside(ROOT);
    writer.written
}

impl Writer<'_> {
    fn inside(&mut self, node: usize) {
        let dom = self.dom;
        for child in dom.children(node) {
            if let Some(text) = dom.text(*child) {
                escape(text, &mut self.written.html);
            } else if let Some(tag) = dom.tag(*child) {
                self.element(*child, tag);
            }
        }
    }

    fn element(&mut self, node: usize, tag: &str) {
        let dom = self.dom;
        if GONE.contains(&tag) {
            return;
        }
        if tag == "style" {
            let sheet = self.style(&dom.whole_text(node));
            let _ = write!(self.written.html, "<style>{sheet}</style>");
            return;
        }
        // The body is written once, around everything. Its look goes to a box inside of it.
        let name = if tag == "body" { "div" } else { tag };
        if tag != "body" && !KEPT.contains(&tag) {
            return self.inside(node);
        }
        let mut start = format!("<{name}");
        for (attribute, value) in dom.attributes(node) {
            if let Some(value) = self.attribute(tag, attribute, value) {
                let _ = write!(start, " {attribute}=\"");
                escape(&value, &mut start);
                start.push('"');
            }
        }
        if tag == "a" {
            self.keep_link(node);
        }
        self.written.html += &start;
        self.written.html.push('>');
        if !SINGLE.contains(&tag) {
            self.inside(node);
            let _ = write!(self.written.html, "</{name}>");
        }
    }

    /// The value that an attribute has in the new page, if it stays.
    fn attribute(&mut self, tag: &str, name: &str, value: &str) -> Option<String> {
        match name {
            "style" => Some(self.style(value)),
            "background" => self.picture(value),
            "src" if tag == "img" => self.picture(value),
            "srcset" if tag == "img" => Some(self.source_set(value)).filter(|it| !it.is_empty()),
            // The links are in a list. Here they only have to look like one, and not even their names
            // are looked up in the network.
            "href" if tag == "a" => Some("#".into()),
            name => (LOOKS.contains(&name) || MORE_LOOKS.contains(&name)).then(|| value.into()),
        }
    }

    fn style(&mut self, style: &str) -> String {
        css::clean(style, &mut |address| self.picture(address))
    }

    /// The address that a picture has in the new page. `None` when it must not be loaded.
    fn picture(&mut self, address: &str) -> Option<String> {
        let address = address.trim();
        if links::starts_with(address, "cid:") {
            return self.inner_picture(address[4..].trim());
        }
        if links::starts_with(address, "data:") {
            let kind = address[5..].split([';', ',']).next().unwrap_or_default().to_lowercase();
            let kind = kind.strip_prefix("image/").unwrap_or_default();
            return PICTURES.contains(&kind).then(|| address.into());
        }
        if let Some(known) =
            self.pictures.contains_key(address).then(|| self.inner_picture(address))
        {
            return known;
        }
        let url = links::allowed(address).filter(|it| it.starts_with("http"))?;
        self.written.outside.insert(url.clone());
        self.known_picture(&url)
    }

    fn inner_picture(&mut self, id: &str) -> Option<String> {
        let id = percent_decoded(id);
        self.written.shown.insert(id.clone());
        self.known_picture(&id)
    }

    fn known_picture(&mut self, name: &str) -> Option<String> {
        let data = self.pictures.get(name)?;
        self.bytes += data.len();
        (self.bytes <= MOST_PICTURE_BYTES).then(|| data.clone())
    }

    /// `small.png 1x, large.png 2x`. An address can have commas, but not at its end.
    fn source_set(&mut self, set: &str) -> String {
        let mut kept: Vec<String> = Vec::new();
        let mut rest = set;
        loop {
            rest = rest.trim_start_matches(|it: char| it.is_whitespace() || it == ',');
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let (address, after) = rest.split_at(end);
            if address.is_empty() {
                return kept.join(", ");
            }
            let (address, size, next) = match address.strip_suffix(',') {
                Some(address) => (address, "", after),
                None => {
                    let end = after.find(',').unwrap_or(after.len());
                    (address, after[..end].trim(), &after[end..])
                }
            };
            let is_size = |it: char| it.is_ascii_alphanumeric() || it == '.' || it == ' ';
            if let Some(address) = self.picture(address).filter(|_| size.chars().all(is_size)) {
                kept.push(format!("{address} {size}").trim_end().into());
            }
            rest = next;
        }
    }

    fn keep_link(&mut self, node: usize) {
        if self.written.links.len() >= MOST_LINKS {
            return;
        }
        let Some(url) = links::allowed(self.dom.attribute(node, "href")) else { return };
        let mut text = clean_line(&self.dom.whole_text(node));
        if text.is_empty() {
            let mut inner = self.dom.children(node).iter();
            let picture = inner.find(|it| self.dom.tag(**it) == Some("img"));
            text = picture.map(|it| clean_line(self.dom.attribute(*it, "alt"))).unwrap_or_default();
        }
        let link = OriginalLink { text: cut(&text, 200).into(), url };
        if !self.written.links.contains(&link) {
            self.written.links.push(link);
        }
    }
}
