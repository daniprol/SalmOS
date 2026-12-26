//! People, parts of letters and accounts for the tests of Mail.

use os_core::mail::{
    AccountStatus, FolderRole, LetterPart, LetterWords, MailAccount, MailFolder, MailServer,
    MailState, Person,
};

pub fn person(name: &str, address: &str) -> Person {
    Person { name: name.into(), address: address.into() }
}

pub fn ana() -> Person {
    person("Ana Lopez", "ana@example.org")
}

pub fn text_part(text: &str) -> LetterPart {
    LetterPart::Paragraph { words: vec![LetterWords { text: text.into(), ..Default::default() }] }
}

pub fn link_part(text: &str, url: &str) -> LetterPart {
    let link = Some(url.into());
    LetterPart::Paragraph { words: vec![LetterWords { text: text.into(), link, strong: false }] }
}

pub fn account(address: &str) -> AccountStatus {
    let server = |name: &str, port| MailServer {
        host: format!("{name}.home.example"),
        port,
        security: Default::default(),
    };
    let folder = |id, name: &str, role, unread| MailFolder { id, name: name.into(), role, unread };
    AccountStatus {
        account: MailAccount {
            id: address.replace(['@', '.'], "-"),
            address: address.into(),
            login: address.into(),
            incoming: server("imap", 993),
            outgoing: server("smtp", 465),
            days: 90,
            ..MailAccount::default()
        },
        state: MailState::Ready,
        folders: vec![folder(1, "Inbox", Some(FolderRole::Inbox), 1), folder(2, "Work", None, 0)],
    }
}
