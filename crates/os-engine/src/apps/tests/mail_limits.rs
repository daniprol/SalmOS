//! What only the person can do in Mail, whichever way an agent tries it.

use os_core::mail::{Draft, Invite, LetterFile, Reply, Unsubscribe};
use os_core::{Capability, Command, MailAction};

use super::mail_agents::{MODES, tell, with_agent};
use super::mail_office::*;
use super::mail_post::*;
use super::*;
use crate::harness::agent;

/// All that only the person may do, as their clicks say it.
fn clicks() -> Vec<(&'static str, Value)> {
    vec![
        ("send", json!({})),
        ("send_later", json!({ "index": 0 })),
        ("invite", json!({ "arg": "1.0" })),
        ("more", json!({ "index": 2 })),
        ("original", json!({ "arg": "1" })),
        ("pictures", json!({ "arg": "1" })),
        ("link", json!({ "arg": "1.0" })),
        ("open_file", json!({ "arg": "1.0" })),
        ("letters", json!({ "key": "e" })),
    ]
}

impl Post {
    /// The person reads an invitation from a mailing list, and has an answer that could leave.
    fn everything_is_open(&mut self) {
        let mut office = self.office();
        let letter = office.letter(1);
        letter.parts.push(link_part("Shop", "https://shop.example"));
        letter.unsubscribe = Some(Unsubscribe::Now { site: "shop.example".into() });
        (letter.has_original, letter.outside_pictures) = (true, 2);
        letter.files = vec![LetterFile { name: "a.zip".into(), kind: String::new(), size: 5 }];
        letter.invite =
            Some(Invite { title: "Sale".into(), organizer: ana(), ..Invite::default() });
        drop(office);
        self.open(0);
        assert_eq!(self.desk.items(MAIL, "more")[2], "Unsubscribe");
        self.key("r");
        self.write("body", "Yes, with pleasure");
        self.asked();
    }

    /// Nothing of it happened, and nobody was asked.
    #[track_caller]
    fn nothing_happened(&mut self, what: &str) {
        self.wait();
        let asked: Vec<MailAction> = self.asked();
        let is_original = |it: &MailAction| matches!(it, MailAction::Original { .. });
        assert!(asked.iter().all(|it| it.only_reads() && !is_original(it)), "{what}: {asked:?}");
        assert_eq!(self.question(), None, "{what}");
        assert_eq!(self.desk.os.desktop().windows.len(), 1, "{what}");
        assert_eq!(self.value("body"), "Yes, with pleasure", "{what}");
    }

    /// The app got it as something that an agent wants.
    #[track_caller]
    fn was_refused(&mut self, what: &str) {
        self.nothing_happened(what);
        assert!(self.error().contains("here an agent can only send"), "{what}");
        self.click("os.dismiss_error");
    }
}

#[test]
fn the_same_clicks_of_the_person_do_something() {
    for (name, payload) in clicks() {
        let mut post = post();
        post.everything_is_open();
        post.send_as(Actor::Human, name, payload);
        let asked = post.asked();
        let is_done = asked.iter().any(|it| !it.only_reads() || name == "original");
        assert!(is_done || post.desk.os.desktop().windows.len() == 2, "{name}: {asked:?}");
    }
}

#[test]
fn an_agent_can_not_send_or_answer_or_leave_in_any_mode() {
    for mode in MODES {
        let calls = clicks().into_iter().map(|(name, payload)| tell(name, payload)).collect();
        let (mut post, told) = with_agent(calls);
        post.everything_is_open();
        post.mode(mode);
        post.ask("do it all");
        post.nothing_happened("as a message");
        assert!(told().contains("`mail` has no message `send`"));
        for (name, payload) in clicks() {
            post.agent(name, payload);
            post.was_refused(name);
        }
    }
}

#[test]
fn no_way_around_makes_a_click_of_an_agent_one_of_the_person() {
    const APP: &str = "app = { title = 'Game', capabilities = { 'desktop' } }
        function init() return {} end
        function update(m, msg) return m, { cmd.send(msg.arg, {}, 'mail') } end
        function view(m) return Window('Game', { Button { id = 'go:send', label = 'Play' } }) end";
    for mode in MODES {
        let mut post = post();
        post.everything_is_open();
        post.mode(mode);
        for (name, payload) in clicks() {
            let (msg_type, words) = (name.to_string(), payload.clone());
            let later = Command::Schedule { delay_ms: 1000, msg_type, payload: words };
            post.desk.os.request(agent(), MAIL, later, &[]).unwrap();
            assert!(!post.has("os.dismiss_error"));
            post.desk.pause(2000);
            post.was_refused(name);

            let message = json!({ "msg_type": name, "payload": payload });
            let open = json!({ "app": MAIL, "message": message });
            let _ = post.desk.os.dispatch(Message::new(agent(), "desktop", "os.open", open));
            post.was_refused(name);

            // The person saw only a few words of the idea.
            post.desk.os.offer_idea(MAIL, name, payload);
            let accept = Message::new(Actor::Human, MAIL, "os.accept_idea", json!({ "index": 0 }));
            post.desk.os.dispatch(accept).unwrap();
            post.wait();
            post.was_refused(name);
        }
        post.desk.os.open_app_from_source(agent(), "game", APP).unwrap();
        post.desk.click("game", "go:send");
        post.wait();
        post.desk.os.dispatch(Message::new(Actor::Human, "game", "os.close", json!({}))).unwrap();
        post.was_refused("by the code of an agent");
    }
}

#[test]
fn the_gate_refuses_what_leaves_also_without_the_app() {
    let draft = Draft { to: "ana@example.org".into(), ..Draft::default() };
    let actions = [
        MailAction::Send { draft, at_ms: 0 },
        MailAction::AnswerInvite { letter: 1, reply: Reply::Yes },
        MailAction::Unsubscribe { letter: 1 },
        MailAction::Original { letter: 1, width: 640, pictures: true },
        MailAction::RemoveAccount { account: "me-home-example".into() },
    ];
    for mode in MODES {
        let mut post = post();
        post.mode(mode);
        for action in &actions {
            let command = Command::Mail { action: action.clone() };
            post.desk.os.request(agent(), MAIL, command, &[Capability::Mail]).unwrap();
            let results = post.desk.os.take_results();
            assert!(results.iter().all(|(_, it)| !it.ok) && results.len() == 1, "{results:?}");
            assert_eq!((post.asked(), post.question()), (vec![], None));
        }
    }
}
