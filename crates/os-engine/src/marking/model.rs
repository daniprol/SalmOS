//! What the model of an app says more often or less often than before.

use serde_json::Value;

use super::things::Thing;

/// The words in the model of an app, from before and after.
pub struct Model {
    before: String,
    after: String,
    /// Something came into a list, or went away from one.
    lists_changed: bool,
    /// The app keeps its words to itself, see [`os_core::App::is_private`].
    is_private: bool,
}

impl Model {
    pub fn new(before: &Value, after: &Value) -> Self {
        let words = |value: &Value| {
            let mut words = String::new();
            add_words(value, &mut words);
            words
        };
        Model {
            before: words(before),
            after: words(after),
            lists_changed: lists_in(before) != lists_in(after),
            is_private: false,
        }
    }

    /// Of a private app nobody knows what is in its model. So only what is in its fields counts, such as the text of
    /// a letter: whatever else shows there may have been there before.
    pub fn private() -> Self {
        Model { is_private: true, ..Model::new(&Value::Null, &Value::Null) }
    }

    /// Whether the first says it more often than the second. A text that the app makes, such as a sum, is in neither.
    fn has_more(&self, (more, less): (&str, &str), thing: &Thing) -> bool {
        if self.is_private {
            return thing.is_field || thing.widget.starts_with("input:");
        }
        let count = |text: &str, cell: &str| text.matches(cell).count();
        let cells = thing.cells.iter().map(|cell| cell.trim()).filter(|cell| !cell.is_empty());
        let mut is_known = false;
        for cell in cells {
            let (in_more, in_less) = (count(more, cell), count(less, cell));
            if in_more > in_less {
                return true;
            }
            is_known |= in_more + in_less > 0;
        }
        !is_known && self.lists_changed
    }

    pub fn is_new(&self, thing: &Thing) -> bool {
        self.has_more((&self.after, &self.before), thing)
    }

    pub fn is_gone(&self, thing: &Thing) -> bool {
        self.has_more((&self.before, &self.after), thing)
    }
}

fn add_words(value: &Value, words: &mut String) {
    match value {
        Value::String(text) => words.push_str(text),
        Value::Number(number) => words.push_str(&number.to_string()),
        Value::Array(items) => items.iter().for_each(|item| add_words(item, words)),
        Value::Object(fields) => fields.values().for_each(|field| add_words(field, words)),
        _ => {}
    }
    // So that two texts are never one.
    words.push('\0');
}

fn lists_in(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(fields) => fields.values().flat_map(lists_in).collect(),
        _ => Vec::new(),
    }
}
