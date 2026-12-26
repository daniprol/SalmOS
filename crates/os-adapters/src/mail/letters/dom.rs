//! HTML as a tree, read like a web browser reads it. The nodes are in one list and know each other by
//! their number, so that a tree of any depth can be built and dropped.

use std::borrow::Cow;
use std::cell::{Cell, Ref, RefCell};

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeBuilderOpts, TreeSink};
use html5ever::{Attribute, ParseOpts, QualName, ns, parse_document};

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
    nodes: Vec<Node>,
}

#[derive(Debug)]
struct Node {
    parent: Option<usize>,
    depth: usize,
    children: Vec<usize>,
    what: What,
}

#[derive(Debug)]
enum What {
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

/// Gets the tree from the parser, node by node.
struct Builder {
    nodes: RefCell<Vec<Node>>,
    deepest: Cell<usize>,
}

impl Default for Builder {
    fn default() -> Self {
        let root = Node { parent: None, depth: 0, children: Vec::new(), what: What::Nothing };
        Builder { nodes: RefCell::new(vec![root]), deepest: Cell::new(0) }
    }
}

impl Builder {
    fn add(&self, what: What) -> usize {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node { parent: None, depth: 0, children: Vec::new(), what });
        nodes.len() - 1
    }

    /// Puts something into `parent`, before the child at `place`.
    fn put(&self, parent: usize, place: usize, child: NodeOrText<usize>) {
        let child = match child {
            NodeOrText::AppendNode(node) => {
                self.remove_from_parent(&node);
                node
            }
            NodeOrText::AppendText(text) => {
                let mut nodes = self.nodes.borrow_mut();
                let before = place.checked_sub(1).and_then(|it| nodes[parent].children.get(it));
                if let Some(before) = before.copied()
                    && let What::Text(known) = &mut nodes[before].what
                {
                    known.push_str(&text);
                    return;
                }
                drop(nodes);
                self.add(What::Text(text.into()))
            }
        };
        let mut nodes = self.nodes.borrow_mut();
        nodes[child].parent = Some(parent);
        let depth = nodes[parent].depth + 1;
        nodes[child].depth = depth;
        self.deepest.set(self.deepest.get().max(depth));
        let place = place.min(nodes[parent].children.len());
        nodes[parent].children.insert(place, child);
    }
}

impl TreeSink for Builder {
    type Handle = usize;
    type Output = Dom;
    type ElemName<'a> = Ref<'a, QualName>;

    fn finish(self) -> Dom {
        Dom { nodes: self.nodes.into_inner() }
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> usize {
        ROOT
    }

    fn elem_name<'a>(&'a self, target: &'a usize) -> Ref<'a, QualName> {
        const NO_NAME: &QualName =
            &QualName { prefix: None, ns: ns!(html), local: html5ever::local_name!("") };
        Ref::map(self.nodes.borrow(), |nodes| match &nodes[*target].what {
            What::Element { name, .. } => name,
            _ => NO_NAME,
        })
    }

    fn create_element(&self, name: QualName, attributes: Vec<Attribute>, _: ElementFlags) -> usize {
        self.add(What::Element { name, attributes })
    }

    fn create_comment(&self, _: StrTendril) -> usize {
        self.add(What::Nothing)
    }

    fn create_pi(&self, _: StrTendril, _: StrTendril) -> usize {
        self.add(What::Nothing)
    }

    fn append(&self, parent: &usize, child: NodeOrText<usize>) {
        let end = self.nodes.borrow()[*parent].children.len();
        self.put(*parent, end, child);
    }

    fn append_based_on_parent_node(
        &self,
        element: &usize,
        before: &usize,
        child: NodeOrText<usize>,
    ) {
        if self.nodes.borrow()[*element].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(before, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    /// What is in a template stays in it, where nobody looks.
    fn get_template_contents(&self, target: &usize) -> usize {
        *target
    }

    fn same_node(&self, x: &usize, y: &usize) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &usize, child: NodeOrText<usize>) {
        if let NodeOrText::AppendNode(node) = &child {
            self.remove_from_parent(node);
        }
        let nodes = self.nodes.borrow();
        let Some(parent) = nodes[*sibling].parent else { return };
        let place = nodes[parent].children.iter().rposition(|it| it == sibling).unwrap_or(0);
        drop(nodes);
        self.put(parent, place, child);
    }

    fn add_attrs_if_missing(&self, target: &usize, more: Vec<Attribute>) {
        if let What::Element { attributes, .. } = &mut self.nodes.borrow_mut()[*target].what {
            for attribute in more {
                if attributes.iter().all(|it| it.name != attribute.name) {
                    attributes.push(attribute);
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &usize) {
        let mut nodes = self.nodes.borrow_mut();
        let Some(parent) = nodes[*target].parent.take() else { return };
        // It is one of the last ones nearly always.
        if let Some(place) = nodes[parent].children.iter().rposition(|it| it == target) {
            nodes[parent].children.remove(place);
        }
    }

    fn reparent_children(&self, node: &usize, new_parent: &usize) {
        let mut nodes = self.nodes.borrow_mut();
        let children = std::mem::take(&mut nodes[*node].children);
        let depth = nodes[*new_parent].depth + 1;
        for child in &children {
            nodes[*child].parent = Some(*new_parent);
            nodes[*child].depth = depth;
        }
        nodes[*new_parent].children.extend(children);
    }
}
