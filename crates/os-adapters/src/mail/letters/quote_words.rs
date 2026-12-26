//! How the lines above an older letter look, in all languages of SalmOS. They can have marks for the
//! direction in them, such as around an address.

use super::clean::clean;

/// The longest line before an older letter that is still one.
const LONGEST: usize = 300;

/// How `On ... Ana wrote:` starts and what is in it, in every language.
const STARTS: [&str; 13] = [
    "on ", "el ", "le ", "il ", "am ", "em ", "o ", "a ", "en ", "al ", "ao ", "no dia ", "a las ",
];
const WROTE: [&str; 9] = [
    "wrote",
    "escribió",
    "escribiu",
    "a écrit",
    "ha scritto",
    "schrieb",
    "escreveu",
    "ha escrito",
    "scrive",
];

/// The names of the lines above an older letter, as Outlook writes them.
const FROM: [&str; 6] = ["from", "de", "da", "von", "expéditeur", "remitente"];
const OTHERS: [&str; 34] = [
    "sent",
    "date",
    "to",
    "cc",
    "subject", // English
    "enviado",
    "enviado el",
    "fecha",
    "para",
    "asunto", // Spanish and Galician
    "enviado o",
    "data", // Galician
    "envoyé",
    "envoyé le",
    "à",
    "objet",
    "destinataire", // French
    "inviato",
    "a",
    "oggetto", // Italian
    "gesendet",
    "datum",
    "an",
    "betreff", // German
    "enviada",
    "enviado em",
    "enviada em",
    "assunto", // Portuguese
    "reply-to",
    "importance",
    "mailed-by",
    "copia",
    "kopie",
    "sujet",
];

/// What stands above a letter that somebody passes on.
pub const FORWARDED: [&str; 16] = [
    "forwarded message",
    "forwarded by",
    "begin forwarded",
    "mensaje reenviado",
    "message transféré",
    "message réexpédié",
    "messaggio inoltrato",
    "weitergeleitete nachricht",
    "weitergeleiteten nachricht",
    "mensagem encaminhada",
    "mensagem reencaminhada",
    "mensaxe reenviada",
    "e-mail transféré",
    "correo reenviado",
    "e-mail inoltrata",
    "original forwarded",
];

/// `On Monday, Ana <ana@a.example> wrote:` in any of the languages.
pub fn is_title(text: &str) -> bool {
    if text.trim().len() > LONGEST {
        return false;
    }
    let text = clean(text);
    let text = text.trim();
    if !text.ends_with(':') {
        return false;
    }
    let text = text.to_lowercase().replace(['\n', '\u{a0}'], " ");
    WROTE.iter().any(|it| text.contains(it))
        && text.chars().any(|it| it.is_ascii_digit())
        && (text.contains('@') || has_start(&text))
}

pub fn has_start(text: &str) -> bool {
    STARTS.iter().any(|it| text.starts_with(it))
}

/// A year and a time, such as `3 Dec 2026, 10:05`.
pub fn has_date(text: &str) -> bool {
    let has_year = text
        .split(|it: char| !it.is_ascii_digit())
        .any(|it| it.len() == 4 && (it.starts_with("19") || it.starts_with("20")));
    let has_time = text.split(|it: char| !it.is_ascii_digit() && it != ':').any(|it| {
        it.split_once(':').is_some_and(|(hour, rest)| !hour.is_empty() && rest.len() >= 2)
    });
    has_year && has_time
}

/// `From: Ana`, and below it at least two lines such as `Sent:` and `Subject:`.
pub fn has_header(text: &str) -> bool {
    let name = |line: &str| {
        let (name, _) = line.split_once(':')?;
        Some(clean(name).trim_matches(['*', ' ', '\u{a0}']).to_lowercase())
    };
    let mut lines = text.lines();
    let is_first = lines.next().and_then(name).is_some_and(|it| FROM.contains(&it.as_str()));
    let known = |line: &&str| name(line).is_some_and(|it| OTHERS.contains(&it.as_str()));
    is_first && lines.take(8).filter(known).count() >= 2
}

/// `-----Original Message-----`
pub fn is_original_mark(text: &str) -> bool {
    let line = clean(text.lines().next().unwrap_or_default());
    let line = line.trim();
    let inner = line.trim_matches(['-', '_', ' ']).to_lowercase();
    let marks = [
        "original message",
        "original appointment",
        "mensaje original",
        "message d'origine",
        "message original",
        "messaggio originale",
        "ursprüngliche nachricht",
        "mensagem original",
        "mensaxe orixinal",
    ];
    line.starts_with("--") && marks.contains(&inner.as_str())
}
