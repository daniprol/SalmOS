//! Small stand-ins for [`crate::mail::letters`]: enough of a letter for the tests of the engine.

use os_core::mail::{
    Draft, Invite, Letter, LetterPart, LetterWords, MailAccount, MailHint, Person, Reply,
    Unsubscribe,
};
use os_core::{MailFile, OsError};

use crate::mail::letters::read::ReadLetter;
use crate::mail::letters::write::Outgoing;

/// The head as `(name, value)`, and the text. `X-Hint` has a hint as JSON, `X-File` the name of a file.
fn parts(raw: &[u8]) -> (Vec<(String, String)>, String) {
    let text = String::from_utf8_lossy(raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let lines = head.lines().filter_map(|line| line.split_once(": "));
    (lines.map(|(name, value)| (name.to_lowercase(), value.into())).collect(), body.into())
}

fn ids(text: &str) -> Vec<String> {
    text.split_whitespace().map(|id| id.trim_matches(['<', '>']).to_string()).collect()
}

pub fn read_letter(raw: &[u8]) -> ReadLetter {
    let (head, body) = parts(raw);
    let value =
        |name: &str| head.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
    let people = |name: &str| read_people(&value(name).unwrap_or_default()).unwrap_or_default();
    let file = value("x-file").map(|name| os_core::mail::LetterFile {
        name,
        kind: "text/plain".into(),
        size: 3,
    });
    let words = LetterWords { text: body.trim().into(), ..LetterWords::default() };
    let invite = value("x-invite").map(|title| Invite { title, ..Invite::default() });
    let letter = Letter {
        from: people("from").into_iter().next().unwrap_or_default(),
        to: people("to"),
        cc: people("cc"),
        subject: value("subject").unwrap_or_default(),
        at_ms: value("date").and_then(|date| date.parse().ok()).unwrap_or(0),
        parts: vec![LetterPart::Paragraph { words: vec![words] }],
        files: file.into_iter().collect(),
        invite: invite.clone(),
        unsubscribe: value("list-unsubscribe")
            .map(|_| Unsubscribe::Letter { address: "leave@list.example".into() }),
        ..Letter::default()
    };
    let hint = value("x-code").map(|code| MailHint::Code { code });
    ReadLetter {
        message_id: ids(&value("message-id").unwrap_or_default()).pop().unwrap_or_default(),
        references: ids(&value("references").unwrap_or_default()),
        letter,
        start: body.trim().chars().take(60).collect(),
        text: body,
        hint: hint.or(invite.map(|_| MailHint::Invite { letter: 0 })),
        is_bulk: value("list-unsubscribe").is_some(),
        is_automatic: value("auto-submitted").is_some(),
        ..ReadLetter::default()
    }
}

pub fn read_file(raw: &[u8], file: usize) -> Result<MailFile, OsError> {
    let files = read_letter(raw).letter.files;
    let file = files.get(file).ok_or_else(|| OsError::Invalid("no such file".into()))?;
    Ok(MailFile { name: file.name.clone(), bytes: b"abc".to_vec() })
}

pub fn read_people(line: &str) -> Result<Vec<Person>, OsError> {
    let parts = line.split(',').map(str::trim).filter(|part| !part.is_empty());
    parts
        .map(|part| {
            let (name, address) = part.split_once('<').unwrap_or(("", part));
            let address = address.trim_end_matches('>').to_string();
            if !address.contains('@') {
                return Err(OsError::Invalid(format!("`{part}` is no address")));
            }
            Ok(Person { name: name.trim().into(), address })
        })
        .collect()
}

pub fn write_letter(
    account: &MailAccount,
    draft: &Draft,
    files: &[MailFile],
    original: Option<&[u8]>,
    at_ms: u64,
    message_id: &str,
) -> Result<Outgoing, OsError> {
    let mut to = Vec::new();
    for line in [&draft.to, &draft.cc, &draft.bcc] {
        to.extend(read_people(line)?.into_iter().map(|person| person.address));
    }
    let answered = original.map(read_letter);
    let references = answered.map(|it| format!("<{}>", it.message_id)).unwrap_or_default();
    let files: String = files.iter().map(|file| format!("X-File: {}\r\n", file.name)).collect();
    let raw = format!(
        "From: {}\r\nTo: {}\r\nSubject: {}\r\nMessage-ID: <{message_id}>\r\nReferences: {references}\r\n\
         Date: {at_ms}\r\n{files}\r\n{}\r\n",
        account.address, draft.to, draft.subject, draft.body
    );
    Ok(Outgoing { from: account.address.clone(), to, raw: raw.into_bytes() })
}

pub fn answer_invite(
    account: &MailAccount,
    letter: &[u8],
    reply: Reply,
    at_ms: u64,
    message_id: &str,
) -> Result<Outgoing, OsError> {
    let letter = read_letter(letter).letter;
    let draft = Draft {
        to: letter.from.address,
        subject: format!("{reply:?}: {}", letter.subject),
        ..Draft::default()
    };
    write_letter(account, &draft, &[], None, at_ms, message_id)
}

pub fn start_answer(_account: &MailAccount, own: &[String], letter: &[u8], all: bool) -> Draft {
    let letter = read_letter(letter).letter;
    let others = letter.to.iter().filter(|person| all && !own.contains(&person.address));
    let to: Vec<&str> =
        [&letter.from].into_iter().chain(others).map(|person| person.address.as_str()).collect();
    Draft { to: to.join(", "), subject: format!("Re: {}", letter.subject), ..Draft::default() }
}

pub fn start_forward(_account: &MailAccount, letter: &[u8]) -> (Draft, Vec<MailFile>) {
    let subject = format!("Fwd: {}", read_letter(letter).letter.subject);
    let files = read_file(letter, 0).into_iter().collect();
    (Draft { subject, ..Draft::default() }, files)
}
