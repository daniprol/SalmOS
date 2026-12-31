//! A program that is played by the test, over pipes, and a real client for the offered windows.

use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Write, pipe};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread::{self, JoinHandle};

use os_core::{
    AgentRequest, Brain, Mode, OsError, OtherState, PlanItem, Progress, Started, StepKind,
    ToolCall, ToolResult,
};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

use super::account;
use super::brain::{Manner, ProgramBrain, Teach};
use super::lines::Event;
use super::offer::Offer;
use crate::gateway::Provider;
use crate::secrets::Keys;

/// The side of the program.
struct Program {
    heard: BufReader<PipeReader>,
    says: PipeWriter,
}

impl Program {
    fn hear(&mut self) -> Value {
        let mut line = String::new();
        self.heard.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn say(&mut self, message: Value) {
        writeln!(self.says, "{message}").unwrap();
    }

    /// Waits for this request and answers it.
    fn answer(&mut self, method: &str, result: Value) -> Value {
        let request = self.hear();
        assert_eq!(request["method"], method, "{request}");
        self.say(json!({ "id": request["id"], "result": result }));
        request["params"].clone()
    }

    /// Up to the first request, and returns that with the parameters of the session.
    fn open(&mut self) -> (Value, Value) {
        self.answer("initialize", json!({ "protocolVersion": 1 }));
        assert_eq!(self.answer("authenticate", json!({}))["methodId"], "api-key");
        let options = [json!({ "id": "model", "currentValue": "gpt-6-luna[high]" })];
        let modes = json!({ "currentModeId": "other" });
        let session = json!({ "sessionId": "s", "modes": modes, "configOptions": options });
        let session = self.answer("session/new", session);
        assert_eq!(self.answer("session/set_mode", json!({}))["modeId"], "edits");
        (self.hear(), session)
    }

    fn update(&mut self, update: Value) {
        let params = json!({ "sessionId": "s", "update": update });
        self.say(json!({ "method": "session/update", "params": params }));
    }

    fn text(&mut self, text: &str) {
        let content = json!({ "type": "text", "text": text });
        self.update(json!({ "sessionUpdate": "agent_message_chunk", "content": content }));
    }

    fn end(&mut self, prompt: &Value) {
        self.say(json!({ "id": prompt["id"], "result": { "stopReason": "end_turn" } }));
    }
}

/// A brain with a program that does what `plays` says.
fn play(plays: impl FnOnce(Program) + Send + 'static) -> (ProgramBrain, JoinHandle<()>) {
    let ((heard, input), (output, says)) = (pipe().unwrap(), pipe().unwrap());
    let started = Started {
        folder: PathBuf::from("/copy"),
        input: Box::new(input),
        output: Box::new(output),
        last_words: Arc::new(|| "warning\nno such model\n".into()),
    };
    let manner = Manner {
        name: "Toy",
        provider: Provider::OpenAi,
        has_plan: false,
        sign_in: Some(json!({ "methodId": "api-key" })),
        mode: "edits",
        session: json!({ "_meta": { "own": 1 } }),
        teach: teach(),
    };
    let brain = ProgramBrain::new(manner, started);
    let program = Program { heard: BufReader::new(heard), says };
    (brain, thread::spawn(move || plays(program)))
}

fn teach() -> Teach {
    let schema = json!({ "type": "object", "properties": { "window_id": {}, "reply": {} } });
    let tool = |name: &str| json!({ "name": name, "description": "About", "input_schema": schema });
    Teach {
        tools: json!([tool("inspect_ui"), tool("fs_ops"), tool("run_command")]),
        guide: "How it works".into(),
        render: |request| request.prompt.clone(),
    }
}

fn request(history: Vec<(ToolCall, ToolResult)>) -> AgentRequest {
    AgentRequest {
        work: Value::Null,
        happened: Value::Null,
        people: Vec::new(),
        code: Vec::new(),
        desktop: json!(null),
        files: Vec::new(),
        task_id: "t1".into(),
        window_id: "notes".into(),
        prompt: "Tidy up".into(),
        about_person: String::new(),
        now: String::new(),
        language: Default::default(),
        background: false,
        mode: Mode::default(),
        on_copy: None,
        target: None,
        given: Vec::new(),
        small_model: false,
        just_did: Vec::new(),
        input: None,
        copied: None,
        state: json!({ "text": "hi" }),
        ui_tree: json!({}),
        services: Vec::new(),
        skills: vec![],
        messages: vec!["type".into()],
        fields: Default::default(),
        earlier: Vec::new(),
        history,
    }
}

/// What the harness is told, and the next call.
fn next(
    brain: &mut ProgramBrain,
    history: Vec<(ToolCall, ToolResult)>,
) -> (Vec<Progress>, Result<ToolCall, OsError>) {
    let mut told = Vec::new();
    let calls = brain.reason(&request(history), &mut |progress| told.push(progress));
    (told, calls.map(|mut calls| calls.remove(0)))
}

#[test]
fn a_program_works_and_its_last_words_are_the_answer() {
    let (mut brain, program) = play(|mut program| {
        let (prompt, session) = program.open();
        assert_eq!(prompt["params"]["prompt"][0]["text"], "Tidy up");
        assert_eq!((&session["cwd"], &session["_meta"]["own"]), (&json!("/copy"), &json!(1)));
        assert_eq!(session["mcpServers"][0]["name"], "salmos");
        program.text("I look first.");
        let step = json!({ "toolCallId": "1", "kind": "execute", "title": "Run it" });
        let with = |state: &str, status: &str, more: Value| {
            let mut update = step.clone();
            update["sessionUpdate"] = state.into();
            update["status"] = status.into();
            update.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            update
        };
        let input =
            json!({ "title": "ls -a", "rawInput": { "command": "/bin/bash -lc \"ls -a\"" } });
        program.update(with("tool_call", "pending", input));
        let shown = json!({ "terminal_output_delta": { "data": "a.txt" } });
        program.update(with("tool_call_update", "in_progress", json!({ "_meta": shown })));
        let output = json!({ "_meta": { "terminal_exit": { "exit_code": 2 } } });
        program.update(with("tool_call_update", "completed", output));
        let entries = [json!({ "content": "Look", "status": "completed" })];
        program.update(json!({ "sessionUpdate": "plan", "entries": entries }));
        let usage = json!({ "inputTokens": 1_000, "cachedReadTokens": 400, "outputTokens": 50 });
        program.update(json!({ "sessionUpdate": "token_usage", "usage": usage }));
        program.text("All ");
        program.text("tidy: [a](/copy/b/a.txt), /copy/c.txt.");
        program.end(&prompt);
    });
    let (told, call) = next(&mut brain, Vec::new());
    assert_eq!(call, Ok(ToolCall::Reply { text: "All tidy: b/a.txt, c.txt.".into() }));
    program.join().unwrap();

    assert!(told.contains(&Progress::Doing("ls -a".into())), "{told:?}");
    let plan = vec![PlanItem { text: "Look".into(), done: true }];
    assert!(told.contains(&Progress::Planned(plan)), "{told:?}");
    let did = told.iter().find_map(|it| if let Progress::Did(did) = it { Some(did) } else { None });
    let did = did.unwrap();
    assert_eq!((did.kind, &*did.input, &*did.output), (StepKind::Command, "ls -a", "a.txt"));
    assert!(!did.ok, "the command said that it failed");
    let used = told.iter().find_map(|it| if let Progress::Used(it) = it { Some(it) } else { None });
    let used = used.unwrap();
    assert_eq!((&*used.model, used.input_tokens, used.cached_tokens), ("gpt-6-luna", 1_000, 400));
    assert!(used.cost_usd.is_some_and(|cost| cost > 0.0));
}

#[test]
fn a_command_waits_for_the_person_and_a_change_of_the_copy_does_not() {
    for (is_allowed, expected) in [(true, "yes"), (false, "no")] {
        let (mut brain, program) = play(move |mut program| {
            let (prompt, _) = program.open();
            let mut ask = |id: u64, kind: &str, title: &str| {
                let options =
                    [("always", "allow_always"), ("yes", "allow_once"), ("no", "reject_once")]
                        .map(|(id, kind)| json!({ "optionId": id, "kind": kind }));
                let step = json!({ "toolCallId": "1", "kind": kind, "title": title });
                let params = json!({ "sessionId": "s", "toolCall": step, "options": options });
                program.say(
                    json!({ "id": id, "method": "session/request_permission", "params": params }),
                );
                program.hear()["result"]["outcome"]["optionId"].clone()
            };
            assert_eq!(ask(70, "edit", "Write a.txt"), "yes");
            assert_eq!(ask(71, "execute", "`rm a.txt`"), expected);
            program.end(&prompt);
        });
        let (_, call) = next(&mut brain, Vec::new());
        let call = call.unwrap();
        let what =
            ToolCall::LetProgram { name: "Toy".into(), what: "rm a.txt".into(), is_command: true };
        assert_eq!(call, what);
        let result = if is_allowed { ToolResult::ok("yes") } else { ToolResult::error("no") };
        let (_, call) = next(&mut brain, vec![(call, result)]);
        assert!(matches!(call, Ok(ToolCall::Reply { .. })), "{call:?}");
        program.join().unwrap();
    }
}

#[test]
fn what_it_read_is_told_with_its_place_in_the_copy() {
    let (mut brain, program) = play(|mut program| {
        let (prompt, _) = program.open();
        let places = ["/copy/b/letter.pdf", "c.txt", "/home/page.txt", "/copy/../a.txt"];
        let places = places.map(|path| json!({ "path": path }));
        let step =
            json!({ "toolCallId": "1", "kind": "read", "title": "Read", "locations": places });
        for (state, status) in [("tool_call", "pending"), ("tool_call_update", "completed")] {
            let mut update = step.clone();
            (update["sessionUpdate"], update["status"]) = (state.into(), status.into());
            program.update(update);
        }
        program.end(&prompt);
    });
    let (told, _) = next(&mut brain, Vec::new());
    program.join().unwrap();
    let did = told.iter().find_map(|it| if let Progress::Did(did) = it { Some(did) } else { None });
    assert_eq!(did.unwrap().files, ["b/letter.pdf", "c.txt", "", ""], "nobody knows the others");
}

#[test]
fn a_request_gets_an_account_that_it_cannot_renew() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join(account::FILE);
    let write = |access: &str| {
        let tokens = json!({ "access_token": access, "refresh_token": "secret" });
        std::fs::write(&file, json!({ "tokens": tokens }).to_string()).unwrap();
    };
    let codex = || ["no-such-node", "codex.js"].map(PathBuf::from);
    write("old");
    let given: Value =
        serde_json::from_str(&account::for_request(folder.path(), codex()).unwrap()).unwrap();
    assert_eq!(given["tokens"], json!({ "access_token": "old", "refresh_token": "" }));
    assert!(std::fs::read_to_string(&file).unwrap().contains("secret"), "it stays with SalmOS");
}

/// Codex is played by a shell.
#[cfg(unix)]
#[test]
fn an_old_account_is_renewed_before_a_request() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join(account::FILE);
    std::fs::write(&file, "{}").unwrap();
    let days = std::time::Duration::from_secs(6 * 24 * 60 * 60);
    let old = std::time::SystemTime::now() - days;
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    let script = folder.path().join("codex.sh");
    let plays = r#"read a; read b; read c
        case "$1 $c" in "app-server "*'"refreshToken":true'*) echo '{"new":1}' > "$CODEX_HOME/auth.json";; esac
        echo '{"id":2}'; read end"#;
    std::fs::write(&script, plays).unwrap();
    let given = account::for_request(folder.path(), ["/bin/sh".into(), script]).unwrap();
    assert_eq!(given, r#"{"new":1}"#);
}

#[test]
fn an_answer_that_was_not_taken_goes_back_to_the_same_session() {
    let (mut brain, program) = play(|mut program| {
        let (prompt, _) = program.open();
        program.say(json!({ "id": 5, "method": "fs/read_text_file", "params": {} }));
        assert_eq!(program.hear()["error"]["code"], -32601);
        program.end(&prompt);
        let prompt = program.hear();
        assert_eq!(prompt["params"]["prompt"][0]["text"], "Not yet");
        program.end(&prompt);
    });
    let (_, call) = next(&mut brain, Vec::new());
    let history = vec![(call.unwrap(), ToolResult::error("Not yet"))];
    assert!(next(&mut brain, history).1.is_ok());
    program.join().unwrap();
}

#[test]
fn a_program_that_ends_or_fails_says_why() {
    let (mut brain, program) = play(|mut program| drop(program.hear()));
    let why = next(&mut brain, Vec::new()).1.unwrap_err();
    assert_eq!(why, OsError::Brain("Toy: no such model".into()));
    program.join().unwrap();

    let (mut brain, program) = play(|mut program| {
        let request = program.hear();
        let error = json!({ "message": "Internal error", "data": { "details": "bad key" } });
        program.say(json!({ "id": request["id"], "error": error }));
    });
    let why = next(&mut brain, Vec::new()).1.unwrap_err();
    assert_eq!(why, OsError::Brain("Toy: Internal error: bad key".into()));
    program.join().unwrap();
}

#[test]
fn the_windows_are_offered_only_to_the_program() {
    let (sender, events) = channel();
    let offer = Offer::start(&teach().tools, "How it works".into(), sender).unwrap();
    let server = offer.for_program();
    let url = server["url"].as_str().unwrap().to_string();
    let key = server["headers"][0]["value"].as_str().unwrap().replace("Bearer ", "");
    // The harness.
    let harness = thread::spawn(move || {
        let Ok(Event::Called(call, answer)) = events.recv() else { panic!("no call") };
        answer.send(ToolResult::ok("A window")).unwrap();
        call
    });
    let client = async move {
        let connect = |key: &str| {
            let config = StreamableHttpClientTransportConfig::with_uri(&*url).auth_header(key);
            ().serve(StreamableHttpClientTransport::from_config(config))
        };
        assert!(connect("wrong").await.is_err());
        let client = connect(&key).await.unwrap();
        let tools = client.list_all_tools().await.unwrap();
        let names: Vec<_> = tools.iter().map(|tool| &*tool.name).collect();
        assert_eq!(names, ["guide", "inspect_ui"], "it has its own tools for files and commands");
        assert!(tools[1].input_schema["properties"].get("reply").is_none());

        let call = async |name: &'static str| {
            let input = json!({ "window_id": "notes" }).as_object().cloned().unwrap();
            let call = CallToolRequestParams::new(name).with_arguments(input);
            let result = json!(client.call_tool(call).await.unwrap());
            (result["isError"] == true, result["content"][0]["text"].clone())
        };
        assert_eq!(call("guide").await, (false, json!("How it works")));
        assert_eq!(call("inspect_ui").await, (false, json!("A window")));
        assert!(call("run_command").await.0 && call("fs_ops").await.0);
    };
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(client);
    let call = harness.join().unwrap();
    assert!(matches!(&call, ToolCall::InspectUi { .. }), "{call:?}");
}

#[test]
fn a_program_that_is_not_here_says_how_to_get_it() {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    let programs = super::programs(&keys, folder.path(), |_| Some("key".into()), &teach());
    let states: Vec<_> = programs.iter().map(|program| (program.look)()).collect();
    let [claude, codex] = &states[..] else { panic!() };
    assert_eq!((claude.state, codex.state), (OtherState::Missing, OtherState::Missing));
    assert!(claude.get.contains("--ignore-scripts"), "{}", claude.get);
    assert_eq!((&*claude.sign_in, &*claude.key), ("", "anthropic"));
    assert!(codex.sign_in.ends_with("login"), "{}", codex.sign_in);
}
