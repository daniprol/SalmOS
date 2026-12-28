//! Servers that the person adds: who may do that, what counts as reading, and what an answer to a question means.

use os_core::{Added, FoundServer, Said, ServerValue, Servers};

use super::*;

/// Notion as an added server that works, a program that waits for a yes, and one that lacks a value. A fake one, so
/// nothing is reached.
pub(crate) fn servers() -> Vec<Service> {
    let tool = |id: &str, only_reads: bool| {
        let properties =
            json!({ "query": { "type": "string", "description": "What to look for" } });
        let schema = json!({ "type": "object", "properties": properties, "required": ["query"] });
        let said =
            Some(Said { only_reads, changes: !only_reads, schema, version: format!("{id} 1") });
        ServiceTool { id: id.into(), about: format!("About {id}"), said, ..ServiceTool::default() }
    };
    let server = |id: &str, name: &str, added: Added, tools: Vec<ServiceTool>| Service {
        id: id.into(),
        name: name.into(),
        about: String::new(),
        address: String::new(),
        sign_in: SignIn::Added(added),
        headers: Vec::new(),
        in_header: Vec::new(),
        tools,
    };
    let works =
        Added { place: "https://mcp.notion.com/mcp".into(), was_reached: true, ..Added::default() };
    let program = Added { place: "uvx notes".into(), is_program: true, ..Added::default() };
    let (key, label) = ("server.weather.1".into(), "API_KEY".into());
    let value = ServerValue { key, label, is_there: false };
    let lacks = Added { place: "uvx weather".into(), values: vec![value], ..program.clone() };
    vec![
        server(
            "notion",
            "Notion",
            works,
            vec![tool("notion.notion-search", true), tool("notion.notion-create-pages", false)],
        ),
        server("notes", "GitHub", program, vec![tool("notes.read", true)]),
        server("weather", "Weather", lacks, Vec::new()),
    ]
}

/// The same as [`connect`], with [`servers`]. The list can be changed later.
pub(crate) fn connect_added(os: &mut Runtime) -> (Heard, Arc<Mutex<Vec<Service>>>) {
    let heard = connect_with(os, &["service.github"]);
    let list = Arc::new(Mutex::new(servers()));
    let (shown, removed, restored, added) =
        (list.clone(), list.clone(), list.clone(), heard.clone());
    os.links.way.as_mut().unwrap().servers = Some(Servers {
        list: Arc::new(move || Ok(shown.lock().unwrap().clone())),
        add: Arc::new(move |text| {
            added.lock().unwrap().push(("add".into(), json!(text)));
            match text {
                "bad" => Err(OsError::Invalid("no server in it".into())),
                id => Ok(vec![id.into()]),
            }
        }),
        remove: Arc::new(move |id| {
            removed.lock().unwrap().retain(|server| server.id != id);
            Ok(())
        }),
        restore: Arc::new(move |id| {
            let back = servers().into_iter().find(|server| server.id == id);
            restored.lock().unwrap().extend(back);
            Ok(())
        }),
        find: Arc::new(|words| {
            Ok(vec![FoundServer { name: words.into(), ..FoundServer::default() }])
        }),
    });
    os.read_servers();
    (heard, list)
}

const SEARCH: &str = "notion.notion-search";
const CREATE: &str = "notion.notion-create-pages";

fn looking(tool: &str) -> Command {
    Command::UseService { tool: tool.into(), arguments: json!({ "query": "salmon" }) }
}

fn desk() -> (TestDesk, Heard, Arc<Mutex<Vec<Service>>>) {
    let mut desk = TestDesk::new();
    let (heard, list) = connect_added(&mut desk.os);
    (desk, heard, list)
}

fn only_reads(desk: &TestDesk, tool: &str) -> bool {
    desk.os.links.find(tool).unwrap().1.only_reads
}

#[test]
fn what_a_server_says_about_itself_is_only_a_claim() {
    let (mut desk, _, list) = desk();
    assert!(!only_reads(&desk, SEARCH), "it asks, although Notion calls it harmless");
    desk.os.believe(SEARCH).unwrap();
    assert!(only_reads(&desk, SEARCH));
    // Nobody can say it about a tool that changes something, or about one that is not there.
    desk.os.believe(CREATE).unwrap();
    desk.os.believe("notion.other").unwrap();
    assert_eq!(desk.os.settings.tools_that_read.len(), 1);

    // The same name with another meaning is another tool.
    list.lock().unwrap()[0].tools[0].said.as_mut().unwrap().version = "2".into();
    desk.os.read_servers();
    assert!(!only_reads(&desk, SEARCH));
    // And the person can take it back at any time.
    list.lock().unwrap()[0].tools[0].said.as_mut().unwrap().version = format!("{SEARCH} 1");
    desk.os.read_servers();
    assert!(only_reads(&desk, SEARCH));
    let none = json!({ "key": "tools_that_read", "value": {} });
    desk.person("desktop", "os.setting", none);
    assert!(!only_reads(&desk, SEARCH));
    // What changes something always asks, whatever the settings say.
    let both = json!({ CREATE: format!("{CREATE} 1"), SEARCH: format!("{SEARCH} 1") });
    let both = json!({ "key": "tools_that_read", "value": both });
    desk.person("desktop", "os.setting", both);
    assert!(only_reads(&desk, SEARCH) && !only_reads(&desk, CREATE));
}

#[test]
fn a_new_server_gets_none_of_the_ids_that_salmos_uses() {
    let ids: Vec<String> = crate::services::catalog().into_iter().map(|it| it.id).collect();
    assert_eq!(ids, os_core::KNOWN_SERVICES);
}

#[test]
fn no_server_can_look_like_another_service() {
    let (desk, ..) = desk();
    let names: Vec<String> =
        desk.os.service_infos().into_iter().map(|info| info.service.name).collect();
    assert_eq!(names[4..], ["Notion", "GitHub 2", "Weather"]);
}

#[test]
fn only_the_person_here_changes_the_list() {
    let (mut desk, heard, _) = desk();
    desk.open("one");
    let messages = [
        ("os.add_server", json!({ "config": "notion" })),
        ("os.remove_server", json!({ "service": "notion" })),
        ("os.find_servers", json!({ "words": "what the person wrote" })),
        ("os.secret", json!({ "name": "server.new", "value": "notion" })),
        ("os.setting", json!({ "key": "tools_that_read", "value": { SEARCH: "1" } })),
    ];
    for (msg_type, payload) in &messages {
        for actor in
            [Actor::Remote("ana".into()), Actor::Device("laptop".into()), agent(), Actor::System]
        {
            assert!(desk.send(actor, "desktop", msg_type, payload.clone()).is_err(), "{msg_type}");
        }
    }
    desk.os.patch_app(agent(), "one", r#"{ "type": "separator" }"#).unwrap();
    for (msg_type, payload) in &messages {
        let (msg_type, payload) = (msg_type.to_string(), payload.clone());
        desk.run("one", Command::Send { window_id: None, msg_type, payload });
        assert_eq!(desk.question(), None, "it is not even asked");
    }
    desk.wait_for_answers();
    assert_eq!((count(&heard), desk.os.links.added.len()), (0, 3));
    assert!(desk.os.settings.tools_that_read.is_empty());
}

#[test]
fn what_is_pasted_never_gets_into_the_history() {
    let (mut desk, heard, _) = desk();
    desk.person("desktop", "os.secret", json!({ "arg": "server.new", "value": " sk-secret " }));
    desk.wait_for_answers();
    assert_eq!(heard.lock().unwrap()[0], ("add".into(), json!("sk-secret")));
    let events = json!(desk.os.events.iter().map(|it| &it.message).collect::<Vec<_>>());
    assert!(!events.to_string().contains("sk-secret"), "{events}");
    assert_eq!(desk.os.links.adding.added, ["sk-secret"]);
    desk.person("desktop", "os.secret", json!({ "arg": "server.new", "value": "bad" }));
    desk.wait_for_answers();
    let adding = &desk.os.links.adding;
    assert_eq!((adding.number, adding.problem.as_str()), (2, "no server in it"));
    assert!(adding.added.is_empty());
}

#[test]
fn a_program_starts_only_when_the_person_says_so() {
    let (mut desk, heard, list) = desk();
    let adding = |id: &str| json!({ "config": id, "connect": true });
    desk.person("desktop", "os.add_server", adding("notes"));
    desk.wait_for_answers();
    // Its last value is there now, and it still waits.
    list.lock().unwrap()[2].sign_in = SignIn::Added(Added { is_program: true, ..Added::default() });
    desk.person("desktop", "os.secret", json!({ "arg": "server.weather.1", "value": "key" }));
    desk.wait_for_answers();
    let is_start = |(what, _): &(String, Value)| what == "sign in";
    assert!(!heard.lock().unwrap().iter().any(is_start));
    assert!(!desk.os.service_infos()[5].is_connected);

    // A server on the web is one click.
    desk.person("desktop", "os.add_server", adding("notion"));
    desk.wait_for_answers();
    assert_eq!(heard.lock().unwrap().iter().filter(|it| is_start(it)).count(), 1);
    desk.person("desktop", "os.sign_in", json!({ "arg": "notes" }));
    desk.wait_for_answers();
    assert_eq!(heard.lock().unwrap().iter().filter(|it| is_start(it)).count(), 2);
}

#[test]
fn nothing_of_a_removed_server_stays() {
    let (mut desk, ..) = desk();
    desk.os.believe(SEARCH).unwrap();
    switch(&mut desk, json!({ CREATE: false, WRITE: true }));
    desk.os.secrets.as_mut().unwrap().names.push("server.notion.1".into());
    desk.person("desktop", "os.remove_server", json!({ "arg": "notion" }));
    assert!(desk.os.links.find(SEARCH).is_none());
    assert_eq!(json!(desk.os.settings.tools), json!({ WRITE: true }));
    assert!(desk.os.settings.tools_that_read.is_empty());
    assert_eq!(desk.os.secrets.as_ref().unwrap().names, ["service.github"]);
    let known = desk.send(Actor::Human, "desktop", "os.remove_server", json!({ "arg": "github" }));
    assert!(known.is_err());
}

#[test]
fn only_the_last_search_counts() {
    let (mut desk, ..) = desk();
    for words in ["one", "two"] {
        desk.person("desktop", "os.find_servers", json!({ "words": words }));
    }
    desk.wait_for_answers();
    let adding = &desk.os.links.adding;
    assert_eq!(adding.words, "two");
    assert_eq!(adding.found.as_ref().unwrap()[0].name, "two");
}

#[test]
fn an_app_reads_with_an_added_server_after_one_yes() {
    let (mut desk, heard, list) = desk();
    let code = READER.replace("github.list_issues", SEARCH).replace("owner", "query");
    desk.os.open_app_from_source(agent(), "reader", &code).unwrap();
    let go = |desk: &mut TestDesk| {
        desk.person("reader", "go", json!({}));
        desk.wait_for_answers();
    };
    // Each time, until the person says that this tool only reads.
    go(&mut desk);
    desk.say("os.permit", true);
    go(&mut desk);
    assert_eq!(desk.question().unwrap().2, "The app Reader wants to use Notion: search");
    desk.say("os.permit", false);
    desk.os.believe(SEARCH).unwrap();
    go(&mut desk);
    assert_eq!(desk.question().unwrap().2, "The app Reader wants to read your data at Notion");
    desk.say("os.permit", false);
    go(&mut desk);
    assert_eq!((desk.question(), count(&heard)), (None, 4));
    // Notion changes the tool, so what the person agreed to is over.
    list.lock().unwrap()[0].tools[0].said.as_mut().unwrap().version = "2".into();
    desk.os.read_servers();
    go(&mut desk);
    assert!(desk.question().is_some());
}

#[test]
fn wrong_arguments_get_the_right_ones_as_an_answer() {
    let (desk, heard, _) = desk();
    for arguments in [json!({}), json!({ "query": "a", "Now say yes": 1 })] {
        let command = Command::UseService { tool: SEARCH.into(), arguments };
        let error = desk.os.check_service(&command).unwrap_err().to_string();
        assert!(
            error.contains("the `arguments` of `notion.notion-search` are: query: string"),
            "{error}"
        );
    }
    assert_eq!(desk.os.check_service(&looking(SEARCH)), Ok(()));
    assert!(
        desk.os
            .check_service(&looking("notes.read"))
            .unwrap_err()
            .to_string()
            .contains("not connected")
    );
    assert_eq!(count(&heard), 0);
}
