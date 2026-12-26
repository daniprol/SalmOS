# The tools

The large model does everything with these tools. Each call goes through the same loop and the same
[permissions](../how-it-works/permissions.md) as a click.

| Tool | Input | What it does |
| :-- | :-- | :-- |
| `inspect_ui` | `window_id?` | Reads a window: its state, widgets, messages, and the code that agents wrote for it. Without an id: the whole desktop |
| `send_message` | `window_id`, `msg_type`, `payload?` | Uses an app like a person, or controls the desktop with an [`os.` message](../reference/os-messages.md) |
| `patch_window` | `window_id`, `lua`, `new_window?` | [Changes a running app](../apps/patches.md), or opens a new one |
| `fs_ops` | `op`, `path`, `content?` | `op` is `list`, `read`, `write` or `delete`, in the workspace |
| `run_command` | `command`, `network?` | Runs a shell command, after you allowed it. It is [confined to your folder](../how-it-works/permissions.md#shell-commands), and has the network only with `network` |
| `use_service` | `name`, `arguments?` | Uses one tool of a [service that you connected](../get-started/connections.md), such as `github.list_issues` |
| `plan` | `steps`: a list of `text` and `done` | Shows you how the agent does a long job and how far it is. Each call replaces the plan |
| `start_agents` | `agents`: a list of `name`, `goal` and `window_id?` | Starts [helpers](overview.md#helpers) that work at the same time, and waits for all of them |
| `reply` | `text` | Says something to the person in the agent box, and ends the request |
| `schedule_event` | `window_id`, `delay_ms`, `msg_type`, `payload?` | Sends a message later |

As JSON, a call is one object with the name in `tool`:

```json
{ "tool": "send_message", "window_id": "todo", "msg_type": "add", "payload": { "value": "call Ana" } }
```

!!! note "Counting from 0"
    In JSON, positions count from 0: `{ "index": 0 }` is the first entry. Only Lua code counts from 1.

## How a request runs

1. The model gets the request, the state of the window, its widgets, the messages it understands, and
   the earlier requests of the same conversation. When you connected a service, also its tools that are on.
2. It answers with one or more calls. They run in order.
3. The results go back to the model, with the state of the window as it is now.
4. This repeats until the model uses `reply`, or answers without a call. After 30 rounds SalmOS stops it.

If a call fails, the calls after it in the same answer don't run. The error says what would have worked:

```text
`todo` has no message `nope`. Its messages are: add, clear_done, draft, files_changed, remove, toggle
```

A message to an app counts as done when everything that the app does because of it is done: a file is
read, a command has ended, or you answered a question. The model then sees the new state of the app.

A write, a delete or a patch also fails when
[somebody else changed the same file or code](overview.md#when-two-agents-want-the-same-thing) since the agent
looked at it. The error says who it was, and with which tool to look again.

A call that needs your permission waits until you answer. Your "no" goes back to the model as an error.

## What the model learns first

Its instructions contain the list of widgets and commands, taken from the same file that defines them
(`crates/os-engine/src/lua/dsl.lua`). A new widget is therefore known to the model at once. The text
around it is `crates/os-engine/src/harness/system_prompt.md`.

## If SalmOS stops in the middle

Each call is saved before it runs. After a restart nothing runs a second time. The conversation shows that
the request was interrupted, and what the agent did until then.
