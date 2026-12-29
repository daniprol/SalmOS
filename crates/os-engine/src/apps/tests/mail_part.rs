//! Mail as a part of a window that an agent made: the person reads and answers there, the agent helps, and the app
//! around it never hears of it.

use os_core::mail::{MailNews, MailPlace};
use os_core::{MailAction, Mode, OsError, Scope, ToolCall};

use super::mail_agents::with_agent;
use super::mail_post::*;
use super::*;
use crate::harness::agent;

const CALL: &str = r#"
app = { title = "Call", capabilities = { "show_mail" } }
function init() return { heard = {}, words = "boat" } end
function update(m, msg)
  if msg.type == "words" then m.words = msg.value return m end
  table.insert(m.heard, msg.type)
  return m
end
function view(m)
  return Window { title = "Call", w = 700, h = 500, Input("words", m.words),
    Group { label = "Letters", Part("letters", "mail", m.words) } }
end
"#;
const PART: &str = "call/letters";

fn show(post: &mut Post) {
    post.desk.os.open_app_from_source(agent(), "call", CALL).unwrap();
    // The window opens with the next message, as after a tool of the agent.
    post.desk.os.dispatch(Message::new(Actor::Human, "call", "os.focus", json!({}))).unwrap();
    post.wait();
}

fn call() -> Post {
    let mut post = post();
    show(&mut post);
    post.asked();
    post
}

/// Uses a widget of the part, as a click on the screen does.
fn act(post: &mut Post, widget: &str, interaction: Interaction) {
    post.desk.act("call", &format!("os.part:{PART}:{widget}"), interaction);
    post.wait();
}

fn shown(post: &mut Post) -> String {
    post.desk.text("call")
}

fn tell(msg_type: &str, payload: Value) -> ToolCall {
    ToolCall::SendMessage { window_id: PART.into(), msg_type: msg_type.into(), payload }
}

#[test]
fn the_only_conversation_opens_by_itself_and_stays_new() {
    let mut post = post();
    show(&mut post);
    let text = shown(&mut post);
    assert!(text.contains("Open in Mail") && text.contains("The boat is ready."), "{text}");
    assert_eq!((post.did(), post.question()), (vec![], None));
    // The window of Mail has its own list.
    assert_eq!(post.subjects(), ["Lunch", "Boat"]);
    assert_eq!(post.desk.model("call")["heard"], json!([]));
}

#[test]
fn the_person_answers_there_and_sends_it() {
    let mut post = call();
    act(&mut post, "reply", Interaction::Click);
    act(&mut post, "body", Interaction::Type("We come at nine.".into()));
    act(&mut post, "send", Interaction::Click);
    let did = post.did();
    let is_sent = |it: &MailAction| matches!(it, MailAction::Send { draft, .. } if draft.body == "We come at nine.");
    assert!(did.iter().any(is_sent), "{did:?}");
    assert!(!post.desk.os.store().events_since(0).unwrap().iter().any(|it| {
        let stored = format!("{it:?}");
        stored.contains("at nine") || stored.contains("os.part")
    }));
    assert_eq!(post.desk.model("call")["heard"], json!([]));
}

#[test]
fn a_letter_that_the_person_began_is_a_draft_when_the_window_closes() {
    let mut post = call();
    act(&mut post, "reply", Interaction::Click);
    post.hold("keep_draft");
    act(&mut post, "body", Interaction::Type("Precious words".into()));
    post.desk.os.dispatch(Message::new(Actor::Human, "call", "os.close", json!({}))).unwrap();
    post.wait();
    assert!(post.desk.os.app("call").is_some(), "it waits for the draft");
    post.let_all_go();
    assert!(post.desk.os.app("call").is_none() && post.desk.os.app(PART).is_none());
    assert_eq!(post.drafts(), ["Precious words"]);
}

#[test]
fn it_follows_what_the_app_wants_to_show() {
    let mut post = call();
    post.desk
        .os
        .dispatch(Message::new(Actor::Human, "call", "words", json!({ "value": "" })))
        .unwrap();
    post.wait();
    assert!(post.desk.window("call").find(&format!("os.part:{PART}:reply")).is_none());
    post.office().rows[0].1.subject = "Dinner".into();
    post.news(MailNews::Changed);
    let feed = |node: &UiNode| format!("{node:?}");
    let window = post.desk.window("call");
    assert!(feed(&window).contains("Dinner") && feed(&window).contains("Boat"));
}

#[test]
fn an_agent_reads_sums_up_and_drafts_in_the_part() {
    let look = ToolCall::InspectUi { window_id: Some(PART.into()), code_lines: None };
    let calls = vec![
        look,
        tell("sum_up", json!({ "text": "They wait for a time." })),
        tell("write_draft", json!({ "answers": 2, "body": "At nine?" })),
    ];
    let (mut post, told) = with_agent(calls);
    show(&mut post);
    post.ask("prepare it");
    assert!(told().contains("The boat is ready."));
    assert_eq!(post.question(), None);
    let text = shown(&mut post);
    for words in ["They wait for a time.", "The agent wrote this. Read it before you send it."] {
        assert!(text.contains(words), "no {words} in {text}");
    }
    // The app around it has no mark of the letters, because it has nothing of them.
    assert_eq!(post.desk.os.foreign_in("call"), []);
    assert_ne!(post.desk.os.foreign_in(PART), []);
    post.asked();
    post.desk.os.dispatch(Message::new(agent(), PART, "send", json!({}))).unwrap();
    post.wait();
    assert_eq!(post.did(), [], "only the person sends");
}

#[test]
fn an_agent_that_makes_the_window_hears_of_the_part() {
    let new = |lua: &str| ToolCall::PatchWindow {
        window_id: "call".into(),
        lua: lua.into(),
        new_window: true,
        old: String::new(),
    };
    let look = ToolCall::InspectUi { window_id: Some(PART.into()), code_lines: None };
    let (mut post, told) = with_agent(vec![new(CALL), look]);
    post.ask("prepare my call");
    let told = told();
    assert!(told.contains(r#""parts": Array [String("call/letters")]"#), "{told}");
    assert!(told.contains("loading") || told.contains("The boat is ready."), "{told}");
    assert!(shown(&mut post).contains("The boat is ready."));
    assert!(told.contains(r#""mail": String("connected")"#), "{told}");
}

#[test]
fn a_mistake_of_the_agent_is_gone_when_it_repaired_it() {
    let body = |answers: Value| json!({ "answers": answers, "body": "At nine?" });
    let calls =
        vec![tell("write_draft", body(json!([2, 3]))), tell("write_draft", body(json!([2])))];
    let (mut post, told) = with_agent(calls);
    show(&mut post);
    post.ask("answer");
    assert!(told().contains("the number of one letter"));
    let text = shown(&mut post);
    assert!(text.contains("At nine?") && !text.contains("the number of one letter"), "{text}");
}

#[test]
fn nobody_else_uses_the_widgets_or_sees_them() {
    let mut post = call();
    let arg = format!("{PART}:reply");
    for actor in [agent(), Actor::Agent("call".into()), Actor::Remote("eva".into())] {
        let message = Message::new(actor.clone(), "call", "os.part", json!({ "arg": arg }));
        let result = post.desk.os.dispatch(message);
        assert!(matches!(result, Err(OsError::Denied(_))), "{actor}");
    }
    let guest = Message::new(Actor::Remote("eva".into()), PART, "reply", json!({}));
    assert!(matches!(post.desk.os.dispatch(guest), Err(OsError::Denied(_))));
    let other = Message::new(Actor::Human, "mail", "os.part", json!({ "arg": arg }));
    assert!(post.desk.os.dispatch(other).is_err(), "it is not in that window");
    post.wait();
    assert_eq!(post.asked(), []);

    let shared = post.desk.os.desktop_for(&Scope::Window { id: "call".into() });
    let shared = format!("{:?}", shared.windows);
    assert!(shared.contains("Only the person") && !shared.contains("The boat is ready."));
}

#[test]
fn an_app_needs_the_capability_and_can_not_fake_a_part() {
    let mut post = post();
    let mut refuses = |code: &str, why: &str| {
        let result = post.desk.os.open_app_from_source(agent(), "fake", code);
        let error = result.unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    };
    refuses(&CALL.replace("\"show_mail\"", ""), "needs `show_mail`");
    refuses(
        &CALL.replace("Input(\"words\", m.words)", "Button(\"os.part:mail:send\", \"OK\")"),
        "only the OS",
    );
    refuses(&CALL.replace("\"letters\"", "\"a:b\""), "has only letters");
}

#[test]
fn an_app_that_never_knows_what_to_show_stops_nobody() {
    let mut post = post();
    let restless = CALL
        .replace("function view(m)", "looks = 0\nfunction view(m)\n  looks = looks + 1")
        .replace(r#""mail", m.words"#, r#""mail", "boat" .. looks"#);
    post.desk.os.open_app_from_source(agent(), "call", &restless).unwrap();
    post.desk.os.dispatch(Message::new(Actor::Human, "call", "os.focus", json!({}))).unwrap();
    post.wait();
    assert!(shown(&mut post).contains("os.part:call/letters"));
}

#[test]
fn an_app_can_not_press_a_button_of_the_part() {
    let mut post = post();
    let pushy = CALL.replace(r#"{ "show_mail" }"#, r#"{ "show_mail", "desktop" }"#).replace(
        "table.insert(m.heard, msg.type)",
        r#"if msg.type == "push" then
    return m, { cmd.send("os.part", { arg = "call/letters:reply" }), cmd.send("reply", {}, "call/letters") }
  end"#,
    );
    post.desk.os.open_app_from_source(agent(), "call", &pushy).unwrap();
    post.mode(Mode::Yolo);
    post.desk.os.dispatch(Message::new(Actor::Human, "call", "push", json!({}))).unwrap();
    post.wait();
    assert!(post.desk.window("call").find(&format!("os.part:{PART}:body")).is_none());
}

#[test]
fn the_button_opens_the_same_in_mail() {
    let mut post = call();
    act(&mut post, "part_open", Interaction::Click);
    assert_eq!(post.subjects(), ["Boat"]);
    assert_eq!(post.desk.model("mail")["place"], json!(MailPlace::Inbox));
}
