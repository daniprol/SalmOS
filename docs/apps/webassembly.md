# Apps in WebAssembly

Most apps are best in Lua: one file, no compiler, and the agent can change them while they run. Some need more. An app
can also be a **WebAssembly** program, made from Rust, Go, C or another language. It is for work that would be too slow in
Lua, and for code that somebody else has already written.

![Earth: a globe with day and night at the left, and the time in three cities at the right](../images/earth.png)

This is [Earth](https://github.com/daniprol/SalmOS/tree/main/examples/earth), the example. It computes each pixel of the
globe, knows 2,900 cities, and uses a Rust library for the rules of all time zones. It also finds the hours in which nobody
in your cities sleeps.

## The same rules as in Lua

- An app is a model, an `update` and a `view`. SalmOS keeps the model, so Undo, History and the next start work.
- Agents and guests see the window and the model, and use the app with its messages.
- The program reaches nothing by itself: no files, no network, no other window. It asks with a [command](commands.md), and
  SalmOS checks the [permissions](../how-it-works/permissions.md).
- `may` is the most that the app can ever do.

One thing is different: nobody can change the code of a compiled app in SalmOS, not even the agent.

## Your first one, in Rust

You need [Rust](https://rustup.rs) and its target for such programs:

```bash
rustup target add wasm32-wasip1
cargo new counter && cd counter
cargo add serde --features derive
cargo add os-sdk --git https://github.com/daniprol/SalmOS
```

Write this into `src/main.rs`:

```rust
use os_sdk::{About, Around, ButtonKind, Command, Message, UiNode, run, ui};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Model {
    count: u32,
}

fn main() {
    run(About { title: "Counter", ..About::default() }, init, update, view);
}

fn init(_: &Around) -> Model {
    Model { count: 0 }
}

fn update(model: &mut Model, message: &Message, _: &Around) -> Vec<Command> {
    if message.msg_type == "add" {
        model.count += 1;
    }
    Vec::new()
}

fn view(model: &Model, _: &Around) -> UiNode {
    let count = ui::heading(model.count.to_string());
    ui::window("Counter", vec![count, ui::button("add", "Add", ButtonKind::Primary)])
}
```

Build it, and start SalmOS with the folder that has the result:

```bash
cargo build --release --target wasm32-wasip1
salmos --apps target/wasm32-wasip1/release
```

Counter has an icon on the desktop now. To keep it, copy `counter.wasm` to the folder `apps`, beside your
[Lua apps](tutorial.md#1-a-window), or [make a package](#share-it) and get it in the app drawer.

!!! tip "Without opening a window"
    `salmos --headless --apps target/wasm32-wasip1/release --run 'open counter' --run 'click counter add' --run tree` shows
    the window as text. The functions are normal Rust, so `cargo test` works without SalmOS too.

### What the kit has

| | |
| :-- | :-- |
| `About` | `title`, `icon`, `may`, `messages`, `fields` and `remember`. They mean the same as in the [`app` table](rules.md#the-app-table). `may` has the capabilities and the services in one list, such as `&["fs_read", "github.list_issues"]` |
| `Around` | `now_ms`, `utc_offset` in minutes, and `language`, the one of the person |
| `Message` | `msg_type`, `actor` and `payload`, with `message.text("value")` and `message.index("index")` |
| `Command` | What Lua has as `cmd.`, such as `Command::ReadFile { path }` |
| `ui` | Short functions for the usual widgets |
| `UiNode` | All [widgets](widgets.md), also those that `ui` has no function for |

Positions count from 0 here, and from 1 in Lua.

## Share it

A compiled app is a [package](packages.md) like every other one, and its `entry` is the program. Put both files into a
public repository on GitHub, at the top or in a folder:

```text
counter/
  salmos.json
  counter.wasm
```

```json
{ "id": "counter", "name": "Counter", "version": "1.0", "about": "Counts", "entry": "counter.wasm" }
```

Others write its [address](packages.md#addresses) into the [app drawer](drawer.md#get-an-app-from-somebody-else). They see what the app may do, and can
try it first. From the drawer, everybody can share it again, also as one `.salmos` file. A new version comes to them as an
[update](drawer.md#updates) like any other, but nobody can see what changed in the program.

`salmos app pack` makes the one file from your folder. `salmos app check` tests only apps in Lua.

## In another language

An app is a normal program for [WASI](https://wasi.dev), version 1. SalmOS starts it for each call, writes one JSON object
to its standard input, and reads the answer from its standard output. So any language works that can do this and has JSON.
In Go it is `GOOS=wasip1 GOARCH=wasm go build -o counter.wasm`.

SalmOS asks for three things:

=== "start"

    ```json
    { "ask": { "call": "start" }, "now_ms": 1798329600000, "utc_offset": 60, "language": "en" }
    ```

    The answer says what the app is, and has the model of a new window. Only `title` and `model` are needed:

    ```json
    { "title": "Counter", "icon": "plus", "may": ["fs_read"], "messages": [], "remember": ["count"],
      "model": { "count": 0 } }
    ```

=== "update"

    ```json
    { "ask": { "call": "update", "model": { "count": 0 },
               "message": { "actor": "human", "window_id": "counter", "msg_type": "add", "payload": {} } },
      "now_ms": 1798329600000, "utc_offset": 60, "language": "en" }
    ```

    The answer is the new model, and the commands if there are any:

    ```json
    { "model": { "count": 1 }, "commands": [{ "cmd": "read_file", "path": "a.txt" }] }
    ```

=== "view"

    ```json
    { "ask": { "call": "view", "model": { "count": 1 } },
      "now_ms": 1798329600000, "utc_offset": 60, "language": "en" }
    ```

    The answer is a window:

    ```json
    { "type": "window", "title": "Counter", "children": [
      { "type": "text", "content": "1", "style": "heading" },
      { "type": "button", "id": "add", "label": "Add", "kind": "primary" } ] }
    ```

The fields of the widgets are those of the [Lua ones](widgets.md), and `type` is the name in small letters, such as
`split_pane`. A program that ends with an error code has a mistake: the window shows what it wrote to its standard error, and
the model stays as it was.

## Limits

- Nothing stays in memory between two calls. What the app has to know belongs in the model.
- One call may take a billion steps, which is less than half a second on most computers, and 64 MB of memory. The whole
  desktop waits for it.
- `view` is called once after each message. To show a clock, send yourself a message with `Command::Schedule`.
- A program may have 8 MB, and an answer 32 MB.
- Files, arguments, variables and the network of WASI are not there. The clock and random numbers are, but the random ones
  are not good enough for a secret.
