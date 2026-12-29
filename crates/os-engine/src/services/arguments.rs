//! The arguments of a tool: as the service wants them, and as the person reads them.

use serde_json::{Value, json};

use crate::question::visible;

/// A long list of people is no long text.
fn has_long_text(value: &Value) -> bool {
    const LONG: usize = 80;
    match value {
        Value::String(text) => text.len() > LONG || text.contains('\n'),
        Value::Array(items) => items.iter().any(has_long_text),
        Value::Object(fields) => fields.values().any(has_long_text),
        _ => false,
    }
}

/// In Lua an empty table can also be a list, and nobody has to write arguments when there are none.
pub(super) fn fields(arguments: &Value) -> Value {
    match arguments {
        Value::Null => json!({}),
        Value::Array(items) if items.is_empty() => json!({}),
        arguments => arguments.clone(),
    }
}

/// The arguments of a tool for the person who decides: each with all of its text, and the lines of a text
/// a little to the right, so that no text can look like another argument.
pub(crate) fn arguments_in_words(arguments: &Value) -> String {
    let arguments = &fields(arguments);
    let Value::Object(fields) = arguments else { return visible(&arguments.to_string()) };
    let line = |(name, value): (&String, &Value)| match value {
        Value::String(text) if text.contains('\n') => {
            let lines: Vec<String> = text.lines().map(|line| format!("    {line}")).collect();
            format!("{name}:\n{}", lines.join("\n"))
        }
        Value::String(text) => format!("{name}: {text}"),
        value => format!("{name}: {value}"),
    };
    // The long texts come last, so that nobody has to scroll to see where they go.
    let (long, short): (Vec<_>, Vec<_>) =
        fields.iter().partition(|(_, value)| has_long_text(value));
    visible(&short.into_iter().chain(long).map(line).collect::<Vec<_>>().join("\n"))
}
