# Install and run

## What you need

- A recent stable [Rust](https://rustup.rs). If you have an old one, run `rustup update stable`.
- A C compiler, because Lua and SQLite are compiled into the program. On Debian and Ubuntu that is
  `sudo apt install build-essential`. On macOS it is `xcode-select --install`.
- On Linux with X11, one library that many minimal systems lack:
  `sudo apt install libxkbcommon-x11-0`.
- Only for the [Browser app](browser.md): Chromium, Chrome, Brave or Edge.

SalmOS does not build on Windows yet, because the terminal and the file handling use Unix features.
It is developed and tested on Linux.

## Run it

```bash
git clone https://github.com/daniprol/salmos
cd salmos
cargo run --release
```

The first build takes a few minutes. After that you see the desktop with a note open.

Start it from the folder of the repository, because it looks for these folders next to you:

| Path | What it is |
| :-- | :-- |
| `workspace/` | Your files. The only folder that apps can touch |
| `.workspace-trash/` | Deleted files, for undo. It is always next to the workspace |
| `apps/` | The Lua apps |
| `themes/` | Your own themes, if you make some |
| `.salmos/salmos.db` | Open windows, history and all events |

Each of them can be somewhere else: see the [command line](../reference/command-line.md).

## Try the agent without a model

```bash
cargo run --release -- --brain demo
```

This demo knows a few requests, such as "make a timer". To use a real model, see
[Connect a model](models.md).

## Without a screen

On a server there may be no display and no display libraries. Leave the window out of the program,
and use it as text:

```bash
cargo run --no-default-features -- --headless
```

Type `help` to see [the commands](../reference/headless.md).

## Start again from zero

Close SalmOS and delete the folder `.salmos`. Your files in `workspace` stay.
