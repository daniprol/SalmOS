//! Finds the widgets, entries and items of menus that a command names.

use os_core::{Desktop, Interaction, MenuItem, UiNode};
use os_engine::desktop::{BAR_ID, DESKTOP_ID};

pub(super) fn find_widget<'a>(
    desktop: &'a Desktop,
    window_id: &str,
    widget_id: &str,
) -> Result<&'a UiNode, String> {
    let places: Vec<&UiNode> = match window_id {
        DESKTOP_ID => desktop.icons.iter().collect(),
        BAR_ID => desktop.bar.iter().collect(),
        _ => desktop.windows.iter().filter(|window| window.id() == Some(window_id)).collect(),
    };
    if places.is_empty() {
        return Err(format!("no window called `{window_id}` on the screen"));
    }
    let mut links = desktop.signs.get(window_id).into_iter().flat_map(|sign| &sign.links);
    if let Some(link) = links.find(|link| link.id() == Some(widget_id)) {
        return Ok(link);
    }
    // A widget can have the name of its window.
    let widget = places.into_iter().find_map(|place| match place {
        UiNode::Window { .. } => place.children().into_iter().find_map(|part| part.find(widget_id)),
        _ => place.find(widget_id),
    });
    widget.ok_or_else(|| format!("`{window_id}` has no widget `{widget_id}`. `tree` shows them"))
}

/// The number of an entry that exists.
pub(super) fn entry(node: &UiNode, number: &str) -> Result<usize, String> {
    let length = match node {
        UiNode::List { items, .. } | UiNode::Menu { items, .. } => items.len(),
        UiNode::Table { rows, .. } => rows.len(),
        UiNode::Steps { items, .. } => items.len(),
        UiNode::Feed { first, rows, total, .. } => (*total).max(first.saturating_add(rows.len())),
        UiNode::Select { options, .. } | UiNode::Radio { options, .. } => options.len(),
        UiNode::Tabs { labels, .. } => labels.len(),
        _ => return Err("this widget has no entries".into()),
    };
    let index = number.parse().map_err(|_| format!("`{number}` is not the number of an entry"))?;
    if index < length { Ok(index) } else { Err(format!("there are only {length} entries")) }
}

/// `3`, or for a list in which several rows can be selected also `3 5 6` or `none`.
pub(super) fn pick(node: &UiNode, numbers: &str) -> Result<Interaction, String> {
    let several = matches!(
        node,
        UiNode::List { selected: Some(_), .. } | UiNode::Table { selected: Some(_), .. }
    );
    if !several {
        return entry(node, numbers).map(Interaction::Pick);
    }
    if numbers == "none" {
        return Ok(Interaction::Choose { index: None, selected: Vec::new() });
    }
    let numbers = if numbers.is_empty() { vec![""] } else { numbers.split_whitespace().collect() };
    let rows: Result<Vec<usize>, String> =
        numbers.into_iter().map(|number| entry(node, number)).collect();
    let mut selected = rows?;
    let index = selected.last().copied();
    selected.sort_unstable();
    selected.dedup();
    Ok(Interaction::Choose { index, selected })
}

/// An item of a menu that a right click would open. `None` also when a widget has the same id and can
/// be clicked itself.
pub(super) fn menu_item<'a>(
    desktop: &'a Desktop,
    window_id: &str,
    item_id: &str,
) -> Option<&'a MenuItem> {
    if find_widget(desktop, window_id, item_id).is_ok() {
        return None;
    }
    let menus = match window_id {
        DESKTOP_ID => &desktop.menus,
        _ => match desktop.windows.iter().find(|window| window.id() == Some(window_id))? {
            UiNode::Window { menus, .. } => menus,
            _ => return None,
        },
    };
    let items = menus.iter().flat_map(|menu| &menu.items).filter(|item| item.id == item_id);
    // The same action can be in several menus.
    items.min_by_key(|item| item.disabled)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A window with two lists, and menus.
    fn desktop() -> Desktop {
        let window = json!({
            "type": "window", "id": "files", "title": "Files",
            "menus": [
                { "of": "files", "items": [{ "id": "bin", "label": "To the bin", "disabled": true }] },
                { "of": "", "items": [{ "id": "bin", "label": "Bin" }, { "id": "up", "label": "Up" }] }
            ],
            "children": [
                { "type": "list", "id": "files", "items": ["a", "b", "c"], "selected": [] },
                { "type": "list", "id": "places", "items": ["Home"] },
                { "type": "button", "id": "up", "label": "Up" }
            ]
        });
        let menus =
            json!([{ "of": "os.open:a", "items": [{ "id": "os.unpin:a b", "label": "" }] }]);
        Desktop {
            windows: vec![serde_json::from_value(window).unwrap()],
            menus: serde_json::from_value(menus).unwrap(),
            ..Desktop::default()
        }
    }

    #[test]
    fn a_pick_chooses_several_rows_where_a_person_can() {
        let desktop = desktop();
        let pick = |widget: &str, numbers: &str| {
            pick(find_widget(&desktop, "files", widget).unwrap(), numbers)
        };
        let chose = |index, selected: &[usize]| {
            Ok(Interaction::Choose { index, selected: selected.to_vec() })
        };
        assert_eq!(pick("files", "2 0"), chose(Some(0), &[0, 2]));
        assert_eq!(pick("files", "1"), chose(Some(1), &[1]));
        assert_eq!(pick("files", "none"), chose(None, &[]));
        assert!(pick("files", "").is_err() && pick("files", "3").is_err());
        assert_eq!(pick("places", "0"), Ok(Interaction::Pick(0)));
        assert!(pick("places", "none").is_err());
    }

    #[test]
    fn items_of_menus_have_the_ids_of_buttons() {
        let desktop = desktop();
        let item = |window, id| menu_item(&desktop, window, id).map(|item| item.label.as_str());
        // The one that can be chosen wins over a disabled one, and a button over both.
        assert_eq!(item("files", "bin"), Some("Bin"));
        assert_eq!(item("files", "up"), None);
        assert_eq!(item("desktop", "os.unpin:a b"), Some(""));
        assert_eq!(item("nobody", "bin"), None);
    }
}
