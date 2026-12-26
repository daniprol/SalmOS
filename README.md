# SalmOS

![The SalmOS desktop in its first theme, with Notes, Files and Terminal open](docs/images/desktop.png)

SalmOS is a desktop where every window is live data: you see widgets, and AI agents read and use the same
widgets, without screenshots. Tell any window what to change, and the agent rewrites the running app while
you watch. Nothing is deleted and no agent runs a command without your yes, and one history takes back
what went wrong.

## Quick start

You need a recent stable [Rust](https://rustup.rs) and a C compiler, on Linux or macOS. On Linux with X11,
also install `libxkbcommon-x11-0`.

```bash
git clone https://github.com/daniprol/salmos
cd salmos
cargo run --release -- --brain demo     # a demo agent, no key needed
```

Write a few words in Notes, wait for the dotted button and press <kbd>Tab</kbd>. Then press
<kbd>Ctrl</kbd>+<kbd>K</kbd> and type `make a timer`.

For Claude, OpenAI or Gemini, choose the agent in Settings and paste your key there. Models on your own computer
[work too](docs/get-started/models.md).

## Learn more

- [A five minute tour](docs/get-started/tour.md)
- [Build the demo for a web page](docs/get-started/demo.md), with recorded answers
- [Browse the web](docs/get-started/browser.md) with native widgets
- [Write your first app](docs/apps/tutorial.md), in one Lua file
- [The ten themes](docs/themes/gallery.md), from Windows 95 to manga
- [Permissions and safety](docs/how-it-works/permissions.md), with the limits
- [Architecture](ARCHITECTURE.md), one page to read before the code
- [Contributing](CONTRIBUTING.md)

To read the documentation as a website, run `uvx zensical serve`.

## Status

This is a first version. It is developed and tested on Linux.

[MIT license](LICENSE). The fonts and line icons have [their own licenses](crates/os-look/licenses/README.md).
