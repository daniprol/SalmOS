//! What a person most likely wants from a letter, found with fixed rules: a code, a bill or a ticket, or an
//! invitation to answer. No hint is better than a wrong one.

use os_core::mail::{Letter, LetterPart, MailHint};

use super::flow::text_of;
use super::{codes, subjects};

/// Words in the name of a file, in all languages of SalmOS. A file with one of them is what the letter
/// is about.
const PAPERS: [&str; 39] = [
    "invoice",
    "receipt",
    "eticket",
    "boardingpass",
    "boarding pass",
    "ticket",
    "tickets",
    "factura",
    "recibo",
    "billete",
    "billetes",
    "entradas",
    "tarjeta de embarque",
    "tarxeta de embarque",
    "facture",
    "reçu",
    "recu",
    "billet",
    "billets",
    "carte d embarquement",
    "carte embarquement",
    "fattura",
    "ricevuta",
    "biglietto",
    "biglietti",
    "carta d imbarco",
    "carta imbarco",
    "rechnung",
    "quittung",
    "fahrkarte",
    "bordkarte",
    "eintrittskarte",
    "beleg",
    "fatura",
    "bilhete",
    "bilhetes",
    "cartao de embarque",
    "cartão de embarque",
    "nota fiscal",
];
/// Words in a subject. Fewer, because a letter can be about a ticket without having one.
const SUBJECTS: [&str; 24] = [
    "invoice",
    "receipt",
    "boarding pass",
    "factura",
    "recibo",
    "tarjeta de embarque",
    "tarxeta de embarque",
    "facture",
    "reçu",
    "carte d embarquement",
    "fattura",
    "ricevuta",
    "carta d imbarco",
    "rechnung",
    "quittung",
    "fahrkarte",
    "bordkarte",
    "eintrittskarte",
    "fatura",
    "bilhete",
    "cartão de embarque",
    "nota fiscal",
    "eticket",
    "e ticket",
];
/// Files that come with a bill but are none.
const NOT_PAPERS: [&str; 14] = [
    "terms",
    "conditions",
    "condiciones",
    "condicións",
    "condizioni",
    "condições",
    "agb",
    "bedingungen",
    "privacy",
    "privacidad",
    "datenschutz",
    "widerruf",
    "cgv",
    "template",
];

/// The most useful one. `text` is what the sender wrote, without older letters.
pub fn find(letter: &Letter, text: &str) -> Option<MailHint> {
    if letter.invite.as_ref().is_some_and(|it| !it.cancelled) {
        return Some(MailHint::Invite { letter: 0 });
    }
    // Nobody answers with a code for this person or passes one on.
    if letter.invite.is_none()
        && !subjects::is_answer(&letter.subject)
        && !subjects::is_forward(&letter.subject)
        && let Some(code) = codes::find(&letter.subject, &lines(&letter.parts), text)
    {
        return Some(MailHint::Code { code });
    }
    let file = paper(letter)?;
    Some(MailHint::File { letter: 0, file, name: letter.files[file].name.clone() })
}

fn lines(parts: &[LetterPart]) -> Vec<String> {
    let mut lines = Vec::new();
    for part in parts {
        match part {
            LetterPart::Heading { words }
            | LetterPart::Paragraph { words }
            | LetterPart::Item { words, .. } => {
                lines.extend(text_of(words).lines().map(String::from));
            }
            LetterPart::Code { text } => lines.extend(text.lines().map(String::from)),
            LetterPart::Quote { .. } | LetterPart::Line => {}
        }
    }
    lines
}

/// The position of the bill, the ticket or the boarding pass among the files.
fn paper(letter: &Letter) -> Option<usize> {
    let is_pdf = |at: &usize| {
        let file = &letter.files[*at];
        let name = file.name.to_lowercase();
        let is_pdf = file.kind == "application/pdf" || name.ends_with(".pdf");
        is_pdf && !has_one(&name, &NOT_PAPERS)
    };
    let papers: Vec<usize> = (0..letter.files.len()).filter(is_pdf).collect();
    let named = papers.iter().find(|it| has_one(&letter.files[**it].name, &PAPERS));
    match (named, papers.as_slice()) {
        (Some(file), _) => Some(*file),
        (None, [only]) if has_one(&letter.subject, &SUBJECTS) => Some(*only),
        _ => None,
    }
}

/// Whether one of the words is in the text. German writes `Stromrechnung` in one word.
fn has_one(text: &str, words: &[&str]) -> bool {
    let mut plain = String::from(" ");
    let mut before = ' ';
    for letter in text.chars() {
        // `InvoiceMarch.pdf` and `invoice2026.pdf` are two words each.
        let is_new = letter.is_uppercase() && before.is_lowercase()
            || letter.is_alphabetic() != before.is_alphabetic();
        if is_new && !plain.ends_with(' ') {
            plain.push(' ');
        }
        if letter.is_alphanumeric() {
            plain.extend(letter.to_lowercase());
        }
        before = letter;
    }
    plain.push(' ');
    words.iter().any(|it| {
        plain.contains(&format!(" {it} "))
            || matches!(*it, "rechnung" | "quittung") && plain.contains(it)
    })
}
