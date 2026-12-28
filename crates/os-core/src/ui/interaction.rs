//! What a person does to a widget, and the message that comes of it.

use serde_json::{Value, json};

use crate::event::{Actor, Message};

/// A button whose id starts with this waits for a combination of keys after a click, and sends it as
/// [`Interaction::Keys`]. Its label has the keys that it stands for now, such as `alt+n f6`.
pub const RECORD_KEYS: &str = "record_keys:";
/// A button whose id begins with this and goes on with the name of a skill opens the agent box, which then begins with
/// `/name`. The app gets no message.
pub const USE_SKILL: &str = "use_skill:";

/// What a person did to a widget. The mouse, the keyboard, the headless prompt and remote
/// viewers all turn into messages here, so an app can't tell them apart.
#[derive(Debug, Clone, PartialEq)]
pub enum Interaction {
    /// A button, link or icon was pressed.
    Click,
    /// The text of an input changed, or the day of a date field.
    Type(String),
    /// Enter was pressed in a single-line input or a terminal.
    Submit(String),
    /// A key in a terminal: `up`, `down`, `clear` (Ctrl+L) or `stop` (Ctrl+C). In an input with
    /// `keys`: `up`, `down` or `tab`.
    Key(&'static str),
    /// The keys that were pressed for a button with [`RECORD_KEYS`], such as `ctrl+shift+d`. Empty
    /// when the person wants none.
    Keys(String),
    Toggle(bool),
    /// A slider was let go at this value, or the line of a `SplitPane` at this ratio.
    Slide(f64),
    /// An entry of a list, table, menu, select, radio or tabs was chosen.
    Pick(usize),
    /// The cross on a tab was clicked.
    Close(usize),
    /// A bar or a point of a chart was clicked, in this series.
    Point {
        index: usize,
        series: usize,
    },
    /// An entry of a list or table was double-clicked. In a feed also Enter.
    Open(usize),
    /// Other rows of a list or table with `selected` are chosen now. `index` is the one that was
    /// clicked, and `None` after a click beside the rows. In a feed: a right click on a row that is not
    /// marked, for its menu.
    Choose {
        index: Option<usize>,
        selected: Vec<usize>,
    },
    /// The selected rows of the widget `from` were dropped on this row.
    Drop {
        index: usize,
        from: String,
    },
    /// An entry of a feed was chosen together with others, or not anymore: Ctrl and a click, a click on the
    /// sign at its start, or the space bar.
    Mark(usize),
    /// The suggestion in an entry of a feed was accepted.
    Accept(usize),
    /// A feed is about to show entries that it doesn't have: `first`, and how many.
    Need(usize, usize),
    /// A letter, digit or sign was pressed in a feed, or `delete`.
    Letter(String),
    /// A name in a conversation was clicked.
    Who(String),
    /// An address in a conversation was clicked.
    Link(String),
}

impl Interaction {
    /// The message that a widget sends.
    ///
    /// The widget's id is the message type. An id with a colon carries an argument, so the
    /// button `delete:3` sends `delete` with `{"arg": "3"}`.
    pub fn into_message(self, actor: Actor, window_id: &str, widget_id: &str) -> Message {
        let mut payload = match self {
            Interaction::Click => json!({}),
            Interaction::Type(value) => json!({ "value": value }),
            Interaction::Submit(value) => json!({ "value": value, "submit": true }),
            Interaction::Key(key) => json!({ "key": key }),
            Interaction::Keys(keys) => json!({ "keys": keys }),
            Interaction::Toggle(checked) => json!({ "checked": checked }),
            Interaction::Slide(value) => json!({ "value": plain_number(value) }),
            Interaction::Pick(index) => json!({ "index": index }),
            Interaction::Close(index) => json!({ "close": index }),
            Interaction::Point { index, series } => json!({ "index": index, "series": series }),
            Interaction::Open(index) => json!({ "index": index, "open": true }),
            Interaction::Choose { index: Some(index), selected } => {
                json!({ "index": index, "selected": selected })
            }
            Interaction::Choose { index: None, selected } => json!({ "selected": selected }),
            Interaction::Drop { index, from } => json!({ "index": index, "dropped": from }),
            Interaction::Mark(index) => json!({ "index": index, "mark": true }),
            Interaction::Accept(index) => json!({ "index": index, "accept": true }),
            Interaction::Need(first, count) => json!({ "first": first, "count": count }),
            Interaction::Letter(key) => json!({ "key": key }),
            Interaction::Who(name) => json!({ "who": name }),
            Interaction::Link(address) => json!({ "link": address }),
        };
        let msg_type = match widget_id.split_once(':') {
            Some((name, arg)) => {
                payload["arg"] = Value::from(arg);
                name
            }
            None => widget_id,
        };
        Message::new(actor, window_id, msg_type, payload)
    }
}

/// `40` and not `40.0`, because an app may show the number as it is.
fn plain_number(value: f64) -> Value {
    let is_whole = value.fract() == 0.0 && value.abs() < 2f64.powi(53);
    if is_whole { json!(value as i64) } else { json!(value) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_ids_become_messages() {
        let message = Interaction::Click.into_message(Actor::Human, "todo", "delete:3");
        assert_eq!(message.msg_type, "delete");
        assert_eq!(message.payload, json!({ "arg": "3" }));

        let message = Interaction::Submit("ls".into()).into_message(Actor::Human, "t", "line");
        assert_eq!(message.payload, json!({ "value": "ls", "submit": true }));

        for (value, sent) in [(40.0, json!(40)), (0.5, json!(0.5))] {
            let message = Interaction::Slide(value).into_message(Actor::Human, "t", "volume");
            assert_eq!(message.payload, json!({ "value": sent }));
        }
    }
}
