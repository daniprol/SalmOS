//! Reads the accessibility tree from top to bottom, like a screen reader.

use std::collections::HashMap;

use os_core::page::{PageLink, Words};
use os_core::{PagePart, tr};
use serde_json::Value;

use super::layout::Layout;
use super::{Node, clean, short, table};
use crate::browser::visit::is_web;

/// Endless pages end here.
const MAX_PARTS: usize = 3_000;
const MAX_DEPTH: usize = 400;
/// A part has at most so many bytes of text. The next one goes on.
const MAX_PARAGRAPH: usize = 4_000;
const MAX_LABEL: usize = 80;
pub const MAX_LINK: usize = 200;

pub struct Walk<'a> {
    nodes: HashMap<&'a str, &'a Node>,
    pub layout: &'a Layout,
    pub parts: Vec<PagePart>,
    /// What goes to the end of the page.
    pub last_parts: Vec<PagePart>,
    /// The paragraph that is being read.
    words: Vec<Words>,
    /// The bullet or number of a list. It goes before the next text.
    marker: String,
    /// The spaces and lines of this paragraph count.
    is_code: bool,
    pub in_code: bool,
    in_heading: bool,
    depth: usize,
}

pub fn parts(nodes: &[Node], layout: &Layout) -> Vec<PagePart> {
    let mut walk = Walk {
        nodes: nodes.iter().map(|node| (node.node_id.as_str(), node)).collect(),
        layout,
        parts: Vec::new(),
        last_parts: Vec::new(),
        words: Vec::new(),
        marker: String::new(),
        is_code: false,
        in_code: false,
        in_heading: false,
        depth: 0,
    };
    if let Some(root) = nodes.iter().find(|node| node.parent_id.is_none()) {
        walk.children(root);
    }
    walk.end_paragraph();
    walk.parts.append(&mut walk.last_parts);
    walk.parts
}

impl<'a> Walk<'a> {
    pub fn children_of(&self, node: &Node) -> Vec<&'a Node> {
        node.child_ids.iter().filter_map(|id| self.nodes.get(id.as_str()).copied()).collect()
    }

    pub fn children(&mut self, node: &Node) {
        if self.depth == MAX_DEPTH || self.parts.len() >= MAX_PARTS {
            return;
        }
        self.depth += 1;
        for child in self.children_of(node) {
            self.read(child);
        }
        self.depth -= 1;
    }

    fn read(&mut self, node: &'a Node) {
        if node.ignored {
            return self.group(node);
        }
        match node.role() {
            "StaticText" => {
                // Chromium folds the spaces of a text, except where the page wants them all.
                self.is_code |= node.name().contains('\n');
                self.write(node.name());
            }
            "ListMarker" => {
                self.end_paragraph();
                self.marker = clean(node.name());
            }
            "LineBreak" => self.write("\n"),
            "InlineTextBox" => {}
            "link" => self.link(node),
            "image" | "img" if !node.name().trim().is_empty() => {
                self.write(&format!("[{}: {}]", tr("Picture"), short(node.name(), MAX_LABEL)));
            }
            "heading" => {
                self.end_paragraph();
                self.in_heading = true;
                self.children(node);
                self.end_paragraph();
                self.in_heading = false;
            }
            "separator" => self.add(PagePart::Line),
            "navigation" => self.navigation(node),
            "table" | "grid" | "treegrid" => {
                self.end_paragraph();
                table::read(self, node);
                self.end_paragraph();
            }
            "LayoutTableCell" | "cell" | "gridcell" | "columnheader" | "rowheader" => {
                self.children(node);
                self.space();
            }

            "button" | "DisclosureTriangle" | "menuitem" | "tab" => self.button(node),
            "textbox" | "searchbox" | "spinbutton" | "slider" | "Date" | "DateTime"
            | "InputTime" | "ColorWell" => self.field(node),
            "checkbox" | "switch" | "menuitemcheckbox" => {
                let label = self.take_label(node);
                let checked = node.property("checked") == Some(&Value::from("true"));
                self.add(PagePart::Check { node: node.id, label, checked });
            }
            "radio" => self.radio(node),
            "combobox" if node.property("editable").is_some() => self.field(node),
            "combobox" | "listbox" => self.choice(node),

            "progressbar" | "meter" => {
                self.write(&format!("{} {}", node.name(), node.value()));
                self.end_paragraph();
            }
            "Iframe" | "video" | "audio" | "Canvas" | "PluginObject" => {
                self.missing(node, tr("Something that only the picture of the page can show"));
            }
            "code" => {
                let before = std::mem::replace(&mut self.in_code, true);
                self.group(node);
                self.in_code = before;
            }
            _ => self.group(node),
        }
    }

    /// Something that only holds other things. A block starts a new paragraph, and in code a new
    /// line. Anything else is a part of the sentence around it.
    fn group(&mut self, node: &Node) {
        let is_block = self.layout.blocks.contains(&node.id);
        if is_block && !self.in_code {
            self.end_paragraph();
        }
        self.children(node);
        if is_block && !self.in_code {
            self.end_paragraph();
        } else if is_block && self.words.last().is_some_and(|last| !last.text.ends_with('\n')) {
            self.is_code = true;
            self.write("\n");
        }
    }

    // Text

    pub fn write(&mut self, text: &str) {
        let text = clean(text);
        if self.words.is_empty() && text.trim().is_empty() {
            return;
        }
        self.write_marker();
        match self.words.last_mut() {
            Some(last) if last.link.is_none() => last.text.push_str(&text),
            _ => self.words.push(Words { text, link: None }),
        }
        if self.words.iter().map(|it| it.text.len()).sum::<usize>() > MAX_PARAGRAPH {
            self.end_paragraph();
        }
    }

    fn write_marker(&mut self) {
        let text = std::mem::take(&mut self.marker);
        if !text.is_empty() {
            self.words.push(Words { text, link: None });
        }
    }

    /// Keeps two things apart that have nothing between them on the page but a gap.
    pub fn space(&mut self) {
        if self.words.last().is_some_and(|last| !last.text.ends_with([' ', '\n'])) {
            self.write(" ");
        }
    }

    fn link(&mut self, node: &Node) {
        let text = short(node.name(), MAX_LINK);
        let url = node.property("url").and_then(Value::as_str).unwrap_or_default();
        let is_script = url.is_empty() || url.starts_with("javascript:") || url.ends_with('#');
        // Links of a heading to itself, and links that jump over the menu.
        let is_help = url.contains('#') && (self.in_heading || text.starts_with("Skip to "));
        if text.is_empty() || is_help {
            return;
        }
        if !is_web(url) && !is_script {
            return self.write(&text);
        }
        // On the page they look like two things, because of a frame or a gap.
        if self.words.last().is_some_and(|last| last.link.is_some()) {
            self.write(" · ");
        }
        self.write_marker();
        let url = if is_script { String::new() } else { clean(url) };
        self.words.push(Words { text, link: Some(PageLink { node: node.id, url }) });
    }

    /// What was written so far becomes a part. Code has no links, so it is a paragraph when it has
    /// some and no indented lines.
    pub fn end_paragraph(&mut self) {
        let mut words = std::mem::take(&mut self.words);
        let is_code = std::mem::take(&mut self.is_code);
        if let Some(first) = words.first_mut() {
            let blank: &[char] = if is_code { &['\n'] } else { &[' ', '\n'] };
            first.text = first.text.trim_start_matches(blank).into();
        }
        if let Some(last) = words.last_mut() {
            last.text.truncate(last.text.trim_end().len());
        }
        words.retain(|it| !it.text.is_empty());
        if words.is_empty() || self.parts.len() >= MAX_PARTS {
            return;
        }
        let text: String = words.iter().map(|it| it.text.as_str()).collect();
        let has_links = words.iter().any(|it| it.link.is_some());
        let is_code = is_code && (!has_links || text.lines().any(|line| line.starts_with("  ")));
        self.parts.push(if self.in_heading {
            PagePart::Heading { words }
        } else if is_code {
            PagePart::Code { text }
        } else {
            PagePart::Paragraph { words }
        });
    }

    pub fn add(&mut self, part: PagePart) {
        self.end_paragraph();
        self.marker.clear();
        if self.parts.len() < MAX_PARTS {
            self.parts.push(part);
        }
    }

    pub fn missing(&mut self, node: &Node, what: &str) {
        let name = short(node.name(), MAX_LABEL);
        if !name.is_empty() {
            self.add(PagePart::Missing { text: format!("{what}: {name}") });
        }
    }

    /// All nodes below `node` that match, in the order of the page. It does not look inside them.
    pub fn find(&self, node: &Node, wanted: impl Fn(&Node) -> bool) -> Vec<&'a Node> {
        let mut found = Vec::new();
        let mut to_do = self.children_of(node);
        to_do.reverse();
        while let Some(next) = to_do.pop() {
            if wanted(next) {
                found.push(next);
            } else {
                to_do.extend(self.children_of(next).into_iter().rev());
            }
        }
        found
    }
}

impl Node {
    pub fn role(&self) -> &str {
        self.role.value.as_str().unwrap_or_default()
    }

    pub fn name(&self) -> &str {
        self.name.value.as_str().unwrap_or_default()
    }

    /// Sliders have a number.
    pub fn value(&self) -> String {
        match &self.value.value {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => format!("{}", (other.as_f64().unwrap_or(0.0) * 100.0).round() / 100.0),
        }
    }

    pub fn property(&self, name: &str) -> Option<&Value> {
        self.properties.iter().find(|property| property.name == name).map(|it| &it.value.value)
    }

    pub fn is(&self, name: &str) -> bool {
        self.property(name) == Some(&Value::Bool(true))
    }
}
