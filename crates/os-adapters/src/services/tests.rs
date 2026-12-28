//! The services against small servers on this computer. No network, no account.

use std::sync::Mutex;
use std::thread;

use os_core::{OAuth, Service, ServiceTool, SignIn};
use serde_json::{Value, json};

use super::*;
use crate::gateway::tests::server::{Seen, serve, serve_bytes};

fn tool(id: &str, only_reads: bool) -> ServiceTool {
    let (about, arguments, scope) = Default::default();
    ServiceTool { id: id.into(), about, arguments, only_reads, scope, said: None }
}

fn github(address: &str) -> Service {
    Service {
        id: "github".into(),
        name: "GitHub".into(),
        about: String::new(),
        address: address.into(),
        sign_in: SignIn::Key {
            page: String::new(),
            advice: String::new(),
            try_with: "get_me".into(),
        },
        headers: vec![("X-MCP-Toolsets".into(), "default,actions".into())],
        in_header: vec!["owner".into(), "repo".into()],
        tools: Vec::new(),
    }
}

/// `google` plays the part that gives tokens.
fn gmail(address: &str, google: &str) -> Service {
    let sign_in = SignIn::Browser(OAuth {
        client: "service.google".into(),
        client_page: String::new(),
        authorize: "https://accounts.example/auth?x=1".into(),
        token: format!("{google}/token"),
    });
    Service { id: "gmail".into(), name: "Gmail".into(), sign_in, ..github(address) }
}

fn answer(result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "result": result })
}

fn said(text: &str) -> Value {
    answer(json!({ "resultType": "complete", "content": [{ "type": "text", "text": text }] }))
}

struct Desk {
    keys: Arc<Keys>,
    services: Services,
    _folder: tempfile::TempDir,
}

fn desk(keys: &[(&str, &str)]) -> Desk {
    desk_with(keys, |_| Ok(()))
}

fn desk_with(
    entered: &[(&str, &str)],
    open: impl Fn(&str) -> Result<(), OsError> + Send + Sync + 'static,
) -> Desk {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    entered.iter().for_each(|(name, key)| keys.keep(name, key).unwrap());
    let workspace = folder.path().join("workspace");
    Desk { services: with_browser(keys.clone(), workspace, open), keys, _folder: folder }
}

/// Uses a tool of GitHub once, and returns what came of it and what the server saw.
fn once(status: &'static str, said: Value, only_reads: bool) -> (Result<Value, String>, Seen) {
    let desk = desk(&[("service.github", "ghp-secret")]);
    let (url, server) = serve(vec![(status, said)]);
    let arguments = json!({ "owner": "ana", "repo": "é", "perPage": 5 });
    let result =
        (desk.services.call)(&github(&url), &tool("github.list_issues", only_reads), &arguments);
    (result.map_err(|error| error.to_string()), server.join().unwrap().remove(0))
}

#[test]
fn a_call_is_one_request_as_the_protocol_wants_it() {
    let (result, seen) = once("200 OK", said("[1, 2]"), true);
    assert_eq!(result, Ok(json!([1, 2])));
    for header in [
        "authorization: bearer ghp-secret",
        "mcp-protocol-version: 2026-07-28",
        "mcp-method: tools/call",
        "mcp-name: list_issues",
        "mcp-param-owner: ana",
        "x-mcp-toolsets: default,actions",
        "accept: application/json, text/event-stream",
    ] {
        assert!(seen.head.contains(&format!("{header}\r\n")), "{header} is not in {}", seen.head);
    }
    // The test server makes the head lower case, and with it the base64 of `é`.
    assert!(seen.head.contains("mcp-param-repo: =?base64?w6k=?="), "{}", seen.head);
    assert_eq!((&seen.body["method"], &seen.body["id"]), (&json!("tools/call"), &json!(1)));
    let params = &seen.body["params"];
    assert_eq!(params["name"], "list_issues");
    assert_eq!(params["arguments"], json!({ "owner": "ana", "repo": "é", "perPage": 5 }));
    assert_eq!(params["_meta"]["io.modelcontextprotocol/protocolVersion"], "2026-07-28");
    assert!(!seen.text.contains("ghp-secret"));
}

#[test]
fn an_answer_can_be_data_texts_a_file_or_a_stream() {
    let read = |result: Value| once("200 OK", answer(result), true).0.unwrap();
    let data =
        json!({ "structuredContent": { "a": 1 }, "content": [{ "type": "text", "text": "x" }] });
    assert_eq!(read(data), json!({ "a": 1 }));
    let file = json!({ "content": [
        { "type": "text", "text": "a file" },
        { "type": "resource", "resource": { "uri": "x", "text": "fn main() {}" } },
        { "type": "image", "data": "aaaa" },
    ] });
    assert_eq!(read(file), json!(["a file", "fn main() {}", "(image, which SalmOS can't show)"]));

    let progress = json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": {} });
    let events = format!(
        ": hello\r\n\r\nevent: message\r\ndata: {progress}\r\n\r\ndata: {}\r\n\r\n",
        said("done")
    );
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
    let (url, server) = serve_bytes(vec![format!("{head}{events}").into_bytes()]);
    let desk = desk(&[("service.github", "ghp-other")]);
    let result = (desk.services.call)(&github(&url), &tool("github.get_me", true), &json!({}));
    assert_eq!(result, Ok(json!("done")));
    server.join().unwrap();
}

#[test]
fn an_answer_counts_although_the_server_keeps_the_stream_open() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (over, is_over) = std::sync::mpsc::channel::<()>();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = std::io::Read::read(&mut stream, &mut [0; 4096]);
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n";
        let events = format!("{head}data: {}\n\n", said("ghp-secret is done"));
        std::io::Write::write_all(&mut stream, events.as_bytes()).unwrap();
        // It closes only after the answer was read.
        let _ = is_over.recv();
    });
    let desk = desk(&[("service.github", "ghp-secret")]);
    let result = (desk.services.call)(&github(&url), &tool("github.get_me", true), &json!({}));
    assert_eq!(result, Ok(json!("(hidden) is done")), "and nobody gets the key");
    drop(over);
    server.join().unwrap();
}

#[test]
fn what_goes_wrong_is_said_without_the_key() {
    let failed = |status, answer, only_reads| once(status, answer, only_reads).0.unwrap_err();
    let error = failed("401 Unauthorized", json!("ghp-secret is wrong"), true);
    assert!(error.contains("GitHub doesn't accept the key") && error.contains("Connections"));
    assert!(failed("403 Forbidden", json!("no"), true).contains("no right"));
    let refused = json!({ "isError": true, "content": [
        { "type": "text", "text": "ghp-secret may not see ana/x" }
    ] });
    assert_eq!(failed("200 OK", answer(refused), true), "GitHub: (hidden) may not see ana/x");
    let error = json!({ "id": 1, "error": { "code": -32602, "message": "no such tool" } });
    assert_eq!(failed("400 Bad Request", error, true), "GitHub: no such tool");
    let asks = answer(json!({ "resultType": "input_required" }));
    assert!(failed("200 OK", asks, true).contains("wants to know more"));
    let page = failed("502 Bad Gateway", json!("x".repeat(5000)), true);
    assert!(page.contains("HTTP 502") && page.len() < 500, "{page}");

    let (url, server) = serve_bytes(vec![Vec::new()]);
    let desk = desk(&[("service.github", "ghp-other")]);
    let change = tool("github.issue_write", false);
    let error = (desk.services.call)(&github(&url), &change, &json!({})).unwrap_err().to_string();
    assert!(error.ends_with("Look at GitHub whether it worked"), "{error}");
    assert_eq!(server.join().unwrap().len(), 1, "it is not repeated");
}

#[test]
fn a_redirect_does_not_get_the_key() {
    let (elsewhere, other) = serve(vec![("200 OK", said("got it"))]);
    let status: &'static str = format!("307 Moved\r\nlocation: {elsewhere}").leak();
    let (result, _) = once(status, json!({}), true);
    assert!(result.unwrap_err().contains("HTTP 307"));
    assert!(!other.is_finished(), "nobody called there");
}

const CLIENT: (&str, &str) = ("service.google", "my-client my-secret");

fn token(name: &str) -> (&'static str, Value) {
    ("200 OK", json!({ "access_token": name, "expires_in": 3600 }))
}

#[test]
fn a_token_is_used_until_the_service_refuses_it() {
    let (google, tokens) = serve(vec![token("first"), token("second")]);
    let refused = ("401 Unauthorized", json!({}));
    let ok = || ("200 OK", said("ok"));
    let (url, calls) = serve(vec![ok(), ok(), refused, ok()]);
    let desk = desk(&[CLIENT, ("service.gmail", "refresh-1")]);
    let service = gmail(&url, &google);
    for _ in 0..3 {
        let result = (desk.services.call)(&service, &tool("gmail.list_labels", true), &json!({}));
        assert_eq!(result, Ok(json!("ok")));
    }
    let used: Vec<bool> =
        calls.join().unwrap().iter().map(|seen| seen.head.contains("bearer first")).collect();
    assert_eq!(used, [true, true, true, false]);
    let form = &tokens.join().unwrap()[0].text;
    for field in ["grant_type=refresh_token", "refresh_token=refresh-1", "client_id=my-client"] {
        assert!(form.contains(field), "{form}");
    }
}

#[test]
fn a_sign_in_that_is_over_says_so() {
    let (google, _tokens) = serve(vec![("400 Bad Request", json!({ "error": "invalid_grant" }))]);
    let desk = desk(&[CLIENT, ("service.gmail", "refresh-1")]);
    let service = gmail("http://127.0.0.1:1", &google);
    let result = (desk.services.call)(&service, &tool("gmail.list_labels", true), &json!({}));
    assert!(result.unwrap_err().to_string().contains("sign in again"));
}

/// Plays the web browser: it goes to the address in `redirect_uri` with each of these ends.
fn browser(
    ends: Vec<&'static str>,
    opened: Arc<Mutex<String>>,
) -> impl Fn(&str) -> Result<(), OsError> + Send + Sync {
    move |page| {
        *opened.lock().unwrap() = page.into();
        let page = url::Url::parse(page).unwrap();
        let field = |name: &str| {
            page.query_pairs().find(|(known, _)| known == name).unwrap().1.into_owned()
        };
        let (back, state) = (field("redirect_uri"), field("state"));
        let ends = ends.clone();
        thread::spawn(move || {
            for end in ends {
                let url = format!("{back}{}", end.replace("STATE", &state));
                let _ = crate::http::client(&url).get(&url).call();
            }
        });
        Ok(())
    }
}

#[test]
fn a_sign_in_ends_with_a_lasting_token_among_the_keys() {
    let opened = Arc::new(Mutex::new(String::new()));
    let ends = vec!["/favicon.ico", "/?code=evil&state=guessed", "/?state=STATE&code=4%2Fgood"];
    let answer = json!({ "access_token": "a", "refresh_token": "lasting", "expires_in": 3600 });
    let (google, tokens) = serve(vec![("200 OK", answer)]);
    let desk = desk_with(&[CLIENT], browser(ends, opened.clone()));
    let scopes = ["scope/one".to_string(), "scope/two".to_string()];
    (desk.services.sign_in)(&gmail("", &google), &scopes, Arc::new(|_| ())).unwrap();
    assert_eq!(desk.keys.read("service.gmail"), Ok(Some("lasting".into())));

    let page = opened.lock().unwrap().clone();
    assert!(page.starts_with("https://accounts.example/auth?x=1&client_id=my-client&"), "{page}");
    for part in ["scope=scope%2Fone+scope%2Ftwo", "code_challenge_method=S256", "offline"] {
        assert!(page.contains(part), "{part} is not in {page}");
    }
    assert!(!page.contains("my-secret"));
    let form = tokens.join().unwrap().remove(0).text;
    assert!(form.contains("code=4%2Fgood") && form.contains("code_verifier="), "{form}");
}

#[test]
fn whoever_signs_out_while_the_page_is_open_stays_out() {
    let answer = json!({ "refresh_token": "new" });
    let (google, _tokens) = serve(vec![("200 OK", answer)]);
    let desk = desk_with(&[CLIENT, ("service.gmail", "old")], |_| Ok(()));
    let go = browser(vec!["/?state=STATE&code=good"], Arc::default());
    let keys = desk.keys.clone();
    let open = move |page: &str| keys.keep("service.gmail", "").and_then(|()| go(page));
    let error = sign_in(&desk.keys, &gmail("", &google), &[], &open).unwrap_err();
    assert!(error.to_string().contains("changed in the meantime"), "{error}");
    assert_eq!(desk.keys.read("service.gmail"), Ok(None));
}

#[test]
fn a_refused_sign_in_keeps_nothing() {
    let ends = vec!["/?state=STATE&error=access_denied"];
    let desk = desk_with(&[CLIENT], browser(ends, Arc::default()));
    let result = (desk.services.sign_in)(&gmail("", "http://127.0.0.1:1"), &[], Arc::new(|_| ()));
    assert!(result.unwrap_err().to_string().contains("access_denied"));
    assert_eq!(desk.keys.read("service.gmail"), Ok(None));
    let without = desk_with(&[], |_| Ok(()));
    let result = (without.services.sign_in)(&gmail("", ""), &[], Arc::new(|_| ()));
    assert!(result.unwrap_err().to_string().contains("needs your client first"));
}
