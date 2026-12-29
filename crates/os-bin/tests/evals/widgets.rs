//! Finds a widget of an app that nobody has seen before, by the words that a person sees. Every model gives its
//! widgets other ids.

use serde_json::Value;

/// Puts the ids in the place of the words, as in `click {button Add}` or `type {input Amount | Bill} 40`.
/// `desktop` is what the command `json` prints. After ` || ` is what to do when the first is not there.
pub fn with_ids(line: &str, desktop: &Value) -> Result<String, String> {
    if let Some((first, other)) = line.split_once(" || ") {
        return with_ids(first, desktop).or_else(|_| with_ids(other, desktop));
    }
    let Some((before, rest)) = line.split_once('{') else { return Ok(line.into()) };
    let (words, after) = rest.split_once('}').ok_or("a `{` without a `}`")?;
    let (kind, names) = words.split_once(' ').unwrap_or((words, ""));
    let place = find(desktop, kind, names)
        .ok_or_else(|| format!("nothing on the screen is a {kind} with the name {names:?}"))?;
    Ok(format!("{before}{place}{after}"))
}

/// `<window> <widget>`, and for a `choice` also the position of the entry. The first of the names that is
/// there wins, and without names the first widget of this kind. `last choice Food` begins at the end.
fn find(desktop: &Value, kind: &str, names: &str) -> Option<String> {
    if kind == "last" {
        let (kind, names) = names.split_once(' ').unwrap_or((names, ""));
        return best(all(desktop, kind)?.into_iter().rev().collect(), names);
    }
    best(all(desktop, kind)?, names)
}

fn all(desktop: &Value, kind: &str) -> Option<Vec<(Vec<String>, String)>> {
    let mut found = Vec::new();
    // The front window is the last one.
    for window in desktop["windows"].as_array()?.iter().rev() {
        let mut above = String::new();
        collect(window, window["id"].as_str()?, kind, &mut above, &mut found);
    }
    Some(found)
}

fn best(found: Vec<(Vec<String>, String)>, names: &str) -> Option<String> {
    if names.is_empty() {
        return found.into_iter().next().map(|(_, place)| place);
    }
    let names: Vec<String> = names.split(" | ").map(|it| it.trim().to_lowercase()).collect();
    let is_exact = |name: &String| found.iter().find(|(words, _)| words.contains(name));
    let has = |name: &String| {
        found.iter().find(|(words, _)| words.iter().any(|word| word.contains(name.as_str())))
    };
    let found = names.iter().find_map(is_exact).or_else(|| names.iter().find_map(has));
    found.map(|(_, place)| place.clone())
}

/// Every widget of this kind with the words that name it. `above` is the text right before it.
fn collect(
    node: &Value,
    window: &str,
    kind: &str,
    above: &mut String,
    found: &mut Vec<(Vec<String>, String)>,
) {
    let word = |name: &str| node[name].as_str().map(str::to_lowercase);
    let tag = node["type"].as_str().unwrap_or_default();
    let place = || format!("{window} {}", node["id"].as_str().unwrap_or_default());
    let is_input = ["input", "date_input", "select", "slider", "checkbox"].contains(&kind);
    if tag == "text" {
        *above = word("content").unwrap_or_default();
    } else if kind == "choice" {
        let lists = ["options", "items", "labels"].iter().filter_map(|name| node[*name].as_array());
        let word = |entry: &Value| entry.as_str().unwrap_or_default().to_lowercase();
        let entries: Vec<_> = lists.flatten().map(word).collect();
        for (index, entry) in entries.iter().enumerate().filter(|_| node["id"].is_string()) {
            // `Travel of All` is in the list that begins with "All", when there are two with "Travel".
            let words = vec![entry.clone(), format!("{entry} of {}", entries[0])];
            found.push((words, format!("{} {index}", place())));
        }
    } else if tag == kind && node["disabled"] != true {
        let mut words: Vec<_> =
            ["label", "tip", "placeholder", "id", "path"].into_iter().filter_map(word).collect();
        if is_input {
            words.push(std::mem::take(above));
        }
        found.push((words, place()));
    }
    for part in ["children", "left", "right"] {
        match &node[part] {
            Value::Array(nodes) => {
                nodes.iter().for_each(|it| collect(it, window, kind, above, found));
            }
            Value::Null => {}
            node => collect(node, window, kind, above, found),
        }
    }
}

#[test]
fn a_widget_is_found_by_what_a_person_reads() {
    let desktop = serde_json::json!({ "windows": [{ "type": "window", "id": "tip", "children": [
        { "type": "text", "content": "Bill" }, { "type": "input", "id": "a" },
        { "type": "input", "id": "b", "placeholder": "People" },
        { "type": "row", "children": [{ "type": "button", "id": "go", "label": "Work it out" }] },
        { "type": "radio", "id": "rate", "options": ["5 %", "10 %"] },
    ]}]});
    let line = |text: &str| with_ids(text, &desktop);
    assert_eq!(line("type {input Amount | Bill} 40").unwrap(), "type tip a 40");
    assert_eq!(line("type {input people} 4").unwrap(), "type tip b 4");
    assert_eq!(line("click {button}").unwrap(), "click tip go");
    assert_eq!(line("pick {choice 10}").unwrap(), "pick tip rate 1");
    assert_eq!(line("pick {last choice %}").unwrap(), "pick tip rate 1");
    assert_eq!(line("pick {choice 10 % of 5}").unwrap(), "pick tip rate 1");
    assert_eq!(line("toggle {checkbox} || click {button Work}").unwrap(), "click tip go");
    assert!(line("pick {choice 10 % of all}").is_err() && line("click {button Save}").is_err());
}
