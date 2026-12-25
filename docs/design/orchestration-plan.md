# Agent-First Retro OS — Multi-Agent Orchestration Plan (V1)

> **Purpose:** Execution playbook for an **Agent Orchestrator** (specifically tuned for **Claude Code** in a cloud Linux sandbox) building V1 of the OS defined in `OS_V1_SPEC.md`.

---

## 1. Claude Code Cloud Sandbox & Model Routing Rules

1. **Model Routing (Cost vs. Quality):**
   * **Architecture, Development & Code Review (Waves 0–3):** Always use **Claude Opus (high effort)** for all coding subagents to ensure clean Rust traits, borrow-checker correctness, and strict adherence to architecture.
   * **Live `StdioBrain` Experiments (Optional Post-Wave 3):** Always use **Claude Haiku** (cheapest, fastest) when wiring a subagent to `--brain stdio` to roleplay as the OS's LLM/bouncer during short live experiments.
2. **Headless Cloud Compilation:**
   * Cloud sandboxes may lack X11/Wayland system headers (`libx11-dev`, `libwayland-dev`).
   * All subagents in Waves 0–3 **must** verify their work using:
     ```bash
     cargo test --workspace --no-default-features
     ```
   * GUI code (`render_softbuffer.rs`) is gated behind `#[cfg(feature = "gui")]`, while its pure layout math, hit-testing, and `Theme` structs remain unconditionally compiled and unit-tested without a display server.
3. **Testing Discipline:**
   * 95% of verification **must** be fast, deterministic unit, integration, and E2E tests using `MockBrain` and `HeadlessRenderer`.
   * Only use `StdioBrain` + Haiku for short, exploratory live experiments at the end of Wave 3.

---

## 2. Orchestration Safety Rules

1. **Contract-First, Freeze-Before-Fanout:** Never spawn Wave 1 until `os-core` compiles cleanly. Once Wave 0 finishes, **`os-core` is FROZEN**.
2. **Strict Disjoint File Ownership:** No two parallel subagents may ever edit the same file (especially `Cargo.toml`, `lib.rs`, or `main.rs`).
3. **Contract Change Protocol:** If a subagent needs a change to `os-core`, it must **NOT** edit `os-core`. It must halt and return a `CONTRACT_CHANGE_REQUEST` to the Orchestrator, who updates `os-core` atomically before resuming.

---

## 3. Execution DAG (4 Waves)

```text
[WAVE 0: Sequential — 1 Opus Agent]
   └── Task 0.1: Workspace Scaffold, Feature Flags & Frozen `os-core` Contracts
           │
           ▼  (Gate 0: `cargo check --workspace --no-default-features` passes)
┌──────────┴──────────┬─────────────────────┬─────────────────────┐
▼                     ▼                     ▼                     ▼
[WAVE 1: Parallel — 4 Opus Subagents]
Task 1A:              Task 1B:              Task 1C:              Task 1D:
os-engine Core        Retro Layout &        SQLite Event Store    WebSocket Transport
(Elm + mlua + CLI)    Softbuffer Renderer   (rusqlite + Journal)  (6-Packet Protocol)
└──────────┬──────────┴─────────────────────┴─────────────────────┘
           ▼  (Gate 1: Orchestrator merges `lib.rs` exports + `cargo test --workspace --no-default-features`)
┌──────────┴──────────┬─────────────────────┐
▼                     ▼                     ▼
[WAVE 2: Parallel — 3 Opus Subagents]
Task 2A:              Task 2B:              Task 2C:
Core Rust Apps        Headless Web Bridge   Agent Harness & Brains
(Files, Term, Bar)    (CDP + Browser App)   (Mock, Stdio, HTTP)
└──────────┬──────────┴─────────────────────┘
           ▼  (Gate 2: Orchestrator merges exports + `cargo test --workspace --no-default-features`)
[WAVE 3: Sequential — 1 Opus Integration Agent (+ Optional Haiku Live Experiment)]
   └── Task 3.1: `os-bin` Wiring (`main.rs`), E2E Headless Tests & Optional Haiku Experiment
```

---

## 4. Detailed Wave & Task Breakdown

### WAVE 0 — Foundation (Sequential, 1 Opus Agent)

#### Task 0.1: Workspace Scaffold & `os-core` Contracts
* **Allowed Files:**
  * `Cargo.toml` (root workspace + `[workspace.dependencies]`)
  * `crates/os-core/**`
  * Stub `Cargo.toml` (including `gui = ["dep:winit", "dep:softbuffer"]` in `os-adapters` and `os-bin`) and empty `src/lib.rs` / `src/main.rs`.
  * `ARCHITECTURE.md`
* **Key Deliverables in `os-core`:**
  * `app.rs`: `App` trait.
  * `ui.rs`: `UiNode` (10 widgets + `Progress` + `BitmapBox`), `LayoutRect`, `Theme`.
  * `event.rs`: `Actor`, `Message`, `Command`, `EventRecord`, `BouncerDecision`, `ToolCall`, `OsError`.
  * `ports.rs`: `Renderer`, `EventStore`, `Transport`, `Brain` traits, plus `NetPacket` enum.
* **Gate 0:** `cargo check --workspace --no-default-features` passes. **Orchestrator commits and freezes `os-core`.**

---

### WAVE 1 — Core Subsystems (4 Parallel Opus Subagents)

#### Task 1A: `os-engine` Runtime, `LuaApp` & Headless Mode
* **Owned Files:**
  * `crates/os-engine/src/runtime.rs`
  * `crates/os-engine/src/lua_app.rs`
  * `crates/os-engine/src/permissions.rs`
  * `crates/os-engine/src/headless.rs`
  * `apps/notes.lua`
* **Requirements:** Elm loop with Time-Travel snapshots, `LuaApp` (`mlua` + `pcall` sandbox + internal DSL), Capability Permission Gate, `HeadlessRenderer` (JSON tree + ASCII grid dump), and `apps/notes.lua`.
* **Done Criteria:** `cargo test -p os-engine --no-default-features` proves `notes.lua` loads, updates, live-patches, and rolls back on error.

#### Task 1B: Retro Layout Engine & `softbuffer` Renderer
* **Owned Files:**
  * `crates/os-adapters/src/layout.rs` *(unconditionally compiled)*
  * `crates/os-adapters/src/themes.rs` *(unconditionally compiled)*
  * `crates/os-adapters/src/font_8x8.rs` *(unconditionally compiled)*
  * `crates/os-adapters/src/render_softbuffer.rs` *(gated behind `#[cfg(feature = "gui")]`)*
* **Requirements:** Pure box-layout math + mouse hit-testing in `layout.rs`, Win95/Classic Mac/High Contrast themes, 8x8 bitmap font, and `winit` + `softbuffer` pixel drawer.
* **Done Criteria:** `cargo test -p os-adapters --no-default-features -- layout` passes layout and hit-testing tests without needing X11/Wayland.

#### Task 1C: SQLite Event Bus & Durable Journal (`rusqlite`)
* **Owned Files:**
  * `crates/os-adapters/src/store_sqlite.rs`
* **Requirements:** `SqliteEventStore` (`rusqlite` bundled) with `events`, `snapshots`, `agent_journal`, and `timers` tables, plus `:memory:` constructor for tests.
* **Done Criteria:** `cargo test -p os-adapters --no-default-features -- store_sqlite` verifies append/replay by `seq`, snapshot rollback, and idempotent journal writes.

#### Task 1D: Zero-Pixel Network Protocol (`tokio-tungstenite`)
* **Owned Files:**
  * `crates/os-adapters/src/net_ws.rs`
* **Requirements:** WebSocket server & client implementing the 6 packet types (`HELLO`, `SUBSCRIBE`, `DISPATCH`, `SNAPSHOT`, `PATCH`, `PRESENCE`) and role-based permission enforcement on `DISPATCH`.
* **Done Criteria:** `cargo test -p os-adapters --no-default-features -- net_ws` passes a full local server/client roundtrip.

**Gate 1:** Orchestrator merges `lib.rs` exports and runs `cargo test --workspace --no-default-features`.

---

### WAVE 2 — Apps, Web & Agent Intelligence (3 Parallel Opus Subagents)

#### Task 2A: Core Rust Apps (with Lua Hooks)
* **Owned Files:**
  * `crates/os-engine/src/apps/file_manager.rs`
  * `crates/os-engine/src/apps/terminal.rs`
  * `crates/os-engine/src/apps/os_bar.rs`
* **Requirements:** `FileManager` (`./workspace` + Lua hooks + gated delete), `Terminal` (async shell + `[Fix]` badge on errors), `OsBar` (Theme switcher, Global Undo, Window switcher).
* **Done Criteria:** Unit tests for all 3 apps using `HeadlessRenderer`.

#### Task 2B: Headless Web Bridge & Retro Browser App
* **Owned Files:**
  * `crates/os-adapters/src/browser_cdp.rs`
  * `crates/os-engine/src/apps/browser.rs`
* **Requirements:** CDP bridge to headless Chromium (with offline mock A11y tree fallback for unit tests), 3-layer translation (WebMCP -> A11y Tree -> `BitmapBox`), and `BrowserApp`.
* **Done Criteria:** Unit tests verify mock A11y Tree -> `UiNode` translation offline.

#### Task 2C: Agent Harness, 6 Tools & `Brain` Adapters
* **Owned Files:**
  * `crates/os-engine/src/harness.rs` *(includes `MockBrain` & `ReplayBrain`)*
  * `crates/os-adapters/src/brain_stdio.rs` *(JSON-Lines over `stdin`/`stdout`)*
  * `crates/os-adapters/src/brain_http.rs` *(OpenAI/Anthropic compatible HTTP client)*
* **Requirements:** 6 core tools, 3-Tier Funnel, per-window threads (injecting live `Model`), Ghost UI, Inline Magic Bar, `MockBrain`, `ReplayBrain`, `StdioBrain` (with `--record-brain`), and `HttpBrain`.
* **Done Criteria:** Deterministic unit tests using `MockBrain` prove Ghost UI suggestion + `patch_window` + rollback.

**Gate 2:** Orchestrator merges `apps/mod.rs` and `lib.rs` exports, then runs `cargo test --workspace --no-default-features`.

---

### WAVE 3 — Integration, E2E Tests & Optional Live Experiment

#### Task 3.1: `os-bin` Wiring & E2E Suite (1 Opus Agent)
* **Owned Files:**
  * `crates/os-bin/src/main.rs`
  * `tests/e2e_headless.rs`
* **Requirements:**
  * Wire CLI flags: `--headless`, `--brain mock|stdio|http|replay:<path>`, `--record-brain <path>`, `--server <addr>`, `--connect <url>`.
  * Write comprehensive E2E tests in `tests/e2e_headless.rs` using `MockBrain` (booting apps, SQLite persistence, live Lua patching, Global Undo, WebSocket remote sync).
* **Gate 3:** `cargo test --workspace --no-default-features` and `cargo clippy --workspace --no-default-features -- -D warnings` pass 100%.

#### Task 3.2: Optional Short Live Experiment (1 Haiku Subagent)
* **Purpose:** Exploratory sanity check only—not a replacement for `tests/e2e_headless.rs`.
* **Execution:** Orchestrator spawns `cargo run --no-default-features -- --headless --brain stdio --record-brain experiment.jsonl` and pipes its `stdout`/`stdin` to a **Claude Haiku** subagent for 3–5 turns (e.g., inspecting `notes.lua`, emitting a Ghost UI button, and live-patching a new button).

---

## 5. Subagent Prompt Template (For the Orchestrator)

```text
You are Subagent [TASK_ID] (Model: Claude Opus, high effort) working on the Agent-First Retro OS (V1) inside a headless Linux cloud sandbox.

1. CONTEXT:
   - Read `OS_V1_SPEC.md` and `crates/os-core/src/**` (FROZEN contracts).

2. YOUR TASK:
   - Execute [TASK_ID] from `ORCHESTRATION_PLAN.md`.
   - Keep files clean, idiomatic, and readable (~150–300 lines per file).

3. STRICT BOUNDARIES:
   - YOU MAY ONLY CREATE/EDIT: [LIST OF OWNED FILES]
   - DO NOT EDIT: `crates/os-core/**`, `Cargo.toml`, or any file outside your owned list.
   - If you need a change to `os-core`, STOP and return a `CONTRACT_CHANGE_REQUEST`.

4. DEFINITION OF DONE:
   - Write thorough, deterministic unit tests (using `MockBrain` / `HeadlessRenderer` where applicable).
   - Run `cargo test -p [YOUR_CRATE] --no-default-features` with 0 warnings and 0 errors.
   - Return a concise summary of files created and tests passed.
```