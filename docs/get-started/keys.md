# Keys and mouse

On a Mac, use ++cmd++ instead of ++ctrl++. For the next window, use ++f6++ there.

## Everywhere

| Keys | What they do |
| :-- | :-- |
| ++ctrl+k++ | Open or close the [agent box](../agents/overview.md#ask), where you also [find things](finding.md) |
| ++tab++ | Accept the suggestion of the front window. Without one: go to the next widget |
| ++shift+tab++ | Go to the widget before |
| ++escape++ | Dismiss the suggestion, close the menu, cancel a dialog, or leave the widget |
| ++ctrl+z++ | Undo the last change, in any app |
| ++ctrl+shift+z++ or ++ctrl+y++ | Redo |
| ++ctrl+w++ | Close the front window |
| ++f6++ or ++ctrl+tab++ | Next window |
| ++f10++ | Open the SalmOS menu. Then use the arrows, ++enter++ and ++escape++ |

## In the agent box

| Keys | What they do |
| :-- | :-- |
| ++enter++ | Open what is highlighted, or ask the agent. The word before the key in the box says which |
| ++ctrl+enter++ | Always ask the agent |
| ++shift+enter++ | Start a new line |
| ++up++, ++down++ | Choose from what was found. In the empty box: bring back an earlier or a later request |
| ++backspace++ in the empty box | Ask about the whole desktop, not about the window |
| ++ctrl+z++ | Take back what you wrote. Again: bring it back |
| ++escape++ | Close the box. When it is empty and the agent works: stop the agent |

## On widgets

| Keys | What they do |
| :-- | :-- |
| ++enter++ or ++space++ | Press the button, switch the checkbox, open the drop-down |
| ++enter++ on nothing | Press the main button of the window |
| Arrows | Choose in a list, table, radio group, tabs or drop-down, or move a slider |
| Arrows, ++home++, ++end++ on the pictures in Settings | Go to another theme. ++enter++ chooses it |
| ++enter++ in a list or table | Open the chosen row, like a double click |
| ++page-up++, ++page-down++, ++home++, ++end++ | Move further in a list, or scroll the window |
| ++home++, ++end++ on a slider | Go to the smallest or the largest value |
| Letters and digits | Go to the first empty input, wherever the keyboard is. In a window without one, they press the button with that label, as in Calculator |

## In a text

The usual keys work: arrows, ++home++ and ++end++, with ++shift++ to select and with ++ctrl++ to jump
over words. ++ctrl+a++ selects everything, and ++ctrl+c++, ++ctrl+x++ and ++ctrl+v++ copy, cut and
paste.

Copy and paste also work between SalmOS and your other programs. The agent sees what you copy
[only if you want it](models.md#the-clipboard).

## In the terminal

Type as soon as the window is in front. You don't have to click anywhere.

| Keys | What they do |
| :-- | :-- |
| ++enter++ | Run the line |
| ++up++, ++down++ | Bring back an earlier or a later command |
| ++ctrl+c++ | Stop the command that is running. When none is running: empty the line. When something is selected: copy it |
| ++ctrl+shift+c++ | Copy what is selected |
| ++ctrl+v++ | Paste. Several lines stay on the line until you press ++enter++, so nothing runs before you saw it |
| ++ctrl+l++, or the command `clear` | Empty the window |
| ++page-up++, ++page-down++, or the wheel | Read what is above. Typing goes back to the end |

While a program runs, all of these go to the program, and more, such as ++ctrl+d++, ++ctrl+z++ and ++tab++. Only
++ctrl+v++, ++ctrl+shift+c++, and ++ctrl+c++ with a selection still copy and paste, and ++page-up++ reads what is above
when there is more than fits in the window. ++ctrl+k++, ++f6++, ++ctrl+tab++ and ++f10++ always belong
to SalmOS. More about it: [Use the terminal](terminal.md).

Drag with the mouse to select, and double click to select a word or a path. On a Mac, ++ctrl+c++ and
++ctrl+l++ work as well as ++cmd+c++ and ++cmd+l++.

## Mouse

| Action | What it does |
| :-- | :-- |
| Double click on a desktop icon | Open the app |
| Drag the title bar, or the bottom right corner | Move or resize the window |
| Double click on the title bar | Fill the desktop, or go back |
| Double click in a list or table | Open the row |
| Rest on a button | Show what it does, if it has a tip |
| ++alt++ and click on a widget | [Point at it](../agents/overview.md#point-at-a-widget) for your next request |

## The permission question

A question of the agent waits in the agent box. ++tab++ goes from the input to its buttons, and ++enter++
presses the one that you are on. The question of an app covers the desktop: there ++escape++ and ++enter++
mean **Deny**. Use ++tab++ or the arrows to move to **Allow once**, or to the third button if there is one:
it allows the same thing again without a question. A question ignores you for the first 0.4 seconds, so that
you can't answer one that you had no time to read.
