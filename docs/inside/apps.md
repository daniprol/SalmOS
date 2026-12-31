# Inside: apps and the loop

*For people who read or change the code. [The loop](../how-it-works/loop.md) explains the idea, and
[Write an app](../apps/tutorial.md) how to use it.*

## Where it is

| File | What it does |
| :-- | :-- |
| `os-core/src/app.rs` | The trait `App`, which every app implements, and `Capability` |
| `os-core/src/system.rs` | `SystemInfo`: what system apps such as the taskbar see of the OS |
| `os-core/src/ui.rs` | `UiNode`, the widgets |
| `os-core/src/event.rs` | `Message`, `Actor`, `Command` |
| `os-engine/src/runtime.rs` | The loop. `Runtime::dispatch` is the way in, `Runtime::tick` brings timers and results, and `Runtime::time_to_tick` says when to call it |
| `os-engine/src/runtime/handle.rs` | One message, from the event bus to the commands that it makes |
| `os-engine/src/desktop/mod.rs` | The windows, and a table of all `os.` messages |
| `os-engine/src/effects/mod.rs` | The gate for commands: `submit` |
| `os-engine/src/effects/execute.rs` | Carries out commands, now or in the background |
| `os-engine/src/wall.rs` | Keeps a crash inside of the app that made it |
| `os-engine/src/kept_view.rs` | The last view of an app in Lua or WebAssembly |
| `os-engine/src/apps/` | The apps written in Rust, such as Files and Settings |
| `os-engine/src/lua/` | Lua apps and patches. `dsl.lua` defines the widgets and commands |
| `os-engine/src/wasm/` | Apps that are WebAssembly programs |
| `os-engine/src/drawer/`, `builds/` | Apps that somebody kept, and apps that an agent is making |
| `os-engine/src/reviews/` | What the person's agent finds in the code of an app |

## One round of the loop

Every message comes in through `Runtime::dispatch` in `runtime.rs`. `Runtime::handle` in `runtime/handle.rs` then does this for each
message, in this order:

1. It writes the message on the event bus (`put_on_bus`, and `log` in `runtime/bus.rs`). What an app gets has been stored before.
2. An `os.` message goes to `handle_os_message` and `carry_out` in `desktop/mod.rs`. All others go to the `update` of the app.
3. It compares the app before and after. A difference becomes a change in the [history](state.md) (`record_if_undoable`).
4. It hands each returned command to `submit` in `effects/mod.rs` (`submit_all`), together with the actor of the message. There
   the [gate](safety.md), `check` in `permissions.rs`, decides. `execute` in `effects/execute.rs` carries it out: quick work at once in
   `carry_out_now`, slow work in `start_in_background`, which hands it to `run_in_background` and a thread of `jobs.rs`.
5. Results are new messages, from the actor `system`: `finish` and `reply` in `effects/results.rs`. The result of slow work comes back
   at the next `Runtime::tick`, which gives it to `finish_job` and then to `finish`. The messages wait in a queue (`enqueue` and
   `empty_queue` in `runtime/queue.rs`), so that an app is never called while it is still working.
6. When the queue is empty, the session is saved (`settle` in `runtime/queue.rs`).

There are limits against going in circles: 100 messages that cause each other, 2,000 in one go, and 100 timers for each window
(`runtime/queue.rs`). Whoever breaks one is stopped, and its window shows an error. The others go on.

## Rules

- **`update` and `view` are fast and touch nothing.** Whatever is slow or dangerous is a `Command`.
- **The model is plain data.** It has to survive JSON, because undo, saving, second views and agents need it.
- **A view is only made again when the app changed.** After each message the OS asks all windows on the screen for their view. An app in Lua or
  WebAssembly answers with the last one (`kept_view.rs`) until it gets a message, a patch or another state, or the person another language. A view in Lua that asks
  for the time is made each time. So a view may depend on nothing else than these: a new thing that it can see has to call `forget`.
- **A widget's id is the name of its message.** `remove:3` sends `remove` with `arg` `"3"`.
- **Only an app with the capability `desktop` can have a widget with an `os.` id**, and never one that answers a question.
- **A selection belongs to the app, an open menu to the renderer.** `List` and `Table` have `selected` and `drops`, and
  `Window.menus` has what a right click offers (`os-core/src/ui/menu.rs`). An item sends its id like a button.
- **A crash ends one step, not the desktop.** Every app has a wall around it (`wall.rs`). When its `update` panics, the message never happened: a
  new copy of the app gets the state from before. When it can't show itself, its window says so, and undo helps. No wall stops a program without memory or with an
  endless recursion, so files of strangers are read by a program of its own.
- **Nothing keeps the person out.** An app that can't start gets a stand-in that keeps its data (`desktop/stand_in.rs`), and an
  app that goes in circles is stopped on its own.

## What goes past the loop

Few things do, and each has a reason:

| What | Way | Why |
| :-- | :-- | :-- |
| Keys for a running program (`os.type`) | From the keyboard to the program (`effects/shell`), only for the person | They can be a password. The live output is not stored either, only what `shell_done` has |
| Clicks and keys on the picture of a web page (`os.touch`) | To the page (`effects/touch.rs`) | The same |
| A key for a model or a service (`os.secret`) | To the function in `Secrets` (`runtime/settings.rs`) | It is in no window, no event and no recording. Only the names of keys can be read. A private app that has `secret_kept` among its messages hears the name of one that was kept, so that Mail can go on and connect |
| Words to a private app, such as Mail | Through the loop, but the bus stores the message without them (`runtime/private.rs`) | See [private apps](safety.md#what-is-never-written-down) |
| Hover, focus, scroll, caret, open menus | They stay in the renderer | Every person has their own |
| Words in the agent box and what they find | `Runtime::search` is called directly | They are the person's own until ++enter++ |

If you want to add a line to this table, the change is probably wrong.

## Lua apps

`lua/app.rs` runs an app that is one Lua file. `lua/hooks.rs` puts Lua patches on top of the apps in Rust.

- The sandbox (`lua/sandbox.rs`) has the usual functions for texts, tables and numbers, and a clock. There are no files, no network and no other
  modules. One call has 64 MB of memory, ten million steps and one second.
- `dsl.lua` is the language, and the [text for the model](agents.md#what-the-model-learns) is made from it. `check.lua` explains
  mistakes, because a model repairs only what it understands.
- `parts.lua` has the ready-made parts, such as `StatCard` and `FindBar`. They become ordinary widgets before anything else sees them, so agents,
  guests and themes need to know nothing about them. The top of the file is a part of the text for the model.
- A patch starts in a new sandbox with the model of now, and has to show a `view` there. Only then it takes the place of the running code. When
  that fails, the app stays as it was.
- A patch can't add to `capabilities`, `services`, `folders` or `sites`.
- **Patches on an installed app end with its window, unless the person keeps them.** `desktop/changed.rs` has the kept ones, by the id of the app, and
  starts each new window with them (`open_installed`). They are the same patches, so the window asks as much as one that an agent changed just now. Only the person can
  send `os.keep_changes`. A kept patch that fails never keeps an app from opening: the original opens instead.
- **`| ?` in the terminal gives output as data.** The agent gets it in `AgentRequest.input`, apart from the request.

## WebAssembly apps

**A compiled app is a program without a world.** It has the target WASI, but SalmOS gives it only an input, an output and a clock
(`wasm/wasi.rs`), and counts its steps (a billion for each message) and memory (64 MB). Each call starts it again with one JSON object
(`os-core/src/program.rs`), so all that it knows is in its model, where undo and agents find it. Its commands pass the same gate.

**Large files come to the program, not to the model.** `Command::Compute` runs the program once more on a background thread
(`effects/computing.rs`), and only this one run has files: those that the command names. The gate decides about each of them as for
reading it, and SalmOS opens them before the program starts. In `wasm/files.rs` a name is only compared with the names of these files, so no
name and no link leads anywhere else. That is why there is no command for a part of a file: every library that reads files works, and no
bytes go through messages. The answer is a message like every other result, and it isn't logged. SalmOS looks at a program after each billion steps,
and ends one that nobody waits for, or after two minutes. Time is the limit there because a step says little about work: SQLite uses up
twenty times more of them in a second than a simple loop.

In the drawer and the history one line of code stands for it, with its SHA-256 (`wasm/programs.rs`). `os-sdk` is the kit for Rust,
and `examples/earth` an example. Nobody can patch such an app.

## Apps that somebody kept

- **A saved app stays an agent's code.** What the person keeps in the app drawer, or imports from somebody else, opens with the same
  sandbox and the same questions (`drawer/mod.rs`). Only the person can change what is in the drawer, and its files are outside
  of the workspace.
- **A shared app never gets more than the person saw.** The line `-- may:` at the top of its file is a limit, which `lua/pin.rs`
  keeps on every start. The drawer writes it before the person sees the app. The app has the mark of where it is from for ever.
- **An app stays in the folders and websites that it names.** `effects/limits.rs` compares each command with them, after following
  links, and `permissions.rs` refuses the rest. `cmd.fetch` is the only network of an app without `shell`. It only reads, over
  https, and `os-adapters/src/package/fetch.rs` checks every redirect again.
- **Only an answer to a question adds a website.** `site:*` allows nothing. It only turns the no for an unknown website into a question,
  and a yes writes this one name into the line `-- may:` (`Runtime::add_site`), where every other rule already looks. So there is no second
  list. `os.limit_app` can take a website away but never add one, and a package for others leaves them out.
- **Nothing updates itself.** `drawer/updates.rs` looks for versions once a day, and only the person takes one: the version that they saw,
  from the place that the app came from. What they took away from the app stays away.
- **A mark is for files, not for an app.** `os-core/src/checks.rs` makes a fingerprint of the manifest and the entry file, and of all files of a skill. The adapter that reads the repository
  (`os-adapters/src/package/github.rs`) works it out from the bytes that it got, never from what a server or the author says. `drawer/checks.rs` keeps
  the list of marks. No rule in `permissions.rs` knows about them.
- **An app travels as one package.** `os-core/src/package.rs` is the only format, for files, repositories, Agora, workspaces
  and settings. What an app may do is one list of words, `May`, on every screen, in every manifest and in `lua/pin.rs`.
- **A skill is a package too**, with the kind `skill` and all files of its folder. The drawer shows it (`apps/drawer/skills.rs`), and [another folder](agents.md#skills) keeps it.
- **Only one place reads addresses.** `os-core/src/package/address.rs` knows folders, branches, tags and commits, for the drawer, the
  command line and the server. It takes only letters that mean nothing in a web address. `Address::id` is the name of the
  app: the place without the version.

## Builds and trials

- **A build never installs itself.** The agent of a build works on files in a folder of its own, and has no tool that reaches the desktop
  (`builds/agent.rs`). Only the person can install, and only the version that they saw.
- **The checks use the app.** `builds/checks/` starts it without a desktop, uses every widget once, and runs its `tests.lua`.
  `imitations.rs` finds what works and is still not right: buttons that stand for tabs, dates typed by hand, numbers with a long tail.
- **An app in a trial stays in its room.** The person can try a build before they install it. All commands of that window go to
  `builds/room.rs`, at the top of `Runtime::submit`, and find practice files there instead of the person's. A widget with an `os.`
  id is not shown in it. Nothing of a trial is in the history or the session.

## Second views and cards

- A window can show the same app once more in another way (`desktop/views.rs`). There is still one model, in the main window.
- **A part is another app in the place of a widget.** `desktop/parts.rs` opens it when the queue is empty and a view has a `Part`. It is in a list of its own in `Windows`, so
  that nothing that goes through all windows finds it. It closes with its window, and is not saved.
  An app says in `App::parts` what it offers, `view_as` chooses it, and the message `part` says what to show. Offer a part when an app has something that no other window can make from files, such as
  the pages of a PDF or the answers of a service.
- **A card is a view of an ordinary window.** `desktop/cards.rs` draws the view `Card` of an app, and `apps/talk.rs` sends what people do in it to
  the window. So undo, permissions and the agent know nothing about cards.

## When you add something

- **First ask if it is needed.** A new part needs at least two apps that want it. Give it the names that others have: `id`, `label`, `value`, `note`,
  `problem`, `tone`, `selected_index`. It takes its colors from the theme and offers no others.
- **A part made of widgets that exist** goes into `lua/parts.lua`. Only one that needs its own drawing, dragging or a fast answer becomes a widget in
  Rust. Apps can't tell the difference, so a part can move from Lua to Rust later.
- **A widget:** `os-core/src/ui.rs`, `lua/dsl.lua`, the layout and drawing in `os-adapters/src/ui/`, the painter in `os-look/src/widgets/`,
  the outline for agents, the app Showcase, and [the page about widgets](../apps/widgets.md).
- **A command:** `os-core/src/event.rs`, `lua/dsl.lua`, its rule in `permissions.rs`, its effect in `effects/`, and
  [the page about commands](../apps/commands.md). Think about the rule first. If nobody can say what undo does with it, it has to ask.
- **An `os.` message:** `desktop/mod.rs` with its table, `may_send` in `permissions/messages.rs`, and
  [the list](../reference/os-messages.md).
