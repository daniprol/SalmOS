//! The way to the server, with the real server at its other end. GitHub is a few pages here.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use os_core::checks::{Mark, mark_of};
use os_core::{Check, CheckWish, PackageSource};

use super::*;
use crate::package::github::{Places, hash, read};
use crate::package::website::{page, website};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
/// Beginning with the letter that some editors on Windows put there.
const TRIPS: &str =
    "\u{feff}{ \"id\": \"trips\", \"name\": \"Trips\", \"version\": \"1\", \"about\": \"Plans\" }";

/// The files of `ana/trips`, by their addresses without the name of the server.
fn trips() -> [(String, String); 3] {
    let refs = format!("001e# service=git-upload-pack\n00000153{COMMIT} HEAD\0multi_ack\n");
    [
        ("/ana/trips.git/info/refs?service=git-upload-pack".into(), refs),
        (format!("/ana/trips/{COMMIT}/salmos.json"), TRIPS.into()),
        (format!("/ana/trips/{COMMIT}/app.lua"), "app = {}".into()),
    ]
}

/// The code is typed as soon as somebody has it.
fn github(address: &str) -> Option<String> {
    let page = match address {
        "https://github.com/login/device/code" => json!({
            "device_code": "d", "user_code": "WDJB-MJHT", "expires_in": 900, "interval": 5,
            "verification_uri": "https://github.com/login/device",
        }),
        "https://github.com/login/oauth/access_token" => json!({ "access_token": "t" }),
        "https://api.github.com/user" => json!({ "id": 7, "login": "Ana" }),
        _ => {
            let is_file = |(path, _): &(String, String)| {
                ["https://github.com", "https://raw.githubusercontent.com"]
                    .iter()
                    .any(|site| address.strip_prefix(site) == Some(path))
            };
            return trips().into_iter().find(is_file).map(|(_, text)| text);
        }
    };
    Some(page.to_string())
}

/// A server that knows nobody yet. Returns its address.
fn server(clock: &Arc<AtomicU64>) -> String {
    let (ready, address) = channel();
    let now = clock.clone();
    thread::spawn(move || {
        let outside = os_server::Outside {
            web: Arc::new(|ask| {
                let page = github(&ask.address);
                let page = page.map(|it| if ask.only_hash { hash(it.as_bytes()) } else { it });
                Box::pin(async move { Ok(page) })
            }),
            github_app: "app-1".into(),
            checker: 7,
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
    let (online, card, _) = person_with_browser(server, handle, clock);
    (online, card)
}

/// Also returns the pages that the web browser was asked to show.
fn person_with_browser(
    server: &str,
    handle: &str,
    clock: &Arc<AtomicU64>,
) -> (Online, Card, Arc<Mutex<Vec<String>>>) {
    let pages = Arc::new(Mutex::new(Vec::new()));
    let shown = pages.clone();
    let open_page = move |page: &str| {
        shown.lock().unwrap().push(page.to_string());
        Ok(())
    };
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    let now = clock.clone();
    let connect =
        connect_with(keys, Arc::new(move || now.load(Ordering::Relaxed)), Arc::new(open_page));
    let settings = OnlineSettings { server: server.into(), ..OnlineSettings::default() };
    let online = connect(&settings).unwrap();
    let card = Card { handle: handle.into(), name: handle.into(), ..Card::default() };
    let card = (online.keep_card)(card).unwrap();
    (online, card, pages)
}

fn app_at(repo: &str) -> Publish {
    Publish { repo: repo.into(), files: Vec::new(), at_ms: 0 }
}

#[test]
fn letters_go_from_one_person_to_another() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let server = server(&clock);
    let (ana, ana_card) = person(&server, "ana", &clock);
    let (bob, bob_card) = person(&server, "bob", &clock);
    let bob_is = |github: Option<&str>| {
        Ok(vec![Person { card: bob_card.clone(), github: github.map(String::from) }])
    };
    assert_eq!((ana.find_people)("Bob".into()), bob_is(None));
    assert_eq!((ana.find_people)("nobody & co".into()), Ok(Vec::new()));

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
fn a_deleted_card_takes_its_letters_along() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let server = server(&clock);
    let (ana, _) = person(&server, "ana", &clock);
    let (bob, bob_card) = person(&server, "bob", &clock);
    let letter = || Outgoing { to: bob_card.clone(), text: "When?".into() };
    (ana.send)(letter()).unwrap();
    (bob.delete_card)("bob".into()).unwrap();
    assert_eq!((ana.find_people)("bob".into()), Ok(Vec::new()));
    assert_eq!((bob.receive)(), Ok(Vec::new()));
    assert!((ana.send)(letter()).is_err());
}

#[test]
fn the_marketplace_answers() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let (ana, _, pages) = person_with_browser(&server(&clock), "ana", &clock);
    let search = Search {
        words: "a & b".into(),
        kind: Some(os_core::PackageKind::Theme),
        ..Search::default()
    };
    assert_eq!((ana.find_apps)(search), Ok(Vec::new()));
    let publish = || (ana.publish)(app_at("ana/other")).unwrap_err().to_string();
    assert!(publish().contains("sign in with GitHub first"));
    let waits = (ana.github)(GitHubStep::Begin).unwrap();
    assert!(matches!(waits, GitHubState::Waits { code, .. } if code == "WDJB-MJHT"));
    assert_eq!(*pages.lock().unwrap(), ["https://github.com/login/device"]);
    let known = GitHubState::Known { login: "Ana".into(), can_check: true };
    assert_eq!((ana.github)(GitHubStep::Look), Ok(known));
    assert_eq!((ana.find_people)("ana".into()).unwrap()[0].github.as_deref(), Some("Ana"));
    let problem = publish();
    assert!(problem.contains("no public repository ana/other"), "{problem}");
    assert_eq!((ana.got)("ana/trips".into()), Ok(()));
}

/// The server and this computer read the files in different ways, and have to come to the same fingerprint.
#[test]
fn what_the_server_marks_is_what_this_computer_reads() {
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let server = server(&clock);
    let (ana, _) = person(&server, "ana", &clock);
    let pages = trips().map(|(path, text)| (path, page("200 OK", text.as_bytes())));
    let here = website(pages.into());
    let places = Places { git: here.clone(), files: here.clone(), api: here };
    let (_, source) = read(&Address::read("ana/trips").unwrap(), &places).unwrap();
    let PackageSource::Repo { repo, fingerprint, .. } = &source else { panic!() };

    let (repo, fingerprint) = (repo.clone(), fingerprint.clone());
    let wish = CheckWish { repo, fingerprint, version: "1".into(), is_checked: true, at_ms: 0 };
    let refused = (ana.check)(wish.clone()).unwrap_err().to_string();
    assert!(refused.contains("only the maker of SalmOS"), "{refused}");
    (ana.github)(GitHubStep::Begin).unwrap();
    (ana.github)(GitHubStep::Look).unwrap();
    (ana.check)(wish.clone()).unwrap();
    let checks: Vec<Check> = (ana.checks)(()).unwrap();
    assert_eq!(mark_of(&checks, &source), Some(Mark::Checked(&checks[0])));
    let listing = (ana.publish)(app_at("ana/trips")).unwrap();
    assert_eq!(
        (listing.fingerprint, listing.checked_ms),
        (wish.fingerprint, Some(checks[0].at_ms))
    );
}

/// For a server that is running already, such as the preview on Cloudflare. It takes its two cards away again.
///
/// `SALMOS_SERVER=http://127.0.0.1:8787 cargo test -p os-adapters a_running_server -- --ignored`
#[test]
#[ignore = "needs a running server"]
fn a_running_server_does_its_work() {
    let server = std::env::var("SALMOS_SERVER").unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let clock = Arc::new(AtomicU64::new(now));
    let (ana_handle, bob_handle) = (format!("ana-{now}"), format!("bob-{now}"));
    let (ana, ana_card) = person(&server, &ana_handle, &clock);
    let (bob, bob_card) = person(&server, &bob_handle, &clock);

    let found = (ana.find_people)(bob_handle.clone()).unwrap();
    assert_eq!(found, [Person { card: bob_card.clone(), github: None }]);
    (ana.send)(Outgoing { to: bob_card, text: "When?".into() }).unwrap();
    let letters = (bob.receive)().unwrap();
    assert_eq!(letters.len(), 1);
    assert_eq!((letters[0].from.as_str(), letters[0].text.as_str()), (&*ana_card.key, "When?"));
    (bob.delete_card)(bob_handle.clone()).unwrap();
    assert_eq!((ana.find_people)(bob_handle), Ok(Vec::new()));

    (ana.find_apps)(Search::default()).unwrap();
    (ana.got)("nobody/nothing".into()).unwrap();
    (ana.checks)(()).unwrap();
    let problem = (ana.publish)(app_at("nobody/nothing")).unwrap_err().to_string();
    assert!(problem.contains("sign in with GitHub first"), "{problem}");
    // The server has to reach GitHub for this one.
    if !os_server::GITHUB_APP.is_empty() {
        let waits = (ana.github)(GitHubStep::Begin).unwrap();
        assert!(matches!(waits, GitHubState::Waits { .. }), "{waits:?}");
    }
    (ana.delete_card)(ana_handle).unwrap();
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
