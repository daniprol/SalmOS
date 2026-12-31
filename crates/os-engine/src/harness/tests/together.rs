//! Several agents at the same time.

use os_core::Actor;

use super::*;

pub(super) fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

pub(super) fn write(path: &str, content: &str) -> ToolCall {
    ToolCall::FsOps {
        op: FsOp::Write,
        path: path.into(),
        content: content.into(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

/// A desk with the windows `pad` and `one`, and an agent for each request.
pub(super) fn busy_desk(scripts: Vec<(&str, Vec<Vec<ToolCall>>)>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let brain = MockBrain::for_requests(scripts);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    desk.open("one");
    (desk, seen)
}

impl TestDesk {
    pub(super) fn run_for(&self, request: &str) -> Run {
        self.os.agent_status().runs.into_iter().find(|run| run.request == request).unwrap()
    }

    /// `(run, action)` of every open question.
    pub(super) fn asked(&mut self) -> Vec<(String, String)> {
        let questions = self.os.desktop().questions.into_iter();
        let mut asked: Vec<_> = questions
            .map(|question| match question {
                UiNode::Permission { run, action, .. } => (run, action),
                other => panic!("{other:?}"),
            })
            .collect();
        asked.sort();
        asked
    }

    pub(super) fn answer_run(&mut self, run: &str, answer: &str, payload: Value) {
        let questions = self.os.desktop().questions.into_iter();
        let mut ids = questions.filter_map(|question| match question {
            UiNode::Permission { id, run: about, .. } => (about == run).then_some(id),
            _ => None,
        });
        let mut payload = payload;
        payload["arg"] = json!(ids.next().unwrap());
        self.person("desktop", answer, payload);
        self.wait();
    }
}

#[test]
fn two_agents_work_at_once_and_keep_their_own_steps() {
    let (mut desk, _) = busy_desk(vec![
        ("count", vec![vec![patch("pad", WORD_COUNT), shell("echo a")], vec![reply("Counted.")]]),
        ("greet", vec![vec![shell("echo b")], vec![reply("Hello.")]]),
    ]);
    desk.ask("pad", "count");
    desk.ask("one", "greet");
    desk.wait();
    let (count, greet) = (desk.run_for("count"), desk.run_for("greet"));
    let wants = |run: &Run| (run.id.clone(), "The agent wants to run a shell command".to_string());
    let mut expected = vec![wants(&count), wants(&greet)];
    expected.sort();
    assert_eq!(desk.asked(), expected, "both wait, and each question names its run");

    desk.answer_run(&greet.id, "os.permit", json!({}));
    let greet = desk.run_for("greet");
    assert_eq!((greet.reply.as_str(), greet.deeds()), ("Hello.", vec!["Ran echo b"]));
    assert_eq!(greet.steps[0].output, "b", "each gets its own result");
    assert!(desk.run_for("count").outcome.is_open(), "the other one still waits");
    desk.answer_run(&count.id, "os.deny", json!({}));
    let count = desk.run_for("count");
    assert_eq!((count.reply.as_str(), count.deeds()), ("Counted.", vec!["Changed Pad"]));

    let changes = desk.os.history.part(0..desk.os.history.position()).to_vec();
    let about = |run: &str| changes.iter().filter(|it| it.run.as_deref() == Some(run)).count();
    assert_eq!(about(&count.id), 1);
    let why = changes.iter().find(|it| it.run.as_ref() == Some(&count.id)).unwrap().why.clone();
    assert_eq!(why.unwrap(), "because of the request “count”");
}

#[test]
fn what_the_person_allows_one_agent_is_not_allowed_for_another() {
    let first = vec![
        vec![write("a.txt", "1")],
        vec![write("a.txt", "2"), shell("echo a")],
        vec![reply("Done.")],
    ];
    let second = vec![vec![write("a.txt", "3")], vec![reply("Done.")]];
    let (mut desk, _) = busy_desk(vec![("first", first), ("second", second)]);
    desk.write("a.txt", "0");
    desk.ask("pad", "first");
    desk.wait();
    let first = desk.run_for("first").id;
    desk.answer_run(&first, "os.permit", json!({ "always": true }));
    assert_eq!(desk.read("a.txt").unwrap(), "2");
    desk.ask("one", "second");
    desk.wait();
    assert!(desk.run_for("first").outcome.is_open(), "its yes still counts for itself");
    let second = desk.run_for("second").id;
    assert!(desk.asked().iter().any(|(run, action)| *run == second && action.contains("a.txt")));
    assert_eq!(desk.read("a.txt").unwrap(), "2");
}

#[test]
fn an_app_that_the_agent_uses_belongs_to_the_run() {
    let (mut desk, _) = busy_desk(vec![("trash", vec![vec![send("pad", "trash", json!({}))]])]);
    desk.write("a.txt", "text");
    desk.ask("desktop", "trash");
    desk.wait();
    let run = desk.run_for("trash").id;
    assert_eq!(desk.asked()[0].0, run, "the app's question names the run");
    desk.answer_run(&run, "os.permit", json!({}));
    let changes = desk.os.history.part(0..desk.os.history.position()).to_vec();
    assert_eq!(changes.last().unwrap().run, Some(run.clone()));
    assert!(desk.run_for("trash").can_undo);
    desk.person("desktop", "os.undo_run", json!({ "arg": run }));
    assert_eq!(desk.read("a.txt").unwrap(), "text");
}

#[test]
fn one_agent_can_be_paused_or_stopped_while_the_others_go_on() {
    let (mut desk, seen) = busy_desk(vec![
        ("first", vec![vec![shell("echo a")], vec![reply("First.")]]),
        ("second", vec![vec![shell("echo b")], vec![reply("Second.")]]),
    ]);
    desk.ask("pad", "first");
    desk.ask("one", "second");
    desk.wait();
    let (first, second) = (desk.run_for("first").id, desk.run_for("second").id);
    desk.person("desktop", "os.pause_agent", json!({ "id": first }));
    desk.answer_run(&first, "os.permit", json!({}));
    assert!(desk.run_for("first").paused && desk.run_for("first").outcome.is_open());
    assert_eq!(requests(&seen).len(), 2, "it asks its model nothing more");
    desk.answer_run(&second, "os.permit", json!({}));
    assert_eq!(desk.run_for("second").outcome, Outcome::Done);

    desk.person("desktop", "os.resume_agent", json!({ "arg": first }));
    desk.wait();
    assert_eq!(desk.run_for("first").reply, "First.");
    let late = desk.send(Actor::Human, "desktop", "os.pause_agent", json!({ "id": first }));
    assert!(late.unwrap_err().to_string().contains("does not work any more"));
}

#[test]
fn at_most_four_models_answer_at_once() {
    let scripts = ["a", "b", "c", "d", "e"].map(|name| (name, vec![vec![reply(name)]]));
    let brain = MockBrain::for_requests(scripts.to_vec());
    let mut desk = desk_with(brain);
    for (app, window, prompt) in
        [("one", "one", "a"), ("two", "two", "b"), ("weak", "weak", "c"), ("pad", "pad", "d")]
    {
        if app != "pad" {
            desk.open(app);
        }
        desk.ask(window, prompt);
    }
    desk.ask("desktop", "e");
    let working = |desk: &TestDesk| {
        let runs = desk.os.agent_status().runs.into_iter();
        runs.filter(|run| run.outcome == Outcome::Working).count()
    };
    assert_eq!(working(&desk), 4);
    desk.wait();
    for name in ["a", "b", "c", "d", "e"] {
        assert_eq!(desk.run_for(name).reply, name);
    }
}
