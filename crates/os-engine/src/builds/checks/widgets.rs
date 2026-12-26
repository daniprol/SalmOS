//! What a person can do with a view, and what they can read in it.

use os_core::ui::FeedRow;
use os_core::{Interaction, UiNode};
use serde_json::{Map, Value, json};

/// What is typed into every input.
const TYPED: &str = "text";
/// How many entries of a menu, or of other choices, are tried.
const MAX_CHOICES: usize = 8;

/// One thing that a person can do with one widget.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub id: String,
    pub interaction: Interaction,
}

impl Action {
    pub fn in_words(&self) -> String {
        let id = &self.id;
        match &self.interaction {
            Interaction::Click => format!("Pressing `{id}`"),
            Interaction::Type(text) => format!("Typing `{text}` in `{id}`"),
            Interaction::Submit(text) => format!("Typing `{text}` and Enter in `{id}`"),
            Interaction::Key(key) => format!("The key {key} in `{id}`"),
            Interaction::Keys(keys) => format!("Pressing {keys} for `{id}`"),
            Interaction::Toggle(_) => format!("Ticking `{id}`"),
            Interaction::Slide(value) => format!("Moving `{id}` to {value}"),
            Interaction::Pick(index) => format!("Choosing item {} of `{id}`", index + 1),
            Interaction::Open(index) => format!("Double-clicking item {} of `{id}`", index + 1),
            Interaction::Choose { index: Some(index), .. } => {
                format!("Choosing item {} of `{id}`", index + 1)
            }
            Interaction::Choose { index: None, .. } => format!("Choosing nothing in `{id}`"),
            Interaction::Drop { index, from } => {
                format!("Dropping what is chosen in `{from}` on item {} of `{id}`", index + 1)
            }
            Interaction::Mark(index) => format!("Marking item {} of `{id}`", index + 1),
            Interaction::Accept(index) => {
                format!("Accepting the hint in item {} of `{id}`", index + 1)
            }
            Interaction::Need(first, _) => format!("Scrolling to item {} of `{id}`", first + 1),
            Interaction::Letter(key) => format!("The key {key} in `{id}`"),
            Interaction::Who(name) => format!("Clicking on {name} in `{id}`"),
            Interaction::Link(address) => format!("Clicking on {address} in `{id}`"),
        }
    }
}

/// Everything that a person can do now, from the top to the bottom.
pub fn actions(view: &UiNode) -> Vec<Action> {
    let mut found = Vec::new();
    for node in nodes(view) {
        let id = node.id().unwrap_or_default();
        let all = interactions(node).into_iter();
        found.extend(all.map(|interaction| Action { id: id.into(), interaction }));
    }
    for item in view.menu_items().filter(|item| !item.disabled && !item.id.is_empty()) {
        if found.iter().all(|action| action.id != item.id) {
            found.push(Action { id: item.id.clone(), interaction: Interaction::Click });
        }
    }
    found
}

fn interactions(node: &UiNode) -> Vec<Interaction> {
    let typed = || TYPED.to_string();
    match node {
        UiNode::Button { disabled: false, .. }
        | UiNode::Link { .. }
        | UiNode::Icon { .. }
        | UiNode::Preview { .. } => vec![Interaction::Click],
        UiNode::Input { rows: 2.., .. } => vec![Interaction::Type(typed())],
        UiNode::Input { .. } | UiNode::Terminal { .. } => {
            vec![Interaction::Type(typed()), Interaction::Submit(typed())]
        }
        UiNode::Checkbox { checked, .. } => vec![Interaction::Toggle(!checked)],
        UiNode::Slider { max, .. } => vec![Interaction::Slide(*max)],
        UiNode::List { items, .. } if !items.is_empty() => {
            vec![Interaction::Pick(0), Interaction::Open(0)]
        }
        UiNode::Table { rows, .. } if !rows.is_empty() => {
            vec![Interaction::Pick(0), Interaction::Open(0)]
        }
        UiNode::Feed { rows, first, .. } if !rows.is_empty() => {
            let hint = rows.iter().position(|row| !row.hint.is_empty());
            let mut all = vec![
                Interaction::Pick(*first),
                Interaction::Open(*first),
                Interaction::Mark(*first),
            ];
            all.extend(hint.map(|at| Interaction::Accept(first.saturating_add(at))));
            all
        }
        UiNode::Menu { items: choices, .. }
        | UiNode::Tabs { labels: choices, .. }
        | UiNode::Radio { options: choices, .. }
        | UiNode::Select { options: choices, .. } => {
            let choices = choices.iter().enumerate().filter(|(_, label)| *label != "-");
            choices.take(MAX_CHOICES).map(|(index, _)| Interaction::Pick(index)).collect()
        }
        _ => Vec::new(),
    }
}

/// Fills in what a test left out, such as the text that is in an input already. Fails when no person
/// could do this with the widget.
pub fn complete(node: &UiNode, payload: &mut Map<String, Value>) -> Result<(), String> {
    let id = node.id().unwrap_or_default();
    let mut or_else = |key: &str, value: Value| {
        payload.entry(key).or_insert(value);
    };
    let count = match node {
        UiNode::Button { disabled: true, .. } => {
            return Err(format!("nobody can press `{id}`, because it is disabled now"));
        }
        UiNode::Input { value, .. } | UiNode::Terminal { value, .. } => {
            or_else("value", json!(value));
            // What a person types is always text.
            if let Some(number) = payload.get("value").filter(|value| value.is_number()) {
                payload.insert("value".into(), json!(number.to_string()));
            }
            return Ok(());
        }
        UiNode::Checkbox { checked, .. } => {
            or_else("checked", json!(!checked));
            return Ok(());
        }
        UiNode::Slider { value, .. } => {
            or_else("value", json!(value));
            return Ok(());
        }
        UiNode::List { items: choices, .. }
        | UiNode::Menu { items: choices, .. }
        | UiNode::Tabs { labels: choices, .. }
        | UiNode::Radio { options: choices, .. }
        | UiNode::Select { options: choices, .. } => choices.len(),
        UiNode::Table { rows, .. } => rows.len(),
        // A letter, or the question for rows.
        UiNode::Feed { .. } if payload.contains_key("key") || payload.contains_key("count") => {
            return Ok(());
        }
        UiNode::Feed { rows, first, total, .. } => {
            let index = payload.get("index").and_then(Value::as_u64).map(|index| index as usize);
            let row = index.and_then(|index| rows.get(index.checked_sub(*first)?));
            let has_hint = row.is_some_and(|row| !row.hint.is_empty());
            if payload.get("accept").is_some_and(|it| it == true) && !has_hint {
                return Err(format!(
                    "nobody can accept a hint in `{id}`, because that row has none"
                ));
            }
            (*total).max(first.saturating_add(rows.len()))
        }
        _ => return Ok(()),
    };
    let index = payload.get("index").and_then(Value::as_u64);
    if index.is_none_or(|index| index >= count as u64) {
        return Err(format!(
            "`{id}` has {count} entries, and needs {{ index = n }} with one of them"
        ));
    }
    Ok(())
}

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

/// A widget and all that are in it, from the top to the bottom.
pub fn nodes(view: &UiNode) -> Vec<&UiNode> {
    let mut found = vec![view];
    for child in view.children() {
        found.extend(nodes(child));
    }
    found
}

/// What a person can read in one widget, also when they have to open it, such as a menu.
fn texts(node: &UiNode) -> Vec<String> {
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
        UiNode::Progress { value, max } => vec![format!("{value} of {max}")],
        UiNode::Chart { values, labels, .. } => {
            values.iter().map(f64::to_string).chain(labels.iter().cloned()).collect()
        }
        UiNode::Tabs { labels: texts, .. }
        | UiNode::Radio { options: texts, .. }
        | UiNode::Select { options: texts, .. }
        | UiNode::List { items: texts, .. } => texts.clone(),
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
