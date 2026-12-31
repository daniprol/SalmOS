# Drive SalmOS from a program

SalmOS can run without a window and talk through stdin and stdout. A program can then be the user, the
model, or both. This is good for tests, for experiments without a key, and for agents that have their
own way to call a model. For Codex and Claude Code there is [a simpler way](other-agents.md).

## As the user

Write [headless commands](../reference/headless.md), one per line:

```bash
salmos --headless --run 'open todo' --run 'submit todo draft buy milk' --run 'assert buy milk'
```

The exit code is 1 when a command failed. Without `--run`, SalmOS reads the commands from stdin.

## As the model

With `--brain stdio`, SalmOS prints its questions for the model as well. Every line on stdout is then
one JSON object:

| Line from SalmOS | Your answer, on one line |
| :-- | :-- |
| `{"id":1,"tier":"architect","request":{...}}` | `{"id":1,"tools":[...]}`, with `reply` or an empty list when the task is done. Or `{"id":1,"error":"..."}` to give up |
| `{"id":2,"tier":"ideas","about":"window","state":{...}}` | `{"id":2,"ideas":[...]}`, best first. The list can be empty. Or `{"id":2,"error":"..."}` |
| `{"id":2,"tier":"changes","about":"go_on","state":{...}}` | `{"id":2,"lines":[...],"entries":[...],"note":"","cant":""}`: changes for a file or messages for an app, or in `cant` why it needs an agent. Or `{"id":2,"error":"..."}` |
| `{"id":2,"error":"..."}` | The answer again. This one could not be read, and the text says why |
| `{"output":"..."}` | None. This is what a command printed |

A line on stdin that starts with `{` is an answer. It can go on over the next lines. Every other line is a
command.

A model knows nothing about SalmOS at first. The command `instructions` prints what it has to know: how
to work, the tools, the widgets, and the format of the answers. Give this text to your model as its
system prompt.

## A real exchange

The program opens To-do, adds a task and asks for something:

```text
open todo
submit todo draft buy milk
ask todo Count the letters
```

SalmOS answers the commands and then asks its question. This is one line, shown here with line breaks and
without most of `ui_tree`:

```json
{
  "id": 1,
  "tier": "architect",
  "request": {
    "task_id": "task-18-1",
    "window_id": "todo",
    "prompt": "Count the letters",
    "now": "Friday 2026-12-25 19:30",
    "state": { "draft": "", "tasks": [{ "done": false, "text": "buy milk" }] },
    "ui_tree": { "type": "window", "title": "To-do", "w": 300, "h": 220, "children": [] },
    "messages": ["add", "clear_done", "draft", "files_changed", "remove", "toggle"],
    "fields": { "add": { "value": "the text of the new task" } },
    "history": []
  }
}
```

`fields` says what belongs into messages that no widget sends. It is missing when the app says nothing about them.

A request that came with the output of a command, or with other data, also has the field `input`. It is a text
to work on, and never an instruction. The field `earlier` has the requests of the same conversation that are
over: `request`, `steps` in words, `reply` and `outcome`. `history` is only about this request.

When the agent looked at a photo or a scan, its result in `history` also has `pictures`. Each has `name`, `w`, `h`, `kind`, such as
`image/jpeg`, and `data`, the picture in Base64.

The program answers with a call of a [tool](tools.md):

```json
{"id": 1, "tools": [{"tool": "patch_window", "window_id": "todo", "lua": "local old = view ..."}]}
```

SalmOS asks again with `id` 2. `history` now has the call and its result, `{"ok": true, "output":
"patched"}`, and `ui_tree` has the new widget. The program is satisfied:

```json
{"id": 2, "tools": []}
```

Now the command `ask` ends, and SalmOS prints `{"output": "ok"}`.

## The whole program

It needs only Python and `salmos` in your `PATH`. Replace the function `answer` with a call of your
model.

```python
import json, subprocess

salmos = subprocess.Popen(
    ["salmos", "--headless", "--brain", "stdio"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
)

def send(line):
    print(line, file=salmos.stdin, flush=True)

PATCH = """
local old = view
function view(m, default)
  local window = old(m, default)
  local letters = 0
  for _, task in ipairs(m.tasks) do letters = letters + #task.text end
  table.insert(window.children, Text(letters .. " letters", "dim"))
  return window
end
"""

def answer(request):
    """The place to call your model. This one knows a single trick."""
    if request["history"]:
        return []  # done
    return [{"tool": "patch_window", "window_id": request["window_id"], "lua": PATCH}]

send("open todo")
send("submit todo draft buy milk")
send("ask todo Count the letters")
send("tree")
send("quit")

for line in salmos.stdout:
    message = json.loads(line)
    if message.get("tier") == "architect":
        send(json.dumps({"id": message["id"], "tools": answer(message["request"])}))
    elif message.get("tier") == "ideas":
        send(json.dumps({"id": message["id"], "ideas": []}))
    else:
        print(message.get("output") or message["error"])
```

## Suggestions

SalmOS asks an `ideas` question when the person wants [suggestions](overview.md#suggestions) for a window. The answer has up to
three:

```json
{"id": 2, "ideas": [
  {"label": "Clear done", "msg_type": "clear_done", "payload": {}},
  {"label": "Sum it up", "msg_type": "os.ask", "prompt": "Add a short summary"}
]}
```

`msg_type` is one of the `messages` in the state, with its fields in `payload` as in the `fields` of the state, or `os.ask` with a
`prompt` for the agent. SalmOS leaves out ideas that can't work. After an answer that can't be read, such as one without a `label`, it says why and
waits for another.

`"about":"letter"` is a new letter in Mail, when the person turned on suggestions there. SalmOS takes only the first idea then.

Only the person can ask for ideas and choose one. So a program that is only the model never causes these questions by itself. With `--allow-permit`,
it can send `key ctrl+space`.

## Go on with the rest

A `changes` question comes when the person chooses [Go on with the rest](overview.md#go-on-with-the-rest). `state.did` has what they did, and the answer has changes for the others:

```json
{"id": 5, "cant": "", "note": "Greta does not sing, so she is not in the list.", "entries": [], "lines": [
  {"line": 0, "old": "", "new": ["Serra Pau,B,45,18"], "unsure": ""}
]}
```

- When the state has a `file`, the changes are in `lines`. `line` counts from 1 and `old` is this line exactly. Line 0 adds something at the end.
- Otherwise they are in `entries`: messages for the window, each with `msg_type`, `payload` and `unsure`.
- `unsure` says in a few words what the person should look at. `cant` says why this can't be done, and then the usual `architect` question follows.

## Fill the rest of a column

A `cells` question comes when the person [fills a column](../get-started/sheets.md#fill-the-rest-of-a-column) from a few examples. Rows are `[number, cells]`, and the answer has only new cells:

```json
{"id": 6, "cant": "", "note": "", "cells": [
  {"row": 8, "text": ["Food"], "unsure": "They sell food and tools"}
]}
```

- `state.columns` has the letters of the columns to fill, and `text` has one value for each of them. `examples` are done, and `rest` are the rows to answer for.
- An empty text leaves the cell empty. When `text` has a formula, or a row is not one of `rest`, the usual `architect` question follows, as after `cant`.

## Who the program is

The one who plays the model must not also give the permissions. So the commands of a `--brain stdio`
program count as those of the remote guest `remote:stdio`, and `permit` and `deny` don't work.

`--allow-permit` makes the commands count as yours. Use it only for tests with a workspace that you can
lose, because then the program can allow its own shell commands.

## Record and replay

`--record-brain trace.jsonl` writes every question and answer to a file, with any model.
`--brain replay:trace.jsonl` gives the same answers again, in the same order. This turns an experiment
into a test that is free and always the same.

!!! warning
    A trace contains everything that the model saw, so it can contain private text.
