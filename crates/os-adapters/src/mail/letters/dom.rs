//! HTML as a tree, read like a web browser reads it. The nodes are in one list and know each other by
//! their number, so that a tree of any depth can be built and dropped.

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::TreeBuilderOpts;
use html5ever::{Attribute, ParseOpts, QualName, ns, parse_document};

use super::dom_builder::Builder;

/// Limits against letters that want to keep the computer busy. The time for a page grows with its depth
/// and with the attributes of a tag, so the page ends where one of them is reached.
const MOST_BYTES: usize = 8 << 20;
const MOST_NODES: usize = 200_000;
/// Chromium stops at 512 too.
const DEEPEST: usize = 500;
/// Between two tags, and so also in one.
const MOST_SPACES: usize = 20_000;
/// More than the others, because pictures inside of a page have them.
const MOST_SLASHES: usize = 100_000;
const AT_ONCE: usize = 8 << 10;

#[derive(Debug, Default)]
pub struct Dom {
    pub nodes: Vec<Node>,
}

#[derive(Debug)]
pub struct Node {
    pub parent: Option<usize>,
    pub depth: usize,
    pub children: Vec<usize>,
    pub what: What,
}

#[derive(Debug)]
pub enum What {
    /// The document, a comment, or something else that nobody shows.
    Nothing,
    Text(String),
    Element {
        name: QualName,
        attributes: Vec<Attribute>,
    },
}

/// The node of the document itself.
pub const ROOT: usize = 0;

impl Dom {
    pub fn read(html: &str) -> Dom {
        let html = &html[..harmless(html)];
        let options = ParseOpts {
            tree_builder: TreeBuilderOpts {
                scripting_enabled: false,
                drop_doctype: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut parser = parse_document(Builder::default(), options);
        let mut rest = html;
        while !rest.is_empty() {
            let (piece, after) = rest.split_at(rest.floor_char_boundary(AT_ONCE.min(rest.len())));
            parser.process(StrTendril::from_slice(piece));
            rest = after;
            let builder = &parser.tokenizer.sink.sink;
            if builder.nodes.borrow().len() > MOST_NODES || builder.deepest.get() > DEEPEST {
                break;
            }
        }
        parser.finish()
    }

    pub fn children(&self, node: usize) -> &[usize] {
        self.nodes.get(node).map_or(&[], |it| &it.children)
    }

    pub fn text(&self, node: usize) -> Option<&str> {
        match &self.nodes.get(node)?.what {
            What::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The name of a tag of HTML, in small letters.
    pub fn tag(&self, node: usize) -> Option<&str> {
        match &self.nodes.get(node)?.what {
            What::Element { name, .. } if name.ns == ns!(html) => Some(&name.local),
            // A picture in SVG or a formula. Its text is no text of the letter.
            What::Element { .. } => Some("svg"),
            _ => None,
        }
    }

    pub fn attributes(&self, node: usize) -> impl Iterator<Item = (&str, &str)> {
        let attributes = match self.nodes.get(node).map(|it| &it.what) {
            Some(What::Element { attributes, .. }) => &attributes[..],
            _ => &[],
        };
        attributes.iter().map(|it| (&*it.name.local, &*it.value))
    }

    /// Empty when the tag has no such attribute.
    pub fn attribute(&self, node: usize, name: &str) -> &str {
        self.attributes(node).find(|(it, _)| *it == name).map_or("", |(_, value)| value)
    }

    /// All nodes in the order of the page.
    pub fn all(&self) -> impl Iterator<Item = usize> {
        let mut waiting = vec![ROOT];
        std::iter::from_fn(move || {
            let node = waiting.pop()?;
            waiting.extend(self.children(node).iter().rev());
            Some(node)
        })
    }

    /// All the text in a node.
    pub fn whole_text(&self, node: usize) -> String {
        let mut text = String::new();
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            text += self.text(node).unwrap_or_default();
            waiting.extend(self.children(node).iter().rev());
        }
        text
    }
}

/// How much of a page can be read without a trick that takes minutes.
fn harmless(html: &str) -> usize {
    let mut end = html.floor_char_boundary(MOST_BYTES.min(html.len()));
    let (mut spaces, mut slashes) = (0, 0);
    for (place, byte) in html.as_bytes()[..end].iter().enumerate() {
        match byte {
            b'<' | b'>' => (spaces, slashes) = (0, 0),
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' => spaces += 1,
            b'/' => slashes += 1,
            _ => {}
        }
        if spaces > MOST_SPACES || slashes > MOST_SLASHES {
            end = place;
            break;
        }
    }
    end
}
