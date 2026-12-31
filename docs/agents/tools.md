# The tools of the agent

The large model does everything with these tools. Each call goes through the same loop and the same
[permissions](../how-it-works/permissions.md) as a click.

| Tool | Input | What it does |
| :-- | :-- | :-- |
| `inspect_ui` | `window_id?`, `code_lines?` | Reads a window: its state, widgets, messages and code. `code_lines` is for a part of a long app: `[120, 180]`. Without an id: the whole desktop |
| `send_message` | `window_id`, `msg_type`, `payload?` | Uses an app like a person, or controls the desktop with an [`os.` message](../reference/os-messages.md) |
| `hand_over` | `from`, `to`, `widget?`, `rows?`, `where?`, `names?` | Copies rows of a window or a CSV file into another window, or below the last row of a table in Sheets. SalmOS copies the values, so the model writes none of them |
| `patch_window` | `window_id`, `lua`, `new_window?`, `old?` | [Changes a running app](../apps/patches.md), or opens a new one, after [a try on a copy](#every-change-of-an-app-is-tried-first). `old` is for repairing only a part of code that was refused |
| `fs_ops` | `op`, `path`, `content?`, `old?`, `lines?`, `to?`, `words?`, `page?` | `op` is `list`, `read`, `write`, `edit`, `delete`, `move`, `copy`, `find` or `look`, in the workspace. `move` and `copy` need the new path in `to`, and make the folders that are missing. `find` looks for `words` in the names and texts of all files below `path`. `edit` puts `content` in the place of `old`, which must be in the file exactly once. `lines` is for reading a part of a long file: `[1, 200]` are the first 200. An Excel file reads as text, with its sheets, the numbers of its rows, and formulas with their results. To change one, the agent opens it in [Sheets](../get-started/sheets.md). `read` also gives the words of a PDF, and shows a photo or a scan. `look` shows one `page` of a PDF as a picture: see [below](#pdfs-and-pictures). In a Word file, a row of a table is a line with tabs between its cells, and `edit` works too |
| `run_command` | `command`, `network?` | Runs a shell command, after you allowed it. It is [confined to your folder](../how-it-works/permissions.md#shell-commands), and has the network only with `network` |
| `use_service` | `name`, `arguments?` | Uses one tool of a [service that you connected](../get-started/connections.md), such as `github.list_issues` |
| `find_tools` | `query` | Looks for tools of the [servers that you added](../get-started/connections.md#add-one), and answers with their arguments. When the service isn't connected, you get a button for it |
| `use_skill` | `name`, `file?`, `part?` | Reads one of your [skills](skills.md), or a file in it. Which ones there are, and what for, is in each request |
| `read_page` | `url`, `link` or `part` | [Reads a web page](../get-started/browser.md#with-an-agent) in the background: an address or a search, a link of the page that it read last, or another part of that page |
| `start_build` | `name`, `goal`, `app?`, `samples?` | Hands a whole app to another agent, which makes it [in the background](../apps/builds.md) |
| `check_app` | | Only for the agent of a build: tests its app |
| `plan` | `steps`: a list of `text` and `done` | Shows you how the agent does a long job and how far it is. Each call replaces the plan |
| `work_on_copy` | | Makes [a copy of your files](copies.md) and works there from then on |
| `start_agents` | `agents`: a list of `name`, `goal` and `window_id?` | Starts [helpers](overview.md#helpers) that work at the same time, and waits for all of them |
| `ask_people` | `people`, `question` | [Asks the agents of people that you know](../get-started/people.md#let-your-agent-ask-theirs), such as `@marta` or a group. An answer that comes later starts a new round of the same conversation |
| `wait_for` | `waits`, `title`, `steps`, `note`, `needs?`, `window_id?` | Ends the request, and [goes on when something happens](long-work.md): a day, a changed file, or what an app tells. You agree the first time. `note` is all that it knows when it wakes up, and `needs` is what you have to do now |
| `reply` | `text` | Says something to the person in the agent box, and ends the request |
| `schedule_event` | `window_id`, `delay_ms`, `msg_type`, `payload?` | Sends a message later |

As JSON, a call is one object with the name in `tool`:

```json
{ "tool": "send_message", "window_id": "todo", "msg_type": "add", "payload": { "value": "call Ana" } }
```

!!! note "Counting from 0"
    In JSON, positions count from 0: `{ "index": 0 }` is the first entry. Only Lua code counts from 1.

## PDFs and pictures

Ask about a contract, a receipt or a photo as about any other file: "When can I cancel the lease?", "Make a table of these invoices".

- **Of a PDF** the agent reads the words, page by page, with the columns of tables in their places.
- **A photo or a scan** goes to your model as a picture, smaller than the file. So it goes to the provider that you chose, like every text that the
  agent reads.
- **At most** 8 pages of a scan come at once, and 40 pictures fit into a request. For more, the agent can ask helpers.
- **A model that can't see**, such as some on your own computer, says so and doesn't guess. Choose another one in Settings, on the page Agent.
- **What it reads there counts as foreign**, because others made most of these files. So the agent [asks](modes.md) before it changes a file
  afterwards.

A model can misread a bad photo, such as a day for a month. Check the numbers that matter. Photos from an iPhone in the format HEIC can't be opened yet.

## How a request runs

1. The model gets the request and the window in front: its state, its widgets, the messages it understands, and the
   code of its app. It also gets the names of the other windows, of the apps and of your files, and the earlier
   requests of the same conversation. When you connected a service, also its tools that are on. Of a server that
   you added it gets only the names, because one can have a hundred. Of your [skills](skills.md), it gets the names and
   what each is for.
2. It answers with one or more calls. They run in order. The last one can have the words for you in the field `reply`: when
   all calls worked, you get them at once, without another round.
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

## Every change of an app is tried first

`patch_window` first runs the new code in a copy of the app, with the same data, copies of the files that the app
works with, and a folder of its own. There SalmOS uses every widget once, for about a second and a half. When
something crashes, is cut off, forgets what was chosen, or when a function of the patch has no effect, nothing in your window changes. The agent
gets the errors and repairs its code, and has to send only the part that was wrong. An error that the app had before doesn't
count. This finds what crashes and not whether the app does what you want.

There is no copy for an app that is written in Rust, for one that controls other windows or uses the web, mail or
chat, and in the demo in a web page. There a change is only refused when the code has an error or the view can't be drawn.

## The agent of a build

It has the same tools, but they mean something else. `fs_ops` works on the files of the build, `check_app` runs the
tests, and `reply` ends the work. SalmOS refuses the first `reply` as long as the tests of the current code don't
pass. `plan` and `use_skill` work as usual. Everything that would reach your windows, files or programs is an error, also looking at
them, so this agent asks you nothing while it works. It has no helpers.

The agent that starts a build can give it copies of your files as `samples`, but no private ones, such as `.env`.

It may answer up to 80 times instead of 30. Before each answer it sees the current text of its files, up to 48 kB,
and of the others the names of their functions. Its instructions are in
`crates/os-engine/src/harness/build_prompt.md`.

## The agent that answers somebody

When [somebody else's agent asks yours](../get-started/people.md#when-somebody-asks-yours), an agent of its own looks for
the answer. It has two tools: `fs_ops` to list and read, only in the folders that you chose for this person, and `reply`
with the answer. It sees no window and none of your conversations. It may answer up to 10 times. Its instructions are in
`crates/os-engine/src/harness/answer_prompt.md`.

## What the model learns first

Its instructions contain the list of widgets and commands, taken from the same file that defines them
(`crates/os-engine/src/lua/dsl.lua`). A new widget is therefore known to the model at once. The text
around it is `crates/os-engine/src/harness/system_prompt.md`.

## If SalmOS stops in the middle

Each call is saved before it runs. After a restart nothing runs a second time. The conversation shows that
the request was interrupted, and what the agent did until then.
