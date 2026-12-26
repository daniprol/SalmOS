//! The parts of a letter that is a web page. Most of these are tables in tables, made for the eye, so
//! this follows what a person would read, not the tags.

use std::collections::HashSet;

use os_core::mail::LetterPart;

use super::clean;
use super::dom::{Dom, ROOT};
use super::flow::{Block, Flow, Look};
use super::style::{self, Hidden};
use super::{links, plain};

/// Nobody needs to see more answers in answers.
const DEEPEST_QUOTE: usize = 20;

/// What counts for all that is inside of a tag.
#[derive(Debug, Clone, Default)]
pub struct Place {
    pub look: Look,
    /// Too small to read.
    pub tiny: bool,
    keeps_lines: bool,
    /// How many lists are around it.
    lists: usize,
    pub in_item: bool,
    in_heading: bool,
    quotes: usize,
}

pub struct Walk<'a> {
    pub dom: &'a Dom,
    pub hidden: Hidden,
    /// The links that have a text. A picture with the same link says nothing new.
    named: HashSet<String>,
    /// Every picture is read out, because there is nothing else.
    all_pictures: bool,
    pub flow: Flow,
}

/// The parts of a page, with older letters as [`LetterPart::Quote`] where the page marks them.
pub fn parts(dom: &Dom) -> Vec<LetterPart> {
    let has_name = |it: &usize| dom.tag(*it) == Some("a") && !dom.whole_text(*it).trim().is_empty();
    let named =
        dom.all().filter(has_name).filter_map(|it| links::allowed(dom.attribute(it, "href")));
    let (named, flow) = (named.collect(), Flow::after(0));
    let mut walk = Walk { dom, hidden: Hidden::of(dom), named, all_pictures: false, flow };
    walk.inside(ROOT, &Place::default());
    let mut parts = std::mem::replace(&mut walk.flow, Flow::after(0)).finish();
    if parts.is_empty() {
        walk.all_pictures = true;
        walk.inside(ROOT, &Place::default());
        parts = walk.flow.finish();
    }
    parts
}

impl Walk<'_> {
    fn inside(&mut self, node: usize, place: &Place) {
        let dom = self.dom;
        for child in dom.children(node) {
            if let Some(text) = dom.text(*child) {
                self.text(text, place);
            } else if let Some(tag) = dom.tag(*child) {
                self.element(*child, tag, place);
            }
        }
    }

    fn text(&mut self, text: &str, place: &Place) {
        if place.tiny {
            return;
        }
        let text = clean::clean_text(text);
        if !place.keeps_lines {
            return self.flow.text(&text, &place.look);
        }
        for (count, line) in text.split('\n').enumerate() {
            if count > 0 {
                self.flow.line_break();
            }
            self.flow.text(line, &place.look);
        }
    }

    fn element(&mut self, node: usize, tag: &str, around: &Place) {
        let dom = self.dom;
        let style = style::read(dom.attribute(node, "style"));
        let has_hidden = dom.attributes(node).any(|(name, _)| name == "hidden");
        if style.hidden || has_hidden || self.hidden.has(dom, node) || self.flow.is_full() {
            return;
        }
        let mut place = around.clone();
        place.tiny = style.tiny.unwrap_or(place.tiny);
        place.look.strong = style.strong.unwrap_or(place.look.strong);
        place.keeps_lines |= style.keeps_lines;
        match tag {
            "script" | "style" | "head" | "title" | "template" | "iframe" | "object" | "svg"
            | "video" | "audio" | "canvas" | "map" | "select" | "textarea" | "input"
            | "noframes" | "noembed" | "applet" => {}
            "br" => self.flow.line_break(),
            "hr" => self.flow.push(LetterPart::Line),
            "img" => self.picture(node, &place),
            "a" => {
                place.look.link = links::allowed(dom.attribute(node, "href")).or(place.look.link);
                self.around(node, &place, style.is_block);
            }
            "b" | "strong" | "th" if style.strong.is_none() => {
                place.look.strong = !place.in_heading;
                self.inside(node, &place);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.heading(node, &mut place),
            "ul" | "ol" | "menu" | "dir" => self.list(node, tag == "ol", &mut place),
            "li" => self.item(node, "•".into(), &place),
            "pre" => self.pre(node, &mut place),
            "blockquote" if !is_indented(dom.attribute(node, "style")) => self.quote(node, &place),
            "table" => self.table(node, &place),
            "div" if is_older_letter(dom, node) => self.quote(node, &place),
            "p" | "dl" | "td" | "tr" | "center" | "article" | "section" | "header" | "footer"
            | "main" | "aside" | "figure" | "address" | "form" | "fieldset" | "nav"
            | "blockquote" | "details" => {
                let is_line = tag == "p" && is_only_a_line(dom, node, style.has_space);
                if is_line || place.in_item {
                    self.around(node, &place, true);
                } else {
                    self.flow.new_paragraph();
                    self.inside(node, &place);
                    self.flow.new_paragraph();
                }
            }
            "div" | "dt" | "dd" | "figcaption" | "caption" | "summary" | "legend" => {
                if style.has_space == Some(true) && !place.in_item {
                    self.flow.new_paragraph();
                    self.inside(node, &place);
                    self.flow.new_paragraph();
                } else {
                    self.around(node, &place, true);
                }
            }
            _ => self.around(node, &place, style.is_block),
        }
    }

    /// With lines of its own if `is_block`.
    fn around(&mut self, node: usize, place: &Place, is_block: bool) {
        if is_block {
            self.flow.new_line();
        }
        self.inside(node, place);
        if is_block {
            self.flow.new_line();
        }
    }

    /// What a picture says that is a link and has no other text.
    fn picture(&mut self, node: usize, place: &Place) {
        let words = clean::clean_line(self.dom.attribute(node, "alt"));
        let is_small = ["width", "height"].iter().any(|it| {
            let size = self.dom.attribute(node, it).trim_end_matches("px").parse::<u32>();
            size.is_ok_and(|it| it <= 3)
        });
        let is_file = words.rsplit_once('.').is_some_and(|(name, _)| !name.contains(' '));
        let is_new = place.look.link.as_ref().is_some_and(|link| !self.named.contains(link));
        if (is_new || self.all_pictures) && !is_small && !is_file && !words.is_empty() {
            // The size of the letters around it says nothing about a picture.
            self.flow.text(" ", &place.look);
            self.flow.text(&words, &place.look);
            self.flow.text(" ", &place.look);
        }
    }

    fn heading(&mut self, node: usize, place: &mut Place) {
        if place.in_item {
            return self.around(node, place, true);
        }
        (place.in_heading, place.look.strong) = (true, false);
        self.flow.start(Block::Heading);
        self.inside(node, place);
        self.flow.start(Block::Paragraph);
    }

    fn list(&mut self, node: usize, has_numbers: bool, place: &mut Place) {
        self.flow.start(Block::Paragraph);
        let mut number = self.dom.attribute(node, "start").parse::<i32>().unwrap_or(1);
        place.lists += 1;
        for child in self.dom.children(node) {
            match self.dom.tag(*child) {
                Some("li") => {
                    let mark = if has_numbers { format!("{number}.") } else { "•".into() };
                    number = number.saturating_add(1);
                    let style = style::read(self.dom.attribute(*child, "style"));
                    if !style.hidden && !self.hidden.has(self.dom, *child) {
                        self.item(*child, mark, place);
                    }
                }
                Some(tag) => self.element(*child, tag, place),
                None => {}
            }
        }
        // What comes after a list inside of an item belongs to that item, without a mark.
        let depth = place.lists.saturating_sub(2);
        let block = Block::Item { depth, mark: String::new() };
        self.flow.start(if place.in_item { block } else { Block::Paragraph });
    }

    fn item(&mut self, node: usize, mark: String, around: &Place) {
        let mut place = around.clone();
        place.in_item = true;
        self.flow.start(Block::Item { depth: around.lists.saturating_sub(1), mark });
        self.inside(node, &place);
        self.flow.start(Block::Paragraph);
    }

    /// Code, or a letter in plain text that a program put into a page.
    fn pre(&mut self, node: usize, place: &mut Place) {
        let class = self.dom.attribute(node, "class");
        let is_letter = class.contains("moz-") || place.keeps_lines;
        if place.tiny {
        } else if is_letter {
            for part in plain::parts(&self.dom.whole_text(node), plain::Wrap::Fixed) {
                self.flow.push(part);
            }
        } else if let Some(code) = super::flow::code(&self.dom.whole_text(node)) {
            self.flow.push(code);
        }
    }

    fn quote(&mut self, node: usize, around: &Place) {
        if around.quotes >= DEEPEST_QUOTE {
            return self.around(node, around, true);
        }
        let place = Place { quotes: around.quotes + 1, ..Place::default() };
        let parts = self.apart(node, &place);
        if !parts.is_empty() {
            self.flow.push(LetterPart::Quote { parts });
        }
    }

    /// The parts in a node, as if it was a page of its own.
    pub fn apart(&mut self, node: usize, place: &Place) -> Vec<LetterPart> {
        let inner = Flow::after(self.flow.written);
        let outer = std::mem::replace(&mut self.flow, inner);
        self.inside(node, place);
        let inner = std::mem::replace(&mut self.flow, outer);
        self.flow.written = inner.written;
        inner.finish()
    }
}

/// A `blockquote` that somebody made with the button for more space on the left.
fn is_indented(style: &str) -> bool {
    let style: String = style.to_lowercase().split_whitespace().collect();
    style.contains("border:none") && style.contains("margin:00040px")
}

/// Outlook has a paragraph for every line, and says so in the styles of the page.
fn is_only_a_line(dom: &Dom, node: usize, has_space: Option<bool>) -> bool {
    has_space == Some(false)
        || has_space.is_none() && dom.attribute(node, "class").starts_with("Mso")
}

/// Marks of programs around the letter that somebody answers.
fn is_older_letter(dom: &Dom, node: usize) -> bool {
    let marks = ["gmail_quote", "yahoo_quoted", "protonmail_quote", "zmail_extra"];
    dom.attribute(node, "class").split_whitespace().any(|it| marks.contains(&it))
}
