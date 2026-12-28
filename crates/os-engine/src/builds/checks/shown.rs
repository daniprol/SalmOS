//! What a person can read in a view.

use os_core::UiNode;
use os_core::ui::FeedRow;

use super::widgets::nodes;

/// Whether some text in the view contains this.
pub fn shows(view: &UiNode, text: &str) -> bool {
    nodes(view).into_iter().any(|node| texts(node).iter().any(|shown| shown.contains(text)))
}

/// The view in few words: a line for each widget with its type, its id and its texts.
pub fn outline(view: &UiNode) -> String {
    let mut lines = Vec::new();
    for node in nodes(view) {
        let (id, texts) = (node.id().unwrap_or_default(), texts(node));
        if id.is_empty() && texts.is_empty() {
            continue;
        }
        let json = serde_json::to_value(node).unwrap_or_default();
        let mut line = json["type"].as_str().unwrap_or_default().to_string();
        if !id.is_empty() {
            line += &format!(" `{id}`");
        }
        if !texts.is_empty() {
            line += &format!(" {}", texts.join(" | ").replace('\n', "\\n"));
        }
        for state in ["disabled", "checked", "selected"] {
            if json[state] == true {
                line += &format!(" ({state})");
            }
        }
        if let Some(index) = json["selected_index"].as_u64() {
            line += &format!(" (selected: {})", index + 1);
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// What a person can read in one widget, also when they have to open it, such as a menu.
pub fn texts(node: &UiNode) -> Vec<String> {
    let mut texts: Vec<String> = match node {
        UiNode::Window { title: text, .. }
        | UiNode::Group { label: text, .. }
        | UiNode::Text { content: text, .. }
        | UiNode::Icon { label: text, .. }
        | UiNode::Preview { label: text, .. }
        | UiNode::Link { label: text, .. }
        | UiNode::Checkbox { label: text, .. } => vec![text.clone()],
        UiNode::Button { label, tip, .. } => vec![label.clone(), tip.clone()],
        UiNode::Input { value, placeholder, .. } => {
            vec![if value.is_empty() { placeholder.clone() } else { value.clone() }]
        }
        UiNode::Slider { value, .. } => vec![value.to_string()],
        UiNode::Progress { value, max, .. } => vec![format!("{value} of {max}")],
        UiNode::DateInput { value, placeholder, .. } => {
            vec![if value.is_empty() { placeholder.clone() } else { value.clone() }]
        }
        UiNode::Chart { values, series, labels, .. } => {
            let rows = series.iter().flat_map(|row| {
                std::iter::once(row.label.clone()).chain(row.values.iter().map(f64::to_string))
            });
            values.iter().map(f64::to_string).chain(rows).chain(labels.iter().cloned()).collect()
        }
        UiNode::Tabs { labels: texts, .. }
        | UiNode::Radio { options: texts, .. }
        | UiNode::Select { options: texts, .. } => texts.clone(),
        UiNode::List { items, notes, .. } => [items.as_slice(), notes].concat(),
        UiNode::Menu { label, items, .. } => [std::slice::from_ref(label), items].concat(),
        UiNode::Table { headers, rows, .. } => {
            headers.iter().chain(rows.iter().flatten()).cloned().collect()
        }
        UiNode::Feed { rows, .. } => {
            let words = |row: &FeedRow| {
                [&row.title, &row.line, &row.start, &row.note, &row.hint].map(String::clone)
            };
            rows.iter().flat_map(words).collect()
        }
        UiNode::Diff { lines } => lines.iter().map(|line| line.text.clone()).collect(),
        UiNode::Terminal { lines, prompt, value, .. } => {
            let last = [prompt.clone(), value.clone()];
            lines.iter().map(|line| line.text.clone()).chain(last).collect()
        }
        UiNode::ChatLog { lines, .. } => lines.iter().map(|line| line.text.clone()).collect(),
        _ => Vec::new(),
    };
    texts.retain(|text| !text.is_empty());
    texts
}
