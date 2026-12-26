//! Microsoft: a page in the web browser, and tokens that change.

use std::sync::Mutex;
use std::thread;

use os_core::mail::{MailAccount, MailSignIn};
use os_core::mail_key;
use serde_json::json;

use super::NOW;
use crate::gateway::tests::server::serve;
use crate::mail::sign_in::Tokens;
use crate::mail::trouble::Trouble;
use crate::secrets::Keys;

fn account(client: &str) -> MailAccount {
    MailAccount {
        id: "ana".into(),
        address: "ana@outlook.example".into(),
        client: client.into(),
        sign_in: MailSignIn::Microsoft,
        ..MailAccount::default()
    }
}

#[test]
fn a_sign_in_keeps_the_newest_token_and_says_no_secret() {
    let folder = tempfile::tempdir().unwrap();
    let keys = std::sync::Arc::new(Keys::in_file(folder.path().join("keys.json")));
    // Longer than a keyring takes in one piece.
    let long = "r".repeat(3000);
    let (url, server) = serve(vec![
        ("200 OK", json!({ "access_token": "a1", "refresh_token": long, "expires_in": 3600 })),
        ("200 OK", json!({ "access_token": "a2", "refresh_token": "short", "expires_in": 3600 })),
        ("400 Bad Request", json!({ "error": "invalid_grant" })),
    ]);
    let tokens = Tokens::new(keys.clone(), url);
    let seen = Mutex::new(String::new());
    let open = |page: &str| {
        *seen.lock().unwrap() = page.to_string();
        let page = url::Url::parse(page).unwrap();
        let field = |name: &str| {
            page.query_pairs().find(|(known, _)| known == name).unwrap().1.into_owned()
        };
        let back = field("redirect_uri").replace("localhost", "127.0.0.1");
        assert!(field("redirect_uri").starts_with("http://localhost:"));
        let address = format!("{back}/?code=c0de&state={}", field("state"));
        thread::spawn(move || ureq::get(&address).call());
        Ok(())
    };
    assert!(
        tokens
            .sign_in(&account(""), &open)
            .unwrap_err()
            .to_string()
            .contains("entra.microsoft.com")
    );
    tokens.sign_in(&account("my-client"), &open).unwrap();
    let page = seen.lock().unwrap().clone();
    assert!(
        page.contains("client_id=my-client") && page.contains("IMAP.AccessAsUser.All"),
        "{page}"
    );
    assert!(page.contains("code_challenge_method=S256") && page.contains("offline_access"));
    assert_eq!(keys.names().unwrap(), ["mail.ana", "mail.ana.2", "mail.ana.3"]);

    assert_eq!(tokens.token(&account("my-client"), NOW).unwrap(), "a2");
    assert_eq!(tokens.token(&account("my-client"), NOW + 1000).unwrap(), "a2");
    let kept = keys.read(&mail_key("ana")).unwrap().unwrap();
    assert_eq!(kept, r#"{"refresh_token":"short"}"#);
    assert_eq!(keys.names().unwrap(), ["mail.ana"]);
    // After an hour the sign-in is over.
    let refused = tokens.token(&account("my-client"), NOW + 3_600_000).unwrap_err();
    assert!(matches!(&refused, Trouble::Refused(text) if text.contains("sign in again")));

    let asked = server.join().unwrap();
    assert!(
        asked[0].text.contains("grant_type=authorization_code")
            && asked[0].text.contains("code=c0de")
    );
    assert!(!asked[0].text.contains("client_secret"), "{}", asked[0].text);
    assert!(asked[1].text.contains(&long));
    assert!(asked[2].text.contains("refresh_token=short"));
}
