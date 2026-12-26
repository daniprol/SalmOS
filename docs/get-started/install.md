# Install and run

SalmOS is a program. It opens in a window beside everything that you have, and doesn't touch the system that
your computer has now.

=== "Linux"

    ```bash
    curl -fsSL https://raw.githubusercontent.com/daniprol/salmos/main/install.sh | sh
    ```

    For computers with an Intel, AMD or ARM processor, and a Linux from 2018 or newer (glibc 2.28). Alpine has
    another C library, so [build it yourself](#build-it-yourself) there.

=== "Windows"

    In PowerShell:

    ```powershell
    irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1 | iex
    ```

    For Windows 10 version 1809 or newer. The program is not signed, so a virus scanner may ask about it.

Then open SalmOS from your menu, or type `salmos` in a terminal.

The script installs it only for you and needs no admin rights. It shows each step, and asks before
it does more, such as adding a missing library on Linux or an icon to your desktop on Windows.
<kbd>Enter</kbd> means yes. It checks the download against its published checksum, and it is short enough to
read before you run it:
[install.sh](https://github.com/daniprol/salmos/blob/main/install.sh),
[install.ps1](https://github.com/daniprol/salmos/blob/main/install.ps1).

The [Browser app](browser.md) also needs Chromium, Chrome, Brave or Edge. Windows has Edge. Elsewhere the app
helps you to install one.

## Where things are

| | Linux | Windows |
| :-- | :-- | :-- |
| Your files, the only ones that apps can touch | `~/SalmOS` | `SalmOS` in your user folder |
| Deleted files, for undo and the [bin](files.md#the-bin) | `~/.SalmOS-trash` | `.SalmOS-trash` in your user folder |
| Open windows, history, your own apps and themes | `~/.local/share/salmos` | `%LOCALAPPDATA%\SalmOS` |
| The program | `~/.local/lib/salmos` | `%LOCALAPPDATA%\Programs\SalmOS` |

All but the program can be somewhere else: see the [command line](../reference/command-line.md).

## Update it

```bash
salmos update
```

This looks for a new version, says which one it found, and asks before it installs it. SalmOS never updates
itself. For another version, name it: `salmos update 0.2.0`. The
[list of versions](https://github.com/daniprol/salmos/releases) says which there are. Your files and open
windows stay. `salmos upgrade` does the same.

`salmos update --yes` installs it without a question, for example in a script. Without `--yes`, and without a
terminal in which you can answer, nothing is changed.

Version 0.2.0 doesn't ask yet: its `salmos update` installs the newest version at once.

The first public build, from 26 December 2026, doesn't know this command yet. Run the install command again
instead.

An older version can't read the open windows and the history of a newer one if their file has changed in
between. It says so and leaves the file alone. To go back all the same, move `salmos.db` away.

On Windows, close SalmOS before you update it.

## Options of the installer

=== "Linux"

    Write them after ` -s -- `:

    ```bash
    curl -fsSL https://raw.githubusercontent.com/daniprol/salmos/main/install.sh | sh -s -- --no-questions
    ```

    | Option | |
    | :-- | :-- |
    | `--version 0.2.0` | Install this version, and not the newest one |
    | `--no-questions` | Ask nothing. It updates at once, and leaves out all that is extra. Without a terminal, a new installation needs no option, but an update needs this one |
    | `--uninstall` | Remove SalmOS, and ask if your files should stay. Without a terminal they stay |
    | `--keep-files` | With `--uninstall`: your files stay, without a question |
    | `--delete-files` | With `--uninstall`: delete your files, without a question |

=== "Windows"

    ```powershell
    & ([scriptblock]::Create((irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1))) -NoQuestions
    ```

    | Option | |
    | :-- | :-- |
    | `-Version 0.2.0` | Install this version, and not the newest one |
    | `-NoQuestions` | Ask nothing. It updates at once, and leaves out all that is extra. Without a terminal, a new installation needs no option, but an update needs this one |
    | `-Uninstall` | Remove SalmOS, and ask if your files should stay. Without a terminal they stay |
    | `-KeepFiles` | With `-Uninstall`: your files stay, without a question |
    | `-DeleteFiles` | With `-Uninstall`: delete your files, without a question |

## Remove it

Close SalmOS, then type:

```bash
salmos uninstall
```

It shows where your files are, and you choose:

- **Keep my files** removes only the program. If you install SalmOS again, it finds them.
- **Delete my files** also deletes your workspace, the bin, the open windows, the history, the copy of your mail,
  your own apps and themes, and the keys that you entered. They can't come back, so it asks you to type
  `delete` first.

<kbd>Enter</kbd> alone changes nothing. In a script, use `salmos uninstall --keep-files` or
`salmos uninstall --delete-files`. Files that you put somewhere else with a flag, such as `--workspace`,
always stay.

On Windows you can also open **Settings**, then **Apps**, and remove SalmOS as you remove every other program.

Version 0.2.0 doesn't know this command yet. On Linux, use `sh ~/.local/lib/salmos/install.sh --uninstall`,
which keeps your files.

## Try the agent without a model

```bash
salmos --brain demo
```

This demo knows a few requests, such as "make a timer". To use a real model, see
[Connect a model](models.md).

## Build it yourself

You need:

- A recent stable [Rust](https://rustup.rs). If you have an old one, run `rustup update stable`.
- A C compiler, because Lua and SQLite are compiled into the program. On Debian and Ubuntu that is
  `sudo apt install build-essential`. On macOS it is `xcode-select --install`, and on Windows the
  [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/), which
  Rust's installer offers you.
- On Linux with X11, one library that many minimal systems lack:
  `sudo apt install libxkbcommon-x11-0`.
- Only for the [Browser app](browser.md): Chromium, Chrome, Brave or Edge. Windows has Edge.

SalmOS is developed on Linux, and its tests also run on Windows. It needs Windows 10 version 1809 or newer.
Nobody has tried macOS yet.

Then:

```bash
git clone https://github.com/daniprol/salmos
cd salmos
cargo run --release
```

The first build takes a few minutes. After that you see the desktop with a note open.

Start it from the folder of the repository, because it looks for these folders next to you:

| Path | What it is |
| :-- | :-- |
| `workspace/` | Your files. The only folder that apps can touch |
| `.workspace-trash/` | Deleted files, for undo. It is always next to the workspace |
| `apps/` | The Lua apps |
| `themes/` | Your own themes, if you make some |
| `.salmos/salmos.db` | Open windows, history and all events |
| `.salmos/salmos.mail.db` | The copy of your [mail](mail.md), if you connected a mailbox |

Each of them can be somewhere else: see the [command line](../reference/command-line.md).

## Without a screen

On a server there may be no display and no display libraries. Leave the window out of the program,
and use it as text:

```bash
cargo run --no-default-features -- --headless
```

Type `help` to see [the commands](../reference/headless.md).

## Start again from zero

Close SalmOS and delete the folder with the open windows and the history, or `.salmos` if you started it from
the repository. Your files stay.
