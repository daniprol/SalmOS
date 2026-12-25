# Agent-First Retro OS — V1 Architecture & Implementation Spec

> **Mission:** Build a lightweight, retro 80s/90s desktop operating system (running in userspace for V1) designed from the ground up to be **agent-native, malleable, time-traveling, and network-transparent**.

---

## 1. Philosophy & Core Principles

1. **UI as Live Data (Never Pixels):** Apps and agents never draw pixels directly. Every window is a semantic UI tree backed by an OS-owned state machine. Humans see crisp 90s retro widgets; AI agents read and drive the exact same structured state in ~40 tokens—zero screenshots, zero vision models.
2. **Malleable Software:** The boundary between "using an app" and "modifying an app" disappears. Agents can drive apps, rewrite their UI (`view`) in place, or extend their behavior (`update`) live while the app is running.
3. **The 90s Aesthetic is an Architectural Superpower:** A small vocabulary of ~10 retro widgets (Windows 95 / Classic Mac style) and a predictable layout grid means LLMs generate 100% valid, instant UIs in a few hundred tokens, and the Rust renderer redraws the screen in < 1 ms.
4. **Thick Rust, Thin Lua:** Rust owns the fast, safe systems plumbing (Elm runtime, layout, pixel rendering, SQLite Event Bus, permission gate, file/PTY/browser services). Lua (`mlua`) owns thin, 50–150 line apps and live-patches via an internal DSL.
5. **Human-Readable Contracts, Isolated Plumbing:** Keep the core interfaces (`os-core`) tiny, pure, and readable in 10 minutes so the human developer always understands the entire OS and never loses control to an AI-generated black box.
6. **Zero-Pixel Remote & Multiplayer:** Because state (`Model`) and rendering (`view`) are decoupled, remote servers and multiplayer sessions stream tiny JSON/Lua diffs instead of video pixels.

---

## 2. V1 Tech Stack & Decisions

| Layer | V1 Choice | Why (and V2 Upgrade Path) |
| :--- | :--- | :--- |
| **Core Language** | **Rust** | Memory safety, fast compilation, clean trait boundaries, path to bare-metal later. |
| **Dynamic Scripting** | **Lua via `mlua`** (`vendored`, `serde`, `async`) | LLMs know Lua fluently. Use an **internal DSL** inside Lua—do *not* invent a custom language/parser. |
| **Execution Environment** | **Userspace binary on Host OS** (`cargo run`) | 1-second edit-compile-run loop with real Wi-Fi/APIs. *(V2: Minimal Linux kernel + Buildroot in QEMU, or bare-metal Rust kernel).* |
| **Rendering** | **`winit` + `softbuffer`** *(behind `gui` feature flag)* | Raw CPU pixel buffer (`&mut [u32]`). Feature-gated so cloud sandboxes without X11/Wayland headers compile cleanly. Custom ~150-line retro drawer + embedded 8x8 bitmap font. |
| **Database & Event Bus** | **SQLite via `rusqlite`** (`bundled`) | Rock-solid local Event Bus, app snapshots, and durable agent step journal. *(V2: `turso` for vector search, `AgentFS` for copy-on-write FS snapshots).* |
| **Filesystem** | **Host FS (`./workspace` sandbox)** | Simple, zero FUSE complexity for V1. |
| **Networking** | **WebSockets (`tokio-tungstenite`) + JSON** | Easy to debug and works everywhere. *(V2: QUIC via `quinn` + MessagePack via `rmp-serde`).* |
| **Headless Web** | **Headless Chromium (via CDP / `chromiumoxide` or Playwright bridge)** | Never build a browser engine. Run Chromium invisibly and translate pages into native retro UI trees. |

---

## 3. Codebase Organization (Cargo Workspace)

Use **Ports and Adapters (Hexagonal Architecture)** in a 4-crate Cargo workspace. Dependencies must **only** flow inward toward `os-core`.

```text
my-os/
├── Cargo.toml                  # Workspace root
├── ARCHITECTURE.md             # 1-page summary of workspace rules
├── apps/                       # Pure Lua apps (e.g., notes.lua, scratchpad.lua)
├── workspace/                  # Sandboxed user filesystem for V1
└── crates/
    ├── os-core/                # THE CONTRACTS (Zero heavy deps! Only serde/serde_json/thiserror)
    │   └── src/
    │       ├── lib.rs
    │       ├── app.rs          # App trait
    │       ├── ui.rs           # UiNode (10 widgets), Layout, Theme structs
    │       ├── event.rs        # Message, Command, Actor, EventRecord
    │       └── ports.rs        # Renderer, EventStore, Transport, Brain traits
    │
    ├── os-engine/              # THE BRAIN (Depends ONLY on os-core + mlua)
    │   └── src/
    │       ├── runtime.rs      # Main Elm loop, Time-Travel snapshots
    │       ├── lua_app.rs      # LuaApp implementing App trait (pcall sandboxed)
    │       ├── permissions.rs  # Capability-Based Permission Gate
    │       ├── harness.rs      # Agent Harness (6 tools, per-window threads, 3-tier funnel)
    │       ├── headless.rs     # --headless mode (dump_tree, ASCII layout, dispatch, assert)
    │       └── apps/           # Core Rust apps (FileManager, Terminal, Browser, OsBar)
    │
    ├── os-adapters/            # THE PLUMBING (Low-level implementations)
    │   └── src/
    │       ├── render_softbuffer.rs  # [cfg(feature = "gui")] winit + softbuffer + retro drawer
    │       ├── store_sqlite.rs       # rusqlite Event Bus, snapshots, durable journal
    │       ├── net_ws.rs             # 6-packet WebSocket server/client
    │       ├── browser_cdp.rs        # Headless Chromium -> WebMCP / A11y Tree / Bitmap
    │       ├── brain_stdio.rs        # StdioBrain (JSON-Lines over stdin/stdout for live experiments)
    │       └── brain_http.rs         # HTTP client for Frontier LLM + local bouncer
    │
    └── os-bin/                 # THE WIRING (main.rs, CLI flags: --headless, --brain, --server, --connect)
```

### The 5 Core Traits (Do NOT Over-Abstract)
Only create traits at these 5 boundaries. Everything else should be plain Rust structs and functions:
1. **`App`**: Unifies Core Rust Apps (with Lua hooks) and Pure Lua Apps.
   ```rust
   pub trait App {
       fn id(&self) -> &str;
       fn title(&self) -> &str;
       fn state_json(&self) -> serde_json::Value;
       fn available_messages(&self) -> Vec<String>;
       fn update(&mut self, msg: Message) -> Vec<Command>;
       fn view(&self) -> UiNode;
       fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError>;
   }
   ```
2. **`Renderer`**: Implemented by `SoftbufferRenderer` (screen, gated behind `gui` feature) and `HeadlessRenderer` (JSON tree + ASCII layout grid for tests & cloud agents).
3. **`EventStore`**: Implemented by `SqliteEventStore` (production) and `InMemoryEventStore` (unit tests).
4. **`Transport`**: Implemented by `LocalChannelTransport` and `WebSocketTransport` (remote/multiplayer).
5. **`Brain`**: Abstracts the Tier 2 bouncer and Tier 3 LLM so tests, cloud subagents, and production APIs are 100% swappable.
   ```rust
   pub trait Brain {
       fn classify_event(&mut self, event: &EventRecord, state: &serde_json::Value) -> BouncerDecision;
       fn reason(&mut self, prompt: &str, ui_tree: &serde_json::Value) -> Result<Vec<ToolCall>, OsError>;
   }
   ```

---

## 4. Cloud Sandbox Development & Testing Strategy

### Cloud Sandbox Compatibility (Claude Code Cloud / Linux Containers)
Cloud sandboxes often lack desktop display headers (`libx11-dev`, `libwayland-dev`, `libxkbcommon-dev`).
* **Feature-Gate the GUI:** `winit` and `softbuffer` must be optional dependencies behind a `gui` feature flag in `os-adapters` and `os-bin`.
* **Headless Build Command:** Cloud agents run `cargo test --workspace --no-default-features` to compile and test 100% of the OS logic, layout math, SQLite store, WebSocket protocol, and agent harness with zero display dependencies.
* **ASCII / JSON Layout Dump:** `HeadlessRenderer` computes real pixel bounding boxes and can dump either a JSON tree or an ASCII grid so agents can verify layout and hit-testing without screenshots.

### Testing Pyramid (95% Deterministic, 5% Live Experiments)
1. **Standard Unit, Integration & E2E Tests (Primary):** Use `MockBrain` (deterministic scripted responses) or `ReplayBrain` (replaying a recorded `.jsonl` trace) inside `cargo test`. Fast (milliseconds), free, and reproducible.
2. **Zero-API-Key Live Experiments (`StdioBrain`):** For short, exploratory live experiments in a cloud sandbox without passing API keys, run:
   ```bash
   cargo run --no-default-features -- --headless --brain stdio
   ```
   * The OS writes a JSON-Line request to `stdout`: `{"id": 1, "tier": "bouncer|architect", "event": ..., "ui_tree": ...}`
   * A cheap subagent (e.g., **Claude Haiku**) reads `stdout`, decides, and writes a JSON-Line response back to `stdin`: `{"id": 1, "decision": "SHOW_GHOST_HINT", ...}` or `{"id": 1, "tools": [...]}`.
   * Optional `--record-brain trace.jsonl` saves the experiment so it can be turned into a permanent deterministic `ReplayBrain` test.

---

## 5. UI Architecture, Retro Widgets & Themes

### The Elm Architecture (TEA)
* **`Model`:** Plain JSON/Lua table owned by the OS.
* **`Message`:** Explicit, typed event stamped with an actor: `{ actor, window_id, msg_type, payload }`.
* **`update(model, msg) -> (new_model, Vec<Command>)`:** Fast, deterministic (< 1 ms). Never calls an LLM directly; emits an async `Command::AskAgent` instead.
* **`view(model) -> UiNode`:** Pure function returning a tree of semantic widgets.

### The 10 Core Retro Widgets (`UiNode`)
Keep the vocabulary strictly to these widgets in V1:
1. `Window { id, title, x, y, w, h, children }`
2. `Row { gap, children }`
3. `Column { gap, children }`
4. `SplitPane { ratio, left, right }`
5. `Text { content, style }`
6. `Button { id, label, ghost: bool }` *(dotted border if `ghost == true`)*
7. `Input { id, value, placeholder }`
8. `Checkbox { id, label, checked }`
9. `List { id, items, selected_index }`
10. `Table { id, headers, rows }` *(plus `Progress { value, max }` and `BitmapBox { w, h, pixels }` for the browser pixel escape hatch)*

### Lua Internal DSL Example
```lua
function view(m)
  return Window("Notes", {
    Column {
      Input { id = "title", value = m.title, placeholder = "Note title..." },
      Row {
        Button { id = "save", label = "Save" },
        Button { id = "summarize", label = "Summarize", ghost = true }
      },
      Text(m.body)
    }
  })
end
```

### Pluggable Themes
`Renderer` takes a `Theme` struct (colors, 3D bevel style, border thickness, titlebar buttons, bitmap font). V1 ships with `Theme::win95()`, `Theme::classic_mac()`, and `Theme::high_contrast()`.

---

## 6. Agent Harness, UX & Safety

* **3-Tier Brain Funnel:**
  1. **Tier 1 — Reflexes (0 ms, free):** Deterministic Lua rules (`update()` and event triggers).
  2. **Tier 2 — Intuition (20–100 ms, local/cheap):** `Brain::classify_event` outputs `IGNORE`, `SHOW_GHOST_HINT`, or `WAKE_LLM`.
  3. **Tier 3 — Architect (1–3 sec, Frontier LLM):** `Brain::reason` writes Lua patches, spawns ephemeral workspaces, or solves multi-step tasks.
* **Frictionless UX:** Ghost UI (`Tab`-to-accept dotted buttons), Inline Magic Bar per window, Spatial Selection (`Space` to patch), and Ambient `[Fix]` badges on errors.
* **Harness Hygiene:** SQLite durable step journal (idempotency + crash recovery), 1 Foreground Agent + ephemeral async background workers, durable `timers` scheduler, per-window threads (always injecting live `Model` JSON before LLM calls).
* **The 6 Core Agent Tools:** `inspect_ui`, `send_message`, `patch_window`, `fs_ops`, `run_command`, `schedule_event`.
* **Safety & Time Travel:** Capability-Based Permission Gate (destructive `Command`s require hard-coded human confirmation), Lua `pcall` sandboxing (stripped `os`/`io`, instruction limits), and SQLite Time-Travel Snapshots (Global `Ctrl+Z`).

---

## 7. Headless Web Integration & Zero-Pixel Networking

* **Headless Web:** Run headless Chromium invisibly via CDP with a 3-layer fallback: (1) **WebMCP** tools -> Elm `Messages`, (2) **Accessibility Tree** -> crisp 90s `UiNode` widgets, (3) **`[Raw View]`** -> `UiNode::BitmapBox`.
* **Zero-Pixel Networking:** Server-Authoritative Event Ordering (no CRDTs in V1). Local UI state (scroll/hover/cursor) stays at 0 ms on the client. 6 JSON packets over WebSockets: `HELLO`, `SUBSCRIBE`, `DISPATCH`, `SNAPSHOT`, `PATCH`, `PRESENCE`. Permission checks run on the Host at `DISPATCH`.

---

## 8. V1 Core Apps to Implement

1. **Notes / Scratchpad (`apps/notes.lua` — Pure Lua App):** Proves `LuaApp`, live-patching, Ghost UI, and Time-Travel Undo.
2. **File Manager (Core Rust App + Lua Hooks):** Lists/previews `./workspace`, proves Thick Rust + Thin Lua and the Permission Gate.
3. **Terminal / Command Runner (Core Rust App + Lua View):** Runs async shell commands, proves ambient `[Fix]` badges on errors.
4. **Headless Web Browser (Core Rust CDP Bridge + Lua View):** Translates websites into retro widgets with `[Raw View]` toggle.
5. **OS Bar & Time-Travel Inspector (System App):** Top retro menu bar (Theme switcher, Global Undo, Window switcher, Event Bus log).

---

## 9. Do's & Don'ts

* **DO** feature-gate `winit`/`softbuffer` behind `gui` so cloud sandboxes run `cargo test --no-default-features` cleanly.
* **DO** rely on deterministic unit/integration/e2e tests (`MockBrain`) for 95% of verification, reserving `StdioBrain` for short live experiments.
* **DO** keep files small (~150–300 lines max) and strictly respect the 4-crate dependency rules.
* **DON'T** write a bare-metal kernel, custom filesystem, custom browser engine, or custom programming language in V1.
* **DON'T** put an LLM call inside the synchronous `update()` loop or inside the rendering loop.
* **DON'T** use heavy GUI frameworks (`egui`, `iced`, Electron) or implement CRDTs in V1.