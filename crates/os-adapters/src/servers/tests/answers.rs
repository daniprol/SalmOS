//! What a small MCP server answers. The tests use it behind an address and as a program.

use serde_json::{Value, json};

/// The answer to a message, or `None` for one that wants none. It knows the protocol as it was before 2026-07-28,
/// as most servers do.
pub fn answer(message: &Value) -> Option<Value> {
    let id = message.get("id")?;
    let arguments = &message["params"]["arguments"];
    let result = match message["method"].as_str()? {
        "initialize" => json!({
            "protocolVersion": "2025-06-18",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "small", "version": "1" },
        }),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => match message["params"]["name"].as_str()? {
            "say" => said(&format!("{} to you", arguments["text"].as_str().unwrap_or("nothing"))),
            "data" => json!({ "content": [], "structuredContent": { "rows": [1, 2] } }),
            "variable" => {
                let name = arguments["name"].as_str().unwrap_or_default();
                said(&std::env::var(name).unwrap_or_else(|_| "not there".into()))
            }
            "folder" => said(&std::env::current_dir().ok()?.display().to_string()),
            "end" => std::process::exit(1),
            _ => {
                json!({ "content": [{ "type": "text", "text": "it is broken" }], "isError": true })
            }
        },
        _ => {
            let error = json!({ "code": -32601, "message": "Method not found" });
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn said(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }] })
}

fn tools() -> Value {
    let text = json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] });
    let nothing = json!({ "type": "object", "properties": {} });
    let tool = |name: &str, reads: bool, schema: &Value| {
        let about = format!("The tool {name}");
        json!({ "name": name, "description": about, "inputSchema": schema, "annotations": { "readOnlyHint": reads } })
    };
    json!([
        tool("say", true, &text),
        tool("data", false, &nothing),
        tool("variable", true, &nothing),
        tool("folder", true, &nothing),
        tool("end", false, &nothing),
        tool("broken", false, &nothing),
        tool("a name with spaces", true, &nothing),
    ])
}
