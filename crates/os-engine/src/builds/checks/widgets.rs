//! What a person can do with a view.

use os_core::{Date, Interaction, UiNode};
use serde_json::{Map, Value, json};

/// What is typed into every input.
const TYPED: &str = "text";
/// How many entries of a menu, or of other choices, are tried.
const MAX_CHOICES: usize = 8;
/// Where the line of a `SplitPane` is moved.
const MOVED: f64 = 0.4;
/// The day that is chosen where nothing says which one can be.
const SOME_DAY: Date = Date::of(2027, 3, 1);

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
            Interaction::Close(index) => format!("Closing tab {} of `{id}`", index + 1),
            Interaction::Point { index, series } => {
                format!("Clicking on point {} of series {} in `{id}`", index + 1, series + 1)
            }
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
        UiNode::DateInput { value, min, max, .. } => {
            let day = day_for(value, [min.as_deref(), max.as_deref()]);
            vec![Interaction::Type(day.to_string()), Interaction::Type(String::new())]
        }
        // Only where the app listens.
        UiNode::SplitPane { id, .. } if !id.is_empty() => vec![Interaction::Slide(MOVED)],
        UiNode::Chart { id, values, series, .. } if !id.is_empty() => {
            let has_numbers =
                !values.is_empty() || series.first().is_some_and(|it| !it.values.is_empty());
            let first = Interaction::Point { index: 0, series: 0 };
            has_numbers.then_some(first).into_iter().collect()
        }
        UiNode::Tabs { labels, closable: true, .. } if !labels.is_empty() => {
            let choose = (0..labels.len().min(MAX_CHOICES)).map(Interaction::Pick);
            choose.chain([Interaction::Close(labels.len() - 1)]).collect()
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

/// Another day than the one in the field, if the field takes one.
fn day_for(value: &str, [min, max]: [Option<&str>; 2]) -> Date {
    let (first, last) = (min.and_then(Date::read), max.and_then(Date::read));
    let now = Date::read(value);
    let next = now.map(|now| now.plus_days(1)).or(first).or(last).unwrap_or(SOME_DAY);
    let next = last.map_or(next, |last| next.min(last));
    first.map_or(next, |first| next.max(first))
}

/// Fails for a day that nobody can choose in this field.
fn check_day(id: &str, value: Option<&Value>, ends: [&Option<String>; 2]) -> Result<(), String> {
    let day = value.and_then(Value::as_str).unwrap_or_default();
    if day.is_empty() {
        return Ok(());
    }
    let Some(date) = Date::read(day) else {
        return Err(format!("`{id}` needs a day such as {{ value = \"2027-03-01\" }}"));
    };
    let [first, last] = ends.map(|end| end.as_deref().and_then(Date::read));
    if first.is_some_and(|first| date < first) || last.is_some_and(|last| date > last) {
        return Err(format!("nobody can choose {day} in `{id}`, because of its `min` and `max`"));
    }
    Ok(())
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
        UiNode::DateInput { value, min, max, .. } => {
            or_else("value", json!(value));
            return check_day(id, payload.get("value"), [min, max]);
        }
        UiNode::SplitPane { .. } => {
            or_else("value", json!(MOVED));
            return Ok(());
        }
        UiNode::Chart { values, series, .. } => {
            or_else("series", json!(0));
            let wanted = payload.get("series").and_then(Value::as_u64).unwrap_or_default();
            let row = usize::try_from(wanted).ok().and_then(|wanted| series.get(wanted));
            row.map_or(values.len(), |row| row.values.len())
        }
        UiNode::Tabs { labels, closable, .. } if payload.contains_key("close") => {
            let at = payload.get("close").and_then(Value::as_u64);
            let is_there = at.is_some_and(|at| at < labels.len() as u64);
            let problem = || format!("`{id}` has no such tab with a cross");
            return if is_there && *closable { Ok(()) } else { Err(problem()) };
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

/// A widget and all that are in it, from the top to the bottom.
pub fn nodes(view: &UiNode) -> Vec<&UiNode> {
    let mut found = vec![view];
    for child in view.children() {
        found.extend(nodes(child));
    }
    found
}
