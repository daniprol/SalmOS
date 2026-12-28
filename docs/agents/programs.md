# Drive SalmOS from a program

SalmOS can run without a window and talk through stdin and stdout. A program can then be the user, the
model, or both. This is good for tests, for experiments without a key, and for agents that have their
own way to call a model.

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
| `{"id":2,"tier":"bouncer","event":{...},"state":{...}}` | `{"id":2,"decision":"IGNORE"}`, or a suggestion |
| `{"id":2,"error":"..."}` | The answer again. This one could not be read, and the text says why |
| `{"output":"..."}` | None. This is what a command printed |

A line on stdin that starts with `{` is an answer. It can go on over the next lines. Every other line is a
command.

A model knows nothing about SalmOS at first. The command `instructions` prints what it has to know: how
to work, the tools, the widgets, and the format of the answers. Give this text to your model as its
system prompt.

## A real exchange

The program started SalmOS with `--no-suggestions`, to keep this short. It opens To-do, adds a task and
asks for something:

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
    elif message.get("tier") == "bouncer":
        send(json.dumps({"id": message["id"], "decision": "IGNORE"}))
    else:
        print(message.get("output") or message["error"])
```

## Suggestions

An answer to a `bouncer` question is one of these:

```json
{"id": 2, "decision": "IGNORE"}
{"id": 2, "decision": "SHOW_GHOST_HINT", "label": "Clear done", "msg_type": "clear_done", "payload": {}}
{"id": 2, "decision": "SHOW_GHOST_HINT", "label": "Sum it up", "msg_type": "os.ask", "prompt": "Add a short summary"}
{"id": 2, "decision": "WAKE_LLM", "prompt": "Sort the tasks by name"}
```

`msg_type` is one of the window's messages, with its fields in `payload` as in the `fields` of the state, or `os.ask` with a
`prompt` for the large model. A suggestion appears as
the button `os.accept_ghost`, so `click todo os.accept_ghost` accepts it.

After an answer that can't be read, such as one without a `label`, SalmOS says why and waits for another.

SalmOS asks these questions about what you, your guests and your program do in an app, but not about
what the agent does. The command that caused the question ends after your answer. While the text of an
input changes with `type`, SalmOS waits for a pause of 1.5 seconds, so use `wait 2` to get the question.
System apps such as Files and Terminal cause none, and `--no-suggestions` turns them off.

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
