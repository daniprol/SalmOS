# A five minute tour

Start SalmOS with its demo agent, which needs no model and no key:

```bash
cargo run --release -- --brain demo
```

On a Mac, use ++cmd++ wherever this page says ++ctrl++.

## 1. Write something and take it back

Notes is open. Press the plus, and type a title and a few words. There is nothing to save: a second after
the last key, the note is a file. Open **Files** from the desktop with a double click: your note is in the
folder `notes`.

Now press ++ctrl+z++ a few times. Your words go away, and the file with them. There is one history for the
whole desktop, so undo works on whatever happened last, in any app. ++ctrl+shift+z++ brings it all
back.

## 2. Accept a suggestion

Type at least five words into a note and wait a moment. A dotted button appears:

![Notes with the dotted button "Count the words"](../images/suggestion.png)

Press ++tab++ to accept it, or ++escape++ to send it away. If you accept, the agent adds a word count
to Notes. It changed the code of the app while you were using it. ++ctrl+z++ removes it.

## 3. Ask for something

Press ++ctrl+k++. The cursor goes to the line at the bottom of the window, the magic bar. Try these
requests, each with ++enter++:

- `make a timer` opens an app that did not exist before.
- `use the windows 95 theme` changes the whole desktop.
- `run date` wants to run a shell command, so SalmOS asks you first:

![The permission question, with the buttons Deny and Allow once](../images/permission.png){ width="420" }

The picture shows the question for a delete. **Deny** is chosen until you move, so pressing
++enter++ by accident only says no. No app and no agent can answer this question for you.

The output of the command is in **History**, on the tab *Events*: choose `os.result`. The demo
knows only these few sentences. A real model understands your own words and can show its answer in a
window.

Nothing open? Press ++ctrl+k++ all the same, or click on *Ask the agent* at the bottom of the empty
desktop. ++ctrl+shift+k++ opens this line above your windows, for wishes that are about none of them.

## 4. Travel in time

Open **History**. The first tab lists every change, with the newest at the top: when it was, who did it
and what it was. Click one, and the desktop goes back to that moment. The second tab lists every event.

## 5. Change the look

Open **Settings**. It shows a small picture of each of the 17 looks. Click on one, and the whole desktop
changes at once.

## Close it

Close the window whenever you like. The next start brings back your windows and your history.

Next: [all keys](keys.md), or [your first app](../apps/tutorial.md).
