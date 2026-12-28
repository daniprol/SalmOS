# For coding agents

SalmOS is a desktop in Rust and Lua where every window is live data, for people and AI agents.

- Read `ARCHITECTURE.md`, then `crates/os-core/src/lib.rs` and the contracts it lists, then the part that you will change and its page in
  `docs/inside/`, which has the rules of that part.
- `os-engine` and `os-adapters` depend on `os-core`, never on each other. `os-bin` wires them, and `os-web` does it for the demo
  in a web page.
- Keep files short (150 to 300 lines) with one subject and a `//!` line at the top. Plain structs and
  functions: no new traits, macros or generic layers. No `unsafe`, no `unwrap` outside tests, no TODOs.
- Never weaken `crates/os-engine/src/permissions.rs` to make something work.
- Changing a widget or command means changing `lua/dsl.lua` too. The model learns the language from it.
- Texts for people go through `tr` or `tr_with`, and every file in `crates/os-core/languages/` needs their
  translation: see `crates/os-core/src/language.rs`. Texts for models and errors for developers stay in English.
- Tests are deterministic and never sleep. Use `MockBrain` and `HeadlessRenderer`.
- Tests also run on Windows. For shell commands in them use `os-engine/src/effects/test_shell.rs`, and
  `effects/links.rs` for links.
- Check: `prek run --all-files` and `cargo test --workspace --no-default-features` (needs no display).
- See your change: `cargo run --no-default-features -- --headless --run 'open notes' --run tree`, or
  `--run 'screenshot shot.png'`.
- Docs are in `docs/`. Check them with `uvx zensical build --strict`. They describe the code as it is now: a change to a rule,
  a decision or a limit also changes its page in `docs/inside/` or `docs/how-it-works/`.
