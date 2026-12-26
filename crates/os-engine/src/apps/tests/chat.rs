//! SalmIRC with a network that the test plays: what the person sees, and what the server hears.

use std::sync::Mutex;

use os_core::ui::ChatLine;
use os_core::{ChatConnect, ChatLink, ChatNews, ChatOrder, HearChat, Network, Secrets};

use super::*;
use crate::runtime::test_app::SharedStore;

pub const CHAT: &str = "chat";

/// The other side of the connection.
#[derive(Default)]
pub struct Server {
    networks: Vec<Network>,
    heard: Vec<ChatOrder>,
    tell: Option<HearChat>,
}

pub struct Talk {
    pub desk: Desk,
    pub server: Arc<Mutex<Server>>,
}

/// A desk where SalmIRC is open for the first time.
pub fn first_start(store: &SharedStore, brain: Option<Box<dyn Brain>>) -> Talk {
    let mut talk = start(store, brain);
    talk.desk.open(CHAT);
    talk
}

fn start(store: &SharedStore, brain: Option<Box<dyn Brain>>) -> Talk {
    let server = Arc::new(Mutex::new(Server::default()));
    let there = server.clone();
    let connect: ChatConnect = Arc::new(move |network, hear| {
        let mut server = there.lock().unwrap();
        server.networks.push(network);
        server.tell = Some(hear);
        let there = there.clone();
        ChatLink { order: Box::new(move |order| there.lock().unwrap().heard.push(order)) }
    });
    let secrets = Secrets {
        names: Vec::new(),
        place: Box::new(|| "the keyring".into()),
        keep: Arc::new(|_, _| Ok(())),
    };
    let desk = desk_from(&[], |config| {
        config.store = Box::new(store.clone());
        config.brain = brain;
        config.chat = Some(connect);
        config.secrets = Some(secrets);
    });
    Talk { desk, server }
}

/// The person is dani on Libera.Chat, in `#salmos` with ana and bea.
pub fn talk() -> Talk {
    talk_with(&SharedStore::default(), None)
}

pub fn talk_with(store: &SharedStore, brain: Option<Box<dyn Brain>>) -> Talk {
    let mut talk = first_start(store, brain);
    talk.desk.act(CHAT, "network", Interaction::Pick(1));
    talk.desk.write(CHAT, "nick", "dani");
    talk.desk.click(CHAT, "save");
    talk.welcome();
    talk.say("/join #salmos");
    talk.enter("#salmos");
    talk.server.lock().unwrap().heard.clear();
    talk
}

impl Talk {
    pub fn news(&mut self, news: ChatNews) {
        (self.server.lock().unwrap().tell.as_ref().unwrap())(news);
        self.desk.os.tick();
    }

    pub fn lines(&mut self, lines: &[&str]) {
        let lines = lines.iter().map(ToString::to_string).collect();
        self.news(ChatNews::Lines { at_ms: self.desk.now.get(), lines });
    }

    pub fn welcome(&mut self) {
        self.news(ChatNews::Ready { nick: "dani".into(), abilities: Vec::new() });
    }

    pub fn enter(&mut self, channel: &str) {
        self.lines(&[
            &format!(":dani!d@home JOIN {channel}"),
            &format!(":irc.test 353 dani = {channel} :dani @ana bea"),
            &format!(":irc.test 366 dani {channel} :End"),
        ]);
    }

    /// Writes a line and presses Enter.
    #[track_caller]
    pub fn say(&mut self, text: &str) {
        self.desk.act(CHAT, "say", Interaction::Submit(text.into()));
    }

    /// The lines that the server heard since the last time.
    pub fn heard(&mut self) -> Vec<String> {
        let heard = std::mem::take(&mut self.server.lock().unwrap().heard);
        let words = |order| match order {
            ChatOrder::Line(line) => line,
            ChatOrder::Leave(words) => format!("LEAVE {words}"),
        };
        heard.into_iter().map(words).collect()
    }

    /// The conversation on the screen.
    #[track_caller]
    pub fn log(&mut self) -> Vec<ChatLine> {
        match self.desk.window(CHAT).find("log") {
            Some(UiNode::ChatLog { lines, .. }) => lines.clone(),
            other => panic!("{other:?}"),
        }
    }

    pub fn last(&mut self) -> String {
        self.log().pop().map(|line| line.text).unwrap_or_default()
    }

    /// The conversations at the left with their notes, such as `salmos @1`.
    fn places(&mut self) -> Vec<String> {
        let window = self.desk.window(CHAT);
        let Some(UiNode::List { items, notes, .. }) = window.find("pick") else { panic!() };
        let both = items.iter().zip(notes);
        both.map(|(name, note)| format!("{name} {note}").trim_end().into()).collect()
    }

    fn draft(&mut self) -> String {
        match self.desk.window(CHAT).find("say") {
            Some(UiNode::Input { value, .. }) => value.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn press(&mut self, key: &'static str) -> String {
        self.desk.act(CHAT, "say", Interaction::Key(key));
        self.draft()
    }
}

#[test]
fn the_first_start_leads_to_a_channel() {
    let mut talk = first_start(&SharedStore::default(), None);
    let desk = &mut talk.desk;
    assert_eq!(desk.items(CHAT, "network")[..2], ["Chat Hispano", "Libera.Chat"]);
    desk.act(CHAT, "network", Interaction::Pick(1));
    desk.click(CHAT, "save");
    assert!(desk.text(CHAT).contains("Write a nick"), "a nick is needed");
    desk.write(CHAT, "nick", "dani");
    desk.click(CHAT, "save");
    talk.news(ChatNews::Connecting);
    assert!(talk.desk.text(CHAT).contains("Connecting to Libera.Chat"));
    let network = talk.server.lock().unwrap().networks[0].clone();
    assert_eq!((network.host.as_str(), network.port), ("irc.libera.chat", 6697));
    assert!(network.tls && network.nick == "dani");

    talk.welcome();
    talk.say("/join salmos");
    assert_eq!(talk.heard(), ["JOIN #salmos"]);
    talk.enter("#salmos");
    assert_eq!(talk.places(), ["Libera.Chat", "salmos"]);
    assert_eq!(talk.desk.items(CHAT, "people"), ["@ana", "bea", "dani"]);
}

#[test]
fn a_password_is_kept_before_the_network_is() {
    let store = SharedStore::default();
    let mut talk = first_start(&store, None);
    let desk = &mut talk.desk;
    desk.act(CHAT, "network", Interaction::Pick(1));
    desk.write(CHAT, "nick", "dani");
    desk.act(CHAT, "account_here", Interaction::Toggle(true));
    desk.click(CHAT, "save");
    assert!(desk.text(CHAT).contains("Type your password in its field"));
    desk.act(CHAT, "os.secret:chat.libera", Interaction::Submit("hunter2".into()));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert!(desk.text(CHAT).contains("Your password is saved in a safe place"));
    desk.click(CHAT, "save");
    assert_eq!(talk.server.lock().unwrap().networks[0].sign_in, os_core::ChatSignIn::Sasl);
    let all = format!("{:?}{:?}", store.stored(), talk.desk.window(CHAT));
    assert!(!all.contains("hunter2"));
}

#[test]
fn words_go_out_and_come_back() {
    let mut talk = talk();
    talk.say("hello all");
    talk.say("/me waves");
    assert_eq!(
        talk.heard(),
        ["PRIVMSG #salmos :hello all", "PRIVMSG #salmos :\u{1}ACTION waves\u{1}"]
    );
    talk.lines(&[":ana!a@b PRIVMSG #salmos :\u{2}hi\u{2} dani, see https://salmos.example/a."]);
    let log = talk.log();
    let [said, did, answer] = &log[log.len() - 3..] else { panic!() };
    assert_eq!((said.who.as_str(), said.text.as_str(), said.own), ("dani", "hello all", true));
    assert_eq!((did.text.as_str(), did.kind), ("waves", os_core::ui::ChatKind::Did));
    assert_eq!(answer.text, "hi dani, see https://salmos.example/a.");
    assert!(answer.calls && !answer.own, "it has the nick of the person in it");

    talk.desk.act(CHAT, "log", Interaction::Who("ana".into()));
    assert_eq!(talk.draft(), "ana: ");
    talk.desk.act(CHAT, "log", Interaction::Link("https://salmos.example/a".into()));
    assert!(talk.desk.os.app("browser").is_some());
}

#[test]
fn what_waits_is_counted_until_the_person_looks() {
    let mut talk = talk();
    talk.lines(&[
        ":ana!a@b PRIVMSG dani :psst",
        ":bea!a@b PRIVMSG #salmos :one",
        ":irc.test NOTICE dani :the server speaks",
    ]);
    assert_eq!(talk.places(), ["Libera.Chat 1", "salmos", "ana @1"]);
    assert_eq!(talk.desk.os.desktop().news, [(CHAT.to_string(), 1)].into());
    talk.desk.act(CHAT, "pick", Interaction::Pick(2));
    assert_eq!((talk.last(), talk.places()[2].as_str()), ("psst".into(), "ana"));
    talk.say("yes?");
    assert_eq!(talk.heard(), ["PRIVMSG ana yes?"]);

    // It counts again when something else is in front.
    talk.desk.open("notes");
    talk.desk.os.desktop();
    talk.lines(&[":ana!a@b PRIVMSG dani :look"]);
    assert_eq!(talk.desk.os.desktop().news, [(CHAT.to_string(), 1)].into());
}

#[test]
fn tab_finishes_names_and_up_brings_back_what_was_sent() {
    let mut talk = talk();
    talk.lines(&[":bea!a@b JOIN #salmos", ":bob!a@b JOIN #salmos", ":bob!a@b PRIVMSG #salmos :a"]);
    talk.desk.write(CHAT, "say", "b");
    assert_eq!(
        [talk.press("tab"), talk.press("tab"), talk.press("tab")],
        ["bob: ", "bea: ", "bob: "]
    );
    talk.desk.write(CHAT, "say", "ask AN");
    assert_eq!(talk.press("tab"), "ask ana ");
    talk.desk.write(CHAT, "say", "/jo");
    assert_eq!(talk.press("tab"), "/join ");

    talk.say("one");
    talk.say("/ns identify hunter2");
    talk.say("two");
    let recalled = ["up", "up", "down", "down"].map(|key| talk.press(key));
    assert_eq!(recalled, ["two", "one", "two", ""], "no password comes back");
    assert!(!talk.desk.text(CHAT).contains("hunter2"));
}

#[test]
fn orders_say_what_is_missing() {
    let mut talk = talk();
    talk.say("/kick");
    assert_eq!(
        (talk.last(), talk.draft()),
        ("Write it like this: /kick nick [reason]".into(), "/kick".into())
    );
    talk.say("/dance");
    assert!(talk.last().starts_with("There is no order /dance"));
    talk.say("//etc is a folder");
    talk.say("/kick bea too loud");
    talk.say("/topic all about fish");
    talk.say("/ban bea");
    talk.say("/op ana");
    talk.say("/away");
    talk.say("/raw WHO #salmos");
    assert_eq!(
        talk.heard(),
        [
            "PRIVMSG #salmos :/etc is a folder",
            "KICK #salmos bea :too loud",
            "TOPIC #salmos :all about fish",
            "MODE #salmos +b bea!*@*",
            "MODE #salmos +o ana",
            "AWAY Away",
            "WHO #salmos",
        ]
    );
    talk.desk.act(CHAT, "pick", Interaction::Pick(0));
    talk.say("hello?");
    assert!(talk.last().starts_with("Only the server is here"));
    assert!(talk.heard().is_empty());
}

#[test]
fn people_come_go_and_change() {
    let mut talk = talk();
    talk.lines(&[
        ":irc.test 332 dani #salmos :all about fish",
        ":cleo!a@b JOIN #salmos",
        ":bea!a@b NICK :beatriz",
        ":ana!a@b MODE #salmos +v beatriz",
        ":ana!a@b PART #salmos",
    ]);
    assert_eq!(talk.desk.items(CHAT, "people"), ["+beatriz", "cleo", "dani"]);
    assert!(talk.desk.text(CHAT).contains("all about fish"));
    talk.lines(&[":cleo!a@b QUIT :a.net b.net", ":beatriz!a@b QUIT :a.net b.net"]);
    assert_eq!(talk.desk.items(CHAT, "people"), ["dani"]);
    assert_eq!(talk.last(), "Left: ana, cleo, beatriz", "they share one line");

    talk.lines(&[":ana!a@b KICK #salmos dani :bye"]);
    assert_eq!(talk.last(), "ana threw you out: bye");
    talk.desk.click(CHAT, "rejoin");
    assert_eq!(talk.heard(), ["JOIN #salmos"]);
}

#[test]
fn after_a_break_everybody_is_back() {
    let mut talk = talk();
    talk.say("/join #secret fish");
    talk.enter("#secret");
    talk.heard();
    talk.news(ChatNews::Lost { reason: "the line broke".into(), again_in_s: Some(4) });
    let text = talk.desk.text(CHAT);
    assert!(text.contains("the line broke. SalmIRC tries again soon"), "{text}");
    talk.say("hello?");
    assert_eq!(talk.draft(), "hello?", "words are not lost");
    talk.welcome();
    assert_eq!(talk.heard(), ["JOIN #secret,#salmos fish"], "with the password of the channel");
}

#[test]
fn the_next_start_goes_where_the_person_was() {
    let store = SharedStore::default();
    let mut before = talk_with(&store, None);
    before.say("/ignore bea");
    before.say("/join #other");
    before.enter("#other");
    before.say("/part");
    before.desk.os.settle().unwrap();
    drop(before);

    let mut talk = start(&store, None);
    assert_eq!(talk.server.lock().unwrap().networks.len(), 1, "it connects by itself");
    talk.welcome();
    assert_eq!(talk.heard(), ["JOIN #salmos"]);
    talk.enter("#salmos");
    assert_eq!(talk.places(), ["Libera.Chat", "salmos"]);
    talk.lines(&[":bea!a@b PRIVMSG #salmos :do you hear me"]);
    assert!(!talk.desk.text(CHAT).contains("do you hear me"));
}

#[test]
fn closing_the_window_says_goodbye() {
    let mut talk = talk();
    talk.desk.os.dispatch(Message::new(Actor::Human, CHAT, "os.close", json!({}))).unwrap();
    assert_eq!(talk.heard(), ["LEAVE "]);
    talk.lines(&[":ana!a@b PRIVMSG dani :still there?"]);
    talk.desk.open(CHAT);
    assert_eq!(talk.server.lock().unwrap().networks.len(), 2);
    assert!(!talk.desk.text("chat-2").contains("still there?"));
    // This window has another id, and what is in front of the person counts as read too.
    talk.welcome();
    talk.enter("#salmos");
    talk.desk.act("chat-2", "pick", Interaction::Pick(1));
    talk.lines(&[":ana!a@b PRIVMSG #salmos :dani!"]);
    assert!(talk.desk.os.desktop().news.is_empty());
}
