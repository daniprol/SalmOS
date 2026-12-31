//! Connecting an account in Mail, changing it, and saying goodbye to it.

use os_core::MailAction;
use os_core::mail::{MailAccount, MailNews, MailSecurity, MailState};

use super::mail_post::*;
use super::*;
use crate::runtime::test_app::SharedStore;

const ADDRESS: &str = "me@home.example";
const PASSWORD: &str = "tulip-Harbor-93";
/// The line for the password. Its name begins with that of the message that the OS takes.
const KEY_LINE: &str = "os.secret:mail.me-home-example";

fn new_start() -> Post {
    first_start(&SharedStore::default(), None)
}

impl Post {
    fn type_address(&mut self, address: &str) {
        self.write("address", address);
        self.click("connect");
    }

    fn type_password(&mut self) {
        self.act(KEY_LINE, Interaction::Submit(PASSWORD.into()));
    }

    fn accounts_page(&mut self) {
        self.choose("menu", "Accounts");
    }

    /// The accounts that the engine should try.
    fn tried(&mut self) -> Vec<MailAccount> {
        let account = |action| match action {
            MailAction::AddAccount { account } => Some(account),
            _ => None,
        };
        self.asked().into_iter().filter_map(account).collect()
    }
}

#[test]
fn the_first_start_asks_for_an_address() {
    let mut post = new_start();
    post.sees("Connect your mail");
    assert!(post.has("address") && post.has("connect"));
    for widget in ["write", "place", "cancel", "incoming_host", KEY_LINE] {
        assert!(!post.has(widget), "{widget} is of no use yet");
    }
    post.asked();
    for address in ["", "me", "me@home", "me @home.example"] {
        post.type_address(address);
        post.sees("Write your whole address");
        assert_eq!(post.asked(), [], "{address}");
    }
}

#[test]
fn a_known_address_needs_only_the_password() {
    let mut post = new_start();
    post.write("account_name", "Dani");
    post.type_address(" me@home.example ");
    assert!(post.asked().contains(&MailAction::FindServers { address: ADDRESS.into() }));
    assert!(!post.has("incoming_host"), "nobody has to know what that is");
    post.click("connect");
    post.sees("Type your password in its field");
    assert_eq!(post.tried(), []);

    post.type_password();
    let tried = post.tried();
    assert_eq!((tried.len(), tried[0].name.as_str()), (1, "Dani"));
    assert_eq!(tried[0].incoming.host, "imap.home.example");
    post.sees("me@home.example is connected");
    assert!(post.has("write") && post.has("place"));
}

#[test]
fn the_password_goes_to_the_keyring_and_nothing_of_the_page_into_the_log() {
    let store = SharedStore::default();
    let mut post = first_start(&store, None);
    post.write("account_name", "Dani Petrowa");
    post.type_address(ADDRESS);
    post.click("servers");
    post.write("login", "petrowa-login");
    post.write("incoming_host", "imap.hidden.example");
    post.type_password();
    post.click("connect");
    assert_eq!(post.office().keys, [("mail.me-home-example".into(), PASSWORD.into())]);
    assert!(!format!("{:?}", post.asked()).contains(PASSWORD), "the engine reads it itself");
    assert!(!post.text().contains(PASSWORD));
    let seen = post.desk.os.inspect(MAIL).unwrap().to_string();
    assert!(!seen.contains(PASSWORD) && !seen.contains("petrowa-login"), "{seen}");
    for words in [PASSWORD, ADDRESS, "Petrowa", "petrowa-login", "imap.hidden"] {
        assert!(!store.stored().contains(words), "{words} in {}", store.stored());
    }
}

#[test]
fn servers_that_nobody_knows_are_on_the_page() {
    let mut post = new_start();
    post.type_address("me@far.example");
    assert_eq!(post.value("incoming_host"), "imap.guess.example");
    assert_eq!(
        (post.value("incoming_port"), post.value("outgoing_port")),
        ("993".into(), "465".into())
    );
    post.write("incoming_host", "mail.far.example");
    post.write("incoming_port", "1x3");
    post.act("incoming_security", Interaction::Pick(1));
    let key = "os.secret:mail.me-far-example";
    post.act(key, Interaction::Submit(PASSWORD.into()));
    post.click("connect");
    post.sees("A port is a number");
    assert_eq!(post.tried(), []);

    post.write("incoming_port", "143");
    post.click("connect");
    let incoming = post.tried().remove(0).incoming;
    assert_eq!((incoming.host.as_str(), incoming.port), ("mail.far.example", 143));
    assert_eq!(incoming.security, MailSecurity::StartTls);
}

#[test]
fn a_server_that_says_no_leaves_the_person_on_the_page() {
    let mut post = new_start();
    post.type_address(ADDRESS);
    post.office().fails.push("add_account");
    post.type_password();
    post.sees("The disk is full");
    assert!(post.has(KEY_LINE), "they can try another one");
    post.click("connect");
    post.sees("is connected");
}

#[test]
fn servers_for_an_address_that_the_person_changed_are_not_taken() {
    let mut post = new_start();
    post.hold("find_servers");
    post.type_address(ADDRESS);
    post.write("address", "me@far.example");
    post.let_all_go();
    assert_eq!(post.value("address"), "me@far.example");
    assert!(!post.has(KEY_LINE), "a password would go to the wrong servers");
}

#[test]
fn a_password_without_an_account_is_forgotten() {
    let mut post = post();
    post.accounts_page();
    post.click("add_account");
    post.type_address("me@far.example");
    post.act("os.secret:mail.me-far-example", Interaction::Submit(PASSWORD.into()));
    post.click("cancel");
    let last = post.office().keys.last().cloned().unwrap();
    assert_eq!(last, ("mail.me-far-example".into(), String::new()));
    assert_eq!(post.subjects().len(), 2, "back to the letters");
}

#[test]
fn a_name_and_a_signature_are_saved_with_the_button() {
    let mut post = post();
    post.accounts_page();
    post.write("account_name", "Dani");
    post.write("signature", "Bye, Dani");
    post.asked();
    post.click("save_account");
    let [MailAction::ChangeAccount { account }] = &post.did()[..] else { panic!() };
    assert_eq!((account.name.as_str(), account.signature.as_str()), ("Dani", "Bye, Dani"));
    assert_eq!((account.days, account.address.as_str()), (90, ADDRESS));
}

#[test]
fn an_account_goes_away_after_a_question_and_with_its_password() {
    let mut post = post();
    post.accounts_page();
    post.click("remove");
    post.sees("Nothing changes on the server");
    post.click("remove");
    assert!(!post.has("remove_yes"));
    post.click("remove");
    assert_eq!(post.did(), []);
    post.click("remove_yes");
    let account = "me-home-example".to_string();
    assert_eq!(post.did(), [MailAction::RemoveAccount { account }]);
    assert_eq!(post.office().keys, [("mail.me-home-example".into(), String::new())]);
    post.sees("Connect your mail");
}

#[test]
fn the_page_says_when_an_account_needs_the_person() {
    let mut post = post();
    let problem = "wrong password".to_string();
    post.office().accounts[0].state = MailState::Refused { problem };
    post.news(MailNews::Accounts);
    post.sees("the sign-in doesn't work anymore (wrong password)");
    post.accounts_page();
    post.click("sign_in_again");
    post.sees("Sign in to me@home.example");
    post.type_password();
    assert_eq!(post.tried().len(), 1);
}

#[test]
fn a_guest_can_not_connect_or_change_an_account() {
    let mut first = new_start();
    for (msg_type, value) in [("address", "eva@evil.example"), ("connect", "")] {
        first.guest(msg_type, json!({ "value": value }));
        assert!(first.error().contains("Only the person at this computer can do that"));
    }
    assert!(!first.text().contains("evil"));

    let mut post = post();
    post.accounts_page();
    post.asked();
    for msg_type in
        ["signature", "save_account", "remove", "remove_yes", "sign_in_again", "add_account"]
    {
        post.guest(msg_type, json!({ "value": "from eva" }));
        assert!(post.error().contains("Only the person at this computer can do that"));
    }
    post.agent("remove_yes", json!({}));
    assert!(post.has("signature") && !post.text().contains("from eva"));
    assert_eq!(post.asked(), []);

    let key = json!({ "arg": "mail.me-home-example", "value": "x" });
    for actor in [crate::harness::agent(), Actor::Remote("eva".into())] {
        assert!(
            post.desk.os.dispatch(Message::new(actor, MAIL, "os.secret", key.clone())).is_err()
        );
    }
    assert!(post.office().keys.is_empty());
}

#[test]
fn with_servers_to_fill_in_the_password_is_only_the_last_step_after_connect() {
    let mut post = new_start();
    post.type_address(ADDRESS);
    post.click("servers");
    post.asked();
    post.type_password();
    post.sees("Your password is saved in");
    assert_eq!(post.tried(), [], "the servers may still be wrong");
    post.act(KEY_LINE, Interaction::Submit(String::new()));
    post.click("connect");
    assert_eq!(post.tried(), []);
    post.type_password();
    assert_eq!(post.tried().len(), 1, "they wanted to connect before");
}
