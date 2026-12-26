# SalmOS

![The SalmOS desktop in its first theme, with Notes, Files and Terminal open](docs/images/desktop.png)

SalmOS is a desktop where every window is live data: you see widgets, and AI agents read and use the same
widgets, without screenshots. Tell any window what to change, and the agent rewrites the running app while
you watch. Nothing is deleted and no agent runs a command without your yes, and one history takes back
what went wrong.

## Quick start

SalmOS is a program. It opens in a window beside everything that you have, and changes nothing else.

On Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/daniprol/salmos/main/install.sh | sh
```

On Windows 10 or 11, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1 | iex
```

Then open SalmOS from your menu. To try it with a small demo agent, which needs no key, start it with
`salmos --brain demo`. `salmos update` [updates it](docs/get-started/install.md#update-it).
[Removing it](docs/get-started/install.md#remove-it) keeps your files. You can also [build it yourself](docs/get-started/install.md#build-it-yourself).

Write a few words in Notes, wait for the dotted button and press <kbd>Tab</kbd>. Then press
<kbd>Ctrl</kbd>+<kbd>K</kbd> and type `make a timer`.

For Claude, OpenAI or Gemini, choose the agent in Settings and paste your key there. Models on your own computer
[work too](docs/get-started/models.md).

## Learn more

- [A five minute tour](docs/get-started/tour.md)
- [Build the demo for a web page](docs/get-started/demo.md), with recorded answers
- [Browse the web](docs/get-started/browser.md) with native widgets
- [Read and write mail](docs/get-started/mail.md) from all your accounts
- [Chat on IRC](docs/get-started/chat.md) with SalmIRC
- [Write your first app](docs/apps/tutorial.md), in one Lua file
- [The ten themes](docs/themes/gallery.md), from Windows 95 to manga
- [Permissions and safety](docs/how-it-works/permissions.md), with the limits
- [Architecture](ARCHITECTURE.md), one page to read before the code
- [Contributing](CONTRIBUTING.md)

All of the documentation is at [daniprol.github.io/SalmOS](https://daniprol.github.io/SalmOS/).

## Status

This is a first version. It is developed on Linux and tested on Linux and Windows.

[MIT license](LICENSE). The fonts and line icons have [their own licenses](crates/os-look/licenses/README.md).
