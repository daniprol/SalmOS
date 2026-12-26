//! Turns what Chromium says about a page into plain data.
//!
//! - [`walk`]: from the accessibility tree to headings and paragraphs.
//! - [`controls`]: fields, buttons, choices and menus.
//! - [`table`]: rows and cells.
//! - [`layout`]: what the tree leaves out.

mod controls;
mod layout;
mod table;
#[cfg(test)]
mod tests;
mod walk;

use os_core::PagePart;
use os_core::page::{PageTool, Picture, Words};
use serde::Deserialize;
use serde_json::{Value, json};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;

/// A section ends after so many parts or letters, so that an agent can read all of it at once.
const SECTION_PARTS: usize = 150;
const SECTION_LETTERS: usize = 24_000;
/// What a website says about its tools goes to the agent, so it has to be short.
const MAX_TOOLS: usize = 20;
const MAX_DESCRIPTION: usize = 200;

/// A node of the accessibility tree, as `Accessibility.getFullAXTree` returns it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Node {
    node_id: String,
    parent_id: Option<String>,
    child_ids: Vec<String>,
    /// It says nothing itself, but its children may.
    ignored: bool,
    role: Property,
    name: Property,
    value: Property,
    properties: Vec<NamedProperty>,
    #[serde(rename = "backendDOMNodeId")]
    id: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Property {
    value: Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct NamedProperty {
    name: String,
    value: Property,
}

/// Takes out what the fields of a page contain, and all other text that somebody can write in.
pub fn empty_fields(tree: &mut Value) {
    const NUMBERS: [&str; 4] = ["spinbutton", "Date", "DateTime", "InputTime"];
    for node in tree["nodes"].as_array_mut().into_iter().flatten() {
        let properties = node["properties"].as_array().into_iter().flatten();
        let is_editable = properties.into_iter().any(|it| it["name"] == "editable");
        if is_editable || node["role"]["value"].as_str().is_some_and(|it| NUMBERS.contains(&it)) {
            (node["value"], node["childIds"]) = (json!({}), json!([]));
        }
    }
}

/// The parts of a page, in sections. There is always one, which can be empty. Takes the results of
/// `Accessibility.getFullAXTree` and `DOMSnapshot.captureSnapshot`.
pub fn sections(mut tree: Value, snapshot: Value) -> Vec<Vec<PagePart>> {
    let nodes: Vec<Node> = serde_json::from_value(tree["nodes"].take()).unwrap_or_default();
    let layout = layout::read(snapshot);
    let mut sections = vec![Vec::new()];
    let mut letters = 0;
    for part in walk::parts(&nodes, &layout) {
        letters += letters_in(&part);
        let last = sections.len() - 1;
        let is_full = sections[last].len() >= SECTION_PARTS || letters > SECTION_LETTERS;
        if is_full && !sections[last].is_empty() {
            letters = letters_in(&part);
            sections.push(vec![part]);
        } else {
            sections[last].push(part);
        }
    }
    sections
}

fn letters_in(part: &PagePart) -> usize {
    let in_words = |words: &[Words]| words.iter().map(|it| it.text.len()).sum();
    match part {
        PagePart::Heading { words } | PagePart::Paragraph { words } => in_words(words),
        PagePart::Menu { links, .. } => in_words(links),
        PagePart::Code { text } | PagePart::Missing { text } => text.len(),
        PagePart::Table { rows, .. } => {
            rows.iter().flat_map(|row| &row.cells).map(|cell| cell.len() + 1).sum()
        }
        PagePart::Choice { options, .. } => options.iter().map(|option| option.label.len()).sum(),
        _ => 20,
    }
}

/// A text of the page as a person would see it: without characters that have no shape or change
/// the direction, in which a page could hide words that only an agent reads.
pub fn clean(text: &str) -> String {
    text.chars().filter(|ch| !is_hidden(*ch)).collect()
}

fn is_hidden(ch: char) -> bool {
    (ch.is_control() && ch != '\n' && ch != '\t')
        || matches!(ch,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// The start of a text, without line breaks and double spaces.
fn short(text: &str, max: usize) -> String {
    let line = clean(text).split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// Whether a button or link that is called `label` in the parts of a page has this name now.
pub fn is_name(label: &str, name: &str) -> bool {
    [controls::MAX_LABEL, walk::MAX_LINK].iter().any(|max| short(name, *max) == label)
}

/// A tool of the website, from its `WebMCP.Tool`.
pub fn tool(tool: &Value) -> PageTool {
    let text = |value: &Value| short(value.as_str().unwrap_or_default(), MAX_DESCRIPTION);
    let fields = tool["inputSchema"]["properties"].as_object().into_iter().flatten();
    PageTool {
        // Chromium needs the exact name to find the tool again.
        name: tool["name"].as_str().unwrap_or_default().into(),
        description: text(&tool["description"]),
        fields: fields
            .take(MAX_TOOLS)
            .map(|(name, field)| (name.clone(), text(&field["description"])))
            .collect(),
    }
}

/// How wide the picture in the base64 text of a PNG file is. It says so at the start.
pub fn width(data: &str) -> Option<u32> {
    let start = BASE64_STANDARD.decode(data.get(..32)?).ok()?;
    Some(u32::from_be_bytes(*start[16..].first_chunk()?))
}

/// A picture from the base64 text of a PNG file.
pub fn picture(data: &str) -> Option<Picture> {
    let bytes = BASE64_STANDARD.decode(data).ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let channels = info.color_type.samples();
    let color = |pixel: &[u8]| match *pixel {
        [r, g, b, ..] => u32::from_be_bytes([0, r, g, b]),
        [gray, ..] => u32::from_be_bytes([0, gray, gray, gray]),
        [] => 0,
    };
    let pixels = buffer[..info.buffer_size()].chunks_exact(channels).map(color).collect();
    Some(Picture { w: info.width, h: info.height, pixels })
}
