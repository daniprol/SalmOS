# SalmOS architecture

SalmOS is a desktop where every window is live data. An app is a model, an `update` and a `view`
that returns a tree of widgets. People see the tree drawn in a theme. AI agents read the same tree
and send the same messages.

## Seven crates, one direction

```text
os-bin ──► os-engine ──► os-core
   └─────► os-adapters ──► os-core
                  └──────► os-look
```

`os-web` has the same arrows as `os-bin`. `os-sdk` only depends on `os-core`, and nothing here depends on it.

| Crate | Job | May depend on |
| :-- | :-- | :-- |
| `os-core` | The contracts: widgets, messages, commands, five traits | serde only |
| `os-engine` | The brain: Elm loop, Lua, permissions, undo, agent harness, built-in apps | `os-core`, mlua, `wasmi`, a PTY, `vt100`, and `ignore` and `nucleo-matcher` for the search |
| `os-adapters` | The plumbing: layout and drawing, SQLite, sharing over WebSocket or QUIC, LLM clients, mail, Chromium, pictures | `os-core`, `os-look` |
| `os-look` | The looks: themes, letters, icons, wallpapers, and a painter for each widget | `vello_cpu` and fonts, nothing of SalmOS |
| `os-bin` | The wiring: the `salmos` program and its flags | everything |
| `os-sdk` | The kit for apps in Rust that become a WebAssembly program, such as `examples/earth` | `os-core` |
| `os-server` | The small server between people: the marketplace, handles and sealed letters. A program of its own | `os-core`, axum, and SQLite outside of Cloudflare |
| `os-web` | The same wiring for a web page: the demo with recorded answers | `os-core`, `os-engine`, and `ui` of `os-adapters` |

`os-engine` and `os-adapters` never depend on each other. The five traits are `App`, `Renderer`,
`EventStore`, `Transport` and `Brain`. Everything else is plain structs and functions.

## One loop

```text
person, agent, remote viewer, timer
        │ Message { actor, window_id, msg_type, payload }
        ▼
    event bus ──► app.update(msg) ──► Vec<Command> ──► permission gate ──► effect
        ▲                │                                                   │
        │                ▼                                                   │
        │         undo history                                               │
        └──────────────────── result, as another Message ◄───────────────────┘

    app.view() ──► OS adds suggestions and errors ──► Desktop ──► screen, text, network
```

1. Everything that happens is a `Message` on the event bus, including moving a window (`os.move`).
2. `update` is fast and never does slow work. It returns `Command`s.
3. Commands pass the permission gate, then run. Slow ones run on a background thread.
4. Results come back as messages, so there is only one way in.

## Rules

- **Permissions follow the cause.** A command has the actor of the message that caused it. An app
  can do only what its capabilities list, and a Lua patch can't add to that list.
- **Code of an agent acts as an agent.** Whatever makes patched or agent-written code run, a click,
  a timer or a result, its commands come from `agent:<window>`.
- **A build never installs itself.** The agent of a build works on files in a folder of its own, and has no tool
  that reaches the desktop (`builds/agent.rs`). A trial runs in a room without the person's files
  (`builds/room.rs`). Only the person can install, and only the version that they saw.
- **A saved app stays an agent's code.** What the person keeps in the app drawer, or imports from
  somebody else, opens with the same sandbox and the same questions (`drawer/mod.rs`). Only
  the person can change what is in the drawer, and its files are outside of the workspace.
- **A shared app never gets more than the person saw.** The line `-- may:` at the top of its file is a limit, which
  `lua/pin.rs` keeps on every start. The drawer writes it before the person sees the app. It comes from
  a repository or the address of a file (`os-adapters/src/package/`), and has the mark of where it is from for ever.
- **An app stays in the folders and websites that it names.** `effects/limits.rs` compares each command with them, after
  following links, and `permissions.rs` refuses the rest. `cmd.fetch` is the only network of an app without `shell`. It only
  reads, over https, and `os-adapters/src/package/fetch.rs` checks every redirect again.
- **Nothing updates itself.** `drawer/updates.rs` looks for versions once a day, and only the person takes one: the
  version that they saw, from the place that the app came from. What they took away from the app stays away.
- **A shared theme can't hide a question.** `ui/shared_themes.rs` refuses one whose texts or buttons could disappear.
- **A compiled app is a program without a world.** It has the target WASI, but SalmOS gives it only an input, an output
  and a clock (`wasm/wasi.rs`), and counts its steps and memory. Each call starts it again with one JSON object
  (`os-core/src/program.rs`), so all that it knows is in its model, where Undo and agents find it. Its commands pass the same
  gate. In the drawer and the history one line of code stands for it, with its SHA-256 (`wasm/programs.rs`).
- **An app in a trial stays in its room.** The person can try a build before they install it. All commands
  of that window go to `builds/room.rs`, at the top of `Runtime::submit`, and find practice files there
  instead of the person's. A widget with an `os.` id is not shown in it. Nothing of a trial is in the
  history or the session.
- **Agents ask first.** Deleting files and shell commands ask, unless a person did it in an app whose
  code was not patched. What a person deletes goes to the bin, and only emptying that asks them too.
  All that sends something to a website asks in the same way: an address, a form, a function of the site.
  Only the person can answer. After a no, the window can't ask again until the person uses it.
  Guests see the question without its id and buttons.
- **Only the person's own commands are free.** Every other shell command, also after a yes, runs in
  `effects/confine`: Linux keeps it in the workspace, and without the network unless the command asked for it. What
  a computer can do is measured at the start (`Runtime.confines`), and the question says it. A command that can't be
  confined there doesn't run.
- **A scheduled task gets no rights from the clock.** `runtime/schedule.rs` gives it to the agent like
  a typed request, and what needs a yes waits for the person. Only the person makes tasks; for everybody
  else `os.schedule` is a question.
- **Every request is a run.** It belongs to a conversation: a window, the desktop, or a scheduled task.
  Runs of one conversation wait for each other, all others go on at the same time (`harness/queue.rs`).
  Everything that follows from a run carries its id, in `Step.run`, and nobody guesses which run is meant.
- **Helpers are runs too.** An agent starts them with a tool (`harness/helpers.rs`) and waits for their
  replies. They have no helpers, their number is limited, and all that counts for a run, such as Stop, Undo
  and the token limit, counts for its helpers.
- **No agent overwrites what it didn't see.** Nothing is locked. A run remembers the files and the code of
  windows as it saw them last. If somebody else changed one since, its write, delete or patch fails, and it
  looks again (`harness/seen.rs`). The data in a window doesn't count.
- **Work on a copy never touches the real files.** An agent on a copy (`branches/`) reads and changes only the folder
  of that copy, next to the workspace, so there it asks nothing. `Runtime::workspace_of` decides which files a request
  means, and without the copy it is an error. Only the person can keep the changes, as one step in the history.
  Windows and services have no copy, so the agent can't change them meanwhile.
- **A paused agent starts nothing.** The check is at one place, in `harness/task.rs`, before the next
  model call or tool.
- **A web page is data.** Chromium reads it on a background thread, and the Browser app gets it as an
  `os_core::Page`. Its words are only ever the text of a widget, never an id, a message or an error.
- **A picture of a page belongs to the person's hands.** What they click and type on it goes to the page as
  `os.touch`, past every app and the history, because it can be a password (`effects/touch.rs`).
- **A photo or PDF is never trusted.** `salmos read-picture` reads it in a process of its own with limits
  (`os-adapters/src/picture`), so that a bad file ends that process and not the desktop.
- **Every connection has the same rules.** WebSocket and QUIC only carry packets, in `net/wire.rs`.
  Roles, names and limits are above that, and the tests run with both.
- **Two people who type at once both keep their words.** An input sends the text that it had before (`was`) with each
  change, and `runtime/typing.rs` puts the change into the text of now. Apps and Lua never see it.
- **Whoever is invited sees only their part.** An `Invite` is for the desktop, a workspace or a window. `Scope::part_of`
  (`os-core/src/share.rs`) cuts a `Desktop` down to it, and names every field, so a new one needs a decision there. The
  engine keeps the invitations (`runtime/sharing.rs`), `os-bin/src/sharing.rs` gives them secrets and links, and
  `net/server.rs` checks each message against them. An invitation ends with its window. With `Use it with me` the person
  also agrees that the app saves what guests change (`question/grants.rs`). All else of a guest asks as before.
- **A window from another computer runs over there.** `visits/` shows the tree that arrives and sends back what the
  person does. The host's rules decide. No widget of it can send an `os.` message here, and it is neither in the session
  nor in the history.
- **A workspace is a list of windows and a folder.** `desktop/spaces.rs` says which windows are on the screen, and
  `Space::windows` is the only place that says where one belongs. The commands of its apps get the path of its folder
  before anybody checks them (`effects/space_files.rs`), so guests can't reach other files. A joined workspace is one
  too, with a `host` and without a folder (`visits/space.rs`).
- **A workspace in one file is a package.** `desktop/space_package.rs` writes the windows as the session does, and gives
  them new ids when somebody opens them. Windows about the whole computer are left out on both sides.
- **A card is a view of an ordinary window.** `desktop/cards.rs` draws the view `Card` of an app, and `apps/talk.rs` sends
  what people do in it to the window. So undo, permissions and the agent know nothing about cards.
- **Another computer of the person is not this one.** `Actor::Device` answers questions and uses the history, but only
  `Actor::Human`, who sits here, changes settings, modes and keys, and shares. `Actor::is_owner` is both, and "the person" in these rules.
- **The engine doesn't know the network of the devices.** It keeps their names and says what the person wants
  (`DeviceWish` in `runtime/devices.rs`). `os-bin/src/devices` does it with `net/pairing.rs` and `net/stay.rs`, and is the
  only one that sees the desktop of another computer: it shows it in place of the own one, or adds its questions to it. A
  second screen is a list of windows with `Window.screen` (`runtime/screens.rs`), so each window is on one screen.
- **An app travels as one package.** `os-core/src/package.rs` is the only format, for files, repositories and the
  marketplace. What an app may do is one list of words, `May`, on every screen, in every manifest and in `lua/pin.rs`.
- **The online server only makes things findable.** It keeps apps, cards of people and sealed letters
  (`os-core/src/online.rs`). It never runs an app, never sees a desktop and never calls a model. SalmOS works without it.
- **The server has one program and two homes.** All of it is in `crates/os-server`, which gets SQL, web pages and the
  time from outside. `os-server/src/local.rs` gives it those of a computer, and `server/cloudflare`, a small workspace of
  its own, those of Cloudflare.
- **A signature is the only proof.** There are no passwords. The keys of the person are in `os-adapters/src/online/identity.rs`
  and nowhere else. What the server gives back counts only with the right signature.
- **An account on GitHub is what the server says, and nobody else.** `os-server/src/github.rs` asks GitHub, without a secret
  and without rights. It is never in a card or a letter, where people write what they want: `Circle.accounts` has it by
  the key of the person. Publishing needs one, and talking to others doesn't.
- **Agents of two people exchange letters and nothing else.** A `PeerMessage` is all that one SalmOS says to another, and
  `os-engine/src/people` reads and writes them. What arrives is foreign content. The run that answers has only `list`
  and `read`, in the folders of that contact (`people/answering.rs`), so it can't tell what it never saw.
- **Work can be undone.** Each change to an app's model or code, each file write, each delete and
  each closed window is one entry in the history. So is what an agent arranges: new windows, their
  places and the theme (`desktop/arranging.rs`). A person's own arranging is not. A timer right after a change of its window
  belongs to that change, so an app that saves by itself adds no steps. System apps such as Files and Settings record only
  changes to their code, so that looking around is never a step to undo. The next start still brings
  back the open folder and the lines of the terminal. A shell
  command that the person did not write gets copies of the workspace's files first (`effects/copies.rs`),
  so the files that it changed are one step too. What the person's own commands did is not in the history.
- **Undo never destroys later work of somebody else.** To take back one run while others went on,
  the history gets new changes of the kind `Reverted`, which the person can undo like any other.
  `history/revert.rs` decides what is in the way, and `harness/undo.rs` names it for the person.
- **A program gets the keys and nobody else.** Each command in the terminal has a PTY of its own
  (`effects/shell`). `os.type` goes from the keyboard to the program, only for the person, and
  never on the event bus. The live output is not stored either, only what `shell_done` has.
- **Piped output is data.** `| ?` gives it to the agent in `AgentRequest.input`, apart from the request.
- **A key is never written down.** It goes from an input with stars to the function in `Secrets`
  (`os.secret`, in `runtime/settings.rs`). It is in no window, no event and no recording, and only
  the names of the keys can be read.
- **A private app keeps its words to itself.** Messages to an app with `App::is_private` are on the event
  bus without what they said, no model suggests anything about them, and the next start gets only what
  `App::keeps` has. News from outside, such as a new mail, comes as `news` (`JobResult::News`) and is not stored.
  `runtime/private.rs` leaves out the words of an agent on every way to such an app, and its timers forget them with
  a restart. A window with `App::is_saving` closes when its last words are on the disk, or with a second click.
- **The agent is a guest in a chat.** SalmIRC (`apps/chat`) shows an agent only the conversations that the person
  switched on, and `permissions/chat.rs` asks before each message, in every mode. `effects/chat.rs` marks the words of
  an agent as such. What strangers write is only ever the text of a widget.
- **Only the person ends the undone future.** After an undo, timers, agents and guests change nothing that
  would be in the history, until the person goes forward again or does something new. A guest may end it when
  all the undone steps are their own.
- **Nothing keeps the person out.** An app that can't start gets a stand-in that keeps its data, and
  an app that goes in circles is stopped on its own.
- **A selection belongs to the app, an open menu to the renderer.** `List` and `Table` have `selected` and `drops`, and
  `Window.menus` has what a right click offers (`os-core/src/ui/menu.rs`). An item sends its id like a button.
- **The bin is what Undo keeps.** A deleted file moves to the trash next to the workspace, and the app Bin shows
  that folder (`effects/workspace/bin.rs`). What undo keeps there for itself is not shown. Only the person can empty it.
- **Files that belong together are one command each and one step in the history.** Their deletions are one question
  (`question.rs`). What a person copied is in `Runtime.copied_files`, only in memory.
- **Icons are settings.** `desktop/icons.rs` keeps their order in `Settings.icons`, by the id of the message that a click
  sends. They are not in the history.
- **Layout is in logical pixels, drawing in real ones.** `os_core::Display` says how many pixels the screen has, and the
  scale in percent. Only `os_look::Canvas` multiplies by it, and it rounds edges to real pixels, so any scale is sharp.
  Whoever draws makes the `Display` and tells the OS with `Runtime::set_display`; the wish is in `Settings.scale`.
- **Sizes are a theme.** `Theme::sized` (`os-look/src/theme/sized.rs`) makes a theme with larger letters, icons or
  buttons from `Settings.sizes`. Layout and painters ask it, such as `theme.tall(32.)`, and have no lengths of their own.
- **What the person must know about a window is a sign.** `Desktop.signs` has a strip for it below the title, such as who
  else uses the window. The OS draws it and not the app, so that no app can leave it out or fake it.
- **View state stays local.** Hover, focus, scroll, caret and open menus belong to the renderer.
  They are not in the tree and never go over the network. The same goes for what a person types in the
  agent box and what it finds: `Runtime::search` is called directly, and no event says so.
- **No LLM call in the loop.** The brain runs on a background thread. Only the gateway
  (`os-adapters/src/gateway.rs`) speaks to providers and reads keys. The person chooses it in Settings,
  and `harness/connection.rs` puts it in the place of the old brain without a restart.
- **SalmOS decides what a service may do.** The tools of GitHub and Google are a fixed list in
  `os-engine/src/services/catalog/`, which also says which ones only read. Nobody asks the server for that.
  Their rules are in `permissions/services.rs`. `os-adapters/src/services/` makes the calls and is the only
  place with their keys. An answer is never the person's words, so whoever gets one has a mark (`origin.rs`).
- **A missing letter comes from a font of the computer.** `os-look/src/text/installed.rs` looks for one when no
  built-in font has it, and never before. The script of the letter decides which files are read, not the text.
- **Mail is here first.** `os-adapters/src/mail/` keeps the letters in `salmos.mail.db`, beside the database of the
  desktop. A list or a change only touches that file. Threads bring it together with the servers, and what
  the person did goes there before anything new comes from there (`mail/sync/`).
- **Only the person sends mail.** `permissions/mail.rs` refuses it to everybody else, in every mode. An agent has messages
  of its own (`apps/mail/agent.rs`) and makes drafts, and the window shows every receiver that it wrote. What strangers
  wrote is parsed in `os-adapters/src/mail/letters/`, drawn without network, and is only ever the text of a widget.
- **Files stay short**, about 150 to 300 lines, with one subject each.

## Where to start reading

1. `crates/os-core/src/lib.rs` lists the contracts in reading order. They take about ten minutes.
2. `crates/os-engine/src/runtime.rs` is the loop, and `desktop/mod.rs` next to it has all `os.`
   messages.
3. `crates/os-engine/src/permissions.rs` decides who may do what, in one function.
4. `apps/todo.lua` is a complete app, and `crates/os-engine/src/lua/dsl.lua` the language it uses.
5. `crates/os-engine/src/harness/task.rs` is how an agent works on a request.
6. `crates/os-adapters/src/ui/mod.rs` is the way from the widget tree to pixels.
7. `crates/os-web/src/lib.rs` is the demo in a web page. It has no threads, so the jobs of `jobs.rs` run
   between two frames there, and its files are only in memory. Of `os-adapters` it has nothing but `ui`.
8. `crates/os-core/src/language.rs` translates the texts for people. The code has them in English.
9. `crates/os-core/src/page.rs` is a web page as data. `crates/os-adapters/src/browser` reads it, and
   `crates/os-engine/src/apps/browser` shows it.

## Checks

```bash
prek run --all-files                               # format and lint
cargo test --workspace --no-default-features       # everything, no display needed
cargo run                                          # the desktop
```
