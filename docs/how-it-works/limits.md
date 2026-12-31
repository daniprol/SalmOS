# What it can't do yet

*A short and honest list, for version 0.8.0.*

## What it can't do

| | |
| :-- | :-- |
| **Confine commands outside of Linux** | On Windows, macOS and a Linux before 5.19, a command that you allow can do everything that you can. The question says so |
| **Connect two homes by itself** | [Sharing](../sharing.md) needs the same network, a VPN or an open port |
| **Stay there when the computer is off** | A shared window lives on one computer. There is no copy anywhere else |
| **Use the programs that you have** | Only what is a window of SalmOS is there for its agents |
| **Show everything in an Excel file** | Pictures and pivot tables stay in the file, but [you don't see them](../get-started/sheets.md#your-excel-files), and charts are simple ones |
| **Show a Word file as Word does** | Write shows the text, its styles, tables, pictures and comments. The rest [stays in the file](../get-started/write.md#word-files) |
| **Check your spelling everywhere** | [Write](../get-started/write.md#spelling) does it in seven languages. Notes, Mail and the other apps don't yet, and nothing checks grammar |
| **Show long notes fast** | From about 500,000 letters, Notes needs a moment for each one. Code and Write don't |
| **Read everything aloud** | [Screen readers](../get-started/screen-readers.md#what-doesnt-work-well-yet) get every app, but tables only as rows, and documents without their headings |
| **Draw freely** | No games, no photo editor, no video |
| **Take a dropped file on Wayland** | Copy it and press ++ctrl+v++, which [does the same](../get-started/files.md#bring-files-in) |
| **Give a file to another computer** by dropping it | A window that shows another computer takes no files from this one, and neither does the demo in a web page |
| **Let Codex or Claude Code work on macOS or Windows** | Only Linux can [keep them in a copy](../agents/other-agents.md) |
| **Sort a table with a click** on its header | An app can offer a `Select` for the order |
| **Undo what left the computer** | A sent letter, a comment on GitHub, an upload |
| **Undo your own commands** | What you do in Terminal yourself isn't in the history. What a command of the agent does to your files is |
| **Keep a very long history** | About the latest 1,000 changes and 2,000 events |
| **Hide the history** | It isn't encrypted on the disk |
| **Know your contacts on all your computers** | People that you know are on one of them |
| **Review a compiled app** | Your agent reads [the code of apps in Lua](../apps/drawer.md#a-review-by-your-agent). Nobody can read a program |
| **Publish the apps of an organization** | A repository in Agora has to belong to the account that publishes it |
| **Show missing languages** | It speaks seven. The [documentation](../index.md) and the command line are in English |

[Permissions and safety](permissions.md#the-limits-honestly) has the limits that are about safety, in detail.

## What nobody has tried enough

Automatic tests run on Linux and on Windows. The following needs people, and had few or none:

- **macOS.** Parts of the code are written for it. There is no download, and nobody has tested it.
- **Windows, used by hand** for more than a short time. The program isn't signed, so Windows may warn you about it.
- **Screen readers.** Orca on Linux with X11 reads SalmOS, and we listened to it. Nobody who uses one every day has tried it, and nobody has listened on Windows, macOS
  or Wayland.
- **Two physical computers.** Sharing and devices were tried between two networks inside of one computer.
- **Dropping files on Windows.** It was tried by hand on Linux with X11 only.
- **Real monitors.** How fast SalmOS draws was measured on Linux, on a screen that exists only in memory.
- **Letters in a window for a goal** with a real mailbox. We used a mail server of our own.
- **Real models with everything.** Many requests and whole apps were made with a small model. Newer parts, such as three attempts at once, or agents
  of two people that ask each other, were only tried with prepared answers.
- **Excel and Word themselves.** Files that Sheets and Write saved were opened again with LibreOffice and other libraries, not with the programs of Microsoft.
- **Codex and Claude Code inside of SalmOS.** Codex was tried with a small model and a few requests, Claude Code only with prepared answers of a model. Nobody has tried
  Codex with a plan.
- **Agents outside of SalmOS.** Codex was tried with a small model and a few requests, Claude Code only with prepared answers of a model. Nobody has tried it on macOS or Windows.
- **Skills written for other agents.** SalmOS reads their format, but some expect tools that only the other agent has.
- **Reviews of apps** by your agent. They were tried with two apps, and one of these tried to fool the reader.
- **Input methods**, such as those for Chinese and Japanese, outside of Linux with X11.
- **Cloud Status with a real account** of Cloudflare.
- **Signing in at a real service** that you added, such as Notion or Linear. That, and keys, were tried with a server of our own. Programs were tried with real ones.
- **Publishing an app** from a real repository. [Agora](../apps/drawer.md#agora) is still empty.
- **The translations.** No native speaker has read them all.
- **Many people on the online server** at the same time.

If you try one of these, a [note about what happened](https://github.com/daniprol/salmos/issues) helps a lot.

## What is left out on purpose

These are not forgotten. [The decisions](decisions.md) have the reasons.

- Agents that start by themselves, without a request, a [scheduled task](../get-started/apps.md#scheduled) or [a work](../agents/long-work.md) of yours.
- Agents that send mail, install apps or answer questions of SalmOS.
- A free canvas for apps.
- Merging two living desktops into one.
- Updates that install themselves.
- Stars and reviews of people for apps.
- Accounts with a password.

## What could come

Nothing here is promised.

- Confined commands on Windows and macOS.
- A way to connect two homes, encrypted from end to end.
- A lighter engine for web pages, when one is ready.
- An image that starts a computer directly into SalmOS.
