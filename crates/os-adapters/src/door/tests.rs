//! A program comes in through the pipe and uses the tools. The test is the harness.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use os_core::{AnswerCaller, ToolCall, ToolResult};
use rmcp::RoleClient;
use rmcp::model::{CallToolRequestParams, ClientConfig, ContentBlock, Implementation};
use rmcp::service::RunningService;
use serde_json::json;

use super::*;

struct Room {
    file: PathBuf,
    news: Receiver<CallerNews>,
    open: Option<Open>,
    _folder: tempfile::TempDir,
}

fn tools() -> Value {
    let tool = |name: &str| {
        json!({ "name": name, "description": "d", "input_schema": { "type": "object", "properties": {
            "window_id": { "type": "string" }, "new_window": { "type": "boolean" } } } })
    };
    json!(["inspect_ui", "send_message", "patch_window", "fs_ops", "run_command"].map(tool))
}

/// No call waits here, so a test doesn't either.
fn room() -> Room {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("salmos.door.json");
    let (tell, news) = channel();
    let tell: Mutex<Sender<CallerNews>> = Mutex::new(tell);
    let hear: HearCaller = Arc::new(move |it| drop(tell.lock().unwrap().send(it)));
    let desk = Desk::new(&tools(), "the guide".into(), Duration::ZERO);
    let open = Some(Open::new(&file, desk, hear).unwrap());
    Room { file, news, open, _folder: folder }
}

impl Room {
    fn called(&self) -> (u64, String, ToolCall, AnswerCaller) {
        match self.news.recv_timeout(Duration::from_secs(20)).unwrap() {
            CallerNews::Called { caller, name, call, answer } => (caller, name, *call, answer),
            CallerNews::Left { .. } => panic!("it left"),
        }
    }

    fn address(&self) -> Address {
        serde_json::from_slice(&fs::read(&self.file).unwrap()).unwrap()
    }
}

/// An agent that is in, as Claude Code would be. The pipe has a test of its own.
async fn agent(room: &Room) -> RunningService<RoleClient, ClientConfig> {
    let address = room.address();
    let mut stream = TcpStream::connect(address.address).await.unwrap();
    stream.write_all(address.key.as_bytes()).await.unwrap();
    let mut proof = vec![0; address.proof.len()];
    stream.read_exact(&mut proof).await.unwrap();
    assert_eq!(proof, address.proof.as_bytes());
    let mut me = ClientConfig::default();
    me.client_info = Implementation::new("claude-code", "1");
    me.serve(stream).await.unwrap()
}

/// What a tool says, and whether it went well.
async fn call(
    agent: &RunningService<RoleClient, ClientConfig>,
    name: &'static str,
    input: Value,
) -> (bool, String) {
    let request = CallToolRequestParams::new(name)
        .with_arguments(input.as_object().cloned().unwrap_or_default());
    let result = agent.call_tool(request).await.unwrap();
    let texts = result.content.iter().filter_map(ContentBlock::as_text);
    (result.is_error != Some(true), texts.map(|it| it.text.clone()).collect())
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

#[test]
fn an_agent_uses_the_few_tools_and_leaves() {
    let room = room();
    let runtime = runtime();
    runtime.block_on(async {
        let agent = agent(&room).await;
        let tools = agent.list_all_tools().await.unwrap();
        let names: Vec<&str> = tools.iter().map(|tool| &*tool.name).collect();
        assert_eq!(names, ["guide", "inspect_ui", "send_message", "patch_window", "done", "wait"]);
        assert!(!json!(tools).to_string().contains("new_window"));
        assert_eq!(call(&agent, "guide", json!({})).await, (true, "the guide".into()));
        for unknown in ["fs_ops", "run_command", "let_in", "reply"] {
            assert!(!call(&agent, unknown, json!({ "text": "x", "name": "x" })).await.0);
        }

        call(&agent, "inspect_ui", json!({ "window_id": "pad" })).await;
        let (caller, name, asked, answer) = room.called();
        assert_eq!((caller, name.as_str()), (1, "Claude Code"));
        assert!(matches!(asked, ToolCall::InspectUi { window_id: Some(id), .. } if id == "pad"));
        answer(ToolResult::ok(json!("a button")));
        assert_eq!(call(&agent, "wait", json!({})).await, (true, "a button".into()));
        call(&agent, "done", json!({ "text": "I looked." })).await;
        assert!(matches!(room.called().2, ToolCall::Reply { text } if text == "I looked."));
        agent.cancel().await.unwrap();
    });
    let left = room.news.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(matches!(left, CallerNews::Left { caller: 1 }));
}

#[test]
fn a_call_that_takes_long_is_not_lost() {
    let room = room();
    let runtime = runtime();
    runtime.block_on(async {
        let agent = agent(&room).await;
        assert!(!call(&agent, "wait", json!({})).await.0, "nothing waits");
        for id in ["a", "b", "c"] {
            let (ok, text) = call(&agent, "inspect_ui", json!({ "window_id": id })).await;
            assert!(ok && text.contains("waits for the person"), "{text}");
        }
        let (first, second, third) = (room.called().3, room.called().3, room.called().3);
        assert!(call(&agent, "wait", json!({})).await.1.contains("waits for the person"));
        first(ToolResult::ok(json!("one")));
        second(ToolResult::ok(json!("two")));
        assert_eq!(call(&agent, "wait", json!({})).await.1, "one");
        assert_eq!(call(&agent, "wait", json!({})).await.1, "two");
        drop(third);
        let (ok, text) = call(&agent, "wait", json!({})).await;
        assert!(!ok && text.contains("did not happen"), "{text}");
    });
}

#[test]
fn only_who_knows_the_secret_comes_in_and_only_as_long_as_it_is_open() {
    let mut room = room();
    let address = room.address();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&room.file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let runtime = runtime();
    runtime.block_on(async {
        let mut stream = TcpStream::connect(address.address).await.unwrap();
        stream.write_all("x".repeat(address.key.len()).as_bytes()).await.unwrap();
        let mut said = Vec::new();
        // The end can come as an error, because there is nobody who reads the rest.
        let _ = stream.read_to_end(&mut said).await;
        assert!(said.is_empty(), "it doesn't even say that it is SalmOS");
    });
    drop(room.open.take());
    assert!(!room.file.exists());
    let nobody = pass_on(&room.file, io::empty(), io::sink());
    assert!(nobody.unwrap_err().to_string().contains("Settings"));
}

#[test]
fn the_pipe_says_nothing_to_another_program() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("door.json");
    let other = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = Address {
        address: other.local_addr().unwrap(),
        key: secret().unwrap(),
        proof: secret().unwrap(),
    };
    fs::write(&file, serde_json::to_vec(&address).unwrap()).unwrap();
    let heard = thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut stream, _) = other.accept().unwrap();
        let mut key = vec![0; address.key.len()];
        stream.read_exact(&mut key).unwrap();
        stream.write_all("x".repeat(address.proof.len()).as_bytes()).unwrap();
        let mut rest = Vec::new();
        let _ = stream.read_to_end(&mut rest);
        rest
    });
    assert!(pass_on(&file, io::Cursor::new("what I work on"), io::sink()).is_err());
    assert!(heard.join().unwrap().is_empty());
}

#[test]
fn the_pipe_passes_on_both_ways() {
    let room = room();
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": "codex-mcp-client", "version": "1" } } });
    // It ends when its input ends, and what was on its way back still comes.
    let mut said = Vec::new();
    pass_on(&room.file, io::Cursor::new(format!("{hello}\n")), &mut said).unwrap();
    let said = String::from_utf8(said).unwrap();
    assert!(said.contains("SalmOS") && said.contains("Begin with"), "{said}");
}

#[test]
fn a_program_that_never_says_hello_has_a_name_too() {
    let room = room();
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "inspect_ui", "arguments": {}, "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": { "name": "codex-mcp-client", "version": "1" } } } });
    let mut said = Vec::new();
    pass_on(&room.file, io::Cursor::new(format!("{call}\n")), &mut said).unwrap();
    assert_eq!(room.called().1, "Codex", "{}", String::from_utf8_lossy(&said));
}
