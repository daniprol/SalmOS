//! Requests that a program of others does, here a shell with a script. A `MockBrain` stands for what it wants from
//! SalmOS. Nothing here runs where the computer can't confine a program.

use std::io::{BufRead, BufReader};

use os_core::agent::OwnStep;
use os_core::{
    Actor, AgentProgram, BranchState, CallStatus, HowToStart, OtherAgent, OtherState,
    PictureForModel, Source, Started, StepKind, Tier, UiNode, Usage,
};

use super::together::reply;
use super::*;

/// Speaks for the program after it said `ready`.
struct Toy {
    inner: Box<dyn Brain>,
    started: Started,
    /// What it tells about its own steps, before its first answer.
    news: Vec<Progress>,
    is_ready: bool,
}

impl Brain for Toy {
    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        self.inner.quick(about, state, pictures)
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        if !std::mem::replace(&mut self.is_ready, true) {
            let mut line = String::new();
            let mut output = BufReader::new(&mut self.started.output);
            output.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "ready", "{}", (self.started.last_words)());
        }
        self.news.drain(..).for_each(tell);
        self.inner.reason(request, &mut |_| {})
    }
}

/// A desk with the program `toy`, which runs `script`, wants `answers`, and tells `news`. `None` where nothing can
/// confine it.
fn toy_desk(
    script: &str,
    answers: Vec<Vec<ToolCall>>,
    news: Vec<Progress>,
) -> Option<(TestDesk, Arc<Mutex<Seen>>)> {
    let brain = MockBrain::for_requests(vec![("do it", answers)]);
    let seen = brain.seen();
    let mut desk = TestDesk::new();
    desk.open("pad");
    let how = HowToStart {
        program: "/bin/sh".into(),
        arguments: vec!["-c".into(), format!("{script}\necho ready\nexec cat")],
        ..HowToStart::default()
    };
    let brain = Mutex::new(brain);
    desk.os.other_programs = vec![AgentProgram {
        look: Arc::new(|| OtherAgent {
            id: "toy".into(),
            name: "Toy".into(),
            state: OtherState::Ready,
            ..OtherAgent::default()
        }),
        start: Arc::new(move || Ok(how.clone())),
        talk: Arc::new(move |started| {
            let inner = brain.lock().unwrap().another().unwrap();
            Box::new(Toy { inner, started, news: news.clone(), is_ready: false })
        }),
    }];
    desk.os.confines.then_some((desk, seen))
}

fn step(what: &str, is_command: bool) -> ToolCall {
    ToolCall::LetProgram { name: "Toy".into(), what: what.into(), is_command }
}

impl TestDesk {
    fn ask_toy(&mut self) {
        self.person("pad", "os.ask", json!({ "prompt": "do it", "with": "toy" }));
        self.wait();
    }

    fn answer_toy(&mut self, answer: &str, payload: Value) {
        let (id, ..) = self.question().unwrap();
        let mut payload = payload;
        payload["arg"] = json!(id);
        self.person("desktop", answer, payload);
        self.wait();
    }
}

#[test]
fn a_program_can_change_only_its_copy_and_ends_with_everything_it_started() {
    let script = "echo changed > a.txt
        echo escaped > \"$OUTSIDE/a.txt\" && echo escaped > escaped
        cat \"$OUTSIDE/a.txt\" > stolen || rm stolen
        setsid sleep 1000 & echo $! > child";
    let outside = tempfile::tempdir().unwrap();
    let script = format!("OUTSIDE={}\n{script}", outside.path().display());
    let answers =
        vec![vec![send("pad", "body", json!({ "value": "hello" }))], vec![reply("Done.")]];
    let Some((mut desk, seen)) = toy_desk(&script, answers, Vec::new()) else { return };
    desk.write("a.txt", "mine");
    std::fs::write(outside.path().join("a.txt"), "secret").unwrap();
    desk.ask_toy();

    let run = desk.latest_run();
    assert_eq!(
        (run.outcome, run.program.as_str(), run.reply.as_str()),
        (Outcome::Done, "Toy", "Done.")
    );
    assert_eq!(desk.read("a.txt").as_deref(), Some("mine"));
    assert_eq!(std::fs::read_to_string(outside.path().join("a.txt")).unwrap(), "secret");
    let copy = desk.os.agent_status().branches.pop().unwrap();
    assert_eq!((copy.state, copy.changed.files()), (BranchState::Ready, 2), "a.txt and child");
    assert_eq!(desk.model("pad")["body"], "hello", "a window goes the usual way");
    assert!(requests(&seen)[0].on_copy.as_deref().unwrap().contains("send_message"));

    let folder = desk.os.branches.folder(&copy.id);
    let child = folder.join("files/child");
    let child = std::fs::read_to_string(child).unwrap();
    let state = std::fs::read_to_string(format!("/proc/{}/stat", child.trim()));
    assert!(state.map_or(true, |it| it.contains(") Z")), "it would go on in the copy");
}

#[test]
fn the_person_decides_about_its_own_steps() {
    let answers = vec![
        vec![step("make test", true)],
        vec![step("make", true)],
        vec![step("Fetch a page", false)],
    ];
    let Some((mut desk, seen)) = toy_desk("", answers.clone(), Vec::new()) else { return };
    desk.ask_toy();
    let question = desk.os.desktop().questions.remove(0);
    let UiNode::Permission { action, detail, because, lasting, .. } = question else { panic!() };
    assert_eq!(
        (action.as_str(), detail.as_str()),
        ("Toy wants to run a shell command", "make test")
    );
    assert!(because.contains("a copy of your files"), "{because}");
    assert_eq!(lasting, "Allow for this request");
    desk.answer_toy("os.deny", json!({}));
    assert!(!last_result(&seen).ok);
    desk.answer_toy("os.permit", json!({ "always": true }));
    assert_eq!(desk.question(), None, "and so is the next one");
    assert!(last_result(&seen).ok);
    let steps = desk.latest_run().steps;
    assert_eq!(steps.len(), 2, "the copy, and the no: the program shows its own steps: {steps:?}");

    let Some((mut desk, _)) = toy_desk("", answers, Vec::new()) else { return };
    desk.person("desktop", "os.mode", json!({ "id": "pad", "mode": "yolo", "understood": true }));
    desk.ask_toy();
    assert_eq!(desk.question(), None);
}

#[test]
fn its_own_steps_can_bring_words_of_others() {
    let did = OwnStep {
        kind: StepKind::File,
        what: "Edit a.txt".into(),
        input: String::new(),
        files: Vec::new(),
        output: "ok".into(),
        ok: true,
    };
    let news = |kind| {
        let doing = Progress::Doing("A step".into());
        vec![doing, Progress::Did(OwnStep { kind, ..did.clone() })]
    };
    let command = || vec![vec![step("make", true)]];
    let Some((mut desk, _)) = toy_desk("", command(), news(StepKind::File)) else { return };
    let yolo = json!({ "id": "pad", "mode": "yolo", "understood": true });
    desk.person("desktop", "os.mode", yolo.clone());
    desk.ask_toy();
    assert_eq!((desk.question(), desk.latest_run().foreign), (None, vec![]));
    let labels: Vec<_> = desk.latest_run().steps.into_iter().map(|step| step.label).collect();
    assert_eq!(labels, ["Made a copy of your files", "Edit a.txt"]);

    let Some((mut desk, _)) = toy_desk("", command(), news(StepKind::Use)) else { return };
    desk.person("desktop", "os.mode", yolo);
    desk.ask_toy();
    assert_eq!(desk.latest_run().foreign, [Source::Program { name: "Toy".into() }]);
    assert!(desk.question().is_some(), "a page may have told it to");
    desk.answer_toy("os.permit", json!({ "trust": true }));
    assert_eq!(desk.question(), None);
}

#[test]
fn a_paper_that_it_reads_itself_is_foreign() {
    let look = |file: &str| {
        let (kind, files) = (StepKind::Look, vec![file.into()]);
        let (what, input, output) = ("Read".into(), String::new(), String::new());
        vec![Progress::Did(OwnStep { kind, what, input, files, output, ok: true })]
    };
    let unknown = Source::Program { name: "Toy".into() };
    let paper = Source::File { path: "letter.pdf".into() };
    for (file, sources) in [("a.txt", vec![]), ("letter.pdf", vec![paper]), ("", vec![unknown])] {
        let command = vec![vec![step("make", true)]];
        let Some((mut desk, _)) = toy_desk("", command, look(file)) else { return };
        desk.write("a.txt", "mine");
        desk.person(
            "desktop",
            "os.mode",
            json!({ "id": "pad", "mode": "yolo", "understood": true }),
        );
        desk.ask_toy();
        assert_eq!(desk.latest_run().foreign, sources, "{file}");
        assert_eq!(desk.question().is_some(), !sources.is_empty(), "{file}");
    }
}

/// The same as below by another way: a window that shows a file of the copy, and saves it.
#[test]
fn no_window_opens_files_of_the_copy_while_it_works() {
    let open =
        || json!({ "commands": [{ "cmd": "open_document", "path": "copy-1000000:/a.txt" }] });
    let answers = vec![vec![send("one", "run", open())], vec![reply("Done.")]];
    let Some((mut desk, seen)) = toy_desk("echo new > a.txt", answers, Vec::new()) else { return };
    desk.write("a.txt", "mine");
    desk.open("one");
    desk.person("desktop", "os.mode", json!({ "id": "pad", "mode": "auto" }));
    desk.ask_toy();
    let result = last_result(&seen).output.to_string();
    assert!(result.contains("still works on this copy"), "{result}");
    assert_eq!(desk.os.agent_status().branches[0].id, "copy-1000000");
    desk.person("one", "run", open());
    assert_eq!(desk.os.lines_now("copy-1000000:/a.txt").unwrap()[0].text, "new");
}

/// It could put a link in the way of SalmOS, which has all rights of the person.
#[test]
fn salmos_does_no_work_on_files_for_it() {
    let read = json!({ "tool": "fs_ops", "op": "read", "path": "a.txt" });
    let read = serde_json::from_value(read).unwrap();
    let Some((mut desk, seen)) = toy_desk("", vec![vec![read], vec![reply("Done.")]], Vec::new())
    else {
        return;
    };
    desk.write("a.txt", "mine");
    desk.ask_toy();
    let result = last_result(&seen);
    assert!(!result.ok && result.output.to_string().contains("your own tools"), "{result:?}");
}

#[test]
fn a_limit_stops_it_while_it_works() {
    let used = Usage {
        tier: Tier::Architect,
        provider: "toy".into(),
        model: "toy-1".into(),
        input_tokens: 10,
        cached_tokens: 0,
        cache_write_tokens: 0,
        output_tokens: 10,
        cost_usd: Some(9.0),
        first_token_ms: None,
        latency_ms: 1,
        status: CallStatus::Ok,
    };
    let answers = vec![vec![reply("Done.")]];
    let Some((mut desk, _)) = toy_desk("", answers, vec![Progress::Used(used)]) else { return };
    desk.ask_toy();
    let failure = desk.failure().unwrap();
    assert!(failure.contains("Today's limit"), "{failure}");
    assert_eq!(desk.latest_run().used.cost_usd, 9.0);
}

#[test]
fn it_never_works_without_limits_or_for_a_guest() {
    let answers = || vec![vec![reply("Done.")]];
    let Some((mut desk, seen)) = toy_desk("", answers(), Vec::new()) else { return };
    desk.os.confines = false;
    desk.ask_toy();
    assert!(desk.failure().unwrap().contains("a copy of your files"));
    assert!(requests(&seen).is_empty());

    let Some((mut desk, seen)) = toy_desk("", answers(), Vec::new()) else { return };
    let guest = Actor::Remote("Ana".into());
    let asked = desk.send(guest, "pad", "os.ask", json!({ "prompt": "do it", "with": "toy" }));
    desk.wait();
    assert!(asked.is_err() || desk.failure().is_some(), "SalmOS has no agent of its own here");
    assert!(requests(&seen).is_empty());
}

#[test]
fn all_that_it_did_to_windows_is_one_step_for_undo() {
    let write = |text: &str| vec![send("pad", "body", json!({ "value": text }))];
    let answers = vec![write("one"), write("one two"), vec![reply("Done.")]];
    let Some((mut desk, _)) = toy_desk("true", answers, Vec::new()) else { return };
    let before = desk.model("pad")["body"].clone();
    desk.ask_toy();
    assert_eq!(desk.model("pad")["body"], "one two");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("pad")["body"], before);
}

/// Something that an agent left there may still run, and our own agent opens files with all rights of the person.
#[test]
fn nobody_goes_on_in_a_copy_that_could_not_be_moved_away() {
    let answers = vec![vec![reply("Done.")]];
    let Some((mut desk, seen)) = toy_desk("echo new > a.txt", answers, Vec::new()) else { return };
    desk.write("a.txt", "mine");
    desk.ask_toy();
    let copy = desk.os.agent_status().branches.pop().unwrap();
    let folder = desk.os.branches.folder(&copy.id);
    // As if it had not worked, and something is in the way of the next try.
    std::fs::remove_file(folder.join("settled")).unwrap();
    std::fs::write(folder.join("new-files"), "").unwrap();
    desk.ask_toy();
    assert!(desk.failure().unwrap().contains("could not read all files"));
    let kept = desk.send(Actor::Human, "desktop", "os.keep_branch", json!({ "branch": copy.id }));
    assert!(kept.is_err());
    desk.wait();
    assert_eq!((requests(&seen).len(), desk.read("a.txt").as_deref()), (1, Some("mine")));

    std::fs::remove_file(folder.join("new-files")).unwrap();
    desk.ask_toy();
    assert_eq!(requests(&seen).len(), 1, "it only tries again");
    desk.ask_toy();
    assert_eq!(requests(&seen).len(), 2);
    desk.person("desktop", "os.keep_branch", json!({ "branch": copy.id }));
    desk.wait();
    assert_eq!(desk.read("a.txt").as_deref(), Some("new\n"));
}
