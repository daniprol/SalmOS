# Contributing

Read [ARCHITECTURE.md](ARCHITECTURE.md) first. It is the map of the code. The rules of each part are in
[docs/inside](docs/inside), and the reasons in [the decisions](docs/how-it-works/decisions.md).

## Set up

```bash
uv tool install prek && prek install
```

[prek](https://github.com/j178/prek) runs the checks for you: format, lint and file checks before each
commit, the tests before each push. It needs [uv](https://docs.astral.sh/uv/) only to install it.

## The checks

```bash
prek run --all-files                             # format, lint, file checks
cargo test --workspace --no-default-features     # all tests, no display needed
cargo clippy --workspace --all-targets -- -D warnings   # also the window code
uvx zensical build --strict                      # the documentation
```

CI runs the same ones. To see the documentation while you write, run `uvx zensical serve`. It is published at
<https://daniprol.github.io/SalmOS/> when `main` changes.

To try Mail with a real server, start [the one for tests](tools/mail-server/README.md). It needs Docker, and nothing leaves it.

## Rules for code

- **Dependencies point inward.** `os-engine` and `os-adapters` depend on `os-core` and never on each other.
  Only `os-bin` and `os-web` know both. `os-core` depends on nothing but serde.
- **No new traits.** There are five. Use plain structs and functions.
- **Files have one subject** and about 150 to 300 lines. When one grows, split it by subject.
- **Each file starts with a few words** that say what it is for. Comments explain why, not what.
- **No `unsafe`, and no `unwrap`** on anything that can fail while the program runs. Tests may.
- **Tests are fast and always give the same result.** They never sleep, and they use `MockBrain` or a
  recorded trace instead of a real model.
- A new crate dependency needs a good reason.

## Where things go

| You want to add | Look at |
| :-- | :-- |
| An app | `apps/`, one Lua file. No Rust needed. See [the tutorial](docs/apps/tutorial.md) |
| An app that is too much for Lua | `examples/earth`, and [Apps in WebAssembly](docs/apps/webassembly.md) |
| A theme | One file in `crates/os-look/src/theme`. The docs explain [the fields](docs/themes/make-your-own.md) |
| A widget | `os-core/src/ui.rs`, then `lua/dsl.lua`, the layout, the drawing and the outline |
| An `os.` message | `crates/os-engine/src/desktop/mod.rs` |
| An example in the browser demo | `crates/os-web/src/scenes.rs`, with a recorded answer in `answers/` |
| A page of documentation | `docs/`, and its place in `zensical.toml` |

Write the documentation in short, plain sentences, and try every command that you put there.
