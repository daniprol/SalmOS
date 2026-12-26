//! The names of folders: how IMAP writes letters that are not English (modified UTF-7, RFC 3501), and what
//! a folder is for.

use base64::Engine;
use base64::alphabet::IMAP_MUTF7;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use os_core::mail::FolderRole;

const LETTERS: GeneralPurpose = GeneralPurpose::new(
    &IMAP_MUTF7,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone)
        .with_decode_allow_trailing_bits(true),
);

/// The names that programs and providers give a folder, for servers that don't say what it is for.
const NAMES: [(FolderRole, &[&str]); 5] = [
    (
        FolderRole::Sent,
        &[
            "sent",
            "sent items",
            "sent messages",
            "sent mail",
            "enviados",
            "elementos enviados",
            "mensajes enviados",
            "correo enviado",
            "envoyés",
            "messages envoyés",
            "éléments envoyés",
            "inviata",
            "posta inviata",
            "inviati",
            "gesendet",
            "gesendete objekte",
            "gesendete elemente",
            "gesendete",
            "itens enviados",
            "mensagens enviadas",
            "enviadas",
            "outbox/sent",
            "отправленные",
        ],
    ),
    (
        FolderRole::Drafts,
        &[
            "drafts",
            "draft",
            "borradores",
            "brouillons",
            "bozze",
            "entwürfe",
            "rascunhos",
            "borradors",
            "черновики",
        ],
    ),
    (
        FolderRole::Trash,
        &[
            "trash",
            "deleted",
            "deleted items",
            "deleted messages",
            "bin",
            "papelera",
            "elementos eliminados",
            "eliminados",
            "corbeille",
            "éléments supprimés",
            "cestino",
            "posta eliminata",
            "papierkorb",
            "gelöscht",
            "gelöschte objekte",
            "gelöschte elemente",
            "lixo",
            "lixeira",
            "itens eliminados",
            "корзина",
        ],
    ),
    (
        FolderRole::Spam,
        &[
            "spam",
            "junk",
            "junk e-mail",
            "junk email",
            "junk mail",
            "bulk mail",
            "bulk",
            "correo no deseado",
            "no deseado",
            "courrier indésirable",
            "indésirables",
            "indesiderata",
            "posta indesiderata",
            "spamverdacht",
            "junk-e-mail",
            "unerwünscht",
            "lixo eletrónico",
            "lixo eletrônico",
            "lixo electrónico",
            "correo lixo",
            "спам",
        ],
    ),
    (
        FolderRole::Archive,
        &[
            "archive",
            "archives",
            "archived",
            "archivo",
            "archivados",
            "archiviati",
            "archivio",
            "archiv",
            "arquivo",
            "arquivados",
            "архив",
        ],
    ),
];

/// `&AMk-` becomes `É`. What can't be read stays as it is.
pub fn read_name(name: &str) -> String {
    let mut read = String::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('&') {
        read += before;
        let Some((code, after)) = after.split_once('-') else {
            return read + "&" + after;
        };
        if code.is_empty() {
            read.push('&');
        } else {
            let units = LETTERS.decode(code).ok().filter(|bytes| bytes.len() % 2 == 0);
            let units = units.map(|bytes| {
                let pairs = bytes.as_chunks::<2>().0;
                pairs.iter().map(|pair| u16::from_be_bytes(*pair)).collect::<Vec<_>>()
            });
            match units.and_then(|units| String::from_utf16(&units).ok()) {
                Some(text) => read += &text,
                None => read += &format!("&{code}-"),
            }
        }
        rest = after;
    }
    read + rest
}

/// `É` becomes `&AMk-`.
pub fn write_name(name: &str) -> String {
    let mut written = String::new();
    let mut waiting: Vec<u8> = Vec::new();
    let end = |waiting: &mut Vec<u8>, written: &mut String| {
        if !waiting.is_empty() {
            *written += &format!("&{}-", LETTERS.encode(&waiting));
            waiting.clear();
        }
    };
    for letter in name.chars() {
        if matches!(letter, ' '..='~') {
            end(&mut waiting, &mut written);
            written.push(letter);
            if letter == '&' {
                written.push('-');
            }
        } else {
            let mut units = [0; 2];
            waiting.extend(letter.encode_utf16(&mut units).iter().flat_map(|it| it.to_be_bytes()));
        }
    }
    end(&mut waiting, &mut written);
    written
}

/// What the server says about a folder in its attributes (RFC 6154).
pub fn role_of_flags(flags: &[String]) -> Option<FolderRole> {
    let has = |flag: &str| flags.iter().any(|known| known.eq_ignore_ascii_case(flag));
    [
        ("\\Sent", FolderRole::Sent),
        ("\\Drafts", FolderRole::Drafts),
        ("\\Junk", FolderRole::Spam),
        ("\\Trash", FolderRole::Trash),
        ("\\Archive", FolderRole::Archive),
        ("\\All", FolderRole::All),
    ]
    .into_iter()
    .find_map(|(flag, role)| has(flag).then_some(role))
}

/// What a folder is for by its name, without the folders that it is in when these are only the inbox.
pub fn role_of_name(name: &str, delimiter: &str) -> Option<FolderRole> {
    let name = name.to_lowercase();
    let name = name.strip_prefix("inbox").map_or(name.as_str(), |rest| {
        if delimiter.is_empty() { rest } else { rest.strip_prefix(delimiter).unwrap_or(rest) }
    });
    NAMES.iter().find(|(_, names)| names.contains(&name)).map(|(role, _)| *role)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_and_go_in_every_script() {
        for (name, written) in [
            ("Entwürfe", "Entw&APw-rfe"),
            ("Black & White", "Black &- White"),
            ("台北/日本語", "&U,BTFw-/&ZeVnLIqe-"),
            ("😀", "&2D3eAA-"),
        ] {
            assert_eq!(write_name(name), written);
            assert_eq!(read_name(written), name);
        }
        for broken in ["a&b", "&!!!-x", "&A-", "&2D0-"] {
            assert_eq!(read_name(broken), broken);
        }
    }

    #[test]
    fn folders_are_known_by_their_names_in_many_languages() {
        assert_eq!(role_of_name("INBOX.Borradores", "."), Some(FolderRole::Drafts));
        assert_eq!(role_of_name("Éléments supprimés", "/"), Some(FolderRole::Trash));
        assert_eq!(role_of_name("Work/Sent", "/"), None);
        assert_eq!(
            role_of_flags(&["\\HasNoChildren".into(), "\\Junk".into()]),
            Some(FolderRole::Spam)
        );
    }
}
