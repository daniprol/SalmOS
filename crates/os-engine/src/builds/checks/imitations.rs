//! Finds what works, but is not what it looks like: buttons that stand for tabs, dates that are typed
//! by hand, and numbers that nobody can read. There is a widget or a format for each of them.

use os_core::{ButtonKind, UiNode};

use super::shown::texts;
use super::widgets::nodes;

/// So many digits after the point come from a calculation, and not from a person.
const MOST_DECIMALS: usize = 8;
/// Longer texts only have a date in them, such as an example for a whole sentence.
const MOST_DATE_CHARS: usize = 20;

/// What is wrong in one view.
pub fn imitations(view: &UiNode) -> Vec<String> {
    nodes(view).into_iter().filter_map(imitation).collect()
}

fn imitation(node: &UiNode) -> Option<String> {
    agents_button(node).or_else(|| typed_date(node)).or_else(|| odd_text(node))
}

/// Buttons that look as if the agent of the desktop suggested something. Models like the name `ghost`
/// for a button without a frame.
fn agents_button(node: &UiNode) -> Option<String> {
    let UiNode::Button { id, kind: ButtonKind::Ghost | ButtonKind::Fix, .. } = node else {
        return None;
    };
    Some(format!(
        "the button `{id}` looks like a suggestion of the agent, because its kind is `ghost` or `fix`. \
         Use `plain` for a button that is less important"
    ))
}

/// A field for a date, which a person has to write in the right order.
fn typed_date(node: &UiNode) -> Option<String> {
    let UiNode::Input { id, value, placeholder, rows: 0..=1, .. } = node else { return None };
    let is_date = |text: &String| text.chars().count() <= MOST_DATE_CHARS && has_date(text);
    (is_date(value) || is_date(placeholder)).then(|| {
        format!(
            "the input `{id}` is for a date, and nobody should have to type one. Use DateInput, which \
             opens a calendar"
        )
    })
}

/// Such as `2027-03-01`, `YYYY-MM-DD` or `dd/mm/yyyy`.
fn has_date(text: &str) -> bool {
    let is_part = |part: &str, letter: char, lengths: &[usize]| {
        let of_one_kind = part.chars().all(|it| it.is_ascii_digit())
            || part.chars().all(|it| it.eq_ignore_ascii_case(&letter));
        of_one_kind && lengths.contains(&part.len())
    };
    text.split_whitespace().any(|word| {
        let word = word.trim_matches(|letter: char| !letter.is_alphanumeric());
        let parts: Vec<_> = word.split(['-', '/', '.']).collect();
        let [first, second, third] = parts[..] else { return false };
        let is_day_or_month =
            |part: &str| is_part(part, 'd', &[1, 2]) || is_part(part, 'm', &[1, 2]);
        is_part(first, 'y', &[4]) && is_day_or_month(second) && is_day_or_month(third)
            || is_day_or_month(first) && is_day_or_month(second) && is_part(third, 'y', &[4])
    })
}

fn odd_text(node: &UiNode) -> Option<String> {
    match node {
        // What a person or a program wrote there is not up to the app.
        UiNode::Terminal { .. } | UiNode::ChatLog { .. } | UiNode::Diff { .. } => None,
        // A chart can't show such a number, and says nothing about it.
        UiNode::Input { .. } | UiNode::Chart { .. } => None,
        _ => texts(node).iter().find_map(|text| odd_number(text)),
    }
}

/// A number, or what should have been one, that came right out of a calculation.
fn odd_number(text: &str) -> Option<String> {
    if text.contains("table: 0x") || text.contains("function: 0x") {
        return Some(format!(
            "the text {} shows a Lua table or function instead of its content",
            quoted(text)
        ));
    }
    let word = text.split_whitespace().map(number_in).find(|word| is_odd(word))?;
    let advice = match word {
        "nil" => "Show something else when a value is missing",
        "inf" | "nan" => "It is a division by zero. Show something else when there is nothing yet",
        _ => "Round it with string.format, such as \"%.2f\"",
    };
    Some(format!("the text {} shows `{word}`. {advice}", quoted(text)))
}

/// Without signs around it, such as `(` and `%`.
fn number_in(word: &str) -> &str {
    let word = word.trim_matches(|letter: char| !letter.is_alphanumeric());
    // Windows writes `nan(ind)`.
    word.strip_suffix("(ind").unwrap_or(word)
}

fn is_odd(word: &str) -> bool {
    if matches!(word, "nil" | "inf" | "nan") {
        return true;
    }
    let Some((whole, rest)) = word.split_once('.') else { return false };
    let decimals = rest.bytes().take_while(u8::is_ascii_digit).count();
    let is_number = !whole.is_empty() && whole.bytes().all(|letter| letter.is_ascii_digit());
    is_number && (decimals > MOST_DECIMALS || rest[decimals..].starts_with("e+"))
}

/// One of several buttons is always the chosen one, and pressing `pressed` made it that one. So they
/// are pages or choices, and a person can't see that. `before` and `after` are the views around it.
pub fn faked_choice(before: &UiNode, pressed: &str, after: &UiNode) -> Option<String> {
    let old: Vec<Choice> = nodes(before).into_iter().filter_map(choice).collect();
    let new = nodes(after).into_iter().filter_map(choice).find(|choice| {
        let same = |old: &&Choice| old.ids == choice.ids && old.chosen != choice.chosen;
        choice.chosen == pressed && old.iter().any(|old| same(&old))
    })?;
    let ids: Vec<_> = new.ids.iter().map(|id| format!("`{id}`")).collect();
    let instead = if new.is_column {
        "a List with `selected_index`, at the left of a SplitPane when it leads to pages"
    } else {
        "Tabs for pages, or Radio or Select for a choice"
    };
    Some(format!(
        "one of the buttons {} is always the chosen one, so they are no buttons. Use {instead}",
        ids.join(", ")
    ))
}

/// Buttons beside or below each other, of which exactly one stands out.
struct Choice<'a> {
    ids: Vec<&'a str>,
    chosen: &'a str,
    is_column: bool,
}

fn choice(node: &UiNode) -> Option<Choice<'_>> {
    let (children, is_column) = match node {
        UiNode::Row { children, .. } | UiNode::Flow { children } => (children, false),
        UiNode::Column { children, .. } => (children, true),
        _ => return None,
    };
    let mut ids = Vec::new();
    let mut chosen = Vec::new();
    for child in children {
        let UiNode::Button { id, label, kind, active, .. } = child else { continue };
        // Pictures in a toolbar are switches, and numbers the days of a month.
        if label.is_empty() || label.chars().all(|letter| letter.is_ascii_digit()) {
            continue;
        }
        ids.push(id.as_str());
        if *active || *kind == ButtonKind::Primary {
            chosen.push(id.as_str());
        }
    }
    let [chosen] = chosen[..] else { return None };
    (ids.len() > 1).then_some(Choice { ids, chosen, is_column })
}

fn quoted(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("\"{}\"", super::problems::short(&line, 60))
}

#[cfg(test)]
mod tests {
    use os_core::TextStyle;
    use serde_json::json;

    use super::*;

    fn odd(text: &str) -> Option<String> {
        let node = UiNode::text(text, TextStyle::Normal);
        imitations(&node).pop()
    }

    #[test]
    fn numbers_right_out_of_a_calculation_are_found() {
        for text in ["33.333333333333 %", "Total: 0.30000000000000004", "1.5e+15", "(nan %)"] {
            assert!(odd(text).is_some(), "{text}");
        }
        assert!(odd("-inf €").unwrap().contains("division by zero"));
        assert!(odd("nil nights").unwrap().contains("missing"));
        assert!(odd("table: 0x5581").unwrap().contains("instead of its content"));
        for text in ["33.33 %", "3.14159265", "info", "Nan", "v1.2.3", "10.0.0.1", "a.txt"] {
            assert_eq!(odd(text), None, "{text}");
        }
    }

    #[test]
    fn dates_that_are_typed_are_found() {
        let field = |value: &str, placeholder: &str| {
            let node = json!({ "type": "input", "id": "from", "value": value, "placeholder": placeholder });
            imitations(&serde_json::from_value(node).unwrap()).pop()
        };
        assert!(field("2027-03-01", "").unwrap().contains("Use DateInput"));
        for example in ["YYYY-MM-DD", "e.g. 2027-03-01", "dd/mm/yyyy", "1.3.2027"] {
            assert!(field("", example).is_some(), "{example}");
        }
        for text in ["", "192.168.1.10", "1-2", "A trip that starts on 2027-03-01", "v1.2.3"] {
            assert_eq!(field(text, "Name"), None, "{text}");
        }
    }

    /// Buttons with these labels, and the one with this id stands out.
    fn bar(kind: &str, ids: &[&str], chosen: &str) -> UiNode {
        let button = |id: &&str| {
            let look = if *id == chosen { "primary" } else { "normal" };
            json!({ "type": "button", "id": id, "label": id, "kind": look })
        };
        let children: Vec<_> = ids.iter().map(button).collect();
        serde_json::from_value(json!({ "type": kind, "children": children })).unwrap()
    }

    #[test]
    fn buttons_that_stand_for_tabs_are_found() {
        let pages = ["guests", "costs", "year"];
        let found =
            faked_choice(&bar("row", &pages, "guests"), "costs", &bar("row", &pages, "costs"));
        assert!(found.unwrap().contains("Use Tabs for pages"));
        let menu = |chosen| bar("column", &pages, chosen);
        assert!(faked_choice(&menu("guests"), "year", &menu("year")).unwrap().contains("a List"));
        // Start leads to Stop, so nothing is chosen here.
        let timer = |chosen| bar("row", &["start", "stop"], chosen);
        assert_eq!(faked_choice(&timer("start"), "start", &timer("stop")), None);
        // The days of a month.
        let days = |chosen| bar("row", &["1", "2", "3"], chosen);
        assert_eq!(faked_choice(&days("1"), "2", &days("2")), None);
    }
}
