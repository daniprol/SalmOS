# Commands

`update` returns the model and, if something should happen, a list of commands:

```lua
return m, { cmd.write_file("a.txt", m.body), cmd.list_dir(".") }
```

`nil` and `false` in the list are skipped. SalmOS checks the [permissions](../how-it-works/permissions.md),
runs the commands, and sends the result to your window as a message.

## Files and the shell

Paths are relative to your SalmOS folder. An app in a [workspace](../sharing.md#share-a-workspace) has the folder of
that workspace instead, and can't run commands there.

| Command | Needs | Answer | Fields of the answer |
| :-- | :-- | :-- | :-- |
| `cmd.read_file(path)` | `fs_read` | `file_read` | `path`, `content`. Of a PDF, `content` has its words. In front of each page is a line such as `--- page 2 of 5 ---`, unless there is only one. A scan or a photo has no words, so that is an error |
| `cmd.list_dir(path)` | `fs_read` | `dir_listed` | `path`, and `entries`: a list of `{ name, is_dir, size, changed }`, where `changed` is a time such as `2026-12-25 19:30` |
| `cmd.find_files(words, path)` | `fs_read` | `files_found` | `path`, `words`, and `found`: a list of `{ path, is_dir, line, letter, text }` |
| `cmd.write_file(path, content)` | `fs_write` | `file_written` | `path` |
| `cmd.rename(path, new_path)` | `fs_write` | `path_renamed` | `path`, `new_path` |
| `cmd.make_folder(path)` | `fs_write` | `folder_made` | `path` |
| `cmd.copy(path, new_path)` | `fs_write` | `path_copied` | `path`, and `new_path`: the name that the copy has |
| `cmd.delete(path)` | `fs_delete` | `path_deleted` | `path` |
| `cmd.shell(command, network)` | `shell` | `shell_done` | `command`, `stdout`, `stderr`, `code`, `stopped` |

- `"."` is the workspace itself. `write_file` creates missing folders.
- `find_files` looks below the folder `path`, which can be left out. It finds files with the words in their
  name, and in a line of their text. `line` is the number of that line and `text` what it says; both are
  missing when only the name fits. It skips hidden files and what a `.gitignore` names, and stops at 200.
  With `every_line = true` it leaves out the names and finds all lines with exactly these words, up to 1000. `letter` is where
  they begin.
- `rename` never replaces another file. It fails when `new_path` exists.
- `copy` copies folders too, and never replaces anything either: when `new_path` is taken, the copy gets another name, such
  as `plan (2).txt`. `make_folder` does the same.
- `delete` moves something to the [bin](../get-started/files.md#the-bin).
- Reading a file that doesn't exist is an error. List the folder first if you are not sure.
- A shell command runs with `sh` in the workspace, for at most 30 seconds. The code
  is then 124. Of an output longer than 256 KB, the middle is left out.
- A command from code of an agent, or from an app that you imported, is
  [confined to the workspace](../how-it-works/permissions.md#shell-commands). It has no network unless `network` is
  true: `cmd.shell { command = "curl -s https://example.com", network = true }`.
- `cmd.send("os.stop")` needs `desktop` too. It ends the shell commands of your window, with everything that they started. They
  get half a second to clean up. Then `shell_done` comes with `stopped == true`, usually with the code 130.

## Data from a website

An app lists the websites that it needs in `sites`, by their names alone. It needs no capability for that:

```lua
app = { title = "Rain", sites = { "api.open-meteo.com" } }

function update(m, msg)
  if msg.type == "reload" then
    return m, { cmd.fetch("https://api.open-meteo.com/v1/forecast?latitude=42.2&longitude=-8.7&current=rain") }
  elseif msg.type == "fetched" then
    m.rain = msg.data.current.rain
  end
  return m
end
```

| Command | Needs | Answer | Fields of the answer |
| :-- | :-- | :-- | :-- |
| `cmd.fetch(address)` | The website in `sites` | `fetched` | `address`, and `data`: a table when the answer is JSON. Otherwise there is `text` |

- It only reads: there is no way to send a form, a key or a header. Everything that goes to the website is the address.
- Only `https`, no port, and at most 1 MB. When the website leads to another one, that has to be in `sites` too.
- `a.example` in the list is not `www.a.example`.
- An app that nobody installed asks before it does this. After that, its window has something that is
  [not from you](../how-it-works/permissions.md).
- When a website gives nothing, the window shows the error. An app with `effect_failed` in `app.messages` says it in
  its own way instead.

### Websites that the person adds

A feed reader can't know its websites. It writes a `*`, which allows nothing by itself:

```lua
app = { title = "Reader", sites = { "*" }, messages = { "effect_failed" } }

function update(m, msg)
  if msg.type == "add" then
    return m, { cmd.fetch(msg.value) }
  elseif msg.type == "fetched" and msg.moved then
    return m, { cmd.fetch(msg.moved) }
  elseif msg.type == "fetched" then
    m.text = msg.text
  end
  return m
end
```

- For a website that is new, SalmOS asks the person, and sends nothing before the answer. **Always from this website** adds
  it to the app, and **Allow once** is only for this address and this moment.
- It asks only right after somebody did something in the app. When a timer goes off, a new website is refused.
- When a website leads to another one that the person has not added, the answer has `moved` with the new address,
  instead of `text` or `data`. The app can fetch that, and the person is asked again.
- The websites are on the page of the app in the [app drawer](drawer.md#what-an-app-may-do), each with a box. An app that is not in
  the drawer keeps them only until its window closes.

## Services

An app can use the tools of a [service that the person connected](../get-started/connections.md), one by one. It lists
them in `services`:

```lua
app = { title = "My issues", services = { "github.search_issues" } }

function update(m, msg)
  if msg.type == "reload" then
    return m, { cmd.use_service("github.search_issues", { query = "is:open assignee:@me" }) }
  elseif msg.type == "service_answered" then
    m.issues = msg.answer.items
  end
  return m
end
```

| Command | Needs | Answer | Fields of the answer |
| :-- | :-- | :-- | :-- |
| `cmd.use_service(tool, arguments)` | The tool in `services` | `service_answered` | `tool`, `arguments`, `answer` |

- What is in `answer` depends on the tool. All tools of GitHub, Google and Cloudflare are with their arguments in
  [these files](https://github.com/daniprol/salmos/tree/main/crates/os-engine/src/services/catalog). A server that the person
  [added](../get-started/connections.md#add-one) has its name before the dot, such as `linear.list_issues`. Ask the agent for the
  app, and it can look at a real answer first.
- An app asks the person once for all tools in its `services` that only read at the same service, and shows them as a list. So list only
  what you use.
- A tool that changes something asks the person each time. A tool of an added server does too, until the person says that it only reads.
- An answer has at most 1 MB. It stays in the history as long as it is in your model, so keep only what you show.

## Everything else

| Command | Needs | What it does |
| :-- | :-- | :-- |
| `cmd.ask(prompt, input)` | `ask_agent` | Asks the agent for help with this window. `input` is text that it is about, such as the content of a file. Code from an agent can do this only when a person clicked |
| `cmd.send(msg_type, payload)` | nothing | Sends a message to this window |
| `cmd.send(msg_type, payload, window_id)` | `desktop` | Sends a message to another window |
| `cmd.open(path, line)` | `fs_read` | Opens a file or a folder in the app for it, or a web page in the Browser. See [below](#from-one-app-to-another) |
| `cmd.schedule(delay_ms, msg_type, payload)` | nothing | Sends a message to this window later, also after a restart. At most 100 can wait, and they go off at most about 60 times a second |
| `cmd.tell(event, fields)` | nothing | Tells that something of `app.tells` happened. See [below](#telling-others) |
| `cmd.notify(title, text)` | nothing | Tells the person something, such as that a timer is over. See [below](#notifications) |
| `cmd.error(text)` | nothing | Shows an error with a **Fix** button that calls the agent |

The answer of the agent appears in the agent box. An app that lists `"agent_done"` in `app.messages` gets it as
a message instead: `request`, `reply`, `steps` (what the agent did, in words), and `problem` if something went wrong.

A message that starts with `os.` controls the desktop and always needs `desktop`. All of them are in
the [list of OS messages](../reference/os-messages.md):

```lua
return m, { cmd.send("os.open", { app = "calculator" }, "desktop") }
```

Fields can have names too: `cmd.write_file { path = "a.txt", content = m.body }`.

## Documents

For the widget [`Document`](widgets.md#documentid-path-look).

| Command | Needs | Message | Fields |
| :-- | :-- | :-- | :-- |
| `cmd.open_document(path)` | `fs_read` | `document` | `path`, `lines`: how many it has, `version`, `saved`, `problem`, `read_only`, `refused`, `selection` |
| `cmd.close_document(path)` | `fs_read` | | Lets go of a document that no widget shows any more. What was typed is saved |
| `cmd.edit_document(path, steps)` | `fs_write` | | Changes some lines of an open document |
| `cmd.read_cells(path, at)` | `fs_read` | `cells_read` | `path`, `at`, `rows`: a list for each row, with the numbers and texts in it |
| `cmd.find_in_document(path, words, from, back)` | `fs_read` | `document_found` | `path`, `words`, `total`: how many places there are, `index` and `selection` of the next one, and its `sheet` in an Excel file |
| `cmd.outline_document(path)` | `fs_read` | `document_outline` | `path`, `version`, `words`: how many, `letters`, `titles`, each with `line`, `level` and `text`, and the `comments` of a Word file |
| `cmd.export_document(path, new_path)` | `fs_write` | `document_exported` | Makes a PDF. `path`, `new_path`: another one when the name was taken |
| `cmd.insert_picture(path, picture, more)` | `fs_write` | `picture_inserted` | Puts the file `picture` into the open Word file `path`, where the person is, and then those in the list `more`. `path`, `selection` for the field `show` |
| `cmd.dictionary(language, get)` | | `dictionary` | `language`, `name`: as its speakers write it, `is_here`, `kilobytes`, `licence`, `site`. For `spelling` of a `Document` |

- With `"document"` in `app.messages`, the message comes again whenever the text has changed or was saved, or something else is selected.
  `problem` is only there when the file can't be shown, or not yet. `read_only` says why nobody can change it, and `refused`
  why the last change is not in the file.
- `cmd.dictionary()` is about the language of the person. When `is_here` is false, `cmd.dictionary("de", true)` downloads it, after a click. Show the size,
  the licence and the website before. If something else than the person's click in unchanged code wants it, SalmOS asks and shows all of that itself. Without `licence`, there
  is nothing to get, as while somebody tries an app.
- A step has the lines as they are and as they should be:
  `cmd.edit_document("a.txt", { { at = 3, old = { "b" }, new = { "c", "d" } } })`. It fails when line 3 is not `b` any more.
- `cmd.edit_document { path = "a.txt", replace = { words = "milk", with = "bread" } }` replaces words in the whole file. With
  `at = msg.selection` it does so only in this place.
- `cmd.edit_document { path = "a.md", style = { look = "bold" } }` changes how the selected words look: `bold`, `italic`, `struck` or `code`.
  With `kind` it changes the lines: `"plain"`, `"bullet"`, `"numbered"`, `"quote"` or `{ heading = 1 }`. What is there already goes away. Afterwards
  `document_styled` has the `selection` for the field `show`. In the message `document`, `style` says what the selected words and lines are. It is
  missing for a file that can't have styles.
- `cmd.edit_document { path = "a.docx", comment = { change = "add", text = "Why?", words = "ten days" } }` writes a comment about the first place with these
  words, or without `words` about what the person has selected. The others are `answer` with `id` and `text`, `resolve` with `id` and `done`, and `remove` with
  `id`. Afterwards `document_commented` has its `id` and `selection`. Each of the `comments` in `document_outline` has `id`, `line`, `selection`, `words`, `done` and
  `notes`: what somebody wrote and then the answers, each with `id`, `who`, `when` and `text`. In the message `document`, `comment` is the id of the one where the person is.
  Who writes is never up to the app.
- A Word file also has the look `underlined`, and `style = { align = "center" }`, or `"start"`, `"end"` and `"both"`, for the lines. Its text has no signs. So in
  `new`, a line can say what it is: `{ text = "Costs", kind = { heading = 1 } }`. A row of a table is one line with `kind = "row"` and a tab between its
  cells. What is no text has a name, such as `[picture 1]`: where the name goes, the picture goes.
- `cmd.edit_document { path = "a.csv", table = { ... } }` changes a table, and the formulas follow. It takes a list of these, with
  cells named as in every spreadsheet: `B2`, `B2:C5`, the rows `3:4` or the columns `B:C`. In an Excel file this is about the first sheet, and
  `Prices!B2` or `'My prices'!B2` about another one. After `add_sheet` it is about the new one, for the rest of the list.

    | | |
    | :-- | :-- |
    | `{ change = "put", at = "B2", text = "=SUM(B3:B9)" }` | Writes in cells. Several have a tab between them and a line for each row |
    | `{ change = "insert", at = "3:4" }` | Makes as many empty rows or columns, before these |
    | `{ change = "remove", at = "B" }` | Takes rows or columns out |
    | `{ change = "fill", at = "B2:B9", from = "B2" }` | Goes on with `from` in all of `at` |
    | `{ change = "sort", by = "B2", down = true }` | Sorts the rows around this cell by its column, up to the next empty row. With `at` only these |

- In a Word file, `insert` and `remove` do the same for rows and columns of the table where the person is. `A1` is its first cell. The answer is
  `document_styled`, with the first new cell as the `selection`.
- An Excel file has more of them. A CSV file has no place for these:

    | | |
    | :-- | :-- |
    | `{ change = "look", at = "B2:C5", look = "bold" }` | Also `"italic"`, `"underlined"` and `"struck"`. `on = false` takes it away |
    | `{ change = "look", at = "B2", look = { ground = "#ffeeaa" } }` | The color of the cell. `ink` is that of its letters, `side` is `"left"`, `"center"` or `"right"`, and `format` is a number format of Excel, such as `"0.00%"` |
    | `{ change = "width", at = "B:C", letters = 20 }` | How wide columns are |
    | `{ change = "merge", at = "A1:D1" }` | Makes one large cell. `unmerge` takes it apart |
    | `{ change = "add_sheet", name = "Prices" }` | A new sheet after the others |
    | `{ change = "rename_sheet", sheet = "Prices", name = "Costs" }` | The formulas follow this too |
    | `{ change = "remove_sheet", sheet = "Prices" }` | Formulas about it show `#REF!` |

- In a table of a Word file, the message `document` also has `cells`, the name of what is selected.
- For a CSV or Excel file it has `cells`, the name of what is selected, `cell`, with the `name`, the `text` and what is `shown`
  and its `looks` and `comment` of the one with the keyboard, and `numbers`, with `count`, `sum`, `average`, `min` and `max` of what is selected.
- For an Excel file it also has `sheets`, a list with the `name` of each and whether it is `hidden`, and `sheet`, the name of the one that shows.
  When this sheet has charts, `charts` is a list of them, each with a `name` and its `series`: `{ kind = "bars", name = "Tea", labels = { ... }, values = { ... } }`.
- `cmd.write_file("new.xlsx", "")` makes an Excel file with an empty sheet, and `"new.docx"` an empty Word file. Only without content, and not over another file.
- `read_cells` gives the results of formulas. They come a moment after a change, and then `document` comes again. Up to 20,000 cells at once. A day
  is a text such as `2026-12-29`, and with a time `2026-12-29 09:30`.
- `cmd.edit_document { path = "a.txt", take_back = { against = "old.txt", at = msg.selection } }` brings back the lines of the other file
  where the selection is, and everywhere without `at`. Both files have to be open.
- `cmd.find_in_document { path = "a.txt", against = "old.txt", from = msg.selection }` goes to the next lines that are different.
- The steps of one command happen together or not at all, and one undo takes them back.
- `find_in_document` starts at the end of the selection `from`, or at its start and goes up when `back` is true. After the last place
  comes the first again. Give `msg.selection` to the field `show` of the widget to go there.
- In a table it finds cells, by what is typed in them and by what formulas show, in all sheets that are not hidden. Give `msg.sheet` to the field `sheet`.
  `replace` only changes what is typed, and never a result.
- A document can have 10 MB, and an Excel or Word file 50 MB.

## From one app to another

What people work with is in files, so apps hand each other files. With `cmd.open("src/main.rs", 12)` a text opens in Code at line 12, and
a photo in the Viewer. The app doesn't choose which one, and needs no right to control the desktop.

- It works only after somebody clicked, and not from a timer.
- `cmd.open("https://a.example/hours")` opens a page in the Browser. The person sees the address and says yes first, because an address can carry
  something away. With **Always allow** the window doesn't ask again.
- When the file isn't there, `effect_failed` comes, and nothing opens. A line below the end of the file is the last one.
- Something that is in no file yet, such as a report, is written with `cmd.write_file` first. Return both commands together.

A table goes from one window to another as cells that people copy and paste.

## Notifications

```lua
return m, { cmd.notify("Time for a break", "You did 3 of 4 rounds.") }
```

SalmOS shows it in the corner of the screen with the name and the icon of the app, and puts a sign on its button in the
taskbar. A click opens the window. While the person uses another program, the computer shows a notification too. The
`text` can be left out.

Each window has one notification, and a new one replaces it. It stays until the person opens the window or sends it away. Use it for what the
person waits for, and not for what they just did: while the window is in front, there is only the notification of the
computer.

## Telling others

```lua
app = { title = "Shop", tells = { failed = { site = "the name of the site" } } }

return m, { cmd.tell("failed", { site = "shop" }) }
```

An app says in `tells` what can happen in it, and `cmd.tell` says that it happened. It is for things that somebody could wait
for: a letter came, a site is down, a number is above a limit.

- An event that is not in `tells`, or a field that is not there, is an error.
- Nobody gets the fields. SalmOS only compares them with what was waited for, so a private app can tell too.
- An app tells only while its window is open.
- `app.told` is the last one in a [test](builds.md#tests).

## When a command fails

The window shows the error, and the app gets this message:

| Message | Fields |
| :-- | :-- |
| `effect_failed` | `cmd`: the name of the command, such as `read_file`. `error`: what went wrong |

The message also arrives when a person answers **Deny**, but then the window shows no error. Don't just
ask again: until the person uses the window, every further question gets a no without being shown.

Treat something as saved only when `file_written` arrives, because the disk can be full. In `cmd`, four names differ from the ones in Lua:
`delete_path`, `rename_path`, `run_shell` and `ask_agent`.

## Hearing about changed files

List `files_changed` in `app.messages`, and the app gets that message when it opens, when an agent changes its code, and whenever
a file in the workspace changes, in SalmOS or by another program. It has no fields, so look again with `cmd.list_dir`.

## Before the window closes

List `closing` in `app.messages`, and the app gets that message before its window closes. Use it to save
what is not saved yet. When the OS has to ask the person about that, the window stays open.

## A clock

An app has no way to wait. It asks for a message later, and asks again when it arrives:

```lua
if msg.type == "start" then
  m.running = true
  return m, { cmd.schedule(1000, "tick") }
elseif msg.type == "tick" and m.running then
  m.seconds = m.seconds + 1
  return m, { cmd.schedule(1000, "tick") }
end
```

No widget sends `tick`, so list it in `app.messages`. Agents then know that it exists.

The same way makes something move: ask for the next step after 33 milliseconds, and you get about 30 pictures a second. Each step is a message
like any other, so stop when nothing moves. The computer has nothing to do then.

A timer that goes off right after a change of the window is part of that change in the history. That is how
Notes saves by itself: each key schedules `save` with a number, and only the timer with the latest number
does something. Undo then takes back the words and the file together.
