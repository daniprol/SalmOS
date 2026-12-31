# With a screen reader

SalmOS tells the screen reader of your computer what is on its screen: Orca on Linux, NVDA, JAWS or Narrator on Windows, VoiceOver on a Mac. There
is nothing to turn on. Start the screen reader before or after SalmOS.

It works in every app, also in those that an agent or somebody else made, because SalmOS takes it from the widgets of the window and not from the app.

!!! warning "Nobody who uses a screen reader every day has tried it"
    We listened to Orca on Linux, with X11, and used the apps with keys only. Windows, macOS and Wayland have the same code from us, but nobody has
    listened there. If you use a screen reader, [tell us what gets in your way](https://github.com/daniprol/salmos/issues). That counts more than all that we can check.

## Find your way

| Keys | Where they lead |
| :-- | :-- |
| ++ctrl+k++ | The agent box. Type the name of an app, a file or a window, and press ++enter++. ++up++ and ++down++ read what was found |
| ++tab++, ++shift+tab++ | From widget to widget in the window |
| ++ctrl+tab++ | Another window |
| ++f10++ | The menu with all apps |
| ++shift+f10++ | What you can do with the thing that you are on |
| ++f1++ | All shortcuts |

[Keys and mouse](keys.md) has the rest. The review keys of your screen reader also find what ++tab++ leaves out: texts, the buttons in the title of a window,
the taskbar and the icons on the desktop.

## What you hear

- **Lists and tables** say the row, and which one of how many it is. A table says the name of the column before each value: `Rent, Amount 500`.
- **Sheets** says the cell and what is in it: `B2: 500`.
- **Texts** can be read by letter, word and line, in Notes, Write, Code and all inputs. In a Markdown file you hear its signs, such as `**`.
- **Colors and signs** are words: a button that deletes something, a letter with a star, a line that an agent took away.
- **What an agent did** is said after a cell, a row or a field: `new`, or what was there before. Where it wasn't sure, you hear why.
- **A chart** says its numbers, one after the other.

Some things are said although your keyboard is somewhere else: the answer of the agent and its questions, a notice of an app, what a command wrote in the terminal, a new line in a chat, an error in the window in front, and what happens with rows that you [paste or drag into another app](files.md): `Add 2 entries, Bills · without Phone`.

**Questions of SalmOS** take the keyboard, and it is on **Deny**. As for everybody else, an answer in the first moment doesn't count.

## What doesn't work well yet

- **Tables are lists of rows.** You can't go from cell to cell in one, except in Sheets.
- **Headings inside a document** are lines like all others.
- **Files with more than 1,000 lines** have only the lines around the screen. Go on with the arrow keys, and the next ones come.
- **Pictures of web pages.** The Browser app can show a page as text. The picture itself says nothing.
- **Links in a chat**, and the line between two sides of a window, can't be reached with keys.
- **A program that fills the terminal**, such as an editor, can be read, but it doesn't say what changes.
- **The [demo in a web page](demo.md)** is one picture.

## For those who make apps

You get all of it without a line of code. It is as good as your words, so give each button a `label` or a `tip`, and put a text before an input, a list or a slider: the text becomes its name. A [`FormField`](../apps/widgets.md) does that too.

This shows what a screen reader gets:

```bash
salmos --headless --run 'open notes' --run hear
```
