# The demo in a web page

SalmOS also runs inside a web page, as a demo. It is the same desktop: the windows, the Lua apps, undo and
all eleven themes. The answers of the agent are recordings.

## Build and open it

You need [Rust](https://rustup.rs), Python 3 and
[Emscripten](https://emscripten.org/docs/getting_started/downloads.html). It is tested with version 7.0.5, on
Linux.

```bash
git clone https://github.com/emscripten-core/emsdk
./emsdk/emsdk install 7.0.5 && ./emsdk/emsdk activate 7.0.5
. ./emsdk/emsdk_env.sh
cd salmos
crates/os-web/build.sh --open
```

Then open <http://localhost:8000>. The files of the page are in `target/demo`. They work on any web server, and
nothing runs on the server. A visitor loads about 4 MB when the server compresses the files, and 10 MB
otherwise.

## What a visitor can do

The buttons above the desktop start one of six examples. Each opens a fresh desktop and types a request, and
the agent changes the running app. Afterwards the desktop belongs to the visitor: they can use what the
agent made, take it back, open other apps, and choose a theme in Settings.

Claude Haiku gave these answers in real runs. The demo repeats its tool calls, and the engine carries them
out like those of a live agent, with the same permissions.

## What is missing

- **A live agent.** Any request without a recording gets the reply that there is no live AI.
- **Terminal, Browser and Viewer.** A web page can't start other programs.
- **Results of formulas.** Sheets shows the formulas themselves.
- **SalmIRC.** A web page can't reach chat networks.
- **Apps from a link.** Importing the code of an app as text works.
- **Scheduled, Activity and Usage.** They would have nothing to show.
- **Your files.** The demo has its own, in memory. Closing the page forgets everything.
- **Some keys.** The web browser keeps a few for itself, such as Ctrl+W and Alt+Tab.

The desktop is one picture in the page, so [screen readers](screen-readers.md) can't read it. They can read SalmOS on your computer. It needs a keyboard and a screen
that is at least 960 pixels wide. On a phone it is small, and you can't type.

## How it works

`crates/os-web` has the same job as `os-bin`, for a web page. Three things are different there:

- There are no threads. A slow job waits in `jobs.rs` and runs between two frames.
- The files are in memory, and so is the history.
- The page and the program exchange three files in that memory: `events`, `picture` and `news`. They are
  described in `crates/os-web/src/page.rs`.

To add an example, record an answer with `--record-brain`, put its tool calls into `crates/os-web/answers`,
and describe the desktop around it in `crates/os-web/src/scenes.rs`.
