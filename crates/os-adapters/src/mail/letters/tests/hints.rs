//! Codes, bills and tickets: found when they are there, and not when they are something else.

use os_core::mail::MailHint;

use super::*;

fn code(subject: &str, text: &str) -> Option<String> {
    let raw = format!(
        "From: a@a.example\nSubject: {subject}\nContent-Type: text/plain; charset=utf-8\n\n{text}"
    );
    match read(&raw).hint {
        Some(MailHint::Code { code }) => Some(code),
        None => None,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_code_is_found_in_every_language() {
    assert_eq!(read(CODE).hint, Some(MailHint::Code { code: "482913".into() }));
    for (text, wanted) in [
        ("Your verification code is 123456.", "123456"),
        ("G-123456 is your verification code.", "G-123456"),
        ("Use this code to sign in:\n\nABC-123\n\nIt works for 10 minutes.", "ABC-123"),
        ("Your sign-in code:\n\n123 456\n\n© 2026 Shop, 28001 Madrid", "123456"),
        ("To log in, enter the code K7P2QX", "K7P2QX"),
        ("One-time passcode: 9081", "9081"),
        ("Tu código de acceso es 4821. Tu pedido 998877 no cambia.", "4821"),
        ("O teu código de verificación:\n\n771203", "771203"),
        ("Votre code de vérification est 55-1234 ? Non : 551234", "551234"),
        ("Voici votre code de connexion\n\n604 211", "604211"),
        ("Il tuo codice di verifica è 334455", "334455"),
        ("Ihr Bestätigungscode lautet: 902211", "902211"),
        ("Anmeldung\n\nIhr Code: 11223344\n\nGültig für 15 Minuten.", "11223344"),
        ("O seu código de segurança é 0042", "0042"),
        ("Your login code\n\n1 2 3 4 5 6", "123456"),
    ] {
        assert_eq!(code("Hello", text).as_deref(), Some(wanted), "{text}");
    }
    assert_eq!(code("123456 is your login code", "Hello Ben").as_deref(), Some("123456"));
}

#[test]
fn other_numbers_are_no_codes() {
    for text in [
        "Your order 123456 is confirmed. Use the promo code SAVE20 next time.",
        "The verification took place in 2026. Your code of conduct: see 2026 edition.",
        "Please confirm the invoice 445566 over 1200 EUR.",
        "Confirm your visit: the door code will follow. Call +34 900 123 456 or 900 123 456.",
        "Please verify the zip code 28001 of your address.",
        "Verifique su código postal: 28001",
        "I fixed the source code, see line 4711. Can you confirm?",
        "Your code is 123456 or 654321, please verify which one.",
        "Meet at 12:30, room 1204. Please confirm.",
        "The code costs $4500 and login works again.",
        "Hi, 123456 people use our app.",
    ] {
        assert_eq!(code("Hello", text), None, "{text}");
    }
    assert_eq!(code("Re: Login", "Your login code is 123456"), None);
    assert_eq!(code("Login", &format!("Your code is 123456. {}", "Text. ".repeat(2000))), None);
}

#[test]
fn a_bill_or_a_ticket_is_found_by_its_name() {
    let name = "Rechnung Nr. 4711 – März.pdf".to_string();
    assert_eq!(read(INVOICE).hint, Some(MailHint::File { letter: 0, file: 1, name }));
    let hint = |subject: &str, files: &[&str]| {
        let mut raw = format!("Subject: {subject}\nContent-Type: multipart/mixed; boundary=b\n\n");
        for name in files {
            raw += &format!("--b\nContent-Type: application/pdf; name=\"{name}\"\n\n%PDF\n");
        }
        match read(&(raw + "--b--\n")).hint {
            Some(MailHint::File { name, .. }) => Some(name),
            _ => None,
        }
    };
    for name in ["invoice_0042.pdf", "BoardingPass-MAD.pdf", "Factura2026-12.pdf", "fattura.PDF"] {
        assert_eq!(hint("Hi", &["menu.pdf", name]).as_deref(), Some(name));
    }
    assert_eq!(hint("Votre facture", &["doc123.pdf"]).as_deref(), Some("doc123.pdf"));
    assert_eq!(hint("Votre facture", &["a.pdf", "b.pdf"]), None);
    assert_eq!(hint("Holiday", &["ticketing-report.pdf"]), None);
    assert_eq!(hint("Your invoice", &["terms.pdf"]), None);
    assert_eq!(hint("[Ticket 12] Printer", &["photo.pdf"]), None);
}

#[test]
fn an_invitation_comes_first() {
    assert_eq!(read(GOOGLE_INVITE).hint, Some(MailHint::Invite { letter: 0 }));
    let cancelled = GOOGLE_INVITE.replace("METHOD:REQUEST", "METHOD:CANCEL");
    assert_eq!(read(&cancelled).hint, None);
}
