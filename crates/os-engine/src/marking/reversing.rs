//! Finds the one place in the model of an app that made something new, different or gone in its view. Nobody has to know what the
//! model means: each change in it is taken back alone on a second copy of the app, and the view says what that did.

use os_core::{App, AppState, MarkKind};
use serde_json::Value;
use similar::DiffTag;

use super::WindowMark;
use super::things::{Thing, things_in};
use super::windows::times_there;

/// Each one draws the view once.
const MOST_CHANGES: usize = 64;

/// A single change in a model.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelChange {
    /// Another value, with the way to it.
    Set {
        way: Vec<Key>,
        old: Option<Value>,
        new: Option<Value>,
    },
    /// Something came into the list at `way`.
    Added {
        way: Vec<Key>,
        item: Value,
    },
    Removed {
        way: Vec<Key>,
        at: usize,
        item: Value,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Name(String),
    At(usize),
}

/// Gives each mark the change that puts it back, when there is one that changes nothing else that has a mark.
pub fn find_changes(
    marks: &mut [WindowMark],
    app: &mut dyn App,
    (before, after): (&AppState, &AppState),
    things: &[Thing],
) {
    let mut changes = Vec::new();
    add_changes(&before.model, &after.model, &mut Vec::new(), &mut changes);
    if changes.len() > MOST_CHANGES {
        return;
    }
    for change in changes {
        let Some(model) = reversed(&change, &after.model) else { continue };
        if app.restore(&AppState { model, ..after.clone() }).is_err() {
            continue;
        }
        let now = things_in(&app.view());
        if app.crash().is_some() {
            continue;
        }
        let back = |in_its_row: bool| -> Vec<usize> {
            (0..marks.len()).filter(|at| is_back(&marks[*at], things, &now, in_its_row)).collect()
        };
        let mut back = back(false);
        let thing = |at: &usize| &marks[*at].difference.thing;
        // Every row can have a box with the same name. Then the other words of the row say which one it was.
        if back.len() > 1 && back.windows(2).all(|two| thing(&two[0]).is_like(thing(&two[1]))) {
            back.retain(|at| is_back(&marks[*at], things, &now, true));
        }
        if back.windows(2).all(|two| thing(&two[0]) == thing(&two[1])) {
            for at in back {
                marks[at].change.get_or_insert_with(|| change.clone());
            }
        }
    }
}

/// Whether a view has no difference any more there.
fn is_back(mark: &WindowMark, marked: &[Thing], now: &[Thing], in_its_row: bool) -> bool {
    let thing = &mark.difference.thing;
    let is_it = |it: &&Thing| {
        let is_there = !in_its_row || it.around == thing.around;
        it.is_like(thing) && it.is_on == thing.is_on && is_there
    };
    let count = |things: &[Thing]| things.iter().filter(is_it).count();
    match &mark.difference.kind {
        MarkKind::Gone { .. } if mark.difference.part.is_none() => {
            times_there(&mark.difference.kind, now) > mark.left
        }
        MarkKind::Note { .. } => false,
        _ => count(now) < count(marked),
    }
}

fn add_changes(old: &Value, new: &Value, way: &mut Vec<Key>, found: &mut Vec<ModelChange>) {
    if old == new || found.len() > MOST_CHANGES {
        return;
    }
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let names = old.keys().chain(new.keys().filter(|name| !old.contains_key(*name)));
            for name in names {
                way.push(Key::Name(name.clone()));
                match (old.get(name), new.get(name)) {
                    (Some(old), Some(new)) => add_changes(old, new, way, found),
                    (old, new) => found.push(ModelChange::Set {
                        way: way.clone(),
                        old: old.cloned(),
                        new: new.cloned(),
                    }),
                }
                way.pop();
            }
        }
        (Value::Array(old), Value::Array(new)) => add_in_list(old, new, way, found),
        _ => found.push(ModelChange::Set {
            way: way.clone(),
            old: Some(old.clone()),
            new: Some(new.clone()),
        }),
    }
}

fn add_in_list(old: &[Value], new: &[Value], way: &mut Vec<Key>, found: &mut Vec<ModelChange>) {
    let texts = |items: &[Value]| items.iter().map(Value::to_string).collect::<Vec<_>>();
    let ops = similar::capture_diff_slices(similar::Algorithm::Myers, &texts(old), &texts(new));
    for op in ops.iter().filter(|op| op.tag() != DiffTag::Equal) {
        let (was, is) = (op.old_range(), op.new_range());
        if was.len() == is.len() {
            for (from, to) in was.zip(is) {
                way.push(Key::At(to));
                add_changes(&old[from], &new[to], way, found);
                way.pop();
            }
            continue;
        }
        // Which of the new ones was which of the old ones.
        let mut left = was.start;
        for index in is.clone() {
            let twin = (left..was.end).find(|from| is_like(&old[*from], &new[index]));
            let gone = left..twin.unwrap_or(left);
            found.extend(gone.map(|from| ModelChange::Removed {
                way: way.clone(),
                at: index,
                item: old[from].clone(),
            }));
            match twin {
                Some(twin) => {
                    way.push(Key::At(index));
                    add_changes(&old[twin], &new[index], way, found);
                    way.pop();
                    left = twin + 1;
                }
                None => {
                    found.push(ModelChange::Added { way: way.clone(), item: new[index].clone() })
                }
            }
        }
        found.extend(old[left..was.end].iter().enumerate().map(|(more, item)| {
            ModelChange::Removed { way: way.clone(), at: is.end + more, item: item.clone() }
        }));
    }
}

/// Whether two things in a list are the same one, although something in it changed.
fn is_like(old: &Value, new: &Value) -> bool {
    let (same, count) = match (old, new) {
        (Value::Array(old), Value::Array(new)) => {
            (old.iter().zip(new).filter(|(old, new)| old == new).count(), old.len())
        }
        (Value::Object(old), Value::Object(new)) => {
            (old.iter().filter(|(name, value)| new.get(*name) == Some(value)).count(), old.len())
        }
        _ => return false,
    };
    same > 0 && same * 2 >= count
}

/// The model without one change. `None` when somebody changed the same place again.
pub fn reversed(change: &ModelChange, model: &Value) -> Option<Value> {
    let mut model = model.clone();
    match change {
        ModelChange::Set { way, old, new } => {
            let (last, before) = way.split_last()?;
            let around = at(&mut model, before)?;
            match (around, last) {
                (Value::Object(fields), Key::Name(name)) => {
                    if fields.get(name) != new.as_ref() {
                        return None;
                    }
                    match old {
                        Some(old) => fields.insert(name.clone(), old.clone()),
                        None => fields.remove(name),
                    };
                }
                (Value::Array(items), Key::At(at)) => {
                    let item = items.get_mut(*at).filter(|item| Some(&**item) == new.as_ref())?;
                    *item = old.clone()?;
                }
                _ => return None,
            }
        }
        ModelChange::Added { way, item } => {
            let items = at(&mut model, way)?.as_array_mut()?;
            // The last of two that are the same is the new one.
            items.remove(items.iter().rposition(|it| it == item)?);
        }
        ModelChange::Removed { way, at: place, item } => {
            let items = at(&mut model, way)?.as_array_mut()?;
            items.insert((*place).min(items.len()), item.clone());
        }
    }
    Some(model)
}

fn at<'m>(model: &'m mut Value, way: &[Key]) -> Option<&'m mut Value> {
    way.iter().try_fold(model, |value, key| match key {
        Key::Name(name) => value.get_mut(name),
        Key::At(at) => value.get_mut(at),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn changes(old: &Value, new: &Value) -> Vec<ModelChange> {
        let mut found = Vec::new();
        add_changes(old, new, &mut Vec::new(), &mut found);
        found
    }

    #[test]
    fn each_change_goes_back_alone_and_later_ones_stay() {
        let old = json!({ "rows": [["a", 1], ["b", 2]], "page": 1 });
        let new = json!({ "rows": [["a", 5], ["b", 2], ["c", 3], ["d", 4]], "page": 1 });
        let changes = changes(&old, &new);
        assert_eq!(changes.len(), 3);
        let later = json!({ "rows": [["a", 5], ["c", 3], ["d", 4], ["e", 9]], "page": 2 });
        let back = |change| reversed(change, &later).map(|it| it["rows"].clone());
        assert_eq!(back(&changes[0]), Some(json!([["a", 1], ["c", 3], ["d", 4], ["e", 9]])));
        assert_eq!(back(&changes[1]), Some(json!([["a", 5], ["d", 4], ["e", 9]])));
        assert_eq!(reversed(&changes[1], &old), None);
    }
}
