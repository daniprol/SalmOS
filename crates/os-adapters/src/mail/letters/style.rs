//! What the styles of a page say about its text: what is hidden, and what stands alone.

use std::collections::HashMap;

use super::dom::Dom;

/// What the text of a page needs to know of a `style`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    pub hidden: bool,
    /// Too small to read, or not. What is inside can have another size.
    pub tiny: Option<bool>,
    pub strong: Option<bool>,
    pub is_block: bool,
    /// There is space above or below, or there is none. `None` when it says nothing.
    pub has_space: Option<bool>,
    /// Lines and spaces in the text count.
    pub keeps_lines: bool,
}

pub fn read(style: &str) -> Style {
    let mut read = Style::default();
    let mut clips = false;
    let mut is_flat = false;
    for (name, value) in declarations(style) {
        let is_zero = number(&value) == Some(0.0);
        match name.as_str() {
            "display" => (read.hidden, read.is_block) = (value == "none", value == "block"),
            "visibility" => read.hidden |= value == "hidden" || value == "collapse",
            "opacity" => read.hidden |= is_zero,
            "overflow" | "overflow-y" => clips = value.starts_with("hidden"),
            "height" | "max-height" | "width" | "max-width" if is_zero => is_flat = true,
            "font-size" => {
                let is_small = |it| it == 0.0 || it <= 2.0 && !value.ends_with("em");
                read.tiny = number(&value).map(is_small);
            }
            "font-weight" => {
                read.strong = match value.as_str() {
                    "bold" | "bolder" => Some(true),
                    "normal" | "lighter" => Some(false),
                    value => value.parse::<u32>().ok().map(|it| it >= 600),
                }
            }
            "margin" | "margin-top" | "margin-bottom" | "padding" | "padding-top"
            | "padding-bottom" => {
                // The second and the fourth value are for the sides.
                let sides: Vec<_> = value.split_whitespace().collect();
                let space = |it: &&str| number(it) != Some(0.0) && *it != "auto";
                let has_space = match (name.contains('-'), sides.as_slice()) {
                    (false, [top, _, bottom, ..]) => space(top) || space(bottom),
                    (_, sides) => sides.first().is_some_and(space),
                };
                read.has_space = Some(has_space || read.has_space == Some(true));
            }
            "white-space" => read.keeps_lines = value.starts_with("pre") || value == "break-spaces",
            _ => {}
        }
    }
    read.hidden |= is_flat && clips;
    read
}

/// The names and values of a style, in small letters.
fn declarations(style: &str) -> impl Iterator<Item = (String, String)> {
    style.split(';').filter_map(|it| {
        let (name, value) = it.split_once(':')?;
        let value = value.trim().to_lowercase();
        let value = value.trim_end_matches("!important").trim_end().to_string();
        Some((name.trim().to_lowercase(), value))
    })
}

/// The number at the start of a value such as `12.5px`.
fn number(value: &str) -> Option<f32> {
    let end = value.find(|it: char| !it.is_ascii_digit() && it != '.').unwrap_or(value.len());
    value[..end].parse().ok()
}

/// The classes and ids that the page itself hides, such as the text for phones. With their mark, as in
/// `.mobile` or `#phone`.
#[derive(Debug, Default)]
pub struct Hidden(HashMap<String, bool>);

impl Hidden {
    pub fn of(dom: &Dom) -> Hidden {
        let mut hidden = Hidden::default();
        for node in dom.all().filter(|it| dom.tag(*it) == Some("style")) {
            hidden.read_sheet(&dom.whole_text(node));
        }
        hidden
    }

    /// Only the simple rules. Those in `@media` are for other screens.
    fn read_sheet(&mut self, sheet: &str) {
        let mut rest = without_comments(sheet);
        rest = rest.replace("<!--", " ").replace("-->", " ");
        let mut rest = rest.as_str();
        while let Some(open) = rest.find('{') {
            let head = rest[..open].rsplit(';').next().unwrap_or_default().trim();
            let body = &rest[open + 1..];
            let end = end_of_block(body);
            if !head.starts_with('@') {
                self.read_rule(head, &body[..end]);
            }
            rest = body.get(end + 1..).unwrap_or_default();
        }
    }

    fn read_rule(&mut self, head: &str, body: &str) {
        let display = declarations(body).filter(|(name, _)| name == "display").last();
        let Some((_, display)) = display else { return };
        for name in head.split(',') {
            let name = name.trim();
            let Some(start) = name.find(['.', '#']) else { continue };
            let is_name = |it: char| it.is_alphanumeric() || matches!(it, '-' | '_');
            if name[..start].chars().all(is_name) && name[start + 1..].chars().all(is_name) {
                self.0.insert(name[start..].into(), display == "none");
            }
        }
    }

    pub fn has(&self, dom: &Dom, node: usize) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let is_hidden =
            |mark: char, name: &str| self.0.get(&format!("{mark}{name}")) == Some(&true);
        dom.attribute(node, "class").split_whitespace().any(|it| is_hidden('.', it))
            || is_hidden('#', dom.attribute(node, "id"))
    }
}

fn without_comments(sheet: &str) -> String {
    let mut text = String::new();
    let mut rest = sheet;
    while let Some((before, after)) = rest.split_once("/*") {
        text += before;
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    text + rest
}

/// Where the block ends whose first letter this is.
fn end_of_block(body: &str) -> usize {
    let mut depth = 0;
    for (place, letter) in body.char_indices() {
        match letter {
            '{' => depth += 1,
            '}' if depth == 0 => return place,
            '}' => depth -= 1,
            _ => {}
        }
    }
    body.len()
}
