# What was built, and why

SalmOS started with a spec and a plan. They are kept here unchanged, because they explain the ideas:

- [The original spec](v1-spec.md): the goals, the principles and the first design.
- [The original plan](orchestration-plan.md): how the work was divided among coding agents.
- [The UI contract](ui-contract.md): the widgets and the theme format, written before the code.

Where they differ from the [architecture](../how-it-works/architecture.md) or the code, the code is right.

## Where the build differs from the spec

**One layout engine.** The spec put the headless renderer in `os-engine`. It is in `os-adapters`, next
to the layout and the drawing. The text output, the pictures and the mouse use the same boxes, so a test
without a screen checks what you see.

**The model gets a whole request.** `Brain::reason` was to take a prompt and a widget tree. It takes an
`AgentRequest`, which also has the state, the messages, the widget you pointed at, and the steps so far.
Without the steps, work that needs more than one round is not possible.

**`App` can save itself.** The trait also has `snapshot` and `restore`, for undo and restarts,
`capabilities` for the permission check, and `observe` for system apps.

**21 widgets instead of about 10.** The new ones are Menu, Select, Radio, Tabs, Group, Scroll, Icon,
Separator and Slider. Without most of them the menu bar, Settings and Terminal would have needed tricks.
Slider came last, and is not in the UI contract. Two more, the magic bar and the permission question,
belong to the OS alone.

**The desktop has a magic bar too.** In the spec only windows have one. But you may want something that
is about no window, or have none open, so ++ctrl+shift+k++ asks for the whole desktop.

**17 themes instead of 3.** They are data in one JSON file, not code. The fields `era`, `family` and
`desktop_alt` of the UI contract were never used, so they are gone. About half of them are modern, because not
everybody wants a retro desktop.

**The small model never starts the large one.** In the spec, `WAKE_LLM` wakes it directly. Here it shows a
button first. An agent that begins to change windows by itself takes the control away from you, and
spends your money.

**Undo keeps both sides of each change.** The spec talked about snapshots of everything. One change with
its "before" and "after" is smaller, and includes files.

**Folders instead of long files.** Several single files of the spec are folders with short files, such as
`net/` and `harness/`.

## What comes later

- **The web browser app**, which turns pages into widgets.
- **Live experiments with Claude Haiku** that plays the model through `--brain stdio`. The connection is
  [ready](../agents/programs.md), the experiments are not done.
