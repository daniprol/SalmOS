//! The messages that an agent can send to Mail, and what belongs into them.

use os_core::{MessageFields, message_fields};

use super::files::ATTACH_FILES;

/// The messages that an agent can send. All others are for the person.
pub const FOR_AGENTS: [&str; 7] =
    ["find", "read", "sum_up", "write_draft", "change_draft", "change", ATTACH_FILES];

const DRAFT_FIELDS: [(&str, &str); 6] = [
    ("to", "the addresses, with commas between them"),
    ("cc", "the same"),
    ("bcc", "the same"),
    ("subject", "the subject"),
    ("body", "the text of the letter"),
    (
        "if_nobody_answers",
        "a day such as `2027-01-07`. The letter is in the inbox again then, and the person can send a reminder",
    ),
];

/// What belongs into them.
pub fn fields_for_agents() -> MessageFields {
    let writes = [
        (
            "answers",
            "the number of the letter that this answers. Then `to` and `subject` are there already",
        ),
        ("all", "true: the answer goes to everybody who got that letter"),
        ("forwards", "the number of a letter to forward"),
    ];
    message_fields(&[
        (
            "find",
            &[
                ("words", "what to look for, such as `from:ana has:file \"last week\"`"),
                (
                    "place",
                    "inbox (when you leave it out), starred, snoozed, drafts, sent, archive, spam, trash or all",
                ),
            ],
        ),
        ("read", &[("thread", "the number of the conversation to open")]),
        (
            "sum_up",
            &[(
                "text",
                "a few lines above the open conversation, only for the person: what the others want, by when, and what is \
                 not answered",
            )],
        ),
        ("write_draft", &[&DRAFT_FIELDS[..], &writes].concat()),
        ("change_draft", &DRAFT_FIELDS),
        (
            "change",
            &[
                ("threads", "a list with the numbers of conversations. The person is asked first"),
                ("what", "archive, inbox, trash, spam, read, unread, star or unstar"),
            ],
        ),
        (ATTACH_FILES, &[("paths", "a list with files of the workspace, for the open letter")]),
    ])
}
