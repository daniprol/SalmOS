//! Answers and letters that somebody passes on, as different programs write them.

use super::*;

#[test]
fn an_answer_from_gmail() {
    let read = read(GMAIL);
    assert_eq!(
        outline(&read.letter.parts),
        [
            "¡Perfecto! Nos vemos el *sábado*.\nLlevo la tierra.",
            "El plano: [vivero](https://maps.example/vivero?x=1&y=2)",
            "Un abrazo,\nAna",
            "> El jue, 24 dic 2026 a las 9:05, Ben Soto (<[ben@garden.example](mailto:ben@garden.example)>) escribió:",
            "> ¿Te va bien el sábado?",
            "> > El mié, 23 dic 2026 a las 20:00, Ana Díaz (<[ana.diaz@gmail.example](mailto:ana.diaz@gmail.example)>) escribió:",
            "> > Hola Ben, ¿vamos al vivero?",
        ]
    );
    assert_eq!(read.letter.subject, "Re: Plantas para el balcón");
    assert_eq!(read.letter.from, person("Ana Díaz", "ana.diaz@gmail.example"));
    assert_eq!(read.letter.cc, [person("Vidal, Iria", "iria@garden.example")]);
    assert_eq!(read.message_id, "CAF123+abc=xyz@mail.gmail.example");
    assert_eq!(
        read.references,
        ["first@garden.example", "second@gmail.example", "third@garden.example"]
    );
    assert_eq!(read.letter.at_ms, 1_798_104_030_000);
    assert!(!read.text.contains("vamos al vivero") && read.text.contains("Llevo la tierra"));
    assert_eq!(
        read.start,
        "¡Perfecto! Nos vemos el sábado. Llevo la tierra. El plano: vivero Un abrazo, Ana"
    );
    assert!(read.letter.warnings.is_empty() && read.hint.is_none() && !read.is_bulk);
}

#[test]
fn an_answer_from_outlook() {
    let read = read(OUTLOOK);
    assert_eq!(
        outline(&read.letter.parts),
        [
            "Hallo Marta,",
            "das passt für uns. Drei Punkte:",
            "1. Preis bleibt bei 1.200 €",
            "2. Lieferung im März",
            "Viele Grüße\nJonas Weber",
            "> *Von:* Marta Klein <[marta@firma.example](mailto:marta@firma.example)>\n*Gesendet:* Mittwoch, 23. Dezember 2026 14:00\n*An:* Jonas Weber <[jonas.weber@firma.example](mailto:jonas.weber@firma.example)>\n*Betreff:* Angebot für März",
            "> Hallo Jonas, passt euch das Angebot?",
        ]
    );
    // The logo is in the text and so no file.
    let files: Vec<&str> = read.letter.files.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(files, ["Angebot März.xlsx"]);
    assert_eq!(read.letter.files[0].size, 4);
    assert_eq!(read.letter.outside_pictures, 0);
}

#[test]
fn an_answer_from_apple_mail() {
    let read = read(APPLE);
    let expected = [
        "Avec plaisir ! On apporte le dessert.",
        "> Le 24 déc. 2026 à 12:30, Luc Martin <[luc@maison.example](mailto:luc@maison.example)> a écrit :",
        "> Vous venez dîner samedi ?",
    ];
    assert_eq!(outline(&read.letter.parts), expected);
    // The same without the page.
    let text = APPLE.replace("text/html", "text/x-other");
    assert_eq!(outline(&super::read(&text).letter.parts), expected);
}

#[test]
fn a_letter_that_is_passed_on_is_no_older_letter() {
    let read = read(FORWARD);
    assert_eq!(
        outline(&read.letter.parts),
        [
            "Mira esto.",
            "---------- Forwarded message ---------",
            "From: *Iria Vidal* <[iria@garden.example](mailto:iria@garden.example)>\nDate: Thu, Dec 24, 2026 at 8:00 AM\nSubject: Riego\nTo: Ben Soto <[ben@garden.example](mailto:ben@garden.example)>",
            "El riego no funciona.",
            "> ¿Funciona el riego?",
        ]
    );
    let files: Vec<(&str, &str)> =
        read.letter.files.iter().map(|it| (it.name.as_str(), it.kind.as_str())).collect();
    assert_eq!(files, [("Riego _ manguera.eml", "message/rfc822")]);
    let file = super::super::read::read_file(&raw(FORWARD), 0).unwrap();
    let inner = super::super::read::read_letter(&file.bytes);
    assert_eq!((inner.letter.subject.as_str(), inner.letter.files.len()), ("Riego / manguera", 1));
    assert_eq!(inner.text, "El riego no funciona.");
}

#[test]
fn every_language_has_a_line_before_an_older_letter() {
    for title in [
        "On Thu, Dec 24, 2026 at 9:05 AM Ana <ana@a.example> wrote:",
        "On 24.12.26 09:05, Ana wrote:",
        "El 24/12/26 a las 9:05, Ana escribió:",
        "O xov, 24 dec 2026 ás 9:05, Ana (<ana@a.example>) escribiu:",
        "Le jeu. 24 déc. 2026 à 09:05, Ana <ana@a.example> a écrit\u{a0}:",
        "Il giorno gio 24 dic 2026 alle ore 09:05 Ana <ana@a.example> ha scritto:",
        "Am Do., 24. Dez. 2026 um 09:05 Uhr schrieb Ana <ana@a.example>:",
        "Em qui., 24 de dez. de 2026 às 09:05, Ana <ana@a.example> escreveu:",
        "Ana <ana@a.example> schrieb am 24.12.2026 um\n> 09:05:",
    ] {
        let title = title.replace("\n> ", "\n");
        let text = format!("Hello.\n\n{title}\n> Old text\n>> Older text\n\nMore.");
        let parts = letter("text/plain", &text).letter.parts;
        assert!(matches!(&parts[1], LetterPart::Quote { parts } if parts.len() == 3), "{parts:#?}");
        assert_eq!(plain(&parts), ["Hello.", "More."], "{title}");
    }
}

#[test]
fn outlook_has_lines_above_an_older_letter_in_every_language() {
    for (from, sent, to, subject) in [
        ("From", "Sent", "To", "Subject"),
        ("De", "Enviado", "Para", "Asunto"),
        ("De", "Envoyé", "À", "Objet"),
        ("Da", "Inviato", "A", "Oggetto"),
        ("Von", "Gesendet", "An", "Betreff"),
        ("De", "Enviada em", "Para", "Assunto"),
    ] {
        let head = format!("{from}: Ana\n{sent}: Montag\n{to}: Ben\n{subject}: Hi");
        for before in ["", "-----Original Message-----\n", "________________________________\n"] {
            let text = format!("New text.\n\n{before}{head}\n\nOld text.");
            let read = letter("text/plain", &text);
            assert_eq!(plain(&read.letter.parts), ["New text."], "{text}");
            assert_eq!(read.text, "New text.");
        }
        let text = format!("FYI\n\n{head}\n\nOld text.");
        let forward = format!("Subject: WG: Hi\nContent-Type: text/plain; charset=utf-8\n\n{text}");
        assert!(super::read(&forward).text.ends_with("Old text."));
    }
}

#[test]
fn ordinary_words_are_no_older_letter() {
    for text in [
        "On Monday Ana wrote:\n\nWe should go.",
        "From: the bottom of my heart\n\nThanks.",
        "He wrote on page 3:\n\nNothing.",
        "To: do\nSubject: change\n\nFine.",
    ] {
        let parts = letter("text/plain", text).letter.parts;
        assert!(!parts.iter().any(|it| matches!(it, LetterPart::Quote { .. })), "{parts:#?}");
    }
}

#[test]
fn an_answer_between_the_lines_stays_in_its_place() {
    let text = "Hi Ben,\n\nOn 24.12.2026 09:05, Ben wrote:\n> One?\n\nYes.\n\n> Two?\n\nNo.\n";
    let parts = letter("text/plain", text).letter.parts;
    assert_eq!(
        outline(&parts),
        ["Hi Ben,", "> On 24.12.2026 09:05, Ben wrote:", "> One?", "Yes.", "> Two?", "No."]
    );
}
