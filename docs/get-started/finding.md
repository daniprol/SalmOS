# Find things

Press ++ctrl+k++ and type. The box that asks the agent also finds what you already have:

![The agent box with "tim": the app Timer is highlighted, and the last row asks the agent](../images/found.png)

| It finds | By |
| :-- | :-- |
| Open windows | Their title or the name of the app |
| Apps, also those in your [app drawer](../apps/drawer.md) | Their name or a tag |
| Files and folders | Their name, or a line of their text |
| Steps in the [history](../how-it-works/history.md) | What the step says |

Texts open in Notes, documents (`.md`) in [Write](write.md), code in [Code](code.md), tables in [Sheets](sheets.md), photos and PDFs in the [Viewer](apps.md#viewer), and everything else in Files.

You can leave out letters: `calc` and `clc` both find Calculator. The text of files is searched from
three letters on.

## Open or ask

One row is highlighted, and the box says what ++enter++ does with it: **Open** or **Ask**.

- When you type the beginning of a word in the name of an app, a window or a file, that one is highlighted.
- Otherwise the last row is highlighted, which asks the agent. So "make a timer" is always a request, also
  when a file has these words in it.
- Without an agent, the first thing that was found is highlighted.
- ++up++ and ++down++ choose another row, and a click opens it. ++ctrl+enter++ always asks.

Something that is found later never moves the highlight, so ++enter++ does what you saw.

Your words stay in the box: other people who [share the desktop](../sharing.md) don't see them, and the
agent gets them only when you ask. Guests can't search.

## In Files and History

**Files** has a search in its toolbar, which looks in the open folder and everything below it. **History**
has one for its steps.

Files shows changes that another program makes in the folder by itself. You don't have to reload it.

## What it leaves out

Hidden files, and everything that a `.gitignore` in the workspace names, such as `node_modules`. They are
still in Files when you open their folder. The search reads text files up to 1 MB. It
has no index, so in a very large workspace it looks at 50,000 files and folders and reads 64 MB of text at most.
