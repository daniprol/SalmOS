//! Letters that go out: read again with the other half of this module, and line by line.

use os_core::language::speak;
use os_core::mail::Draft;
use os_core::{Language, MailFile};

use super::super::quote_words::is_title;
use super::super::read::all_files;
use super::super::write::{Outgoing, read_people, start_answer, start_forward, write_letter};
use super::*;

const NOON: u64 = 1_798_110_000_000;

fn draft(to: &str, body: &str) -> Draft {
    Draft { to: to.into(), subject: "Hi".into(), body: body.into(), ..Default::default() }
}

fn write(draft: &Draft, files: &[MailFile], original: Option<&str>) -> Outgoing {
    let original = original.map(raw);
    write_letter(&account(), draft, files, original.as_deref(), NOON, "new@garden.example").unwrap()
}

fn text(outgoing: &Outgoing) -> String {
    let raw = String::from_utf8(outgoing.raw.clone()).unwrap();
    for line in raw.split_inclusive("\r\n") {
        assert!(line.ends_with("\r\n") && line.len() <= 200 && line.is_ascii(), "{line:?}");
        assert!(!line.trim_end_matches("\r\n").contains(['\r', '\n']), "{line:?}");
    }
    raw
}

/// The parts of the text for programs without pages.
fn plain_text(outgoing: &Outgoing) -> String {
    let message = super::super::body::parse(&outgoing.raw).unwrap();
    message.root().body_text(0).unwrap().into_owned()
}

#[test]
fn a_new_letter_can_be_read_again() {
    let mut draft = draft("Ana Díaz <ana@a.example>, \"Soto, Eva\" <eva@b.example>", "");
    draft.body = "¡Hola!\n\n  Mira https://a.example/?a=1&b=2 …\n.\nFrom me\ntrailing \n".into();
    draft.subject =
        "Plan für 2027: ¿árboles o flores en el jardín de la abuela y en el balcón? 🌳".into();
    (draft.cc, draft.bcc) = ("iria@c.example".into(), "secret@d.example; ana@a.example".into());
    let files = [MailFile { name: "größe & maß.pdf".into(), bytes: (0..=255).collect() }];
    let mut account = account();
    account.signature = "Ben\nGarden".into();
    let sent = write_letter(&account, &draft, &files, None, NOON, "new@garden.example").unwrap();
    let raw = text(&sent);
    assert_eq!(sent.from, "ben@garden.example");
    assert_eq!(sent.to, ["ana@a.example", "eva@b.example", "iria@c.example", "secret@d.example"]);
    assert!(!raw.contains("secret") && !raw.contains("Bcc") && !raw.contains("User-Agent"));
    assert!(
        raw.starts_with(
            "Date: Thu, 24 Dec 2026 11:00:00 +0000\r\nFrom: Ben Soto <ben@garden.example>\r\n"
        ),
        "{raw}"
    );
    assert!(raw.contains("\r\nMessage-ID: <new@garden.example>\r\n"));

    let read = read_letter(&sent.raw);
    assert_eq!(read.letter.subject, draft.subject);
    assert_eq!(
        read.letter.to,
        [person("Ana Díaz", "ana@a.example"), person("Soto, Eva", "eva@b.example")]
    );
    assert_eq!(read.letter.cc, [person("", "iria@c.example")]);
    assert_eq!((read.letter.at_ms, read.message_id.as_str()), (NOON, "new@garden.example"));
    assert_eq!(read.letter.files[0].kind, "application/pdf");
    assert_eq!(all_files(&sent.raw), files);
    let body = "¡Hola!\r\n\r\n  Mira https://a.example/?a=1&b=2 …\r\n.\r\nFrom me\r\ntrailing\r\n\r\n-- \r\nBen\r\nGarden";
    assert_eq!(plain_text(&sent), body);
    let page = outline(&read.letter.parts);
    assert_eq!(
        page[1],
        "Mira [https://a.example/?a=1&b=2](https://a.example/?a=1&b=2) …\n.\nFrom me\ntrailing"
    );
    assert_eq!(page[2], "--\nBen\nGarden");
}

#[test]
fn an_answer_has_the_older_letter_below_it() {
    let mut draft = start_answer(&account(), &[], &raw(GMAIL), true);
    assert_eq!(draft.to, "Ana Díaz <ana.diaz@gmail.example>");
    assert_eq!(draft.cc, "\"Vidal, Iria\" <iria@garden.example>");
    assert_eq!((draft.subject.as_str(), draft.with_original), ("Re: Plantas para el balcón", true));
    (draft.body, draft.answers) = ("Vale.".into(), Some(7));
    let sent = write(&draft, &[], Some(GMAIL));
    let raw = text(&sent);
    assert!(raw.contains("In-Reply-To: <CAF123+abc=xyz@mail.gmail.example>\r\n"), "{raw}");
    let read = read_letter(&sent.raw);
    assert_eq!(read.references.len(), 4);
    assert_eq!(read.references[3], "CAF123+abc=xyz@mail.gmail.example");
    assert_eq!(read.text, "Vale.");
    let text = plain_text(&sent).replace("\r\n", "\n");
    assert!(text.starts_with("Vale.\n\nOn 2026-12-2"), "{text}");
    assert!(text.contains(", Ana Díaz wrote:\n\n> ¡Perfecto! Nos vemos el sábado.\n> Llevo la tierra.\n>\n> El plano: vivero <https://maps.example/vivero?x=1&y=2>\n"), "{text}");
    assert!(text.contains("\n>> ¿Te va bien el sábado?\n>>\n>>> El mié"), "{text}");

    draft.with_original = false;
    assert_eq!(plain_text(&write(&draft, &[], Some(GMAIL))), "Vale.");
}

#[test]
fn the_line_before_an_older_letter_is_found_again_in_every_language() {
    for language in Language::ALL {
        speak(language);
        let mut draft = draft("ana@a.example", "Ok.");
        (draft.with_original, draft.answers) = (true, Some(1));
        let sent = write(&draft, &[], Some(GMAIL));
        assert_eq!(read_letter(&sent.raw).text, "Ok.", "{language:?}");
        let text = plain_text(&sent);
        assert!(is_title(text.lines().nth(2).unwrap()), "{text}");
        // One that passes a letter on has all of it.
        (draft.forwards, draft.answers, draft.subject) = (Some(1), None, "Fwd: x".into());
        let read = read_letter(&write(&draft, &[], Some(APPLE)).raw);
        assert!(read.text.contains("Avec plaisir"), "{language:?} {}", read.text);
    }
    speak(Language::English);
}

#[test]
fn a_letter_is_passed_on_with_its_files() {
    let (mut draft, files) = start_forward(&account(), &raw(OUTLOOK));
    assert_eq!((draft.to.as_str(), draft.subject.as_str()), ("", "Fwd: AW: Angebot für März"));
    assert_eq!((draft.files[0].name.as_str(), draft.files[0].size), ("Angebot März.xlsx", 4));
    draft.to = "eva@b.example".into();
    draft.forwards = Some(3);
    let sent = write(&draft, &files, Some(OUTLOOK));
    let text = plain_text(&sent).replace("\r\n", "\n");
    assert!(text.contains("---------- Forwarded message ----------\nFrom: Jonas Weber <jonas.weber@firma.example>\nDate: 2026-12-2"), "{text}");
    assert!(text.contains("\n1. Preis bleibt bei 1.200 €\n2. Lieferung im März\n"), "{text}");
    assert!(!String::from_utf8(sent.raw.clone()).unwrap().contains("In-Reply-To"));
    assert_eq!(all_files(&sent.raw), files);
}

#[test]
fn an_answer_goes_to_the_right_people() {
    let own = ["ben@garden.example".to_string(), "Ben@home.example".into()];
    let start = |head: &str, all: bool| {
        let draft = start_answer(&account(), &own, &raw(&format!("{head}\nSubject: x\n\nx")), all);
        (draft.to, draft.cc)
    };
    let two = |to: &str, cc: &str| (to.to_string(), cc.to_string());
    let list = "From: Ana <ana@a.example>\nReply-To: list@l.example\nTo: ben@home.example, eva@b.example\nCc: ana@a.example";
    assert_eq!(start(list, false), two("list@l.example", ""));
    assert_eq!(start(list, true), two("list@l.example", "eva@b.example, ana@a.example"));
    let same = "From: Ana <ana@a.example>\nReply-To: ana@a.example\nTo: ben@home.example";
    assert_eq!(start(same, true), two("Ana <ana@a.example>", ""));
    let sent = "From: BEN@home.example\nReply-To: ben@garden.example\nTo: Eva <eva@b.example>, ben@home.example\nCc: iria@c.example";
    assert_eq!(start(sent, false), two("Eva <eva@b.example>", ""));
    assert_eq!(start(sent, true), two("Eva <eva@b.example>", "iria@c.example"));
    assert_eq!(
        start("From: ben@home.example\nTo: ben@home.example", true),
        two("ben@home.example", "")
    );
}

#[test]
fn a_subject_has_one_mark() {
    use super::super::subjects::{answer, forward};
    for (subject, answered, forwarded) in [
        ("Plan", "Re: Plan", "Fwd: Plan"),
        ("RE: re: Plan", "Re: Plan", "Fwd: RE: re: Plan"),
        ("AW: Antw: SV: Plan", "Re: Plan", "Fwd: AW: Antw: SV: Plan"),
        ("Re[3]: Plan", "Re: Plan", "Fwd: Re[3]: Plan"),
        ("R: Plan", "Re: Plan", "Fwd: R: Plan"),
        ("WG: Plan", "Re: WG: Plan", "Fwd: Plan"),
        ("RV: TR: Fwd: Plan", "Re: RV: TR: Fwd: Plan", "Fwd: Plan"),
        ("Rust: a plan", "Re: Rust: a plan", "Fwd: Rust: a plan"),
        ("", "Re:", "Fwd:"),
    ] {
        assert_eq!(
            (answer(subject), forward(subject)),
            (answered.into(), forwarded.into()),
            "{subject}"
        );
    }
}

#[test]
fn people_are_read_as_they_are_typed() {
    let line = "\"Diaz, Ana\" <ana@a.example>; Ben <ben@b.example>,, eva@c.example,\n \"O\\\"Neil\" <o@d.example>, ANA@A.example";
    assert_eq!(
        read_people(line).unwrap(),
        [
            person("Diaz, Ana", "ana@a.example"),
            person("Ben", "ben@b.example"),
            person("", "eva@c.example"),
            person("O\"Neil", "o@d.example"),
        ]
    );
    assert_eq!(read_people("a@a.example b@b.example").unwrap().len(), 2);
    assert_eq!(read_people("jürgen@bücher.example").unwrap()[0].address, "jürgen@bücher.example");
    assert_eq!(read_people(" , ").unwrap(), []);
    for (line, part) in [
        ("ana@a.example, Ben", "Ben"),
        ("ben@", "ben@"),
        ("ben@home", "ben@home"),
        ("Ben <ben at b.example>", "Ben <ben at b.example>"),
        ("a@b@c.example", "a@b@c.example"),
        ("\"Ben <ben@b.example>", ""),
    ] {
        let result = read_people(line);
        if part.is_empty() {
            assert_eq!(result.unwrap()[0].address, "ben@b.example", "{line}");
        } else {
            let problem = format!("“{part}” is no address for mail");
            assert_eq!(result.unwrap_err().to_string(), problem);
        }
    }
}

#[test]
fn nobody_can_add_a_header() {
    let evil = "x\r\nBcc: evil@e.example\r\n\r\n<script>";
    let mut draft = draft("ana@a.example", "Hi");
    draft.subject = evil.into();
    let mut account = account();
    account.name = evil.into();
    let files = [MailFile { name: evil.into(), bytes: vec![1] }];
    let id = "id\r\nBcc: evil@e.example";
    let sent = write_letter(&account, &draft, &files, None, NOON, id).unwrap();
    let raw = text(&sent);
    assert!(!raw.lines().any(|it| it.starts_with("Bcc") || it.starts_with("<script")), "{raw}");
    let read = read_letter(&sent.raw);
    assert_eq!(read.letter.subject, "x Bcc: evil@e.example <script>");
    assert_eq!(
        (read.letter.from.address.as_str(), read.letter.files.len()),
        ("ben@garden.example", 1)
    );
    assert!(
        write_letter(
            &account,
            &self::draft("a@a.example\r\nBcc: e@e.example", "x"),
            &[],
            None,
            0,
            "x"
        )
        .is_err()
    );
}

#[test]
fn a_letter_needs_somebody_who_gets_it() {
    let sent = |to: &str| write_letter(&account(), &draft(to, "x"), &[], None, NOON, "x@x.example");
    let problem = sent("").unwrap_err().to_string();
    assert_eq!(problem, "Nobody would get this letter. Write an address in To");
    assert!(sent("ana").unwrap_err().to_string().contains("“ana”"));
    let hidden = Draft { bcc: "ana@a.example".into(), ..draft("", "x") };
    let raw = text(&write(&hidden, &[], None));
    assert!(raw.contains("To: undisclosed-recipients:;\r\n") && !raw.contains("ana@"));
    // The name of a site in the letters of DNS.
    let foreign = sent("Zoë <zoe@bücher.example>").unwrap();
    assert_eq!(foreign.to, ["zoe@xn--bcher-kva.example"]);
    text(&foreign);
}

#[test]
fn long_names_stay_whole() {
    let name = format!("{} – {}.pdf", "información".repeat(6), "größe".repeat(8));
    let files = [MailFile { name: name.clone(), bytes: b"x".to_vec() }];
    let sent = write(&draft("ana@a.example", &"wörd ".repeat(500)), &files, None);
    text(&sent);
    assert_eq!(all_files(&sent.raw)[0].name, name);
    assert_eq!(plain_text(&sent), "wörd ".repeat(500).trim_end());
}
