//! Letters that are broken, or made to break something.

use os_core::mail::MailAccount;

use super::super::original::original_page;
use super::super::read::all_files;
use super::super::write::{answer_invite, start_answer, start_forward};
use super::*;

/// Everything that takes a letter from outside.
fn try_all(raw: &[u8]) {
    let read = read_letter(raw);
    assert_eq!(all_files(raw).len(), read.letter.files.len());
    original_page(raw, true);
    let account = MailAccount { address: "a@a.example".into(), ..Default::default() };
    start_answer(&account, &[], raw, true);
    start_forward(&account, raw);
    let _ = answer_invite(&account, raw, os_core::mail::Reply::Yes, 0, "x");
}

#[test]
fn a_broken_letter_shows_what_is_left() {
    let read = read(BROKEN);
    assert_eq!(read.letter.from.address, "roto@averiado.example");
    assert!(read.letter.subject.starts_with("Hola ñ"), "{}", read.letter.subject);
    assert!(read.text.starts_with("Hola ñu"), "{}", read.text);
    assert!(
        read.text.contains("esto no cierra") && read.text.contains("Uno · Dos\nTres"),
        "{}",
        read.text
    );
    assert_eq!(read.letter.at_ms, 0);
}

#[test]
fn a_letter_that_was_cut_off_breaks_nothing() {
    for sample in SAMPLES {
        let raw = raw(sample);
        for end in (0..raw.len()).step_by(raw.len() / 60 + 1) {
            try_all(&raw[..end]);
        }
    }
}

#[test]
fn wrong_bits_break_nothing() {
    // The same numbers every time (xorshift).
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % limit as u64).unwrap()
    };
    for sample in SAMPLES {
        let raw = raw(sample);
        for round in 0..50 {
            let mut raw = raw.clone();
            for _ in 0..=round {
                let place = random(raw.len());
                raw[place] ^= 1 << random(8);
            }
            try_all(&raw);
        }
    }
}

#[test]
fn bombs_end_soon() {
    let page = |html: String| format!("Content-Type: text/html\n\n{html}").into_bytes();
    let deep = |tag: &str| page(tag.repeat(100_000));
    let attributes: String = (0..200_000).map(|it| format!("a{it} ")).collect();
    let boundaries: String = (0..3000)
        .map(|it| format!("Content-Type: multipart/mixed; boundary=b{it}\n\n--b{it}\n"))
        .collect();
    let calendar = format!("BEGIN:VCALENDAR\nMETHOD:REQUEST\n{}", "BEGIN:VEVENT\n".repeat(100_000));
    for raw in [
        deep("<div>"),
        deep("<blockquote>"),
        deep("<table><tr><td>"),
        deep("<ul><li>"),
        deep("<b><a href=x>"),
        deep("<svg><p>"),
        page(format!("<p {attributes}>x</p>")),
        page(format!("<style>{}</style>x", "a{".repeat(100_000))),
        page(format!("<p style=\"{}\">x</p>", "calc(".repeat(100_000))),
        page(format!("<img srcset=\"{}\">", "a.png 1x,".repeat(100_000))),
        page(format!("<style>{}</style>x", "@media x{.a{display:none}".repeat(20_000))),
        boundaries.into_bytes(),
        "--b\nContent-Type: text/plain\n\nx\n".repeat(50_000).into_bytes(),
        format!("Content-Type: text/calendar\n\n{calendar}").into_bytes(),
        format!("Subject: x\n\n{}", ">".repeat(100_000)).into_bytes(),
        format!("Subject: x\n\n{}", "> ".repeat(100_000)).into_bytes(),
        format!("Subject: x\n\n{}", "On 1 wrote:\n".repeat(20_000)).into_bytes(),
        format!("Subject: x\n\n{}", "www.".repeat(100_000)).into_bytes(),
        format!("Subject: x\n\n{}", "a@".repeat(100_000)).into_bytes(),
        format!("Subject: x\n\n{}", "- a\n".repeat(20_000)).into_bytes(),
        format!("Subject: x\n\nhttp://a.example/{}", ")".repeat(100_000)).into_bytes(),
        format!("To: {}\n\nx", "a@a.example,".repeat(30_000)).into_bytes(),
        format!("References: {}\n\nx", "<a@a.example> ".repeat(30_000)).into_bytes(),
    ] {
        let start = std::time::Instant::now();
        let title = String::from_utf8_lossy(&raw[..raw.len().min(60)]).into_owned();
        try_all(&raw);
        // Much more than it needs, also for a slow computer.
        assert!(start.elapsed().as_secs() < 60, "{title}");
        eprintln!("{:?} {title:?}", start.elapsed());
    }
}
