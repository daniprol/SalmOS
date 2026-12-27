//! Where new letters go among everything that doesn't show, and what goes away with letters that are gone.

use crate::paragraph::{Item, Role};

/// Where new letters go between two that stay, and whether that is behind the end of a link or something like it.
pub fn place_in(region: &[Item], is_start: bool) -> (usize, bool) {
    let mut open = 0;
    let mut place = None;
    for (at, item) in region.iter().enumerate() {
        match item {
            Item::Open { .. } | Item::Hidden { role: Role::FieldStart, .. } => open += 1,
            Item::Close { .. } | Item::Hidden { role: Role::FieldEnd, .. } if open > 0 => open -= 1,
            Item::Close { .. } | Item::Hidden { role: Role::FieldEnd, .. } => place = Some(at + 1),
            _ => {}
        }
    }
    let opens = |item: &Item| {
        matches!(item, Item::Open { .. } | Item::Hidden { role: Role::FieldStart, .. })
    };
    match place {
        Some(place) => (place, true),
        None if is_start => match region.iter().position(opens) {
            Some(place) => (place, true),
            None => (region.len(), false),
        },
        None => (0, false),
    }
}

/// Takes away what is about nothing any more: a link without letters, a field without a result, a bookmark around
/// nothing. Everything that goes on outside of `items` stays.
pub fn tidy(items: Vec<Item>) -> Vec<Item> {
    let mut stays = vec![true; items.len()];
    for (at, item) in items.iter().enumerate() {
        let end = match item {
            Item::Hidden { role: Role::Forgettable, .. } => Some(at),
            Item::Open { number, .. } => items
                .iter()
                .position(|it| matches!(it, Item::Close { number: end, .. } if end == number)),
            Item::Hidden { role: Role::FieldStart, .. } => {
                end_of_field(&items[at..]).map(|end| at + end)
            }
            Item::Hidden { role: Role::Start(name), .. } => items.iter().rposition(
                |it| matches!(it, Item::Hidden { role: Role::End(end), .. } if end == name),
            ),
            _ => None,
        };
        let Some(end) = end.filter(|end| *end >= at) else { continue };
        if items[at..=end].iter().any(|item| item.letter().is_some()) {
            continue;
        }
        let is_all = matches!(item, Item::Hidden { role: Role::FieldStart, .. });
        for (index, it) in items.iter().enumerate().take(end + 1).skip(at) {
            let is_same = match (item, it) {
                (
                    Item::Hidden { role: Role::Start(name), .. },
                    Item::Hidden { role: Role::End(end), .. },
                ) => name == end,
                _ => index == at || index == end,
            };
            stays[index] &= !(is_all || is_same);
        }
    }
    items.into_iter().zip(stays).filter_map(|(item, stays)| stays.then_some(item)).collect()
}

/// `items` begin with the start of the field, which can have others in it.
fn end_of_field(items: &[Item]) -> Option<usize> {
    let mut open = 0;
    items.iter().position(|item| {
        match item {
            Item::Hidden { role: Role::FieldStart, .. } => open += 1,
            Item::Hidden { role: Role::FieldEnd, .. } => open -= 1,
            _ => return false,
        }
        open == 0
    })
}
