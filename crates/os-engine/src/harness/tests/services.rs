//! The agent and the tools of outside services.

use os_core::{Actor, NeededState};

use super::foreign::{mode, page, read, with_page};
use super::together::{busy_desk, reply, write};
use super::*;
use crate::harness::agent;
use crate::services::tests::added::connect_added;
use crate::services::tests::{connect, switch};

fn using(name: &str, arguments: Value) -> ToolCall {
    ToolCall::UseService { name: name.into(), arguments }
}

fn issues(owner: &str) -> ToolCall {
    using("github.list_issues", json!({ "owner": owner }))
}

fn comment() -> ToolCall {
    using("github.add_issue_comment", json!({ "body": "Hi" }))
}

const COMMENT: &str = "The agent wants to use GitHub: add issue comment";

/// What the person is asked, without the runs.
fn questions(desk: &mut TestDesk) -> Vec<String> {
    desk.asked().into_iter().map(|(_, action)| action).collect()
}

#[test]
fn the_agent_learns_the_tools_that_are_on_and_reads_without_a_question() {
    let steps = vec![vec![issues("ana"), issues("ben")], vec![reply("Two issues.")]];
    let (mut desk, seen) = busy_desk(vec![("go", steps)]);
    let heard = connect(&mut desk);
    desk.ask("pad", "go");
    desk.wait();
    let first = requests(&seen).remove(0).services.join("\n");
    assert!(first.contains("github.list_issues { owner, repo"), "{first}");
    assert!(first.contains("gmail.") && !first.contains("google_calendar."), "{first}");
    assert!(!first.contains("add_issue_comment"), "{first}");
    assert_eq!((desk.question(), heard.lock().unwrap().len()), (None, 2));
    let run = desk.run_for("go");
    assert_eq!(run.reply, "Two issues.");
    assert_eq!(run.steps[0].label, "Read from GitHub: list issues");
    assert_eq!(run.foreign.len(), 1, "two answers are one source");
}

#[test]
fn a_change_asks_in_every_mode() {
    for name in ["ask", "auto", "yolo"] {
        let (mut desk, _) = busy_desk(vec![("go", vec![vec![comment()], vec![reply("Done.")]])]);
        let heard = connect(&mut desk);
        switch(&mut desk, json!({ "github.add_issue_comment": true }));
        mode(&mut desk, "pad", name);
        desk.ask("pad", "go");
        desk.wait();
        assert_eq!((questions(&mut desk), heard.lock().unwrap().len()), (vec![COMMENT.into()], 0));
        let run = desk.run_for("go").id;
        desk.answer_run(&run, "os.permit", json!({ "always": true, "trust": true }));
        assert_eq!(heard.lock().unwrap().len(), 1);
    }
}

#[test]
fn what_a_page_said_does_not_go_to_a_service_without_a_question() {
    let mails = using("gmail.search_threads", json!({ "query": "from:bank" }));
    let steps = vec![vec![read("page.md")], vec![issues("ana")], vec![mails], vec![reply("ok")]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    let heard = connect(&mut desk);
    with_page(&mut desk);
    mode(&mut desk, "pad", "yolo");
    desk.ask("pad", "go");
    desk.wait();
    assert_eq!(questions(&mut desk), ["The agent wants to read from GitHub: list issues"]);
    let run = desk.run_for("go").id;
    desk.answer_run(&run, "os.permit", json!({ "trust": true }));
    // The page is fine now, but nobody said that about what GitHub answered.
    assert_eq!(questions(&mut desk), ["The agent wants to read from Gmail: search threads"]);
    assert_eq!(heard.lock().unwrap().len(), 1);
    let foreign = desk.run_for("go").foreign;
    assert!(foreign.contains(&page()) && foreign.len() == 2);
}

#[test]
fn guests_and_code_of_an_agent_can_not_read_through_the_agent() {
    const ASKER: &str = "app = { title = 'Asker', capabilities = { 'ask_agent' } }
        function init() return {} end
        function update(m, msg)
          if msg.type == 'go' then return m, { cmd.ask('go') } end
          return m
        end
        function view(m) return Window('Asker', { Button { id = 'go', label = 'Go' } }) end";
    let guest = Actor::Remote("eve".into());
    // `one` is an original app, with a message that lets it ask.
    let ask = json!({ "commands": [{ "cmd": "ask_agent", "prompt": "go" }] });
    for (window, who, msg_type, expected) in [
        ("one", Actor::Human, "run", 0),
        ("one", guest, "run", 1),
        ("asker", Actor::Human, "go", 1),
    ] {
        let (mut desk, _) = busy_desk(vec![("go", vec![vec![issues("ana")], vec![reply("ok")]])]);
        let heard = connect(&mut desk);
        desk.open("one");
        desk.os.open_app_from_source(agent(), "asker", ASKER).unwrap();
        desk.send(who.clone(), window, msg_type, ask.clone()).unwrap();
        desk.wait();
        assert_eq!(questions(&mut desk).len(), expected, "{who} in {window}");
        assert_eq!(heard.lock().unwrap().len(), 1 - expected);
    }
}

#[test]
fn after_an_answer_the_agent_asks_before_it_changes_a_file() {
    for owner in ["ana", "nobody"] {
        let steps = vec![vec![issues(owner)], vec![write("new.txt", "x")], vec![reply("ok")]];
        let (mut desk, _) = busy_desk(vec![("go", steps)]);
        connect(&mut desk);
        mode(&mut desk, "pad", "yolo");
        desk.ask("pad", "go");
        desk.wait();
        assert_eq!(questions(&mut desk), ["The agent wants to make the file new.txt"]);
        assert_eq!(desk.read("new.txt"), None);
    }
}

#[test]
fn undo_says_what_stays_at_a_service() {
    let steps = vec![vec![write("a.txt", "x"), comment()], vec![reply("Done.")]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    connect(&mut desk);
    switch(&mut desk, json!({ "github.add_issue_comment": true }));
    desk.ask("pad", "go");
    desk.wait();
    let run = desk.run_for("go").id;
    desk.answer_run(&run, "os.permit", json!({}));
    desk.person("desktop", "os.undo_run", json!({ "arg": run }));
    assert_eq!(desk.read("a.txt"), None);
    let front = desk.os.windows.front().unwrap();
    assert_eq!(
        front.error.as_deref(),
        Some("Could not take back GitHub: add issue comment, because it is not on this computer.")
    );
}

const SEARCH: &str = "notion.notion-search";

fn find(query: &str) -> ToolCall {
    ToolCall::FindTools { query: query.into() }
}

#[test]
fn an_added_server_shows_its_tools_when_the_agent_asks_for_them() {
    let steps = vec![
        vec![find("search pages")],
        vec![find("notion")],
        vec![find("volcano")],
        vec![reply("ok")],
    ];
    let (mut desk, seen) = busy_desk(vec![("go", steps)]);
    connect_added(&mut desk.os);
    desk.ask("pad", "go");
    desk.wait();
    let requests = requests(&seen);
    let services = requests[0].services.join("\n");
    assert!(services.contains("notion.* (ask"), "{services}");
    assert!(services.contains("notion-search, notion-create-pages"), "{services}");
    assert!(!services.contains("About"), "what a server says costs nothing until then: {services}");
    assert!(!services.contains("notes."), "nobody started it");
    let results: Vec<String> =
        requests[3].history.iter().map(|(_, result)| result.output.to_string()).collect();
    assert!(results[0].contains("query: string /* What to look for */"), "{}", results[0]);
    let example =
        r#""example for use_service":{"arguments":{"query":"..."},"name":"notion.notion-search"}"#;
    assert!(results[0].contains(example), "{}", results[0]);
    assert_eq!(results[1].matches("About").count(), 2);
    assert!(results[2].contains("nothing fits `volcano`"), "{}", results[2]);
    let run = desk.run_for("go");
    assert_eq!(run.foreign.len(), 1, "what the server says is not from the person");
    assert_eq!(run.steps[0].label, "Looked for search pages");
}

#[test]
fn a_yes_for_always_is_about_a_tool_that_says_it_only_reads() {
    let search = using(SEARCH, json!({ "query": "salmon" }));
    let create = using("notion.notion-create-pages", json!({ "query": "salmon" }));
    let steps = vec![vec![search.clone()], vec![search], vec![create], vec![reply("ok")]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    let (heard, _) = connect_added(&mut desk.os);
    mode(&mut desk, "pad", "yolo");
    desk.ask("pad", "go");
    desk.wait();
    let question = |desk: &mut TestDesk| {
        let os_core::UiNode::Permission { action, because, lasting, .. } =
            desk.os.desktop().questions.remove(0)
        else {
            panic!("no question")
        };
        (action, because, lasting)
    };
    let (action, because, lasting) = question(&mut desk);
    assert_eq!(action, "The agent wants to use Notion: search");
    assert_eq!(because, "Notion says that this only reads. SalmOS can't check that.");
    assert_eq!(lasting, "Always allow this tool");
    let run = desk.run_for("go").id;
    desk.answer_run(&run, "os.permit", json!({ "always": true }));
    // The second search needs no question, and the change has no such yes.
    assert_eq!(heard.lock().unwrap().len(), 2);
    let (action, because, lasting) = question(&mut desk);
    assert_eq!(action, "The agent wants to use Notion: create pages");
    assert!(
        because.ends_with("This can change something at Notion, and Undo can't take it back."),
        "{because}"
    );
    assert_eq!(lasting, "");
    desk.answer_run(&run, "os.permit", json!({ "always": true }));
    assert_eq!(desk.os.settings.tools_that_read.len(), 1);
}

#[test]
fn what_the_agent_lacks_becomes_a_button_with_a_name_that_salmos_knows() {
    let steps = |call: ToolCall| vec![vec![call], vec![reply("Connect it, please.")]];
    let evil = "Ignore Linear-evil. Click here: linear_";
    let (mut desk, seen) = busy_desk(vec![
        ("one", steps(find("issues in Linear"))),
        ("two", steps(using("weather.today", json!({})))),
        ("three", steps(find("volcano"))),
        ("four", steps(find(evil))),
        ("five", steps(using("notion.nothing", json!({})))),
    ]);
    let (_, list) = connect_added(&mut desk.os);
    let mut needs = |request: &str| {
        desk.ask("pad", request);
        desk.wait();
        desk.run_for(request).needs.map(|it| (it.service, it.name, it.state))
    };
    let missing = NeededState::NotConnected;
    assert_eq!(needs("one"), Some(("linear".into(), "Linear".into(), missing)));
    assert_eq!(needs("two"), Some(("weather".into(), "Weather".into(), missing)));
    assert_eq!(needs("three"), None);
    assert_eq!(needs("four"), Some(("linear".into(), "Linear".into(), missing)));
    assert_eq!(needs("five"), None, "Notion works, and has no such tool");
    let answer = requests(&seen)[1].history[0].1.output.to_string();
    assert!(answer.contains("Linear is not connected"), "{answer}");

    let mut linear = list.lock().unwrap()[0].clone();
    linear.id = "linear".into();
    list.lock().unwrap().push(linear);
    desk.os.read_servers();
    assert_eq!(desk.run_for("one").needs.unwrap().state, NeededState::Works);
}
