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

This gets the newest version. For another one, name it: `salmos update 0.2.0`. The
[list of versions](https://github.com/daniprol/salmos/releases) says which there are. Your files and open
windows stay. `salmos upgrade` does the same.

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
    | `--no-questions` | Ask nothing, and do nothing that would need a yes. A script without a terminal gets this by itself |
    | `--uninstall` | Remove SalmOS |

=== "Windows"

    ```powershell
    & ([scriptblock]::Create((irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1))) -NoQuestions
    ```

    | Option | |
    | :-- | :-- |
    | `-Version 0.2.0` | Install this version, and not the newest one |
    | `-NoQuestions` | Ask nothing, and do nothing that would need a yes. A script without a terminal gets this by itself |
    | `-Uninstall` | Remove SalmOS |

## Remove it

=== "Linux"

    ```bash
    sh ~/.local/lib/salmos/install.sh --uninstall
    ```

=== "Windows"

    Open **Settings**, then **Apps**, and remove SalmOS as you remove every other program.

Your files stay, and on Linux the script says where they are. Keys that you entered stay in the keyring of your computer,
unless you removed them in SalmOS first.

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
