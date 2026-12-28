<img src="docs/images/logo.svg" alt="The SalmOS logo: a salmon in the shape of an S" width="112" height="112">

# SalmOS

![The SalmOS desktop in its first theme, with a Word file, an Excel file and a program open](docs/images/desktop.png)

SalmOS is a desktop where every window is live data: you see widgets, and AI agents read and use the same
widgets, without screenshots. Tell any window what to change, and the agent rewrites the running app while
you watch. No agent deletes a file or runs a command without your yes, and one history takes back
what went wrong.

Its apps work on normal files: **Write** for documents, **Sheets** for tables with formulas and **Code** for programs. They open and save Word
and Excel files, and change only the places that you changed. An agent can work in the same file while you type.

![Sheets with an Excel file, its sheets, a chart and a comment](docs/images/sheets.png)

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
`salmos --brain demo`. `salmos update` [updates it](https://daniprol.github.io/SalmOS/get-started/install/#update-it)
after your yes, and `salmos uninstall` [removes it](https://daniprol.github.io/SalmOS/get-started/install/#remove-it),
with or without your files. You can also [build it yourself](https://daniprol.github.io/SalmOS/get-started/install/#build-it-yourself).

Write a few words in Notes, press <kbd>Ctrl</kbd>+<kbd>Space</kbd> for ideas and <kbd>Enter</kbd> for the first one. Then press
<kbd>Ctrl</kbd>+<kbd>K</kbd> and type `make a timer`.

For Claude, OpenAI or Gemini, choose the agent in Settings and paste your key there. Models on your own computer
[work too](https://daniprol.github.io/SalmOS/get-started/models/).

## Learn more

The documentation is at **[daniprol.github.io/SalmOS](https://daniprol.github.io/SalmOS/)**. Good places to start:

- [A five minute tour](https://daniprol.github.io/SalmOS/get-started/tour/)
- [Documents](https://daniprol.github.io/SalmOS/get-started/write/), [tables](https://daniprol.github.io/SalmOS/get-started/sheets/) and
  [programs](https://daniprol.github.io/SalmOS/get-started/code/): Write, Sheets and Code
- [Get more apps](https://daniprol.github.io/SalmOS/apps/drawer/), such as those of [salmos-apps](https://github.com/daniprol/salmos-apps)
- [Build the demo for a web page](https://daniprol.github.io/SalmOS/get-started/demo/), with recorded answers
- [Browse the web](https://daniprol.github.io/SalmOS/get-started/browser/) with native widgets
- [Read and write mail](https://daniprol.github.io/SalmOS/get-started/mail/) from all your accounts
- [Chat on IRC](https://daniprol.github.io/SalmOS/get-started/chat/) with SalmIRC
- [Write your first app](https://daniprol.github.io/SalmOS/apps/tutorial/), in one Lua file
- [The eleven themes](https://daniprol.github.io/SalmOS/themes/gallery/), from Windows 95 to manga
- [Permissions and safety](https://daniprol.github.io/SalmOS/how-it-works/permissions/), with the limits
- [Why SalmOS](https://daniprol.github.io/SalmOS/how-it-works/why/), [the ideas](https://daniprol.github.io/SalmOS/how-it-works/ideas/)
  behind it, and [the decisions](https://daniprol.github.io/SalmOS/how-it-works/decisions/) with what each one costs
- [Architecture](https://daniprol.github.io/SalmOS/how-it-works/architecture/), the map to read before the code
- [Contributing](CONTRIBUTING.md)

## Status

This is a first version. It is developed on Linux and tested on Linux and Windows.

[MIT license](LICENSE). The fonts and line icons have [their own licenses](crates/os-look/licenses/README.md),
and so do [the dictionaries](crates/os-adapters/dictionaries/licenses/README.md).
