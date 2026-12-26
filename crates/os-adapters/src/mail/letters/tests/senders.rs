//! Warnings about the sender, and how to leave a list.

use os_core::mail::{LetterWarning, Unsubscribe};

use super::*;

fn warnings(head: &str) -> Vec<LetterWarning> {
    read(&format!("{head}\nSubject: x\n\nx")).letter.warnings
}

#[test]
fn a_letter_that_plays_a_trick_has_warnings() {
    let read = read(PHISHING);
    assert_eq!(
        read.letter.warnings,
        [
            LetterWarning::OtherSender {
                shown: "seguridad@banco.example".into(),
                real: "aviso@correo-raro.example".into()
            },
            LetterWarning::NotFromDomain { domain: "banco.example".into() },
            LetterWarning::OtherReply { address: "recuperar@otro-sitio.example".into() },
        ]
    );
    let text = read.text;
    assert!(
        text.contains("Su cuenta está bloqueada. Entre aquí o en www.banco.example."),
        "{text}"
    );
    assert!(!text.contains("svg") && !text.contains("PIN"), "{text}");
}

#[test]
fn ordinary_senders_have_none() {
    for head in [
        "From: Ana <ana@a.example>",
        "From: \"ana@a.example\" <ANA@a.example>",
        "From: Ana @ work <ana@a.example>",
        "From: Ana <ana@a.example>\nReply-To: help@mail.a.example",
        "From: Shop <a@news.shop.co.uk>\nReply-To: b@shop.co.uk",
        "From: Ana <ana@a.example>\nReply-To: list@lists.example\nList-Id: <l.lists.example>",
        "From: Ana <ana@a.example>\nAuthentication-Results: x; spf=fail; dmarc=pass",
        "From: Ana <ana@a.example>\nAuthentication-Results: x; dmarc=none (dmarc=fail)",
    ] {
        assert_eq!(warnings(head), [], "{head}");
    }
    let other = warnings("From: A <a@one.co.uk>\nReply-To: b@two.co.uk");
    assert_eq!(other, [LetterWarning::OtherReply { address: "b@two.co.uk".into() }]);
    let second = "Authentication-Results: x; dmarc=pass\nAuthentication-Results: y; dmarc=fail";
    assert_eq!(warnings(&format!("From: a@a.example\n{second}")), []);
    let failed =
        warnings("From: a@a.example\nAuthentication-Results: x;\n\tdmarc=fail action=none");
    assert_eq!(failed, [LetterWarning::NotFromDomain { domain: "a.example".into() }]);
}

#[test]
fn a_list_says_how_to_leave_it() {
    let newsletter = read(NEWSLETTER);
    let site = "news.tienda.example".to_string();
    assert_eq!(newsletter.letter.unsubscribe, Some(Unsubscribe::Now { site }));
    let now = "https://news.tienda.example/baja?u=42&t=abc";
    assert_eq!(newsletter.unsubscribe_now.as_deref(), Some(now));

    let leave = |list: &str| read(&format!("List-Unsubscribe: {list}\nSubject: x\n\nx"));
    let letter = leave("<https://a.example/x>, <mailto:out+1@a.example?subject=leave%20me>");
    let address = "out+1@a.example".to_string();
    assert_eq!(letter.letter.unsubscribe, Some(Unsubscribe::Letter { address }));
    assert_eq!((letter.unsubscribe_now, letter.unsubscribe_subject.as_str()), (None, "leave me"));
    assert!(letter.is_bulk);
    let page = leave("<http://a.example/x>\nList-Unsubscribe-Post: List-Unsubscribe=One-Click");
    let url = "http://a.example/x".to_string();
    assert_eq!(page.letter.unsubscribe, Some(Unsubscribe::Page { url }));
    assert_eq!(page.unsubscribe_now, None);
    assert_eq!(leave("<javascript:x()>, <mailto:nobody>").letter.unsubscribe, None);
}

#[test]
fn machines_are_known() {
    let is_bulk = |head: &str| read(&format!("{head}\nSubject: x\n\nx")).is_bulk;
    assert!(is_bulk("From: No Reply <no-reply@a.example>"));
    assert!(is_bulk("From: a@a.example\nPrecedence: bulk"));
    assert!(is_bulk("From: a@a.example\nAuto-Submitted: auto-replied"));
    assert!(!is_bulk("From: noah@a.example\nAuto-Submitted: no"));
}
