//! What a screen reader gets, as an outline for whoever makes an app. It has no place on the screen, and `>`
//! before what the keyboard is on.

use std::collections::HashMap;
use std::fmt::Write;

use accesskit::{Node, NodeId, Role, Toggled};

use super::{ROOT, Told};

/// More letters of one text are cut.
const MOST_LETTERS: usize = 200;

pub fn spoken(told: &Told) -> String {
    let nodes: HashMap<NodeId, &Node> = told.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let mut out = String::new();
    add(ROOT, 0, &nodes, told.focus, &mut out);
    out
}

fn add(id: NodeId, depth: usize, nodes: &HashMap<NodeId, &Node>, focus: NodeId, out: &mut String) {
    let Some(node) = nodes.get(&id) else { return };
    let mark = if id == focus { "> " } else { "" };
    let _ = write!(out, "{:indent$}{mark}{:?}", "", node.role(), indent = depth * 2);
    let is_run = |id: &NodeId| nodes.get(id).is_some_and(|node| node.role() == Role::TextRun);
    let runs = node.children().iter().filter(|id| is_run(id));
    let letters: String = runs.filter_map(|id| nodes.get(id)?.value()).collect();
    let number = node.numeric_value().map(|number| number.to_string());
    let value = node.value().map(String::from).or(number);
    let value = value.or_else(|| node.children().iter().any(is_run).then_some(letters));
    for words in [node.label().map(String::from), value].into_iter().flatten() {
        let start: String = words.chars().take(MOST_LETTERS).collect();
        let _ = write!(out, " {start:?}");
    }
    let states = [
        (node.toggled() == Some(Toggled::True), "on"),
        (node.is_selected() == Some(true), "selected"),
        (node.is_expanded() == Some(true), "open"),
        (node.is_disabled(), "disabled"),
        (node.is_read_only(), "can't be changed"),
    ];
    let mut more: Vec<String> =
        states.into_iter().filter(|(is, _)| *is).map(|(_, words)| words.into()).collect();
    if let (Some(at), Some(count)) = (node.position_in_set(), node.size_of_set()) {
        more.push(format!("{} of {count}", at + 1));
    }
    more.extend(node.placeholder().map(|words| format!("hint {words:?}")));
    more.extend(node.description().map(|words| format!("{words:?}")));
    if !more.is_empty() {
        let _ = write!(out, " ({})", more.join(", "));
    }
    out.push('\n');
    for child in node.children().iter().filter(|id| !is_run(id)) {
        add(*child, depth + 1, nodes, focus, out);
    }
}
