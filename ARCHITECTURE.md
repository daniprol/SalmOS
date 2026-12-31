# SalmOS architecture

SalmOS is a desktop where every window is live data. An app is a model, an `update` and a `view`
that returns a tree of widgets. People see the tree drawn in a theme. AI agents read the same tree
and send the same messages.

This page is the map of the code. It has the parts, the loop, and the rules that hold everywhere. The rules of each
part are on [a page of its own](#the-pages-about-the-parts): read the one about the part that you change.

## The crates, one direction

```text
os-bin ──► os-engine ──► os-core
   └─────► os-adapters ──► os-core
                  └──────► os-look
```

`os-web` has the same arrows as `os-bin`. `os-sdk` and `os-server` only depend on `os-core`, and nothing here depends on them. `os-xlsx` and `os-docx`
change office files, and `os-office` is what both need for that. `os-engine` uses only `os-xlsx`, for the formulas of tables and without IronCalc.

| Crate | Job | May depend on |
| :-- | :-- | :-- |
| `os-core` | The contracts: widgets, messages, commands, five traits | `serde`, `serde_json` and `thiserror` only |
| `os-engine` | The brain: Elm loop, Lua, permissions, undo, agent harness, built-in apps | `os-core`, `os-xlsx` without IronCalc, mlua, `wasmi`, a PTY, `vt100`, and `ignore` and `nucleo-matcher` for the search |
| `os-adapters` | The plumbing: layout and drawing, SQLite, sharing over WebSocket or QUIC, LLM clients, agents of others over ACP, mail, Chromium, pictures | `os-core`, `os-look`, `os-xlsx`, `os-docx` |
| `os-look` | The looks: themes, letters, icons, wallpapers, and a painter for each widget | `vello_cpu` and fonts, nothing of SalmOS |
| `os-xlsx` | Changes Excel files in place, so that they lose nothing, and knows how formulas follow and what they come to | `os-office`, `ironcalc` |
| `os-docx` | Opens Word files as lines, and changes them in place, so that they lose nothing | `os-core`, `os-office`, `similar` |
| `os-office` | The archive and the XML of an office file, where everything that nobody changed stays byte by byte | `quick-xml` and `zip`, nothing of SalmOS |
| `os-bin` | The wiring: the `salmos` program and its flags | everything |
| `os-web` | The same wiring for a web page: the demo with recorded answers | `os-core`, `os-engine`, and `ui` of `os-adapters` |
| `os-sdk` | The kit for apps in Rust that become a WebAssembly program, such as `examples/earth` | `os-core` |
| `os-server` | The small server between people: Agora, the marketplace, with its website, handles and sealed letters. A program of its own | `os-core`, axum, Askama, and SQLite outside of Cloudflare |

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

    app.view() ──► OS adds signs and errors       ──► Desktop ──► screen, text, network
```

1. Everything that happens is a `Message` on the event bus, including moving a window (`os.move`).
2. `update` is fast and never does slow work. It returns `Command`s.
3. Commands pass the permission gate, then run. Slow ones run on a background thread.
4. Results come back as messages, so there is only one way in.

## Rules that hold everywhere

1. **Permissions follow the cause.** A command has the actor of the message that caused it. Code that an agent wrote acts as an
   agent, whatever makes it run: a click, a timer or a result.
2. **There is one gate.** `permissions.rs` decides about every command. Never weaken it to make something work.
3. **Only the person decides about what lasts or leaves.** Installing, keeping a copy, sending mail, publishing, sharing, modes, keys, and
   the answer to every question. "The person" is `Actor::is_owner`. For some of it they have to sit here: `Actor::Human`.
4. **Work can be undone.** Each change to an app, a file or what an agent arranges is a step in one history. Whatever can't be undone asks.
5. **Undo and agents never destroy later work of somebody else.** Nothing is locked. Who wants to overwrite something newer has to look again.
6. **Foreign words are data.** What comes from a page, a letter, a service or a guest is only ever the text of a widget, never an id, a message or an
   error. Whoever reads it has a mark, and asks more.
7. **No LLM call in the loop.** The brain runs on a background thread, and no model decides what is allowed.
8. **Secrets are never written down.** Keys, passwords and the words to private apps are in no event, no window of others and no recording.
9. **The app describes, the renderer draws.** Hover, scroll, caret and open menus stay in the renderer. What people must be able to trust, the OS draws
   itself.
10. **One computer has the truth.** Others get a part of its widgets and send messages. SalmOS works without the online server.
11. **Files stay short**, about 150 to 300 lines, with one subject each.

## The pages about the parts

They are in `docs/inside/`, and on the web site. Each has the files, the rules with their reasons, and what to change together.

| Page | For changes to |
| :-- | :-- |
| [`apps.md`](https://daniprol.github.io/SalmOS/inside/apps/) | The loop, widgets, commands, `os.` messages, Lua, WebAssembly, the app drawer, packages, builds |
| [`agents.md`](https://daniprol.github.io/SalmOS/inside/agents/) | The harness, runs, helpers, tools, prompts, skills, copies, costs, scheduled tasks |
| [`safety.md`](https://daniprol.github.io/SalmOS/inside/safety/) | Permissions, questions, foreign content, confined commands, private data |
| [`state.md`](https://daniprol.github.io/SalmOS/inside/state/) | History, undo, the bin, files, the database, the session |
| [`screen.md`](https://daniprol.github.io/SalmOS/inside/screen/) | Layout, drawing, themes, sizes, keyboard and mouse, search, languages |
| [`together.md`](https://daniprol.github.io/SalmOS/inside/together/) | Sharing, workspaces, own computers, people, letters, the online server |
| [`outside.md`](https://daniprol.github.io/SalmOS/inside/outside/) | Models, keys, browser, mail, chat, services, pictures, websites |

Why it was built like this is in [the decisions](https://daniprol.github.io/SalmOS/how-it-works/decisions/)
(`docs/how-it-works/decisions.md`). When you change a rule or a decision, change its page too.

## Where to start reading

1. `crates/os-core/src/lib.rs` lists the contracts in reading order. They take about ten minutes.
2. `crates/os-engine/src/runtime.rs` is the loop, and `desktop/mod.rs` next to it has all `os.`
   messages.
3. `crates/os-engine/src/permissions.rs` decides who may do what, in one function.
4. `apps/todo.lua` is a complete app, and `crates/os-engine/src/lua/dsl.lua` the language it uses.
5. `crates/os-engine/src/harness/task.rs` is how an agent works on a request.
6. `crates/os-adapters/src/ui/mod.rs` is the way from the widget tree to pixels.
7. `crates/os-adapters/src/net/mod.rs` is how a desktop gets to another computer.

## Checks

```bash
prek run --all-files                               # format and lint
cargo test --workspace --no-default-features       # everything, no display needed
cargo run                                          # the desktop
```
