//! Agents ask each other.

use os_core::agent::FsOp;
use os_core::{Answer, AnswerRule, Outcome, ToolCall};
use serde_json::json;

use super::hub::{Hub, Someone, befriend};

fn ask(people: &[&str], question: &str) -> ToolCall {
    let people = people.iter().map(|it| it.to_string()).collect();
    ToolCall::AskPeople { people, question: question.into() }
}

fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

fn read(path: &str) -> ToolCall {
    ToolCall::FsOps {
        op: FsOp::Read,
        path: path.into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

/// Ana, whose agent asks, and Ben, whose agent may read `trips` for her. There is a secret beside it.
fn ana_and_ben(ana: Vec<Vec<ToolCall>>, ben: Vec<Vec<ToolCall>>) -> (Hub, Someone, Someone) {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", ana), Someone::new(&hub, "ben", ben));
    befriend(&mut ana, &mut ben);
    std::fs::create_dir_all(ben.desk.folder.path().join("home/trips")).unwrap();
    ben.desk.write("trips/hotel.md", "Casa do Rio, two nights");
    ben.desk.write("diary.md", "secret");
    ben.does("os.change_person", json!({ "person": "key-ana", "folders": ["trips"] }));
    (hub, ana, ben)
}

const QUESTION: &str = "Which hotel is it?";

/// Ana's agent asks, and its run waits.
fn asks(ana: &mut Someone) {
    ana.asks_agent("which hotel did @ben book?");
    assert_eq!(ana.desk.os.circle.talks.len(), 1);
}

#[test]
fn an_answer_goes_out_only_after_the_person_saw_it() {
    let (_hub, mut ana, mut ben) = ana_and_ben(
        vec![vec![ask(&["@ben"], QUESTION)], vec![reply("It is Casa do Rio.")]],
        vec![vec![read("diary.md")], vec![read("trips/hotel.md")], vec![reply("Casa do Rio")]],
    );
    asks(&mut ana);
    ben.later();
    let card = ben.card().unwrap();
    assert_eq!(card["action"], format!("Ana's agent asks: {QUESTION}"));
    assert_eq!(card["detail"], "Casa do Rio");
    assert_eq!(card["because"], "Your agent would answer this, from trips/hotel.md:");
    assert_eq!(card["words"], json!({ "allow": "Answer once", "deny": "Don't answer" }));
    assert_eq!(card["lasting"], "Always answer Ana");
    let seen = ben.seen.lock().unwrap().requests.clone();
    assert_eq!(
        (&*seen[0].prompt, seen[0].input.as_deref()),
        ("Answer Ana's agent", Some(QUESTION))
    );
    assert_eq!(seen[0].state["asked_by"], "Ana's agent");
    let (_, refused) = &seen[1].history[0];
    assert!(!refused.ok && refused.output.to_string().contains("only read these folders: trips"));

    ben.answers_card("os.permit", false);
    assert!(ben.card().is_none() && ben.desk.os.circle.news() == 0);
    ana.desk.now.set(ana.desk.now.get() + 5_000);
    ana.rest();
    assert_eq!(ana.reply(), "It is Casa do Rio.");
    let answer =
        Answer::Given { text: "Casa do Rio".into(), sources: vec!["trips/hotel.md".into()] };
    assert_eq!(ana.desk.os.circle.talks[0].answer(), Some(&answer));
    let run = ana.desk.os.desktop().agent.runs.pop().unwrap();
    assert_eq!(run.foreign[0].to_string(), "the words of Ben's agent");
    let step = run.steps.iter().find(|it| it.label == "Asked Ben's agent").unwrap();
    assert_eq!(step.output, "Ben's agent: Casa do Rio");
}

#[test]
fn an_agent_answers_by_itself_when_the_person_chose_that() {
    let answer = || vec![read("trips/hotel.md"), reply("Casa do Rio")];
    let (hub, mut ana, mut ben) = ana_and_ben(vec![], vec![answer(), answer()]);
    let question = json!({ "person": "@ben", "value": QUESTION });
    ana.does("os.ask_person", question.clone());
    ana.rest();
    ben.later();
    ben.answers_card("os.permit", true);
    assert_eq!(ben.desk.os.circle.contacts[0].answers, AnswerRule::ByItself);
    ana.does("os.ask_person", question);
    ana.rest();
    ben.later();
    assert!(ben.card().is_none());
    ana.later();
    assert_eq!(ana.desk.os.circle.news(), 2, "the person asked these, and not their agent");
    assert!(ana.desk.os.circle.talks.iter().all(|it| !it.is_open()));
    assert!(ben.desk.os.desktop().agent.runs.is_empty(), "People remembers them");

    // The other side can't go on for ever.
    hub.put("ana", "ben", json!({ "is": "ask", "id": "x5", "question": "And?", "turn": 5 }));
    ben.later();
    assert_eq!(hub.letters_for("ana"), [json!({ "is": "refuse", "id": "x5" })]);
}

#[test]
fn a_no_is_final_and_has_no_reason() {
    let (hub, mut ana, mut ben) = ana_and_ben(
        vec![vec![ask(&["@ben"], QUESTION)], vec![reply("Ben gives no answer.")]],
        vec![vec![reply("Casa do Rio")], vec![reply("I try again")]],
    );
    asks(&mut ana);
    ben.later();
    ben.answers_card("os.deny", false);
    assert!(ben.card().is_none());
    assert_eq!(ben.seen.lock().unwrap().requests.len(), 1);
    let letters = hub.letters_for("ana");
    let kinds: Vec<_> = letters.iter().map(|it| it["is"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["wait", "refuse"]);
    ana.desk.now.set(ana.desk.now.get() + 5_000);
    ana.rest();
    assert_eq!(ana.reply(), "Ben gives no answer.");
    assert_eq!(ana.desk.os.circle.talks[0].answer(), Some(&Answer::Refused));
}

#[test]
fn a_late_answer_starts_the_agent_again() {
    let (hub, mut ana, mut ben) = ana_and_ben(
        vec![
            vec![ask(&["@ben"], QUESTION)],
            vec![reply("Ben has to say yes first.")],
            vec![reply("It is Casa do Rio.")],
        ],
        vec![vec![reply("Casa do Rio")]],
    );
    asks(&mut ana);
    ben.later();
    ana.desk.now.set(ana.desk.now.get() + 5_000);
    ana.rest();
    assert_eq!(ana.reply(), "Ben has to say yes first.", "it does not wait for a person");
    ben.answers_card("os.permit", false);
    ana.later();
    assert_eq!(ana.reply(), "It is Casa do Rio.");
    let run = ana.desk.os.desktop().agent.runs.pop().unwrap();
    assert_eq!((&*run.request, &*run.conversation), ("Go on: Ben's agent answered", "desktop"));
    let seen = ana.seen.lock().unwrap().requests.last().unwrap().clone();
    assert!(seen.input.unwrap().contains("Casa do Rio") && seen.earlier.len() == 1);

    // Nobody answers twice, and nobody answers what they were not asked.
    let id = ana.desk.os.circle.talks[0].id.clone();
    let other = json!({ "is": "answer", "id": id, "text": "Another", "sources": [] });
    hub.put("ben", "ana", other);
    ana.later();
    assert_eq!(ana.seen.lock().unwrap().requests.len(), 3);
}

#[test]
fn nobody_waits_for_ever() {
    let (_hub, mut ana, _ben) =
        ana_and_ben(vec![vec![ask(&["ben"], QUESTION)], vec![reply("No answer yet.")]], vec![]);
    asks(&mut ana);
    assert!(ana.desk.os.desktop().agent.runs.last().unwrap().outcome.is_open());
    ana.later();
    assert_eq!(ana.reply(), "No answer yet.");
    assert_eq!(ana.desk.os.desktop().agent.runs.last().unwrap().outcome, Outcome::Done);
}

#[test]
fn it_asks_the_person_before_it_asks_somebody_they_did_not_name() {
    let (hub, mut ana, _ben) =
        ana_and_ben(vec![vec![ask(&["@ben"], QUESTION)], vec![reply("Fine.")]], vec![]);
    ana.asks_agent("which hotel is it? mail ana@ben-hotel.example");
    let card = ana.card().unwrap();
    assert_eq!(card["action"], "The agent wants to ask @ben");
    assert_eq!(card["detail"], QUESTION);
    assert!(hub.letters_for("ben").is_empty());
    ana.answers_card("os.deny", false);
    assert!(hub.letters_for("ben").is_empty() && ana.desk.os.circle.talks.is_empty());
}

#[test]
fn a_group_asks_everybody_in_it() {
    let hub = Hub::default();
    let mut ana = Someone::new(
        &hub,
        "ana",
        vec![vec![ask(&["@trip", "@ben"], "Who has the tickets?")], vec![reply("Eva has them.")]],
    );
    let (mut ben, mut eva) =
        (Someone::new(&hub, "ben", vec![]), Someone::new(&hub, "eva", vec![vec![reply("I have")]]));
    befriend(&mut ana, &mut ben);
    befriend(&mut ana, &mut eva);
    std::fs::create_dir_all(eva.desk.folder.path().join("home/plan")).unwrap();
    let everybody = json!({ "name": "Trip", "people": ["key-ana"], "folders": ["plan"] });
    eva.does("os.group", everybody);
    eva.does("os.change_person", json!({ "person": "key-ana", "answers": "by_itself" }));
    ben.does("os.change_person", json!({ "person": "key-ana", "answers": "never" }));
    ana.does("os.group", json!({ "name": "Trip", "people": ["key-ben", "key-eva"] }));
    ana.asks_agent("ask everybody in @trip, also @ben, who has the tickets");
    [&mut ben, &mut eva].into_iter().for_each(Someone::later);
    ana.desk.now.set(ana.desk.now.get() + 5_000);
    ana.rest();
    assert_eq!(ana.reply(), "Eva has them.");
    let run = ana.desk.os.desktop().agent.runs.pop().unwrap();
    let step = run.steps.iter().find(|it| it.label == "Asked Ben's agent, Eva's agent").unwrap();
    assert_eq!(step.output, "Ben's agent: they give no answer\nEva's agent: I have");
}

#[test]
fn without_a_folder_the_person_writes_the_answer() {
    let (_hub, mut ana, mut ben) = ana_and_ben(vec![], vec![]);
    ben.does("os.change_person", json!({ "person": "key-ana", "folders": [] }));
    ana.does("os.ask_person", json!({ "person": "key-ben", "value": QUESTION }));
    ana.rest();
    ben.later();
    let card = ben.card().unwrap();
    assert_eq!(
        (&card["words"]["allow"], &card["lasting"]),
        (&json!("Write an answer"), &json!(""))
    );
    assert!(ben.seen.lock().unwrap().requests.is_empty(), "no model was asked");
    let talk = ben.desk.os.circle.talks[0].id.clone();
    ben.does("os.answer_person", json!({ "talk": talk, "value": "Casa do Rio" }));
    ben.rest();
    assert!(ben.card().is_none());
    ana.later();
    let answer = Answer::Given { text: "Casa do Rio".into(), sources: vec![] };
    assert_eq!(ana.desk.os.circle.talks[0].answer(), Some(&answer));
}

#[cfg(unix)]
#[test]
fn a_link_leads_nowhere_else() {
    let (_hub, mut ana, mut ben) =
        ana_and_ben(vec![], vec![vec![read("trips/link.md")], vec![reply("I don't know.")]]);
    let home = ben.desk.folder.path().join("home");
    std::os::unix::fs::symlink(home.join("diary.md"), home.join("trips/link.md")).unwrap();
    ana.does("os.ask_person", json!({ "person": "key-ben", "value": QUESTION }));
    ana.rest();
    ben.later();
    let seen = ben.seen.lock().unwrap().requests.clone();
    assert!(!seen[1].history[0].1.ok);
}
