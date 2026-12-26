//! The things on a page that a person can press, fill in or choose from.

use os_core::page::{PageOption, Words};
use os_core::{PagePart, tr, tr_with};
use serde_json::Value;

use super::walk::Walk;
use super::{Node, clean, short};

pub const MAX_LABEL: usize = 80;
/// A menu with more items would not fit on the screen.
const MAX_MENU: usize = 20;
const MAX_OPTIONS: usize = 200;

impl<'a> Walk<'a> {
    /// The name of a field. When the page has it as a text just before the field, that text goes,
    /// because the name is shown again with the field.
    pub fn take_label(&mut self, node: &Node) -> String {
        let label = short(node.name(), MAX_LABEL);
        self.end_paragraph();
        let plain = |text: &str| text.trim_end_matches([' ', ':', '*']).to_lowercase();
        if let Some(PagePart::Paragraph { words }) = self.parts.last()
            && let [Words { text, link: None }] = &words[..]
            && plain(text) == plain(&label)
        {
            self.parts.pop();
        }
        label
    }

    pub fn button(&mut self, node: &Node) {
        let label = short(node.name(), MAX_LABEL);
        if self.in_code {
            return self.write(&label);
        }
        // The button of a field for files has a value: the name of the file.
        if !node.value().is_empty() {
            return self.missing(node, tr("SalmOS can't send files yet"));
        }
        if !label.is_empty() {
            let disabled = node.is("disabled");
            self.add(PagePart::Button { node: node.id, label, disabled });
        }
    }

    pub fn field(&mut self, node: &Node) {
        let label = self.take_label(node);
        let value = clean(&node.value());
        if self.layout.secrets.contains(&node.id) {
            let text = tr_with(
                "SalmOS remembers what you type, so it has no field for: {label}",
                &[("label", &label)],
            );
            return self.add(PagePart::Missing { text });
        }
        if node.is("disabled") || node.is("readonly") {
            self.write(&format!("{label}: {value}"));
            return self.end_paragraph();
        }
        let long = node.is("multiline");
        self.add(PagePart::Field { node: node.id, label, value, long });
    }

    /// Radio buttons that follow each other are one question.
    pub fn radio(&mut self, node: &Node) {
        self.end_paragraph();
        let option = PageOption { node: node.id, label: short(node.name(), MAX_LABEL) };
        let checked = node.property("checked") == Some(&Value::from("true"));
        if let Some(PagePart::Choice { options, selected, open: true, .. }) = self.parts.last_mut()
            && !(checked && selected.is_some())
        {
            if checked {
                *selected = Some(options.len());
            }
            options.push(option);
            return;
        }
        let (label, selected) = (String::new(), checked.then_some(0));
        self.add(PagePart::Choice { label, options: vec![option], selected, open: true });
    }

    pub fn choice(&mut self, node: &'a Node) {
        let mut options = self.find(node, |it| matches!(it.role(), "option" | "menuitem"));
        if options.is_empty() {
            return self.button(node);
        }
        options.truncate(MAX_OPTIONS);
        let selected = options.iter().position(|option| option.is("selected"));
        let options = options.into_iter();
        let options = options
            .map(|it| PageOption { node: it.id, label: short(it.name(), MAX_LABEL) })
            .collect();
        let label = self.take_label(node);
        self.add(PagePart::Choice { label, options, selected, open: false });
    }

    /// The links to the other pages of a site become a menu. Its fields and buttons come after it.
    /// With too many links for a menu, all of it goes to the end, so that the page itself comes
    /// first.
    pub fn navigation(&mut self, node: &Node) {
        self.end_paragraph();
        let before = std::mem::take(&mut self.parts);
        self.children(node);
        self.end_paragraph();
        let inside = std::mem::replace(&mut self.parts, before);
        let texts = inside.iter().filter_map(|part| match part {
            PagePart::Paragraph { words } | PagePart::Heading { words } => Some(words),
            _ => None,
        });
        let links: Vec<Words> = texts.flatten().filter(|it| it.link.is_some()).cloned().collect();
        if links.len() < 2 {
            return self.parts.extend(inside);
        }
        if links.len() > MAX_MENU {
            return self.last_parts.extend(inside);
        }
        let name = short(node.name(), MAX_LABEL);
        let label = if name.is_empty() { "Menu".into() } else { name };
        self.parts.push(PagePart::Menu { label, links });
        let is_text = |part: &PagePart| {
            matches!(part, PagePart::Paragraph { .. } | PagePart::Heading { .. } | PagePart::Line)
        };
        self.parts.extend(inside.into_iter().filter(|part| !is_text(part)));
    }
}
