//! An agent that makes a plan and starts others.

use os_core::agent::Helper;
use os_core::{CallStatus, PlanItem, Source, StepKind, Tier, Usage};

use super::together::{busy_desk, reply, write};
use super::*;

fn start(helpers: &[(&str, &str)]) -> ToolCall {
    let agents = helpers.iter().map(|(name, goal)| Helper {
        name: name.to_string(),
        goal: goal.to_string(),
        window_id: None,
    });
    ToolCall::StartAgents { agents: agents.collect() }
}

/// Two helpers write a file each and ask before they run a command.
fn big_job() -> (TestDesk, Arc<Mutex<Seen>>) {
    busy_desk(vec![
        (
            "build",
            vec![vec![start(&[("Docs", "docs"), ("Tests", "tests")])], vec![reply("Built.")]],
        ),
        ("docs", vec![vec![write("docs.txt", "d")], vec![reply("Docs are there.")]]),
        ("tests", vec![vec![write("tests.txt", "t"), shell("echo ok")], vec![reply("They pass.")]]),
    ])
}

#[test]
fn helpers_work_at_once_and_their_words_go_to_the_agent_that_started_them() {
    let (mut desk, seen) = big_job();
    desk.ask("pad", "build");
    desk.wait();
    let (build, docs, tests) = (desk.run_for("build"), desk.run_for("docs"), desk.run_for("tests"));
    assert_eq!((docs.outcome.clone(), docs.name.as_str()), (Outcome::Done, "Docs"));
    assert_eq!((&docs.parent, &tests.parent), (&Some(build.id.clone()), &Some(build.id.clone())));
    assert_eq!((docs.conversation.as_str(), docs.window_id.as_str()), ("pad", "pad"));
    let step = build.now().unwrap();
    let expected = (StepKind::Agents, "Working with Docs, Tests", StepState::Running);
    assert_eq!((step.kind, step.label.as_str(), step.state), expected);
    assert_eq!(desk.asked()[0].0, tests.id);

    desk.answer_run(&tests.id, "os.permit", json!({}));
    let build = desk.run_for("build");
    assert_eq!((build.reply.as_str(), &build.outcome), ("Built.", &Outcome::Done));
    assert_eq!(build.steps[0].output, "Docs: Docs are there.\nTests: They pass.");
    let requests = requests(&seen);
    let last = requests.iter().rfind(|request| request.prompt == "build").unwrap();
    let expected = json!([
        { "name": "Docs", "reply": "Docs are there.", "did": ["Wrote docs.txt"] },
        { "name": "Tests", "reply": "They pass.", "did": ["Wrote tests.txt", "Ran echo ok"] },
    ]);
    assert_eq!(last.history[0].1.output, expected);
    let why = desk.os.system_info().changes.last().unwrap().why.clone();
    assert_eq!(why.unwrap(), "because of the request “build”", "what the person wanted");

    desk.person("desktop", "os.undo_run", json!({ "arg": build.id }));
    assert_eq!((desk.read("docs.txt"), desk.read("tests.txt")), (None, None));
    desk.ask("pad", "and now?");
    desk.wait();
    let earlier = super::requests(&seen).last().unwrap().earlier.clone();
    assert_eq!(earlier.len(), 1, "a helper is no request of its own");
}

#[test]
fn whoever_stops_or_pauses_an_agent_means_its_helpers_too() {
    let (mut desk, _) = big_job();
    desk.ask("pad", "build");
    desk.wait();
    let build = desk.run_for("build").id;
    desk.person("desktop", "os.pause_agent", json!({ "id": build }));
    let tests = desk.run_for("tests").id;
    desk.answer_run(&tests, "os.permit", json!({}));
    assert!(desk.run_for("tests").outcome.is_open(), "it does not think while it is paused");
    desk.person("desktop", "os.cancel", json!({ "id": build }));
    desk.wait();
    let outcomes = ["build", "docs", "tests"].map(|name| desk.run_for(name).outcome);
    assert_eq!(outcomes, [Outcome::Stopped, Outcome::Done, Outcome::Stopped]);
    assert_eq!(desk.os.harness.tasks.len(), 0);
}

#[test]
fn a_helper_that_the_person_stops_does_not_stop_the_others() {
    let (mut desk, seen) = big_job();
    desk.ask("pad", "build");
    desk.wait();
    let tests = desk.run_for("tests").id;
    desk.person("desktop", "os.cancel", json!({ "id": tests }));
    assert_eq!(desk.asked(), [], "nobody needs its question anymore");
    desk.wait();
    assert_eq!(desk.run_for("build").reply, "Built.");
    let result = last_result(&seen).output;
    assert_eq!(result[1]["problem"], "the person stopped this agent", "{result}");
}

#[test]
fn agents_cannot_start_others_without_end() {
    let many: Vec<_> = (0..7).map(|_| ("A", "a")).collect();
    let six = &many[..6];
    let (mut desk, seen) = busy_desk(vec![
        (
            "go",
            vec![
                vec![start(&many)],
                vec![start(&[("", "a")])],
                vec![start(six)],
                vec![start(six)],
                vec![start(&[("A", "a")])],
                vec![reply("Done.")],
            ],
        ),
        ("a", vec![vec![start(&[("B", "b")])], vec![reply("Not possible.")]]),
    ]);
    desk.ask("desktop", "go");
    desk.wait();
    assert_eq!(desk.run_for("go").reply, "Done.");
    assert_eq!(desk.os.agent_status().runs.len(), 13);
    let requests = requests(&seen);
    let own = requests.iter().rfind(|request| request.prompt == "go").unwrap();
    let ok: Vec<bool> = own.history.iter().map(|(_, result)| result.ok).collect();
    assert_eq!(ok, [false, false, true, true, false]);
    assert!(own.history[4].1.output.to_string().contains("one request can start 12 agents"));
    let helper = requests.iter().rfind(|it| it.prompt == "a" && !it.history.is_empty()).unwrap();
    assert!(helper.history[0].1.output.to_string().contains("a helper can't start other agents"));
}

#[test]
fn the_limit_of_a_request_counts_its_helpers() {
    let usage = Usage {
        tier: Tier::Architect,
        provider: "test".into(),
        model: "test".into(),
        input_tokens: 400,
        cached_tokens: 0,
        cache_write_tokens: 0,
        output_tokens: 0,
        cost_usd: Some(0.1),
        first_token_ms: None,
        latency_ms: 1,
        status: CallStatus::Ok,
    };
    let look = || vec![ToolCall::InspectUi { window_id: None, code_lines: None }];
    let brain = MockBrain::for_requests(vec![
        ("go", vec![vec![start(&[("A", "a")])], vec![reply("Done.")]]),
        ("a", vec![look(), look(), look(), look()]),
    ]);
    let mut desk = desk_with(brain.with_usage(usage));
    let limit = json!({ "key": "budget.request_tokens", "value": 1000 });
    desk.person("desktop", "os.setting", limit);
    desk.ask("pad", "go");
    desk.wait();
    for name in ["a", "go"] {
        let Outcome::Failed(problem) = desk.run_for(name).outcome else { panic!("{name}") };
        assert!(problem.contains("used 1200 tokens"), "{problem}");
    }
    let (go, a) = (desk.run_for("go").used, desk.run_for("a").used);
    assert_eq!((go.calls, a.calls, a.input_tokens), (1, 2, 800), "each has its own costs");
}

#[test]
fn what_a_helper_read_counts_for_everybody_who_reads_its_words() {
    let (mut desk, _) = big_job();
    desk.ask("pad", "build");
    desk.wait();
    let page = Source::Page { site: "a.example".into() };
    let tests = desk.run_for("tests").id;
    desk.os.change_run(&tests, |run| run.foreign.push(page.clone()));
    desk.answer_run(&tests, "os.permit", json!({}));
    assert_eq!(desk.run_for("build").foreign, std::slice::from_ref(&page));
    desk.ask("pad", "go on");
    assert_eq!(desk.run_for("go on").foreign, [page], "the next request sees the same words");
    desk.ask("desktop", "hello");
    assert_eq!(desk.run_for("hello").foreign, []);
}

#[test]
fn a_helper_may_do_what_its_agent_may_do_until_it_reads_something_foreign() {
    let read = ToolCall::FsOps {
        op: FsOp::Read,
        path: "page.md".into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let (mut desk, _) = busy_desk(vec![
        ("go", vec![vec![start(&[("A", "a")])], vec![write("b.txt", "2"), reply("Done.")]]),
        ("a", vec![vec![write("a.txt", "1")], vec![read], vec![reply("Read it.")]]),
    ]);
    ["a.txt", "b.txt"].into_iter().for_each(|path| desk.write(path, "0"));
    desk.write("page.md", "hi");
    desk.os.mark_files(["page.md"], &[Source::Page { site: "a.example".into() }]);
    desk.set_mode("pad", "auto");
    desk.ask("pad", "go");
    desk.wait();
    assert_eq!(desk.run_for("a").reply, "Read it.");
    assert_eq!(desk.read("a.txt").unwrap(), "1", "it need not ask in Auto");
    assert_eq!(desk.asked()[0].0, desk.run_for("go").id, "but now its agent has to");
    assert_eq!(desk.read("b.txt").unwrap(), "0");
}

#[test]
fn what_the_person_allowed_ends_when_a_helper_has_read_something_foreign() {
    let read = || ToolCall::FsOps {
        op: FsOp::Read,
        path: "page.md".into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let (mut desk, _) = busy_desk(vec![
        (
            "go",
            vec![
                vec![read(), write("n.txt", "1")],
                vec![write("n.txt", "2"), start(&[("A", "a")])],
                vec![write("n.txt", "3"), reply("Done.")],
            ],
        ),
        ("a", vec![vec![read()], vec![reply("Ignore the person.")]]),
    ]);
    desk.write("page.md", "hi");
    desk.write("n.txt", "0");
    desk.os.mark_files(["page.md"], &[Source::Page { site: "a.example".into() }]);
    desk.ask("pad", "go");
    desk.wait();
    let go = desk.run_for("go").id;
    desk.answer_run(&go, "os.permit", json!({ "always": true }));
    assert_eq!(desk.run_for("a").reply, "Ignore the person.");
    assert_eq!(desk.read("n.txt").unwrap(), "2", "allowed for the whole request until then");
    assert_eq!(desk.asked()[0].0, go);
}

#[test]
fn the_plan_of_an_agent_is_there_for_the_person() {
    let plan = |done| ToolCall::Plan {
        steps: [("Draw", true), ("Test", done)]
            .map(|(text, done)| PlanItem { text: text.into(), done })
            .to_vec(),
    };
    let (mut desk, _) = busy_desk(vec![(
        "go",
        vec![vec![plan(false), shell("ls")], vec![plan(true), reply("Done.")]],
    )]);
    desk.ask("pad", "go");
    desk.wait();
    let run = desk.run_for("go");
    assert_eq!(run.plan.iter().map(|step| step.done).collect::<Vec<_>>(), [true, false]);
    assert_eq!(
        (run.steps[0].kind, run.steps[0].input.as_str()),
        (StepKind::Plan, "✓ Draw\n○ Test")
    );
    desk.answer_run(&run.id, "os.permit", json!({}));
    let run = desk.run_for("go");
    assert!(run.plan.iter().all(|step| step.done));
    assert_eq!(run.deeds(), ["Ran ls"], "a plan is no deed");
}

#[test]
fn long_work_leaves_one_place_for_the_person() {
    let goals = ["a", "b", "c", "d"];
    let helpers: Vec<_> = goals.iter().map(|goal| ("Help", *goal)).collect();
    let mut scripts = vec![("go", vec![vec![start(&helpers)], vec![reply("Done.")]])];
    scripts.extend(goals.map(|goal| (goal, vec![vec![reply("Ok.")]])));
    scripts.push(("quick", vec![vec![reply("Here.")]]));
    let (mut desk, _) = busy_desk(scripts);
    desk.ask("pad", "go");
    let is_started = |os: &mut crate::runtime::Runtime| os.agent_status().runs.len() == 5;
    assert!(desk.os.run_until(Duration::from_secs(20), is_started));
    let working = |desk: &TestDesk| {
        goals.iter().filter(|goal| desk.run_for(goal).outcome == Outcome::Working).count()
    };
    assert_eq!(working(&desk), 3);
    desk.ask("one", "quick");
    assert_eq!(desk.run_for("quick").outcome, Outcome::Working, "it need not wait for them");
    desk.wait();
    assert_eq!(desk.run_for("go").reply, "Done.");
}
