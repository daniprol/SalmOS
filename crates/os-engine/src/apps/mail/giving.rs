//! What a conversation has for other windows, when the person drags it out of Mail or copies it. No app and no agent can
//! ask for it.

use os_core::mail::{MailRow, Person};
use os_core::{Values, tr_with};
use serde_json::json;

use super::list::subject;
use super::times::Times;

/// The names are those that apps have for their fields. `text` is how it reads in a list of tasks.
pub fn letter_as_values(row: &MailRow, times: &Times) -> Values {
    let subject = subject(&row.subject);
    let from = row.people.first().map(name_of).unwrap_or_default();
    let words: [(&str, &dyn std::fmt::Display); 2] = [("subject", &subject), ("name", &from)];
    let text =
        if from.is_empty() { subject.clone() } else { tr_with("{subject} ({name})", &words) };
    let address = row.people.first().map(|it| it.address.clone()).unwrap_or_default();
    let values = [
        ("text", text),
        ("subject", subject),
        ("from", from),
        ("address", address),
        ("date", times.date_only(row.at_ms)),
        ("preview", row.start.clone()),
    ];
    values.into_iter().map(|(name, value)| (name.to_string(), json!(value))).collect()
}

fn name_of(person: &Person) -> String {
    if person.name.is_empty() { person.address.clone() } else { person.name.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_reads_well_as_a_task() {
        let ana = Person { name: "Ana Ruiz".into(), address: "ana@example.com".into() };
        let row = MailRow { people: vec![ana], subject: "Rent".into(), ..MailRow::default() };
        let values = letter_as_values(&row, &Times::default());
        assert_eq!(values["text"], "Rent (Ana Ruiz)");
        assert_eq!(values["address"], "ana@example.com");
    }
}
