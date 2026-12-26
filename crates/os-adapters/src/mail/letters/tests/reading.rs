//! Charsets, files and headers of letters that come in.

use super::super::read::{all_files, read_file};
use super::*;

fn in_charset(charset: &str, bytes: &[u8]) -> String {
    let head = format!("Subject: x\r\nContent-Type: text/plain; charset=\"{charset}\"\r\n\r\n");
    let mut raw = head.into_bytes();
    raw.extend(bytes);
    read_letter(&raw).text
}

#[test]
fn every_charset_becomes_text() {
    for (charset, bytes, text) in [
        ("iso-8859-1", &b"Espa\xf1a"[..], "España"),
        ("ISO-8859-15", b"5 \xa4", "5 €"),
        ("windows-1252", b"\x93Hi\x94 5 \x80", "“Hi” 5 €"),
        ("windows-1251", b"\xcf\xf0\xe8\xe2\xe5\xf2", "Привет"),
        ("koi8-r", b"\xf0\xd2\xc9\xd7\xc5\xd4", "Привет"),
        ("iso-2022-jp", b"\x1b$B$3$s$K$A$O\x1b(B", "こんにちは"),
        ("shift_jis", b"\x82\xb1\x82\xf1", "こん"),
        ("gb18030", b"\xc4\xe3\xba\xc3", "你好"),
        ("big5", b"\xa7\x41\xa6\x6e", "你好"),
        ("euc-kr", b"\xbe\xc8\xb3\xe7", "안녕"),
        ("utf-8", "naïve 🎄".as_bytes(), "naïve 🎄"),
        ("no-such-one", b"still here", "still here"),
    ] {
        assert_eq!(in_charset(charset, bytes), text, "{charset}");
    }
}

#[test]
fn a_file_is_where_the_letter_says() {
    let read = read(INVOICE);
    let names: Vec<&str> = read.letter.files.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["AGB.pdf", "Rechnung Nr. 4711 – März.pdf"]);
    assert_eq!(read.letter.files[1].size, 14);
    let file = read_file(&raw(INVOICE), 1).unwrap();
    assert_eq!((file.name.as_str(), &file.bytes[..]), (names[1], &b"%PDF-1.4\n%%EOF"[..]));
    let missing = read_file(&raw(INVOICE), 2).unwrap_err().to_string();
    assert_eq!(missing, "This file is not in the letter");
    // The picture in the text is not counted.
    assert_eq!(read_file(&raw(OUTLOOK), 0).unwrap().bytes, b"PK\x03\x04");
    for sample in SAMPLES {
        let letter = super::read(sample).letter;
        let files = all_files(&raw(sample));
        assert_eq!(files.len(), letter.files.len());
        for (file, known) in files.iter().zip(&letter.files) {
            assert_eq!((&file.name, file.bytes.len() as u64), (&known.name, known.size));
        }
    }
}

#[test]
fn a_picture_that_the_page_does_not_show_is_a_file() {
    let letter = |cid: &str| {
        super::read(&format!(
            "Content-Type: multipart/related; boundary=b\n\n--b\nContent-Type: text/html\n\n\
             <p>Hi <img src=\"cid:{cid}\"></p>\n--b\nContent-Type: image/png\nContent-ID: <a%b@c>\n\n\
             x\n--b--\n"
        ))
    };
    assert!(letter("a%25b@c").letter.files.is_empty());
    assert_eq!(letter("other").letter.files[0].name, "file.png");
}

#[test]
fn names_of_files_are_safe() {
    use super::super::clean::file_name;
    let long = format!("{}.pdf", "é".repeat(400));
    for (name, safe) in [
        ("../../etc/passwd", "passwd"),
        ("C:\\Users\\ben\\bill.pdf", "bill.pdf"),
        (".bashrc", "bashrc"),
        ("...", "file.pdf"),
        ("", "file.pdf"),
        ("a\u{202e}fdp.exe", "afdp.exe"),
        ("bill.pdf      \u{a0}   .exe", "bill.pdf.exe"),
        ("a\0b\r\nc.txt", "ab c.txt"),
        ("what?<is>:this*.txt", "what__is__this_.txt"),
        ("CON.txt", "_CON.txt"),
        ("com1", "_com1"),
        ("company.txt", "company.txt"),
        ("name. ", "name"),
    ] {
        assert_eq!(file_name(name, "application/pdf"), safe, "{name:?}");
    }
    let short = file_name(&long, "application/pdf");
    assert!(short.ends_with("é.pdf") && short.chars().count() == 120);
    let phishing = read(PHISHING);
    assert_eq!(phishing.letter.files[0].name, "fdp.exe");
}

#[test]
fn only_header_lines_are_a_letter_too() {
    let sample = GMAIL.replace("\r\n", "\n");
    let read = read(&sample[..sample.find("\n\n").unwrap() + 1]);
    assert_eq!(read.letter.subject, "Re: Plantas para el balcón");
    assert_eq!((read.text.as_str(), read.letter.parts.len(), read.letter.files.len()), ("", 0, 0));
    assert!(!read.letter.has_original);
    assert_eq!(read_letter(b""), ReadLetter::default());
}

#[test]
fn a_letter_without_a_date_was_written_when_it_came() {
    let received = "Received: from a by b; Thu, 24 Dec 2026 10:20:31 +0100\n";
    let read = |date: &str| super::read(&format!("{received}{date}Subject: x\n\nx")).letter.at_ms;
    assert_eq!(read(""), 1_798_104_031_000);
    assert_eq!(read("Date: soon\n"), 1_798_104_031_000);
    assert_eq!(read("Date: Thu, 24 Dec 2026 10:20:30 +0100\n"), 1_798_104_030_000);
    assert_eq!(read("Date: Wed, 01 Jan 1969 00:00:00 +0000\n"), 0);
}

#[test]
fn marks_that_nobody_sees_are_gone() {
    use super::super::clean::{clean, clean_line};
    assert_eq!(clean("a\u{202e}b\u{2066}c\u{200b}d\u{7}\r\ne\rf"), "abcd\ne\nf");
    // Persian words and families need their joiners.
    assert_eq!(
        clean("می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧 a\u{200d}b"),
        "می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧 ab"
    );
    assert_eq!(clean_line("  a \u{200c}\u{a0}\n b "), "a b");
    let letter =
        read("From: \"Ana\u{202e} \" <ana\u{200b}@a.example>\nSubject: a\u{202e}b\n\nx").letter;
    assert_eq!((letter.from, letter.subject), (person("Ana", "ana@a.example"), "ab".into()));
}

/// The text has its true order on the screen, so these marks do in it what the writer wanted.
#[test]
fn the_text_keeps_its_marks_for_the_direction_and_the_names_do_not() {
    use super::super::clean::{clean, clean_text};
    let head = "From: \"\u{2067}Ana\u{2069}\" <a\u{fe0f}na@a.example>\nSubject: a\u{200f}b\u{61c}\n\
        Content-Type: text/plain; charset=utf-8\n\n";
    let text = "\u{202b}מחיר: ABC-1!\u{202c}\n\n\u{200f}\n\n\u{200f}> old\n\n\u{202a}https://a.example/x\u{202c}";
    let read = read(&format!("{head}{text}"));
    assert_eq!(read.letter.from, person("Ana", "ana@a.example"));
    assert_eq!(read.letter.subject, "ab");
    assert_eq!(
        super::outline(&read.letter.parts),
        [
            "\u{202b}מחיר: ABC-1!\u{202c}",
            "> old",
            "\u{202a}[https://a.example/x](https://a.example/x)\u{202c}"
        ]
    );
    // The search and the list know nothing of them.
    assert!(read.text.starts_with("מחיר: ABC-1!\n") && read.start.starts_with("מחיר: ABC-1!"));
    let page = "<p>\u{200f}</p><p>א \u{202a}<b>ab</b>\u{202c}.</p><p>&zwnj;&rlm;</p>";
    assert_eq!(
        super::outline(&letter("text/html", page).letter.parts),
        ["א *\u{202a}ab\u{202c}*."]
    );
    // Gmail puts them around an address.
    let answer =
        "Yes\n\nOn Mon, 3 Dec 2026 at 10:05, Ana <\u{202a}ana@a.example\u{202c}> wrote:\n\n> No";
    assert!(matches!(
        letter("text/plain", answer).letter.parts.as_slice(),
        [LetterPart::Paragraph { .. }, LetterPart::Quote { .. }]
    ));
    assert_eq!(clean_text("a\u{7}\u{202e}b\u{200b}"), "a\u{202e}b");
    // Forms of Chinese letters and of emoji stay, but not where they are only a trick.
    assert_eq!(clean("葛\u{e0100} ❤\u{fe0f} a\u{e0100}"), "葛\u{e0100} ❤\u{fe0f} a");
}
