//! What stays private in SalmIRC, and what the agent and guests can do there.

use super::chat::{CHAT, Talk, first_start, talk, talk_with};
use super::*;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;
use os_core::{Mode, ToolCall};

const WORDS: &str = "nobody else may know";
const PATIENCE: Duration = Duration::from_secs(20);

impl Talk {
    fn agent(&mut self, msg_type: &str, room: &str, text: &str) {
        let payload = json!({ "network": "libera", "room": room, "text": text });
        self.desk.os.dispatch(Message::new(agent(), CHAT, msg_type, payload)).unwrap();
    }

    fn question(&mut self) -> Option<String> {
        match self.desk.os.desktop().questions.into_iter().next()? {
            UiNode::Permission { action, detail, .. } => Some(format!("{action}: {detail}")),
            _ => None,
        }
    }

    fn error(&mut self) -> String {
        let window = self.desk.window(CHAT);
        assert!(window.find("os.dismiss_error").is_some(), "no error");
        serde_json::to_string(&window).unwrap()
    }

    /// The person lets the agent read in the conversation on the screen.
    fn let_agent_in(&mut self) {
        self.desk.click(CHAT, "agent");
        self.desk.click(CHAT, "agent_yes");
    }
}

fn brain() -> Option<Box<dyn Brain>> {
    Some(Box::new(MockBrain::new(Vec::new())))
}

#[test]
fn no_word_is_stored() {
    let store = SharedStore::default();
    let mut talk = talk_with(&store, None);
    talk.lines(&[&format!(":ana!a@b PRIVMSG dani :{WORDS}")]);
    talk.desk.act(CHAT, "pick", Interaction::Pick(2));
    talk.desk.write(CHAT, "say", WORDS);
    talk.say(WORDS);
    talk.say(&format!("/msg bea {WORDS}"));
    assert!(talk.desk.text(CHAT).contains(WORDS));
    talk.desk.os.settle().unwrap();
    assert!(!store.stored().contains(WORDS), "{}", store.stored());
    talk.desk.open("history");
    assert!(!talk.desk.text("history").contains(WORDS));
}

#[test]
fn the_agent_is_blind_until_the_person_lets_it_in() {
    let mut talk = talk_with(&SharedStore::default(), brain());
    talk.lines(&[
        &format!(":ana!a@b PRIVMSG dani :{WORDS}"),
        ":bea!a@b PRIVMSG #salmos :fish is on",
    ]);
    let seen = talk.desk.os.inspect(CHAT).unwrap().to_string();
    assert!(!seen.contains(WORDS) && !seen.contains("fish") && !seen.contains("ana"), "{seen}");
    talk.agent("write", "ana", "hello");
    assert!(talk.error().contains("the agent is not switched on in ana"));
    talk.agent("agent", "#salmos", "");
    talk.agent("agent_yes", "#salmos", "");

    talk.desk.click(CHAT, "agent");
    let asked = talk.desk.text(CHAT);
    assert!(asked.contains("the operators of the channel have agreed"), "{asked}");
    talk.desk.click(CHAT, "agent_no");
    assert!(!talk.desk.os.inspect(CHAT).unwrap().to_string().contains("fish"));

    talk.let_agent_in();
    let seen = talk.desk.os.inspect(CHAT).unwrap().to_string();
    assert!(seen.contains("fish is on") && !seen.contains(WORDS), "only this one: {seen}");
    talk.desk.click(CHAT, "agent");
    assert!(!talk.desk.os.inspect(CHAT).unwrap().to_string().contains("fish"));
}

#[test]
fn the_agent_asks_for_every_message_in_every_mode() {
    for mode in [Mode::Ask, Mode::Auto, Mode::Yolo] {
        let write = |text: &str| ToolCall::SendMessage {
            window_id: CHAT.into(),
            msg_type: "write".into(),
            payload: json!({ "network": "libera", "room": "#salmos", "text": text }),
        };
        let brain = MockBrain::new(vec![vec![write("one"), write("two")]]);
        let mut talk = talk_with(&SharedStore::default(), Some(Box::new(brain)));
        talk.let_agent_in();
        talk.desk.os("os.mode", json!({ "mode": mode, "understood": true }));
        talk.desk.os("os.ask", json!({ "prompt": "say something" }));
        assert!(talk.desk.os.run_until_idle(PATIENCE));
        let question = talk.question().unwrap();
        assert!(question.contains("[AI] one") && question.contains("#salmos"), "{question}");
        assert!(talk.heard().is_empty());
        talk.desk.answer("os.permit");
        assert!(talk.desk.os.run_until_idle(PATIENCE));
        assert_eq!(talk.heard(), ["PRIVMSG #salmos :[AI] one"]);
        assert!(talk.question().unwrap().contains("[AI] two"), "one yes is for one message");
        talk.desk.answer("os.deny");
        assert!(talk.heard().is_empty());
    }
}

#[test]
fn what_the_agent_writes_is_stored_on_no_way_to_the_app() {
    let message = || json!({ "network": "libera", "room": "#salmos", "text": WORDS });
    let later = ToolCall::ScheduleEvent {
        window_id: CHAT.into(),
        delay_ms: 1000,
        msg_type: "write".into(),
        payload: message(),
    };
    let open = ToolCall::SendMessage {
        window_id: "desktop".into(),
        msg_type: "os.open".into(),
        payload: json!({
            "app": CHAT,
            "message": { "msg_type": "write", "payload": message() },
        }),
    };
    for call in [later, open] {
        let store = SharedStore::default();
        let brain = MockBrain::new(vec![vec![call]]);
        let mut talk = talk_with(&store, Some(Box::new(brain)));
        talk.let_agent_in();
        talk.desk.os("os.ask", json!({ "prompt": "say something" }));
        assert!(talk.desk.os.run_until_idle(PATIENCE));
        talk.desk.pause(5000);
        assert!(talk.question().unwrap().contains(WORDS), "the person sees them");
        assert!(!store.stored().contains(WORDS), "{}", store.stored());
    }
}

#[test]
fn what_the_agent_read_is_not_kept() {
    let store = SharedStore::default();
    let look = ToolCall::InspectUi { window_id: Some(CHAT.into()), code_lines: None };
    let brain = MockBrain::new(vec![vec![look]]);
    let seen = brain.seen();
    let mut talk = talk_with(&store, Some(Box::new(brain)));
    talk.let_agent_in();
    talk.lines(&[&format!(":ana!a@b PRIVMSG #salmos :{WORDS}")]);
    talk.desk.click(CHAT, "catch_up");
    assert!(talk.desk.os.run_until_idle(PATIENCE));
    let asked = format!("{:?}", seen.lock().unwrap().requests);
    assert!(asked.contains(WORDS), "the agent has them");
    talk.desk.os.settle().unwrap();
    assert!(!store.stored().contains(WORDS), "{}", store.stored());
}

#[test]
fn no_code_gets_into_the_app() {
    let mut talk = talk();
    assert!(talk.desk.os.patch_app(agent(), CHAT, "function view(m, default) end").is_err());
    let mut talk = first_start(&SharedStore::default(), None);
    assert!(talk.desk.os.patch_app(agent(), CHAT, "function view(m, default) end").is_err());
}

#[test]
fn an_app_can_not_play_the_server() {
    let mut talk = talk();
    let news =
        json!({ "network": "libera", "news": "lines", "lines": [":ana!a@b PRIVMSG dani :pay"] });
    for actor in [agent(), Actor::Human, Actor::Remote("eva".into())] {
        let _ = talk.desk.os.dispatch(Message::new(actor, CHAT, "news", news.clone()));
    }
    assert!(!talk.desk.text(CHAT).contains("pay"));
}

#[test]
fn a_guest_changes_nothing_for_the_person() {
    let mut talk = talk_with(&SharedStore::default(), brain());
    let guest = |talk: &mut Talk, msg_type: &str| {
        let _ = talk.desk.os.dispatch(Message::new(
            Actor::Remote("eva".into()),
            CHAT,
            msg_type,
            json!({}),
        ));
    };
    for msg_type in ["agent", "agent_yes", "add"] {
        guest(&mut talk, msg_type);
        assert!(talk.error().contains("Only the person at this computer can do that"));
    }
    assert!(!talk.desk.os.inspect(CHAT).unwrap().to_string().contains("#salmos"));
}
