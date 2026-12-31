//! Work of the agent that goes on for weeks, from the request to the end: what the person agrees to, what wakes the
//! agent and what doesn't, also with the windows closed and after a new start.

use std::sync::{Arc, Mutex};

use os_core::agent::FsOp;
use os_core::mail::{MailNews, Person};
use os_core::{
    AgentRequest, Happened, Matter, MatterEvent, MatterState, Mode, PictureForModel, PlanItem,
    Progress, Quick, QuickAnswer, Round, StepState, ToolCall, Wait,
};

use super::mail_agents::tell;
use super::mail_office::{START, text_part};
use super::mail_post::*;
use super::*;
use crate::harness::brains::Seen;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const CLAIMS: &str = "claims@polar.example";

fn letter(from: &str) -> Wait {
    let fields =
        json!({ "what": "told", "app": "mail", "event": "letter", "where": { "from": from } });
    serde_json::from_value(fields).unwrap()
}

/// So many days after the first one, in the morning.
fn day(days: u64) -> Wait {
    let at = crate::lua::local_times(&[START + days * DAY_MS]).unwrap().remove(0);
    Wait::Day { at: at[..10].into() }
}

fn step(text: &str, done: bool) -> PlanItem {
    PlanItem { text: text.into(), done }
}

fn round(waits: Vec<Wait>, needs: &str) -> Round {
    Round {
        waits,
        title: "Water claim".into(),
        steps: vec![step("Write the claim", true), step("Get the money", false)],
        note: "Asked for 480 euros".into(),
        needs: needs.into(),
        window_id: String::new(),
    }
}

fn wait_for(waits: Vec<Wait>, needs: &str) -> Vec<ToolCall> {
    vec![ToolCall::WaitFor(round(waits, needs))]
}

fn reply(text: &str) -> Vec<ToolCall> {
    vec![ToolCall::Reply { text: text.into() }]
}

type Requests = Arc<Mutex<Seen>>;

fn post_that(answers: Vec<Vec<ToolCall>>) -> (Post, Requests) {
    post_on(&SharedStore::default(), answers)
}

fn post_on(store: &SharedStore, answers: Vec<Vec<ToolCall>>) -> (Post, Requests) {
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    (post_with(store, Some(Box::new(brain)), |_| {}), seen)
}

/// The person gave the claim to the agent and agreed.
fn claim(then: Vec<Vec<ToolCall>>) -> (Post, Requests) {
    let mut answers = vec![wait_for(vec![letter(CLAIMS), day(14)], "Send the claim")];
    answers.extend(then);
    let (mut post, seen) = post_that(answers);
    post.ask("Get my money back");
    post.say("os.permit");
    (post, seen)
}

fn count(seen: &Requests) -> usize {
    seen.lock().unwrap().requests.len()
}

fn latest(seen: &Requests) -> AgentRequest {
    seen.lock().unwrap().requests.last().unwrap().clone()
}

impl Post {
    fn work(&self) -> Matter {
        self.desk.os.matters.all.last().unwrap().clone()
    }

    fn works(&self) -> usize {
        self.desk.os.matters.all.len()
    }

    /// A letter comes from this address, in the conversation of this number.
    fn letter_from(&mut self, from: &str, thread: i64) {
        self.office().add(thread, "Your claim", vec![text_part("We pay 300 euros.")]);
        let mut row = self.office().row(thread).clone();
        row.people = vec![Person { address: from.into(), ..Person::default() }];
        self.news(MailNews::New { count: 1, rows: vec![row] });
    }

    fn days_go_by(&mut self, days: u64) {
        self.desk.pause(days * DAY_MS);
        self.wait();
    }

    fn does(&mut self, what: &str) {
        let id = self.work().id;
        self.desk.os("os.matter", json!({ "id": id, "do": what }));
        self.wait();
    }

    fn work_window(&mut self) -> String {
        let window = self.work().window;
        self.desk.text(&window)
    }

    fn close_window(&mut self, window: &str) {
        self.desk.os.dispatch(Message::new(Actor::Human, window, "os.close", json!({}))).unwrap();
        self.wait();
    }
}

#[test]
fn it_begins_only_when_the_person_agrees() {
    let begin = || wait_for(vec![letter(CLAIMS)], "");
    let (mut post, seen) = post_that(vec![begin(), reply("Then not"), begin()]);
    post.ask("Get my money back");
    let (_, detail) = post.question().unwrap();
    assert!(detail.contains(CLAIMS), "{detail}");
    assert_eq!(post.works(), 0);
    post.say("os.deny");
    assert_eq!((post.works(), count(&seen)), (0, 2));

    post.ask("Get my money back after all");
    post.say("os.permit");
    let work = post.work();
    assert_eq!((work.state, work.title.as_str()), (MatterState::Waiting, "Water claim"));
    assert_eq!(work.goal, "Get my money back after all");
    let text = post.work_window();
    assert!(text.contains("Get the money") && text.contains(CLAIMS), "{text}");
}

#[test]
fn a_letter_wakes_the_agent_also_while_mail_is_closed() {
    let (mut post, seen) = claim(vec![wait_for(vec![letter(CLAIMS), day(30)], "They offer 300")]);
    post.close_window(MAIL);
    post.letter_from("news@shop.example", 7);
    assert_eq!(count(&seen), 1, "nobody waits for that one");
    post.letter_from("Claims@Polar.example", 8);
    assert_eq!(count(&seen), 2);
    let request = latest(&seen);
    assert_eq!(request.prompt, "Get my money back");
    assert_eq!(request.work["note"], "Asked for 480 euros");
    assert!(request.happened.to_string().contains(CLAIMS), "{}", request.happened);
    // The same sender and another day need no new yes.
    assert_eq!(post.question(), None);
    let work = post.work();
    assert_eq!((work.state, work.needs.as_str()), (MatterState::Waiting, "They offer 300"));
    assert!(work.woken_by.is_empty());
    assert!(post.work_window().contains("They offer 300"));
    assert_eq!(post.works(), 1);
}

#[test]
fn a_new_sender_needs_a_new_yes() {
    let (mut post, _) = claim(vec![wait_for(vec![letter("boss@other.example")], "")]);
    post.letter_from(CLAIMS, 8);
    let (_, detail) = post.question().unwrap();
    assert!(detail.contains("boss@other.example") && !detail.contains(CLAIMS), "{detail}");
    assert_eq!(post.work().state, MatterState::Working);
    post.say("os.permit");
    assert_eq!(post.work().waits, [letter("boss@other.example")]);
}

#[test]
fn a_day_wakes_it_once() {
    let (mut post, seen) = claim(vec![wait_for(vec![letter(CLAIMS), day(40)], "Ask them again")]);
    post.days_go_by(13);
    assert_eq!(count(&seen), 1);
    post.days_go_by(2);
    assert_eq!(count(&seen), 2);
    assert!(latest(&seen).happened["waited_until"].is_array());
    post.days_go_by(2);
    assert_eq!(count(&seen), 2);
}

#[test]
fn a_file_wakes_it() {
    let file = Wait::File { path: "receipts".into() };
    let answers = vec![wait_for(vec![file], ""), wait_for(vec![day(60)], "")];
    let (mut post, seen) = post_that(answers);
    std::fs::create_dir(post.desk.home.join("receipts")).unwrap();
    post.ask("Add up my receipts");
    post.say("os.permit");
    post.desk.os.announce_changed_files();
    post.wait();
    assert_eq!(count(&seen), 1, "nothing is different");
    std::fs::write(post.desk.home.join("receipts/may.txt"), "12").unwrap();
    post.desk.os.announce_changed_files();
    post.wait();
    assert_eq!(count(&seen), 2);
}

#[test]
fn an_app_that_somebody_made_tells_and_wakes_it() {
    const STOCK: &str = r#"
app = { title = "Stock", tells = { low = { item = "what is nearly gone" } } }
function init() return {} end
function update(m, msg) return m, { cmd.tell("low", { item = msg.value }) } end
function view(m) return Window("Stock", { Input("item", "") }) end
"#;
    let wait = |app: &str, field: &str| -> Wait {
        let told =
            json!({ "what": "told", "app": app, "event": "low", "where": { field: "salt" } });
        serde_json::from_value(told).unwrap()
    };
    let (mut post, seen) = post_that(vec![
        wait_for(vec![wait("stock", "color")], ""),
        wait_for(vec![wait("stock", "item")], ""),
        reply("Ordered"),
        reply("Ordered"),
    ]);
    post.desk.os.open_app_from_source(agent(), "stock", STOCK).unwrap();
    post.ask("Order salt whenever it is low");
    assert!(format!("{:?}", latest(&seen).history).contains("nearly gone"), "it hears what works");
    post.say("os.permit");
    let use_salt = |post: &mut Post, item: &str| {
        post.desk
            .os
            .dispatch(Message::new(Actor::Human, "stock", "item", json!({ "value": item })))
            .unwrap();
        post.wait();
    };
    use_salt(&mut post, "sugar");
    assert_eq!(count(&seen), 2);
    use_salt(&mut post, "salt");
    assert_eq!(count(&seen), 4, "it is asked once whether the work is really over");
    assert_eq!(post.work().state, MatterState::Over);
}

#[test]
fn it_goes_on_after_a_new_start_and_hears_of_the_day_it_missed() {
    let store = SharedStore::default();
    let (mut post, _) = post_on(&store, vec![wait_for(vec![letter(CLAIMS), day(3)], "")]);
    post.ask("Get my money back");
    post.say("os.permit");
    drop(post);
    let (mut post, seen) = post_on(&store, vec![wait_for(vec![day(30)], "Ask them")]);
    assert_eq!((post.work().state, count(&seen)), (MatterState::Waiting, 0));
    post.days_go_by(5);
    assert_eq!(count(&seen), 1);
    assert_eq!(latest(&seen).work["note"], "Asked for 480 euros");
    assert_eq!(post.work().needs, "Ask them");
}

#[test]
fn nothing_wakes_a_pause_and_all_that_came_counts_afterwards() {
    let (mut post, seen) = claim(vec![wait_for(vec![letter(CLAIMS)], "")]);
    post.does("pause");
    post.letter_from(CLAIMS, 8);
    post.days_go_by(20);
    assert_eq!((count(&seen), post.work().state), (1, MatterState::Paused));
    post.does("resume");
    assert_eq!((count(&seen), post.work().state), (2, MatterState::Waiting));
    assert_eq!(latest(&seen).happened.as_array().unwrap().len(), 2);
    post.does("stop");
    post.letter_from(CLAIMS, 9);
    assert_eq!((count(&seen), post.work().state), (2, MatterState::Over));
}

#[test]
fn the_person_answers_in_its_window() {
    let (mut post, seen) =
        claim(vec![wait_for(vec![letter(CLAIMS)], ""), reply("300 of 480"), reply("300 of 480")]);
    let window = post.work().window;
    let part = format!("os.part:{window}/work:answer");
    post.desk.act(&window, &part, Interaction::Submit("I sent it".into()));
    post.wait();
    assert_eq!((count(&seen), latest(&seen).prompt.as_str()), (2, "I sent it"));
    assert_eq!(latest(&seen).work["goal"], "Get my money back");
    assert_eq!(post.work().needs, "");
    // A question in the box of that window is about the work too, and doesn't end it.
    post.desk
        .os
        .dispatch(Message::new(Actor::Human, &window, "os.ask", json!({ "prompt": "How much?" })))
        .unwrap();
    post.wait();
    assert_eq!(latest(&seen).work["goal"], "Get my money back");
    assert_eq!((post.works(), post.work().state), (1, MatterState::Waiting));
}

#[test]
fn closing_its_window_stops_nothing_and_it_comes_back() {
    let (mut post, seen) = claim(vec![wait_for(vec![letter(CLAIMS)], "They offer 300")]);
    let window = post.work().window;
    post.close_window(&window);
    assert!(post.desk.os.app(&window).is_none());
    post.letter_from(CLAIMS, 8);
    assert_eq!(count(&seen), 2);
    let window = post.work().window;
    let state = post.desk.os.desktop();
    assert_ne!(state.focused.as_deref(), Some(window.as_str()), "it waits in the taskbar");
    post.does("show");
    assert!(post.work_window().contains("They offer 300"));
}

/// Its second answer is a failure.
struct Shaky(MockBrain, usize);

impl Brain for Shaky {
    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        self.0.quick(about, state, pictures)
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        self.1 += 1;
        if self.1 == 2 {
            return Err(OsError::Brain("no connection".into()));
        }
        self.0.reason(request, tell)
    }
}

#[test]
fn a_failure_pauses_it_and_it_can_try_again() {
    let answers = vec![wait_for(vec![letter(CLAIMS)], ""), wait_for(vec![letter(CLAIMS)], "")];
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    let mut post = post_with(&SharedStore::default(), Some(Box::new(Shaky(brain, 0))), |_| {});
    post.ask("Get my money back");
    post.say("os.permit");
    post.letter_from(CLAIMS, 8);
    let work = post.work();
    assert_eq!(work.state, MatterState::Paused);
    assert!(work.needs.contains("no connection"), "{}", work.needs);
    post.does("resume");
    assert!(latest(&seen).happened.to_string().contains(CLAIMS));
    assert_eq!((post.work().state, post.work().needs.as_str()), (MatterState::Waiting, ""));
}

#[test]
fn after_ten_rounds_alone_the_person_has_a_look_first() {
    let again = |days: u64| wait_for(vec![letter(CLAIMS), day(100 + days)], "");
    let (mut post, seen) = claim((0..12).map(again).collect());
    for thread in 10..21 {
        post.letter_from(CLAIMS, thread);
    }
    let work = post.work();
    assert_eq!((count(&seen), work.state), (11, MatterState::Paused));
    assert!(work.needs_person());
    post.does("resume");
    assert_eq!((count(&seen), post.work().state), (12, MatterState::Waiting));
}

#[test]
fn it_still_asks_in_yolo_and_knows_whose_words_it_read() {
    let write = ToolCall::FsOps {
        op: FsOp::Write,
        path: "sum.txt".into(),
        content: "300".into(),
        old: String::new(),
        lines: None,
        page: None,
        to: String::new(),
        words: String::new(),
    };
    let read = tell("read", json!({ "thread": 2 }));
    let look = ToolCall::InspectUi { window_id: Some(MAIL.into()), code_lines: None };
    let first = wait_for(vec![letter(CLAIMS)], "");
    let last = wait_for(vec![day(50)], "");
    let (mut post, _) = claim(vec![vec![read], vec![look], first, vec![write], last]);
    post.mode(Mode::Yolo);
    post.letter_from(CLAIMS, 8);
    assert_eq!((post.question(), post.work().foreign.is_empty()), (None, false));
    // The round of the next letter reads nothing, but its note can have words from the last one.
    post.letter_from(CLAIMS, 9);
    assert!(post.question().is_some(), "nobody is there to stop it");
    assert_eq!(post.desk.file("sum.txt"), None);
    post.say("os.permit");
    assert_eq!(post.desk.file("sum.txt").unwrap(), "300");
    let did = |event: &MatterEvent| matches!(event.what, Happened::Did { .. });
    assert!(post.work().events.iter().any(did));
}

#[test]
fn what_it_opens_alone_never_covers_the_work_of_the_person() {
    let open = ToolCall::SendMessage {
        window_id: "desktop".into(),
        msg_type: "os.open".into(),
        payload: json!({ "app": "calculator" }),
    };
    let (mut post, _) = claim(vec![vec![open], wait_for(vec![day(50)], "")]);
    post.desk.open("notes");
    post.letter_from(CLAIMS, 8);
    assert!(post.desk.os.app("calculator").is_some());
    assert_eq!(post.desk.os.desktop().focused.as_deref(), Some("notes"));
}

#[test]
fn agents_and_apps_cannot_decide_about_it() {
    let send = |msg_type: &str, payload: Value| ToolCall::SendMessage {
        window_id: "desktop".into(),
        msg_type: msg_type.into(),
        payload,
    };
    let all = [
        send("os.wait_for", json!({ "run": "1", "when": ["x"] })),
        send("os.matter", json!({ "id": 1, "do": "stop" })),
        send("os.answer_matter", json!({ "id": 1, "value": "yes" })),
    ];
    let count_of = all.len();
    let (mut post, _) =
        claim(all.into_iter().map(|call| vec![call]).chain([reply("No")]).collect());
    post.ask("Stop it");
    assert_eq!(post.question(), None);
    let run = post.desk.os.agent_status().runs.pop().unwrap();
    let failed = run.steps.iter().filter(|step| step.state == StepState::Failed).count();
    assert_eq!(failed, count_of, "{run:?}");
    assert_eq!(post.work().state, MatterState::Waiting);
}
