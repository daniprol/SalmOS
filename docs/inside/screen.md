# Inside: from widgets to pixels

*For people who read or change the code. [Widgets](../apps/widgets.md) and [Make your own theme](../themes/make-your-own.md) are for those who use
them.*

## The way

```text
Desktop ──► layout ──► ScreenLayout ──► draw ──► Sheet (window, PNG)
                            ├─────────► hit      (what is under the mouse?)
                            ├─────────► ascii    (for agents and tests)
                            ├─────────► fits     (what is cut off?)
                            └─────────► access   (for screen readers)
```

| Place | What it does |
| :-- | :-- |
| `os-engine/src/desktop/screen.rs` | Makes the `Desktop`: the view of every app, and what only the OS adds, such as errors and signs |
| `os-adapters/src/ui/layout/` | Gives every widget a box. Pure arithmetic |
| `os-adapters/src/ui/draw/` | Goes through the boxes and calls the painters |
| `os-adapters/src/ui/hit.rs`, `events/` | From the mouse and the keyboard to messages |
| `os-adapters/src/ui/outline.rs` | The desktop as text, in few tokens. The headless command `tree` prints it |
| `os-adapters/src/ui/access/` | The desktop for a screen reader: names, roles and the keyboard. The headless command `hear` prints it |
| `os-adapters/src/ui/headless.rs` | The renderer without a screen |
| `os-adapters/src/window/` | The real window, with winit. It knows nothing about the OS behind it |
| `os-look/` | Themes, fonts, icons, wallpapers, and one painter for each widget |

Drawing and the mouse use the same boxes, so what you see is what you click. One drawer serves every theme.

## Rules

- **View state stays local.** Hover, focus, scroll, caret and open menus belong to the renderer (`view_state.rs`). They are not in the tree and never
  go over the network. The same goes for what a person types in the agent box and what it finds.
- **What a person drags stays local too.** The line of a `SplitPane` moves without a message (`events/dividing.rs`), and so do the months of a calendar. An app
  hears only what it asked for, and once: the share when the line is let go, or the chosen day.
- **Files from outside have one rule for all windows.** `os_core::what_happens` says what a drop or a paste does, from the `takes` of the window. The label
  shows its answer (`events/holding.rs`, `draw/holding.rs`), and the engine acts by the same one. No app has code of its own for a drop. winit doesn't
  say where files are held, so `window/pointer.rs` asks X11 or Windows, and elsewhere they go to the window in front.
- **Rows for another window have one rule too.** `os_core::where_rows_go` says it from the names of the rows and the `fields` of the target. `events/handing.rs` shows the answer
  while the person holds them, and Ctrl+V asks the same. In its own window, a drag is still for the app and its `drops`.
  A text with several cells in each line never goes into a one-line field, because most small apps begin with the keyboard in one. A `Row` with `gives` is held wherever nothing in it can be pressed
  (`Hit::Given`), and is found as `os.row:3`, the fourth that gives in its window from 0.
- **A tone is a meaning, not a color.** Each theme has three `tones`. `Ui::tone_ink` makes one as dark or as light as its ground needs, so a text in it can
  always be read. The tests check every theme.
- **The OS draws what people must be able to trust.** The question before something dangerous, the signs below a title, the agent box and the
  mark of an agent at work are not widgets that an app can return. `Permission` is a widget, but SalmOS refuses it from an app.
- **What an agent changed is outlined, and no app knows about it.** `patch_app` compares the view before and after (`desktop/differing.rs` in
  `os-engine`), and `Desktop.outlined` has the ways to the parts. Each screen decides by itself when the outlines come and go (`events/outlining.rs`), and
  draws them over the finished window (`draw/outlines.rs`), so nothing in it moves. There is no general system for animations: `view.outlined`
  has one number for each window, and only while it changes the window is drawn 30 times a second. In High Contrast they come and go at once.
- **What an agent wrote has marks, in every app.** They stay until the person goes on. [The marks](marks.md) has the rules.
- **Layout is in logical pixels, drawing in real ones.** `os_core::Display` says how many pixels the screen has, and the scale in percent. Only
  `os_look::Canvas` multiplies by it, and it rounds edges to real pixels, so any scale is sharp. Whoever draws makes the `Display` and tells the OS with
  `Runtime::set_display`. The wish of the person is in `Settings.scale`.
- **Sizes are a theme.** `Theme::sized` (`os-look/src/theme/sized.rs`) makes a theme with larger letters, icons or buttons from `Settings.sizes`. Layout
  and painters ask it, such as `theme.tall(32.)`, and have no lengths of their own.
- **A `List` with an empty id is only for reading.** It keeps the height of its rows, where a list to choose from takes the room that is
  left (`is_tall` in `ui/layout/size.rs`). Two short lists side by side, as on the page of an app in the drawer, start at the same line.
- **A missing letter comes from a font of the computer.** `os-look/src/text/installed.rs` looks for one when no built-in font has it, and never
  before. The script of the letter decides which files are read, not the text.
- **A theme is data.** One [`Skin`](https://github.com/daniprol/salmos/blob/main/crates/os-look/src/skin.rs) for each kind of box in each state, colors, fonts and sizes. A
  JSON file names a theme that it is like, and what is different.

- **An app can tell something, but not as somebody else.** `cmd.notify` becomes a `Notice` with the name and icon of the app, which only the OS writes. Because it needs
  no permission, it is kept quiet: one for each window, three on the screen, and the computer is told again only after ten seconds
  (`os-engine/src/desktop/notices.rs`). It is not stored, and a guest who sees only a part of the desktop doesn't get it.

## For a screen reader

`ui/access/` describes the screen with nodes of [AccessKit](https://accesskit.dev), and `window/access.rs` hands them to the computer. They come from the same boxes as the
picture, so no app has to do anything. As long as no screen reader asks, nothing is described.

- **What only the eye gets has words** (`names.rs`): a tone, a stage, a line that is new or gone, a picture that says something. A widget without a name gets the text before it.
- **The marks of an agent are words at their place** (`marking.rs`). A mark and a node belong together when the middle of one is in the other.
- **There is one keyboard.** `Writer::claim` finds out where it is, in the same order in which the keys go: a question, the window switcher, a menu, a widget, the window.
- **Only the widget with the keyboard says `selected`.** Orca follows each new choice, and would leave the text that somebody writes for a list beside it.
  The others say it in their description.
- **A text must not change when only the caret moves.** Orca then takes the step for a correction and says nothing. So a page has its Markdown signs in every line here, although they are
  hidden on the screen.
- **What a screen reader does is an `Input` like all others** (`Input::Assist`, in `events/assisting.rs`). It leads to the functions of the mouse and the keys, so a question can't be
  answered earlier or by another way.
- **News go through one node** (`news.rs`), and not through each list that grows. Otherwise a window that opens would be read from its first line to its last.
- **AccessKit always gets the whole screen**, and finds out what is new. With only the changes, a screen reader that starts again in that moment would miss the rest.

To hear it on Linux, start SalmOS and then `orca`. With `orca --debug-file=heard.txt`, the lines with `SPEECH OUTPUT` have what it said.

## Themes from others

A theme draws the questions of the OS too. So `ui/shared_themes.rs` refuses one from somebody else when a text or a button in it could not be read. The same
check runs in the tests for all built-in themes.

## Drawing on the processor

`Canvas` puts shapes, letters and pictures on a sheet with `vello_cpu`. There is no graphics card in the way, so a test in a container gets the same picture
as a computer with a screen. So tests can look at real pixels, in every theme and at any
scale.

**Only what changed is drawn.** Whoever draws doesn't have to know what that is. `paint` in `ui/draw/mod.rs` always goes through the whole desktop, and
`Canvas::draw_changes` makes it do that twice:

1. The first time, the canvas draws nothing. It notes a number for how each shape, text and picture looks, and which pixels it can touch (`canvas/changed.rs`).
2. It compares the notes with those of the last picture. What is new, gone or in another order gives up to eight rectangles.
3. The second time, it draws only what touches one of them.

So there is no list of what a click changes, which somebody could forget to write. Instead, there is one rule: **a function of the canvas that draws asks
`changed.wants` first, and gives it everything that its look depends on.** A test does many different things in every theme, and compares the
picture with one from scratch (`ui/tests/changes.rs`).

**A blurred shadow is kept as a picture** (`canvas/shadows.rs`), because it takes a formula for each of its pixels. The picture of a large one has only
the corners and one pixel between them, which is then made longer. So a window can move and grow without a new one.

**The window decides when** (`window/pace.rs`). It draws at most once for each picture of the monitor, and always the last state. It copies only the changed parts
to the screen where the system keeps the last picture, which is X11 and Windows. After that it sleeps until something happens, or until
`Runtime::time_to_tick` says that a timer of an app is due: 16 milliseconds at least and 250 at most.

## Searching

++ctrl+k++ asks `Runtime::search` (`os-engine/src/search/`) with every letter. Names of apps, windows and steps come at once. Files are listed and read on background
threads, and `Runtime::new_found` brings them a moment later. There is no index on the disk: the workspace is read again each time, up to a limit.

## Languages

`os-core/src/language.rs` translates the texts for people. The code has them in English, and `os-core/languages/` has a file for each other language, from the
English text to the translated one. `tr` translates a text, and `tr_with` one with values in it. A test finds every text that is marked like this, and
fails when a language has no words for it. Texts for models, developers and the log stay in English.

## The demo in a web page

`os-web` compiles the engine and `ui` for a browser. It has no threads, so the jobs of `os-engine/src/jobs.rs` run between two frames there, and its files are only in memory. Of
`os-adapters` it uses nothing but `ui`. The answers of its agent were recorded.

## Look at your change

```bash
cargo run --no-default-features -- --headless --run 'open notes' --run tree
cargo run --no-default-features -- --headless --run 'open notes' --run 'screenshot notes.png'
```
