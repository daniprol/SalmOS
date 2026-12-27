# Rules for Lua code

## The `app` table

```lua
app = {
  title = "Notes",
  icon = "notes",
  capabilities = { "fs_read", "fs_write" },
  messages = { "files_changed" },
  remember = { "draft" },
}
```

| Field | |
| :-- | :-- |
| `title` | The name on the desktop. The default is the name of the file |
| `icon` | One of the [icons](widgets.md#content). The default is `file` |
| `capabilities` | The most that the app may ever do: `fs_read`, `fs_write`, `fs_delete`, `shell`, `ask_agent`, `desktop` |
| `services` | The tools of [connected services](commands.md#services) that it uses, such as `github.list_issues` |
| `folders` | The only folders of the workspace that it uses, such as `{ "Trips" }`. Without this field it is all of them |
| `sites` | The [websites](commands.md#data-from-a-website) that it gets data from, such as `{ "api.open-meteo.com" }` |
| `messages` | Messages that the app understands but no widget sends, so that agents know about them |
| `remember` | The fields of the model that a [new window starts with](#what-an-app-remembers) |

SalmOS holds the app to `folders`: it can't read, list or write anything else, also not through a link. An app with
`folders` can't run shell commands, because a command can reach every folder. Somebody who installs your app agrees to
its `folders` and `sites` once. Then it writes files there and gets data from there without a question each time.

Three messages of the OS come only to apps that list them: `files_changed` when a
[file changed](commands.md#hearing-about-changed-files), `closing` before the
[window closes](commands.md#before-the-window-closes), and `agent_done` with the answer to `cmd.ask`.

The name of the file is the id of the app: `apps/notes.lua` is `notes`.

## The functions

| Function | Gets | Returns |
| :-- | :-- | :-- |
| `init()` | | The first model. Optional |
| `update(m, msg)` | The model and a message | The new model, and a list of commands if needed |
| `view(m)` | The model | A `Window` |

`update` may change `m` and return nothing.

## The model is plain data

It can hold texts, numbers, `true` and `false`, lists, and tables with named fields. It can't hold
functions. SalmOS saves it, undoes it and shows it to agents.

You can add a field to `init` at any time. A window that is open already gets it with its first value.

Don't keep data in global variables. They are not saved, not undone, and no agent sees them.

Helper functions *should* be global. A patch can replace a global function, but it can't reach a
`local` one.

## What an app remembers

The model of a window is gone when the window closes, and the next one starts with `init`. An app that has to
keep something names those fields of its model:

```lua
app = { title = "Trips", remember = { "trips", "currency" } }
```

SalmOS saves them after every change and puts them into the model of the next window, after `init`. The app needs no
capability and no file for that, and nobody is asked. Undo goes for them too.

- Such an app has only one window. Opening it again brings that window to the front.
- It works for apps that are installed or in the [app drawer](drawer.md), and only for the app itself: an app of an agent
  with the same name gets nothing.
- A new version gets the data of the old one, so it has to understand them. Fields that it doesn't name any more stay in
  the file, in case you go back to the old version.
- Only what is in the model counts. A `local` outside of the functions is gone with the window.
- The data are in the folder `memory` of the drawer, one JSON file for each app. They stay when you remove the app, and
  are there again when you undo that.
- Words from elsewhere, such as a web page, stay [marked](../agents/modes.md) as such in the next window.

Use a [file](commands.md) for what you want to use elsewhere, such as an export.

## What is there and what is not

Lua 5.4 with the libraries `string`, `table`, `math` and `utf8`, and two functions of `os`: `os.date` and
`os.time`, in the time zone of the computer. There is no `io`, `require`, `print`, `load`,
`setmetatable` or `coroutine`. Everything that reaches outside is a [command](commands.md).

A window is drawn again only after a message. An app that shows the time sends itself one with
`cmd.schedule`.

One call of `update` or `view` may run for one second or ten million steps, and an app may use 64 MB
of memory.

## Mistakes

SalmOS checks each widget and command, and says what is wrong:

```text
Button "a" needs the field `label`
Button "a" has no field `colour`. Its fields are: active, disabled, ghost, icon, id, kind, label, tip
stopped because it ran too long (is there an endless loop?)
```

If `update` fails, the model stays as it was and the window shows the error, with a **Fix** button that
gives it to the agent. If `view` fails, the window shows the error instead of its content.
