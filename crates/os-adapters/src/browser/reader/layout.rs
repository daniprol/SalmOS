//! What the accessibility tree leaves out: which elements are blocks, and which fields are for
//! secrets. It comes from `DOMSnapshot.captureSnapshot`.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

/// Two sets of nodes, by the number that Chromium gave them.
#[derive(Debug, Default)]
pub struct Layout {
    /// Elements that start on a new line.
    pub blocks: HashSet<u64>,
    /// Fields for passwords and the like. SalmOS remembers all that is typed, so it offers none.
    pub secrets: HashSet<u64>,
}

/// All texts are positions in `strings`, or -1.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Snapshot {
    documents: Vec<Document>,
    strings: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Document {
    nodes: Nodes,
    layout: Boxes,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Nodes {
    backend_node_id: Vec<u64>,
    /// Names and values in turn.
    attributes: Vec<Vec<i64>>,
}

/// The nodes that take up space, with their `display`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Boxes {
    node_index: Vec<usize>,
    styles: Vec<Vec<i64>>,
}

pub fn read(snapshot: Value) -> Layout {
    let Snapshot { documents, strings } = serde_json::from_value(snapshot).unwrap_or_default();
    let text = |index: &i64| {
        usize::try_from(*index).ok().and_then(|index| strings.get(index)).map_or("", String::as_str)
    };
    let mut layout = Layout::default();
    for Document { nodes, layout: boxes } in documents {
        let ids = &nodes.backend_node_id;
        for (index, style) in boxes.node_index.iter().zip(&boxes.styles) {
            if style.first().is_some_and(|display| is_block(text(display))) {
                layout.blocks.extend(ids.get(*index));
            }
        }
        for (id, attributes) in ids.iter().zip(&nodes.attributes) {
            let mut pairs = attributes.as_chunks().0.iter();
            if pairs.any(|[name, value]| is_secret(text(name), text(value))) {
                layout.secrets.insert(*id);
            }
        }
    }
    layout
}

fn is_block(display: &str) -> bool {
    !(display.starts_with("inline")
        || display.starts_with("ruby")
        || matches!(display, "" | "none" | "contents" | "table-cell"))
}

fn is_secret(name: &str, value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    match name {
        "type" => value == "password",
        "autocomplete" => value.split_whitespace().any(|word| {
            word.starts_with("cc-") || word == "one-time-code" || word.ends_with("-password")
        }),
        _ => false,
    }
}
