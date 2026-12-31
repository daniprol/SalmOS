//! The tools as a language model learns them: names, words and JSON schemas.

use serde_json::{Value, json};

use crate::effects::SHELL_NAME;

/// The tools as `[{ name, description, input_schema }]`. The input together with
/// `"tool": name` is an [`os_core::ToolCall`].
pub fn tool_schemas() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let window = text("The id of an open window");
    let payload = json!({
        "type": "object",
        "description": "The fields of the message, such as { \"value\": \"text\" }",
    });
    let reply = text(
        "Words for the person that end the request, as in the tool `reply`. Only in the last call of an \
         answer. They get them when all calls worked. Say what is done, and never what you will do: nothing \
         happens after it. Leave it out while something is still to do, or when you have to see the result",
    );
    let msg_type = text("One of the window's messages, or an `os.` message");
    json!([
        tool(
            "inspect_ui",
            "Reads a window: its state, widgets, messages and code. Without window_id it reads the whole \
             desktop: windows, apps and themes. The request has all of that for its own window already.",
            json!({
                "window_id": window,
                "code_lines": {
                    "type": "array",
                    "items": { "type": "integer", "minimum": 1 },
                    "description": "Only these lines of the code of a long app: the first and the last, such \
                                    as [120, 180]",
                },
            }),
            &[],
        ),
        tool(
            "send_message",
            "Uses an app the way a person would, or controls the desktop with an `os.` message.",
            json!({
                "window_id": window, "msg_type": msg_type, "payload": payload, "reply": reply,
            }),
            &["window_id", "msg_type"],
        ),
        tool(
            "hand_over",
            "Copies rows of a window or a CSV file into another window: into an app that has a message for new \
             entries, or below the last row of a table in `sheets`. SalmOS copies the values, so all of them are \
             exact. For more than two rows this is the way, and not one `send_message` for each. When the names \
             differ, say it in `names`, or the error tells you which ones \
             there are. You know how many rows it was only after it, so name no number in the same answer.",
            json!({
                "from": text("The id of an open window, or the path of a CSV file, such as `bills.csv`"),
                "widget": text("The id of the list, table or document in that window. Not for a file"),
                "rows": {
                    "type": "array",
                    "items": { "type": "integer", "minimum": 0 },
                    "description": "Which rows, from 0. In a CSV or Excel file the numbers of the rows, from 2, \
                                    because row 1 has the names: row 5 is line 5 of the file, when no cell has \
                                    several lines. Leave it out for all",
                },
                "where": {
                    "type": "object",
                    "additionalProperties": { "type": "array", "items": { "type": "string" } },
                    "description": "Better than counting `rows`, when a column says which ones: only rows with one \
                                    of these values there. The bills that nobody paid: { \"Paid\": [\"\", \"no\"] }",
                },
                "to": text("The id of the open window that gets them"),
                "names": {
                    "type": "object",
                    "description": "Only when the names are not the same: each name at the target with the name \
                                    in the rows, such as { \"amount\": \"Total\" }",
                },
                "reply": reply,
            }),
            &["from", "to"],
        ),
        tool(
            "patch_window",
            "Changes a running app with Lua code, or opens a new app when new_window is true. \
             The code is tried in a copy first: when something goes wrong there, you get the errors, and \
             nothing is changed.",
            json!({
                "window_id": text("The window to change, or a short name for the new app"),
                "lua": text("The Lua code. For a new app, all of it"),
                "new_window": { "type": "boolean", "description": "Open a new app" },
                "old": text("Only to repair code that was refused right before: a part of it, copied exactly. \
                             `lua` takes its place, and the rest is kept"),
                "reply": reply,
            }),
            &["window_id", "lua"],
        ),
        tool(
            "fs_ops",
            "Works with the files of the person. Paths are relative to their folder. \
             Overwriting, editing and deleting can wait until the person allows it. Prefer edit to write \
             for a file that exists: the person can work in it at the same time, and only the text \
             that you change counts. Read also shows what is in an Excel file: its sheets, with the letters of \
             the columns on top, and each row with its number and tabs between the cells. Write without content makes a new one. To change one, \
             open it in the app `sheets`. A Word file is text too, with a row of a table on each line and tabs between its \
             cells. Edit works there, also for a new row, and keeps how everything looks. Read a PDF for its words, page by page. \
             Read a photo or a scan and you see it, as a picture with the result.",
            json!({
                "op": { "type": "string",
                        "enum": ["list", "read", "write", "edit", "delete", "move", "copy", "find", "look"] },
                "path": text("Such as `.` or `notes/ideas.txt`"),
                "content": text("For write the whole new text, for edit what takes the place of `old`"),
                "old": text("Only for edit: a text that is in the file exactly once"),
                "lines": {
                    "type": "array",
                    "items": { "type": "integer", "minimum": 1 },
                    "description": "Only for read: the first and the last line, such as [120, 180], also \
                                    of a file that is too long to read at once",
                },
                "to": text("Only for move and copy: the new path. Missing folders are made"),
                "words": text("Only for find: what to look for in the names and texts of all files in \
                               `path` and below"),
                "page": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Only for look, which shows you a page of a PDF as a picture, such as \
                                    for a drawing or a signature. Its words come with read",
                },
                "reply": reply,
            }),
            &["op", "path"],
        ),
        tool(
            "run_command",
            "Runs a shell command in the person's folder, for at most 30 seconds. Most have to \
             be allowed by the person first. Returns stdout, stderr and the exit code. Use fs_ops for files. \
             Most computers confine it: it can change only that folder, reads nothing else of \
             the person, and has an empty home that is gone afterwards, like every program that it started. It has no network unless \
             network is true.",
            json!({
                "command": text(&format!("The command for {SHELL_NAME}")),
                "network": {
                    "type": "boolean",
                    "description": "Only when the command can't work without the network",
                },
            }),
            &["command"],
        ),
        tool(
            "schedule_event",
            "Sends a message to a window later, also after a restart.",
            json!({
                "window_id": window,
                "delay_ms": { "type": "integer", "minimum": 0, "description": "Milliseconds" },
                "msg_type": msg_type,
                "payload": payload,
                "reply": reply,
            }),
            &["window_id", "delay_ms", "msg_type"],
        ),
        tool(
            "use_service",
            "Uses one of the tools under SERVICES, such as those of GitHub or Gmail, with the account \
             of the person. What changes something there waits until the person allows it.",
            json!({
                "name": text("Such as `github.list_issues`"),
                "arguments": {
                    "type": "object",
                    "description": "The arguments that SERVICES names for it. `?` marks those that you \
                                    can leave out",
                },
            }),
            &["name"],
        ),
        tool(
            "find_tools",
            "Tells you the arguments of tools that SERVICES has only by name, such as `notion.*`. Use it \
             once before `use_service` with one of those. The answer has an example call.",
            json!({ "query": text("What you want to do, the name of a tool, or the name of a service \
                                   for all that it has") }),
            &["query"],
        ),
        tool(
            "read_page",
            "Reads a web page in the background, as Markdown, without a window. Give one of the three. \
             A new address waits until the person allows it, the links of a page don't.",
            json!({
                "url": text("An address, or words to search for"),
                "link": { "type": "integer", "description": "12 for a link that looks like \
                          `[More](link:12)` on the page that you read last" },
                "part": { "type": "integer", "minimum": 1,
                          "description": "Another part of the page that you read last" },
            }),
            &[],
        ),
        tool(
            "ask_people",
            "Asks the agents of other people the same question, and waits for a while for their answers. \
             Only for people that the person names. They are under PEOPLE.",
            json!({
                "people": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Such as `@marta`, or `@trip` for everybody in a group",
                },
                "question": text("One question in full sentences. They know nothing of this \
                                  conversation, and see every word of it"),
            }),
            &["people", "question"],
        ),
        tool(
            "plan",
            "Shows the person how you do a long job and how far you are. Each call replaces the plan. \
             Not for small requests.",
            json!({
                "steps": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "text": text("A few words, such as `Draw the board`"),
                            "done": { "type": "boolean" },
                        },
                        "required": ["text", "done"],
                        "additionalProperties": false,
                    },
                },
            }),
            &["steps"],
        ),
        tool(
            "start_agents",
            "Starts helpers that work at the same time, and returns what each of them says when all \
             are done. Only for a long job with parts that don't depend on each other, because each \
             helper costs as much as you.",
            json!({
                "agents": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": text("One or two words for the person, such as `Tests`"),
                            "goal": text(
                                "Everything that the helper has to know: what to do, in which files \
                                 or window, and what to say at the end. It knows nothing else",
                            ),
                            "window_id": text("The window that it is about, if not yours"),
                        },
                        "required": ["name", "goal"],
                        "additionalProperties": false,
                    },
                },
            }),
            &["agents"],
        ),
        tool(
            "work_on_copy",
            "Makes a copy of the person's files, and from then on `fs_ops` and `run_command` work there \
             without questions. At the end the person looks at the changes and keeps what they want. \
             For a change of many files, or one that can go wrong. Not when you work on a copy already.",
            json!({}),
            &[],
        ),
        tool(
            "reply",
            "Says something to the person: the answer to a question, or in one sentence what you \
             changed. It ends the request, so put it last, and never say that you are still doing something.",
            json!({ "text": text("Plain text, as short as possible") }),
            &["text"],
        ),
        tool(
            "wait_for",
            "Ends this round of a work that takes days or weeks, and says what wakes you again. It is the last call, \
             instead of `reply`. The person allows it the first time, and again when you want to wait for somebody or \
             something new.",
            json!({
                "waits": {
                    "type": "array",
                    "description": "The first of them that happens wakes you",
                    "items": {
                        "type": "object",
                        "properties": {
                            "what": { "type": "string", "enum": ["day", "told", "file"] },
                            "at": text("For a day: `2027-01-14 09:00`"),
                            "app": text("For what an app tells: its id. `tells` in DESKTOP says which apps tell \
                                         something, and what"),
                            "event": text("What it tells, such as `letter`"),
                            "where": {
                                "type": "object",
                                "description": "Fields of it that must be the same, such as { \"from\": \
                                                \"claims@bank.example\" }",
                            },
                            "path": text("For a file: its path, or a folder for anything new in it"),
                        },
                        "required": ["what"],
                    },
                },
                "title": text("What the work is called for the person, in two to four words such as `Water damage \
                               claim`. Only the first time counts"),
                "steps": {
                    "type": "array",
                    "description": "The whole work as a person sees it: what is done and what is still to come",
                    "items": {
                        "type": "object",
                        "properties": { "text": text("A few words"), "done": { "type": "boolean" } },
                        "required": ["text", "done"],
                        "additionalProperties": false,
                    },
                },
                "note": text("For yourself: what you have to know when you wake up, because you will remember nothing \
                              else. Facts, amounts, dates, numbers, what was sent and what is open"),
                "needs": text("What the person has to do or decide now, in one or two sentences, such as `Read the \
                               claim and send it`. They get a notification. Empty when there is nothing: then they \
                               are not disturbed"),
                "window_id": text("The window that you made for this work, if there is one"),
            }),
            &["title", "waits", "steps", "note", "needs"],
        ),
        tool(
            "use_skill",
            "Reads one of the skills under SKILLS: how to do a certain kind of work here. Use it before you \
             begin with such work. Returns the instructions, the names of its other files, and the folder \
             with its scripts for `run_command`.",
            json!({
                "name": text("Such as `weekly-report`"),
                "file": text("Another file of the skill, when the instructions name it, such as \
                              `references/style.md`"),
                "part": { "type": "integer", "minimum": 1,
                          "description": "Another part of a text that has several" },
            }),
            &["name"],
        ),
        tool(
            "start_build",
            "Hands a whole app to an agent that makes and tests it in the background. The person \
             can go on meanwhile, and installs it from the app Agents, under Builds, when it is done.",
            json!({
                "name": text("A short name for the app, such as Trip planner"),
                "goal": text("Everything the agent has to know, in full sentences: it sees \
                              nothing of this conversation"),
                "app": text("The id of an app in the drawer, to make a new version of it"),
                "samples": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Files of the person that the app is for. The build gets copies",
                },
            }),
            &["name", "goal"],
        ),
        tool(
            "check_app",
            "Only while you work on a build: starts its app, uses every widget once and runs \
             tests.lua. Returns what went wrong, with file and line.",
            json!({}),
            &[],
        ),
    ])
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "input_schema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

#[cfg(test)]
mod tests {
    use os_core::ToolCall;

    use super::*;

    #[test]
    fn every_tool_has_a_schema_that_fits_its_type() {
        let examples = [
            json!({ "window_id": "notes", "code_lines": [1, 2] }),
            json!({ "window_id": "notes", "msg_type": "save", "payload": {}, "reply": "" }),
            json!({ "from": "sheets", "widget": "table", "rows": [2, 3],
                    "where": { "Paid": [""] }, "to": "todo", "names": {},
                    "reply": "" }),
            json!({ "window_id": "notes", "lua": "", "new_window": true, "old": "", "reply": "" }),
            json!({ "op": "edit", "path": "a.txt", "content": "", "lines": [1, 2],
                    "old": "", "to": "", "words": "", "page": 1, "reply": "" }),
            json!({ "command": "ls", "network": true }),
            json!({ "window_id": "notes", "delay_ms": 5, "msg_type": "save", "payload": {},
                    "reply": "" }),
            json!({ "name": "github.get_me", "arguments": {} }),
            json!({ "query": "issues" }),
            json!({ "url": "a.example", "link": 12, "part": 2 }),
            json!({ "people": ["@marta"], "question": "When are you free?" }),
            json!({ "steps": [{ "text": "Draw", "done": true }] }),
            json!({ "agents": [{ "name": "Tests", "goal": "Test it", "window_id": "notes" }] }),
            json!({}),
            json!({ "text": "Done." }),
            json!({ "waits": [{ "what": "day", "at": "2027-01-14" }], "title": "Claim", "steps": [],
                    "note": "a", "needs": "", "window_id": "claim" }),
            json!({ "name": "pdf", "file": "forms.md", "part": 2 }),
            json!({ "name": "Trips", "goal": "Plan trips", "app": "trips", "samples": ["a.txt"] }),
            json!({}),
        ];
        let tools = tool_schemas();
        assert_eq!(tools.as_array().unwrap().len(), examples.len());
        for (tool, mut call) in tools.as_array().unwrap().iter().zip(examples) {
            let known = tool["input_schema"]["properties"].as_object().unwrap();
            assert!(known.keys().eq(call.as_object().unwrap().keys()), "{tool}");
            call["tool"] = tool["name"].clone();
            serde_json::from_value::<ToolCall>(call.clone()).unwrap();
            let optional =
                |name: &str| !tool["input_schema"]["required"].to_string().contains(name);
            call.as_object_mut().unwrap().retain(|name, _| name == "tool" || !optional(name));
            serde_json::from_value::<ToolCall>(call).unwrap();
        }
    }
}
