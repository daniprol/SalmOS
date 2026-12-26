//! Who else is looking at a shared desktop, as words in the taskbar. They are only on
//! this screen: everybody sees the others, and agents don't see them.

use os_adapters::net::People;
use os_core::{Desktop, TextStyle, UiNode, tr_with};

/// The taskbar has little room on a small screen.
const MAX_LENGTH: usize = 40;

/// Adds `With Ana (Notes), Bob` to the taskbar. Adds nothing when nobody is here.
pub fn show_people(desktop: &mut Desktop, people: &People) {
    if people.is_empty() {
        return;
    }
    let place = |(name, window_id): (&String, &Option<String>)| match window_id
        .as_deref()
        .and_then(|id| title_of(desktop, id))
    {
        Some(title) => format!("{name} ({title})"),
        None => name.clone(),
    };
    let places: Vec<String> = people.iter().map(place).collect();
    let mut content = tr_with("With {people}", &[("people", &places.join(", "))]);
    if content.chars().count() > MAX_LENGTH {
        content = tr_with("With {count} others", &[("count", &people.len())]);
    }
    if let Some(UiNode::Row { children, .. }) = &mut desktop.bar {
        children.push(UiNode::text(content, TextStyle::Dim));
    }
}

fn title_of<'a>(desktop: &'a Desktop, window_id: &str) -> Option<&'a str> {
    desktop.windows.iter().find_map(|window| match window {
        UiNode::Window { id, title, .. } if id == window_id => Some(title.as_str()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn bar_with(people: &[(&str, Option<&str>)]) -> Vec<String> {
        let window = json!({ "type": "window", "id": "notes", "title": "Notes" });
        let mut desktop = Desktop {
            bar: serde_json::from_value(json!({ "type": "row" })).unwrap(),
            windows: vec![serde_json::from_value(window).unwrap()],
            ..Desktop::default()
        };
        let people = people.iter().map(|(name, id)| (name.to_string(), id.map(String::from)));
        show_people(&mut desktop, &people.collect());
        let bar = desktop.bar.unwrap();
        let text = |node: &UiNode| match node {
            UiNode::Text { content, .. } => content.clone(),
            other => panic!("{other:?}"),
        };
        bar.children().into_iter().map(text).collect()
    }

    #[test]
    fn the_taskbar_says_who_is_here_and_where() {
        assert!(bar_with(&[]).is_empty());
        let two = [("Ana", Some("notes")), ("Bob", None), ("Eve", Some("closed"))];
        assert_eq!(bar_with(&two), ["With Ana (Notes), Bob, Eve"]);
        let long = "a name that is much too long for the taskbar";
        assert_eq!(bar_with(&[(long, None), ("Bob", None)]), ["With 2 others"]);
    }
}
