# A five minute tour

Start SalmOS with its demo agent, which needs no model and no key:

```bash
salmos --brain demo
```

On a Mac, use ++cmd++ wherever this page says ++ctrl++.

## 1. Write something and take it back

Notes is open. Press the plus, and type a title and a few words. There is nothing to save: a second after
the last key, the note is a file. Open **Files** from the desktop with a double click: your note is in the
folder `notes`.

[Right click](files.md) on it to see what else you can do.

Now press ++ctrl+z++ a few times. Your words go away, and the file with them. There is one history for the
whole desktop, so undo works on whatever happened last, in any app. ++ctrl+shift+z++ brings it all
back.

## 2. Ask for an idea

Type a few words into a note and press ++ctrl+space++. The agent box opens with ideas for what to do next. The demo
has two: *Count the words* and *Make a timer*.

Press ++enter++ for the first one, or ++escape++ to close the box. If you take it, the agent adds a word count
to Notes. It changed the code of the app while you were using it. ++ctrl+z++ removes it.

If nothing happens, your input method may use these keys. ++ctrl+shift+space++ does the same, and on a Mac it is ++cmd+shift+space++.

## 3. Ask for something

Press ++ctrl+k++, or click on **Ask** in the taskbar. The agent box opens. Try these requests, each with
++enter++:

- `make a timer` opens an app that did not exist before.
- `use the windows 95 theme` changes the whole desktop.
- `run date` wants to run a shell command, so SalmOS asks you first:

![A question on a yellow card in the agent box, with the buttons Allow for this request, Allow once and Deny](../images/question.png){ width="420" }

The picture shows the question before a file changes. It waits until you press one of the buttons. No app
and no agent can answer it for you.

The output of the command is in **History**, in the list of events: choose `os.result`. The demo
knows only these few sentences. A real model understands your own words, and answers questions in the box.

The timer is gone when you close it, unless you keep it: open **App drawer** and press **Save**. Read more in [The app drawer](../apps/drawer.md).

The box also finds things. Press ++ctrl+k++, type `cal`, and ++enter++ opens Calculator. More in [Find
things](finding.md).

The box shows which window you ask about. Read more about it in [Working with the
agent](../agents/overview.md).

## 4. Travel in time

Open **History**. It lists every step, with the newest at the top, and shows what the selected one changed.
Move the slider or click a step, and the desktop goes to that moment. **Back to now** brings you back. The last
button of the toolbar shows every event.

## 5. Change the look

Open **Settings**. It shows a small picture of each of the eleven themes. Click on one, and the whole desktop
changes at once.

The page **Display** makes everything larger or smaller, or only the letters, the icons or the buttons. See
[Screen, scale and sizes](display.md).

The page **Appearance** also has the **Language**: English, Spanish, French, Italian, German, Portuguese or Galician. SalmOS starts in
the language of your computer. Your agent answers in it too. The commands and flags of the terminal stay in English.

## Close it

Close the window whenever you like. The next start brings back your windows and your history.

Next: [all keys](keys.md), or [your first app](../apps/tutorial.md).
