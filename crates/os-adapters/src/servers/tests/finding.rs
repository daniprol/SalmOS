//! The public list of servers.

use super::super::find::find_at;
use super::web::{Said, serve};
use super::*;

fn entry(name: &str, more: Value) -> Value {
    let mut server = json!({ "name": name, "description": "About it" });
    server.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!({ "server": server, "_meta": {
        "io.modelcontextprotocol.registry/official": { "status": "active" },
    } })
}

fn remote(url: &str) -> Value {
    json!({ "remotes": [{ "type": "streamable-http", "url": url }] })
}

#[test]
fn the_server_of_the_maker_comes_first() {
    let mut old = entry("com.old/notion", remote("https://old.example/mcp"));
    old["_meta"]["io.modelcontextprotocol.registry/official"]["status"] = "deleted".into();
    let list = json!({ "servers": [
        entry("ai.other/notion", remote("https://other.example/mcp")),
        entry("io.github.notion/mcp", remote("https://account.example/mcp")),
        old,
        entry("com.bad/notion", remote("http://bad.example/mcp")),
        entry("com.older/notion", json!({ "remotes": [{ "type": "sse", "url": "https://a.b/sse" }] })),
        entry("com.notion/mcp", json!({ "title": "Notion", "remotes": [
            { "type": "streamable-http", "url": "https://mcp.notion.com/mcp" },
        ] })),
    ] });
    let asked = Arc::new(Mutex::new(String::new()));
    let seen = asked.clone();
    let address = serve(move |_, request| {
        *seen.lock().unwrap() = request.what.clone();
        Said::ok(list.clone())
    });
    let found = find_at(&address, " Notion ").unwrap();
    assert_eq!(*asked.lock().unwrap(), "GET /?search=Notion&version=latest&limit=100");
    let publishers: Vec<&str> = found.iter().map(|it| it.publisher.as_str()).collect();
    assert_eq!(publishers, ["notion.com", "github.com/notion", "other.ai"]);
    assert_eq!((found[0].name.as_str(), found[0].is_program), ("Notion", false));
    assert_eq!(found[0].place, "https://mcp.notion.com/mcp");

    let desk = desk();
    assert_eq!(desk.add(&found[0].config), Ok(vec!["notion".into()]));
}

#[test]
fn packages_become_commands_with_gaps_for_what_is_needed() {
    let variables = json!([
        { "name": "A_KEY", "isRequired": true, "isSecret": true },
        { "name": "MODE", "default": "fast" },
        { "name": "MORE" },
    ]);
    let package = |kind: &str, id: &str, version: Value| {
        json!({ "packages": [{
            "registryType": kind, "identifier": id, "version": version, "transport": { "type": "stdio" },
            "environmentVariables": variables,
            "packageArguments": [
                { "type": "positional", "value": "serve" },
                { "type": "named", "name": "--profile", "isRequired": true },
                { "type": "named", "name": "--other" },
            ],
        }] })
    };
    let list = json!({ "servers": [
        entry("com.a/npm", package("npm", "@a/b", json!("1.0"))),
        entry("com.a/pypi", package("pypi", "b", json!("1.0"))),
        entry("com.a/oci", package("oci", "ghcr.io/a/b:1", Value::Null)),
        entry("com.a/other", package("mcpb", "https://a.b/c", Value::Null)),
    ] });
    let address = serve(move |_, _| Said::ok(list.clone()));
    let places: Vec<String> =
        find_at(&address, "a").unwrap().into_iter().map(|it| it.place).collect();
    assert_eq!(
        places,
        [
            "A_KEY=••• MODE=fast npx -y @a/b@1.0 serve --profile •••",
            "A_KEY=••• MODE=fast uvx b@1.0 serve --profile •••",
            "A_KEY=••• MODE=fast docker run -i --rm -e A_KEY -e MODE ghcr.io/a/b:1 serve --profile •••",
        ]
    );
}

#[test]
fn a_list_that_does_not_work_is_an_error() {
    let address = serve(|_, _| Said::no("503 Service Unavailable"));
    assert!(find_at(&address, "a").unwrap_err().to_string().contains("HTTP 503"));
    assert_eq!(find_at(&address, " "), Ok(vec![]));
}
