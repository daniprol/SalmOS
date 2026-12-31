# Inside: the outside world

*For people who read or change the code. Everything here is in `os-adapters`, and the engine meets it only through types of `os-core`.
Only the parts about Excel and Word files are crates of their own: `os-xlsx`, `os-docx`, and `os-office` for what both need.*

All of these have the same pattern. The engine decides *whether* something may happen, and an adapter only *does* it. What comes back is a message
like every other, and its words are data that a stranger may have written.

## Models

`gateway.rs` is the only part of SalmOS that speaks to providers of language models and reads their keys.

- It knows three formats: Anthropic, OpenAI's Responses, and OpenAI's chat format, which Gemini and most servers at home speak too. Each is a file with pure functions,
  tested without a network. Azure speaks Responses, and `Provider::of_address` knows it by its address.
- **Servers don't always keep to their format**, so real answers of many of them are test data: `gateway/tests/recorded/README.md` says where they come from.
- The large and the small model each have an effort (`gateway/config.rs`). Without one, a server at home doesn't even hear the word, because it may refuse it.
- It streams answers, tries again when a server is busy, and counts tokens and money (`gateway/prices.rs`).
- The engine sees a `Brain` with two questions: `reason` for the next step of a request, and `quick` for a question without tools, whose answer has a fixed form.
- **The person waits for ideas, so the large model thinks little for them** (`gateway/ideas.rs`). It knows more than the small one, and one question on request costs
  less than many that nobody asked for. A step for a new letter comes from the small model.
- **What ideas look like is in three places that must agree:** `harness/ideas_prompt.md`, the schema in `gateway/ideas.rs`, and
  `Idea::read_all` in `os-core`, which reads them for every brain. The schema has only required texts, because OpenAI and Azure allow no other fields in
  a strict one. So the `payload` of a message is an object written as a text.
- **A model that fails with a letter disturbs nobody.** `Runtime::note_letter_model` keeps the reason for Settings and shows one note for each connected brain. For a window, the agent box says why there are no ideas. No other model is asked.
- The person chooses it in Settings, and `os-engine/src/harness/connection.rs` puts it in the place of the old one without a restart.

## Agents of others

`other_agents/` speaks with Codex and Claude Code over the [Agent Client Protocol](https://agentclientprotocol.com) (ACP), which is JSON in lines. The engine starts the
program in its copy, see [the agents](agents.md#agents-of-others).

- **It is a `Brain` like the others.** The program works for minutes by itself, so `reason` waits until it wants something from SalmOS, returns that as a tool call, and gives the
  result back when it is called again (`brain.rs`).
- **One MCP server for both** (`offer.rs`). It has our own tools, without those that the programs have themselves, such as the shell, and one more, `guide`, with our whole instructions. So they
  read them only when they make an app. The server does nothing itself: a call goes to the harness.
- **What it tells about its own steps** becomes `Progress` (`news.rs`). `os_core::Progress::Used` has what each call to its model used, and the prices are those of `gateway/prices.rs`.
- **`known.rs` has all that is different between the two**: package, version, variables, sign-in. The versions are fixed, because each new one can behave differently. A third program that
  speaks ACP is one more entry there.
- Tests play a program over pipes, and a real MCP client reads the server.

To try a new version for real, put it in place of the old one in the folder `programs/` beside the keys.

## The door

`door/` lets [agents outside](agents.md#agents-outside) in. Such a program starts `salmos mcp serve`, and that is only a pipe to the SalmOS that is open (`pipe.rs`).

- **SalmOS is the MCP server** (`desk.rs`), so the pipe needs no rules and no updates of its own. It has a few of our tools, and `guide`, `done` and `wait`.
- **It listens on 127.0.0.1**, on both systems in the same way. The address and two secrets are in `<data>.door.json`, which only the account can read, and they are new each time the door opens. With the first
  secret the pipe shows that it may come in. With the second one SalmOS shows that it is SalmOS, before the pipe passes on anything. Commands that SalmOS confines can't read the file.
- **A call waits 45 seconds at most**, because programs give up on a tool after a minute. Then the answer is that the person has not decided yet, and `wait` gets the result later. An answer that is dropped
  means that it will never happen.
- **The name comes from the program**: in newer versions of MCP with each call, in older ones with the first message.

To try it: `codex mcp add salmos -- target/debug/salmos mcp serve --data <FILE>`, with the `--data` of a SalmOS that runs, also with `--headless`.

## Keys

`secrets.rs` keeps all keys in the keyring of the computer, or in a file for this account alone when there is none. Each adapter gets a function for its own keys, and
nobody can list more than their names.

**A key for a language model belongs to one server.** Its name has the server in it, such as `openai@https://my-resource.openai.azure.com`, unless that is the usual one of the
provider (`Provider::key_name` in `os-core`). So another address never gets it, no matter who changes the setting.

## Browser

- **A real Chromium reads the pages**, without a window of its own (`browser/launch.rs`). All windows share one, and each has cookies of its own. It starts with the first page
  and ends with the last.
- What it would tell a screen reader about a page becomes an `os_core::Page` (`browser/reader`). `os-engine/src/apps/browser` shows it as widgets, or as Markdown to an agent.
- **A picture of a page belongs to the person's hands.** What they click and type on it goes to the page as `os.touch`, past every app and the history. An agent uses the
  widgets.
- An agent can read pages in the background, without the cookies of the person (`os-engine/src/harness/pages.rs`).

## Mail

- **Mail is here first.** `mail/` keeps the letters in `salmos.mail.db`, beside the database of the desktop. A list or a change only touches that file. Threads bring it together
  with the servers, and what the person did goes there before anything new comes from there (`mail/sync/`).
- **Only the person sends mail.** `permissions/mail.rs` refuses it to everybody else, in every mode. An agent has messages of its own (`os-engine/src/apps/mail/agent.rs`) and makes
  drafts, and the window shows every receiver that it wrote.
- **"If nobody answers" is only here.** The day is in the draft (`Draft::remind_ms`), and for a sent letter in the table `reminders` (`mail/store/reminders.rs`). A letter from somebody else in
  the conversation ends the wait when it is stored, unless a machine wrote it (`letters/sender.rs`, `is_automatic`). The outbox brings a letter back only after it has looked for new mail since that day. On the
  server nothing moves: the lists show the conversation in the inbox, and it is marked as unread. The app writes the words of the reminder (`apps/mail/waiting.rs`), and only the click of the person sends them.
- **Mail can be a part of another window, and stays Mail.** An app asks for it with the widget `Part`, and gets nothing back. See [safety](safety.md#a-part-of-an-app-in-another-window).
- What strangers wrote is parsed in `mail/letters/`, drawn without network, and is only ever the text of a widget.

## Chat

- `chat/` keeps one connection for each network, over IRC. What the lines mean is decided in `os-engine/src/apps/chat`.
- **The agent is a guest in a chat.** SalmIRC shows an agent only the conversations that the person switched on, and `permissions/chat.rs` asks before each message, in every mode.
  `os-engine/src/effects/chat.rs` marks the words of an agent as such.

## Services

GitHub, Google Calendar, Gmail and Cloudflare, over the Model Context Protocol. [Added servers](#added-servers) are below.

- **SalmOS decides what a service may do.** Its tools are a fixed list in `os-engine/src/services/catalog/`, which also says which ones only read. Nobody asks the server for that.
- Cloudflare's server usually has one tool that runs code of the caller. We use its other way, `codemode=false`, with one tool for each question, because
  nobody can say of code whether it only reads. The list has no tool that changes something there.
- The rules are in `permissions/services.rs`: what changes something asks each time, in every mode, also after the person's own click.
- **An app asks once for all that it reads at a service**, and the question has the list (`services/reading.rs`). The list comes from our catalog and
  not from the app. A yes for always is in the line `-- reads:` above the app in the drawer, tool by tool, and `Head::above` leaves out such a line that
  the app brought along. It counts only for exactly this code, and not when something from elsewhere is in the window. An update keeps it for the old tools and asks
  about new ones. Changed code, another computer and somebody who gets the app start without it.
- `services/` makes the calls and is the only place with their keys. An answer is never the person's words, so whoever gets one has a [mark](safety.md#foreign-words).

### Added servers

What the person adds in the App drawer or with `salmos mcp`. It is an `os_core::Service` too, with `SignIn::Added`, so everything above is also true for it.

- `servers/` in `os-adapters` reaches them, with the library `rmcp` in one thread of its own. `pasted.rs` understands what a person pastes, `saved.rs` keeps it in `servers.json` beside
  the keys, and every value that could be a secret goes to `secrets` instead. Without a yes nothing is reached and no program starts.
- **A tool only reads when the person says so.** What the server says (`os_core::Said`) is shown and not believed. `Settings.tools_that_read` has the version of each tool that they said
  yes to. `services/added.rs` puts it together, and the gate stays as it is: it sees a tool that reads, or one that asks each time.
- **The version is checked at the call too.** `servers/session.rs` refuses a tool that is not the one that the person was asked about.
- **What a server says is foreign.** Descriptions and errors mark whoever gets them. No text of a server is ever in the system prompt: SERVICES has only names, and `find_tools` in
  `services/finding.rs` gives the rest as an answer. The list of the model's own tools never changes during a task.
- **A program has the rights of the person**, but not the variables of SalmOS, and it can't be a file in the workspace, where an agent could write it (`servers/programs.rs`).
- `services/needed.rs` finds which service a failed step needed, among names that SalmOS knows. The button in the agent box comes from there and never from words of the model.

The screens are in `os-engine/src/apps/drawer/connections/`. Only the person at this computer moves there.

## Photos and PDFs

`picture/` starts a second `salmos` for each file, and gets pixels from it. `apart.rs` does the starting for any kind of file that needs a library to
be read: the program gets the open file as its input and little time, and answers with bytes. Its memory has a limit too, but not on Windows.

## Words and pictures of a PDF

`paper/` does for an agent what `picture/` does for Viewer, and answers with words and small pictures:

- **There is one way to read a PDF.** `cmd.read_file` of an app and `fs_ops read` of an agent both end in `effects/paper.rs` in the engine. So an app
  that reads files can read PDFs without knowing it.
- **The words keep their places.** A PDF has no lines, only letters at places. `paper/words.rs` lets `hayro` draw the page and writes down where each
  letter would be, and `paper/layout.rs` makes lines of them, with spaces between the columns of a table.
- **A page without words is a picture.** That is a scan, or a page whose fonts don't say which letters they show. An agent gets the first eight of
  these with the words of the others, and asks for more with `look`.
- **A picture is small and goes only to the model**: a JPEG of at most 1600 pixels a side, in `ToolResult.pictures`. No history and no journal
  keeps it. A request can have 40, because each goes to the provider again with every round.
- **Each provider has its own JSON for it**, in `gateway/pictures.rs`. In the chat format a result can only be text, so the pictures come in a
  message after it. When a server refuses pictures, its model gets a sentence in their place, and tells the person.

## Excel files

`os-xlsx` saves what a person did in a spreadsheet. [An open document](documents.md#excel-files) uses it for that, for how formulas follow the cells that move, and
to calculate with IronCalc.

- **It changes the original, and never writes a new file from a model.** An Excel file is a zip archive of XML parts, with things in it that no library knows. `save` takes the
  original bytes and the steps of the person. It rewrites the elements that the steps are about, and copies all others as they are written.
- **All or nothing.** A step is done in the whole file, or refused with a reason (`Refused`). A new row also moves formulas on other sheets, names, tables, rules for colors, comments,
  pictures and charts. `moving/rules.rs` is the one list of the places where a file has references. Something in another place that looks like one stops the change.
- **A sheet goes with what is only its own** (`removing.rs`): tables, drawings, comments. Names and formulas about it say `#REF!`. It is refused when something else needs the sheet, such as
  a pivot table or a macro.
- **Reading for a screen** (`open.rs`) gives cells, looks, names, comments and charts, and leaves out the rest. A chart is only the names of its cells, because the numbers in it can be old.
- **No saved result is out of date.** [IronCalc](https://www.ironcalc.com) only calculates, it never writes. Its result goes into the file when it also found the one that Excel had saved
  before the change. Every other formula that the change can reach loses its result, and Excel calculates it when it opens the file.
- **What it refuses:** a change through a pivot table, a formula that fills several cells or, in some cases, a table; formulas about several sheets at once; new formulas that fill several
  cells, such as `FILTER`, and those with `LET` or `LAMBDA`; files with a password or a signature.
- **It must run in a process of its own**, with a limit for time and memory. IronCalc needs minutes for some files, and formulas with thousands of brackets crash it. After that, the
  same call with `Calculator::Excel` saves without it. IronCalc also prints to the standard output, so nothing else may count on that.
- **Nobody uses IronCalc's own way** to insert or delete rows and columns. It loses names and turns some texts into numbers.
- IronCalc doesn't know parts of tables, such as `Prices[Amount]`. `parts.rs` gives it the cells instead, and only for calculating. The formula in the file stays as it is.

## Word files

`os-docx` makes lines of a Word file, and changes the file so that it has other lines. [An open document](documents.md#word-files) uses it for both.

- **A paragraph that nobody changed is copied byte by byte.** In one that somebody did change, the letters that stay keep their properties, and new ones get those of the
  letters beside them. `layout.rs` puts the paragraphs in their new order, `changing.rs` changes one, `rows.rs` the cells of a row, and
  `columns.rs` the columns of a table.
- **What doesn't show belongs to something.** A bookmark, half of a field, a comment or the end of a section lies between letters. When these go away, it
  goes with them only if it was about them. Otherwise it moves to the neighbor (`tidying.rs`, `layout/keeping.rs`).
- **It reads the new file again** and compares it with the lines that it should have (`comparing.rs`). When one is different, nobody gets the file.
- **A new paragraph looks like one of its kind nearby.** Only when the file has none, it gets one of the styles that every Word knows, and a new list gets its numbering.
- **What it refuses:** files with a password, a signature or protection, and those that it can't read whole. The reader gets a reason: a password, an older format, damage, or no Word file at all. Tracked changes are kept, and new ones are not tracked.
- **A comment is in up to five parts** (`comments.rs`): what was written, which one answers which and is done, two more names for each, and its places in the text (`anchors.rs`). A change goes
  through all that the file has, and adds only those that it needs. A comment in a header, or in what somebody has deleted, is in no line and stays as it is.
- **It only says which part each picture is** (`pictures.rs`), how large it is on the page and what is cut off. `os-adapters/src/picture/in_text.rs` makes pixels of it, without what
  the author has cut off, also in the same second program.
- **A new picture** (`adding.rs`) stays as its file is, when Word knows such files. Others, such as WebP, become PNG, and a photo that only says that it lies on its side is really turned.
- `os-office` has what Excel files need too: the archive (`package.rs`), the way through XML that remembers where each element was (`xml.rs`), and which part belongs to which
  (`relations.rs`).

## Dictionaries

`spelling.rs` knows how words are spelled in the seven languages of SalmOS. The crate `spellbook` reads the dictionaries, which have the format of Hunspell. That takes 13 to 42 ms, and a word takes
some millionths of a second.

- **Five are in the program**, as the registry of npm has them, unchanged and with their licences: two for English, and one each for Spanish, French and Portuguese. Together they have 1.2 MB. The texts of the licences and
  where everything comes from are in `dictionaries/licenses/`, and go with each download of SalmOS.
- **Three are GPL** and SalmOS is MIT, so SalmOS doesn't give them out: German, Italian and Galician. `Command::Dictionary` gets one from the registry of npm when the person clicks, into the folder `dictionaries` beside the database.
  The gate asks when anybody else wants it.
- **Each has a fixed version and a checksum** in `PACKAGES`. Anything else isn't kept, and a file that changed later is deleted and offered again. For a new version, change the version, the size and the checksum, and for one of the
  five the file.
- **English is American and British at once.** A word that one of its two dictionaries has is right, and the suggestions come from both in turns.
- The Galician one has a mistake in one of its 230,125 words, and `spellbook` would read nothing of it. So this word is corrected each time that it is read.

## Packages and data from websites

- `package/` gets an app from a repository on GitHub or from a link. It is only data there: nothing in it runs, and the person sees it before they keep it.
- `package/github.rs` finds the commit of a branch or a tag as `git` does. For any other commit it asks GitHub whether the main branch has it,
  because GitHub also gives out the commits of copies.
- `package/fetch.rs` gets the data for `cmd.fetch`: only https, only the websites of the app, no keys, and it checks every redirect again. When one leads elsewhere, it
  doesn't go there and only says where that is.

## The computer around

- `watch.rs` notices when another program changes a file of the workspace.
- `gauge.rs` measures how busy the computer is, for the app Activity.
- `window/clipboard.rs` copies and pastes. SalmOS looks at what other programs copy only when the person has switched that on.
