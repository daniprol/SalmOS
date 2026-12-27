//! The way to the server, with the real server at its other end. It has no way to GitHub here.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::thread;

use super::*;

/// A server that knows nobody yet. Returns its address.
fn server(clock: &Arc<AtomicU64>) -> String {
    let (ready, address) = channel();
    let now = clock.clone();
    thread::spawn(move || {
        let outside = os_server::Outside {
            web: Arc::new(|_| Box::pin(async { Ok(None) })),
            clock: Arc::new(move || now.load(Ordering::Relaxed)),
            ..os_server::local::outside(None).unwrap()
        };
        let here = "127.0.0.1:0".parse().unwrap();
        os_server::local::serve(here, outside, |address| ready.send(address).unwrap()).unwrap();
    });
    format!("http://{}", address.recv().unwrap())
}

/// Somebody with a card on this server, and with what they can do there.
fn person(server: &str, handle: &str, clock: &Arc<AtomicU64>) -> (Online, Card) {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    let now = clock.clone();
    let connect = connect(keys, Arc::new(move || now.load(Ordering::Relaxed)));
    let settings = OnlineSettings { server: server.into(), ..OnlineSettings::default() };
    let online = connect(&settings).unwrap();
    let card = Card { handle: handle.into(), name: handle.into(), ..Card::default() };
    let card = (online.keep_card)(card).unwrap();
    (online, card)
}

#[test]
fn letters_go_from_one_person_to_another() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let server = server(&clock);
    let (ana, ana_card) = person(&server, "ana", &clock);
    let (bob, bob_card) = person(&server, "bob", &clock);
    assert_eq!((ana.find_card)("@Bob".into()), Ok(Some(bob_card.clone())));
    assert_eq!((ana.find_card)("nobody".into()), Ok(None));

    for text in ["When?", "Friday"] {
        (ana.send)(Outgoing { to: bob_card.clone(), text: text.into() }).unwrap();
    }
    let letters = (bob.receive)().unwrap();
    let texts: Vec<&str> = letters.iter().map(|letter| letter.text.as_str()).collect();
    assert_eq!(texts, ["When?", "Friday"]);
    assert_eq!(letters[0].from, ana_card.key);
    assert_eq!((bob.receive)(), Ok(Vec::new()));
}

#[test]
fn a_handle_that_is_taken_is_an_error_with_words() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let server = server(&clock);
    person(&server, "ana", &clock);
    let (eve, _) = person(&server, "eve", &clock);
    let card = Card { handle: "ana".into(), ..Card::default() };
    let problem = (eve.keep_card)(card).unwrap_err().to_string();
    assert!(problem.contains("somebody else has this handle"), "{problem}");
}

#[test]
fn the_marketplace_answers() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let (ana, _) = person(&server(&clock), "ana", &clock);
    let search = Search {
        words: "a & b".into(),
        kind: Some(os_core::PackageKind::Theme),
        ..Search::default()
    };
    assert_eq!((ana.find_apps)(search), Ok(Vec::new()));
    let problem = (ana.publish)("ana/trips".into()).unwrap_err().to_string();
    assert!(problem.contains("no public repository ana/trips"), "{problem}");
    assert_eq!((ana.got)("ana/trips".into()), Ok(()));
}

#[test]
fn only_safe_addresses_are_servers() {
    for (text, server) in [
        ("salmos.example", Some("https://salmos.example/")),
        (" https://salmos.example/x/ ", Some("https://salmos.example/x/")),
        ("http://localhost:8787", Some("http://localhost:8787/")),
        ("http://salmos.example", None),
        ("file:///etc/passwd", None),
        ("", None),
    ] {
        assert_eq!(address(text).as_ref().map(Url::as_str), server, "{text}");
    }
}
