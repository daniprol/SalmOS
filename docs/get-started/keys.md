# Keys and mouse

++f1++ shows all keys on the screen. On a Mac, use ++cmd++ instead of ++ctrl++, and ++option++ instead of
++alt++.

Everything here also works [with a screen reader](screen-readers.md).

## Shortcuts

These work everywhere, and you can [change all of them](#change-the-shortcuts).

| What it does | Keys |
| :-- | :-- |
| Switch windows | ++alt+tab++, ++ctrl+tab++, ++f6++ |
| Switch windows, backwards | ++alt+shift+tab++, ++ctrl+shift+tab++ |
| Window to the left half | ++alt+left++ |
| Window to the right half | ++alt+right++ |
| Fill the desktop, or go back | ++alt+up++ |
| Minimize the window | ++alt+down++ |
| Close the window | ++ctrl+w++ |
| Show the desktop, or go back | ++ctrl+shift+d++ |
| Full screen, or go back | ++f11++ |
| Make everything larger | ++ctrl+plus++, ++ctrl+shift+plus++, ++ctrl+equal++ |
| Make everything smaller | ++ctrl+minus++ |
| The size that suits the screen | ++ctrl+0++ |
| Ask the agent, or find something | ++ctrl+k++ |
| Suggest what to do next | ++ctrl+space++, ++ctrl+shift+space++ |
| Stop the agent | ++ctrl+shift+x++ |
| Open the SalmOS menu | ++f10++ |
| Open App drawer | ++ctrl+shift+a++ |
| Open Files | ++ctrl+shift+f++ |
| Open Terminal | ++ctrl+shift+t++ |
| Open History | ++ctrl+shift+h++ |
| Open Mail | ++ctrl+shift+m++ |
| Open SalmIRC | ++ctrl+shift+i++ |
| Open Settings | ++ctrl+comma++ |
| Show all shortcuts | ++f1++ |
| Undo the last change, in any app | ++ctrl+z++ |
| Redo | ++ctrl+shift+z++, ++ctrl+y++ |

**Switching windows:** hold ++alt++ or ++ctrl++ and press ++tab++ until the right window is chosen. Then let go.
The arrows and the mouse choose too, and ++escape++ stops. ++f6++ goes to the next window at once.

**Suggestions:** the agent box opens with up to three [ideas](../agents/overview.md#suggestions) for the window, or for the text that you selected. The arrows and
++enter++ choose one. Some input methods use ++ctrl+space++ to switch languages, so there is a second combination. On a Mac only
that one works, as ++cmd+shift+space++, because the system needs the other.

**Stopping the agent:** the keys stop the requests about the window in front. When there are none, they stop the
only other conversation that goes on. When there are several, the Agents app opens and you choose.

**Full screen** hides the desktop around SalmOS. ++f11++ always leads back, also while a program runs or a
question is open, and so does the button next to **Ask**.

!!! note "Keys that SalmOS does not get"
    The desktop around SalmOS comes first. GNOME, KDE and Windows use ++alt+tab++ and the Windows key
    themselves, also in full screen. Use ++ctrl+tab++ there: it does the same.

These have one meaning and stay as they are:

| Keys | What they do |
| :-- | :-- |
| ++tab++ | Go to the next widget. In the list of Mail: do [the next step](mail.md#go-through-your-letters) of the selected letter, if it has one |
| ++shift+tab++ | Go to the widget before |
| ++escape++ | Close the menu or the agent box, cancel a dialog, or leave the widget |

## Chinese, Japanese and other input methods

The input method of your computer works in every text. What you have not finished yet shows at the caret with a line below it,
and becomes part of the text when you choose a word.

## Change the shortcuts

Open **Settings**, **Shortcuts**, or choose **Keyboard shortcuts** in the SalmOS menu.

![The page Shortcuts in Settings. One row waits for new keys](../images/shortcuts.png)

- Click on the keys of a row and press the new ones. ++backspace++ leaves the row without keys, ++escape++
  changes nothing.
- When something else has these keys, the page says what. **Use it here** takes them away from there.
- **Reset** gives a row its usual keys again, and **Reset all** does it for everything.

You can also add shortcuts of your own:

- **Any app**, also one from your [app drawer](../apps/drawer.md): choose it below **Apps**.
- **A request to the agent**, such as `tidy up my windows`: write it below **Agent**. The keys then do the same as
  typing it in the [agent box](../agents/overview.md#ask): it is about the window in front, it shows in the box, and the
  agent asks you the same questions.

A shortcut needs ++ctrl++, ++alt++ or the Windows key, or it is one of the keys ++f1++ to ++f12++. The keys for
writing text, such as ++ctrl+c++, can't be used, and neither can ++ctrl+alt++ with a letter, because many
keyboards type characters such as `@` with it.

Only you can change shortcuts. The agent may propose one for an action or an app when you ask for it, and
then a question shows you the keys. It can never propose a saved request.

## In the agent box

| Keys | What they do |
| :-- | :-- |
| ++enter++ | Open what is highlighted, or ask the agent. The word before the key in the box says which |
| ++ctrl+enter++ | Always ask the agent |
| ++shift+enter++ | Start a new line |
| ++up++, ++down++ | Choose from what was found, or the mode. In the empty box: bring back an earlier or a later request |
| ++backspace++ in the empty box | Ask about the whole desktop, not about the window |
| ++ctrl+z++ | Take back what you wrote. Again: bring it back |
| ++escape++ | Close the box. When it is empty and the agent works on what the box is about: stop the agent |

## On widgets

| Keys | What they do |
| :-- | :-- |
| ++enter++ or ++space++ | Press the button, switch the checkbox, open the drop-down |
| ++enter++ on nothing | Press the main button of the window |
| Arrows | Choose in a list, table, radio group, tabs or drop-down, or move a slider |
| Arrows, ++home++, ++end++ on the pictures in Settings | Go to another theme. ++enter++ chooses it |
| ++enter++ in a list or table | Open the chosen row, like a double click |
| ++shift++ with the arrows, ++ctrl+a++ | Select several rows, where that is possible, such as in [Files](files.md). ++escape++ selects none |
| ++shift+f10++, or the Menu key | Open the menu of a right click |
| ++page-up++, ++page-down++, ++home++, ++end++ | Move further in a list, or scroll the window |
| ++home++, ++end++ on a slider | Go to the smallest or the largest value |
| Letters and digits | Go to the first empty input, wherever the keyboard is. In a window without one, they press the button with that label, as in Calculator |

## In a text

The usual keys work: arrows, ++home++ and ++end++, with ++shift++ to select and with ++ctrl++ to jump
over words. ++ctrl+a++ selects everything, and ++ctrl+c++, ++ctrl+x++ and ++ctrl+v++ copy, cut and
paste.

Copy and paste also work between SalmOS and your other programs. The agent sees what you copy
[only if you want it](models.md#the-clipboard).

In [Code](code.md) there are more: ++ctrl+f++ finds words, ++f3++ goes to the next ones, ++ctrl+h++ replaces them, ++ctrl+g++ goes to a
line, ++ctrl+n++ makes a file and ++alt+w++ closes one.

In [Write](write.md), ++ctrl+b++ makes words bold and ++ctrl+i++ italic, ++ctrl+1++ to ++ctrl+3++ make titles, ++f7++ chooses the
language of the spelling, and ++ctrl+p++ makes a PDF. In a [Word file](write.md#word-files), ++ctrl+u++ underlines them and ++tab++ goes through the cells of a table.

## In a table

| Keys | What they do |
| :-- | :-- |
| Letters, digits, `=` | Write in the cell, and take the place of what was there |
| ++f2++, or a double click | Change what is there |
| ++enter++, ++tab++ | Go down or to the right. With ++shift++ up or to the left |
| ++escape++ | Leave the cell as it was |
| Arrows | Go to another cell. With ++shift++ they select, and with ++ctrl++ they go to the edge |
| ++ctrl+d++, ++ctrl+r++ | Fill the selected cells down, or to the right |
| ++ctrl+e++ | [Fill the rest of the column](sheets.md#fill-the-rest-of-a-column) like the cells that are there |
| ++delete++ | Empty the selected cells |
| ++ctrl+c++, ++ctrl+x++, ++ctrl+v++ | Also work with cells of other spreadsheets. Formulas move along |
| ++ctrl+b++, ++ctrl+i++, ++ctrl+u++ | Bold, italic and underlined, in an Excel file |
| ++alt+equal++ | In [Sheets](sheets.md): the sum of what is selected |
| ++ctrl+f++, ++f3++, ++ctrl+h++ | In Sheets: find words, go to the next ones, and replace them |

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
| The command `exit` | Close the window |
| ++page-up++, ++page-down++, or the wheel | Read what is above. Typing goes back to the end |

While a program runs, all of these go to the program, and more, such as ++ctrl+d++, ++ctrl+z++ and ++tab++. Only
++ctrl+v++, ++ctrl+shift+c++, and ++ctrl+c++ with a selection still copy and paste, and ++page-up++ reads what is above
when there is more than fits in the window. These shortcuts still belong to SalmOS: ++ctrl+k++, ++f11++, and those
with ++alt++, with ++ctrl+shift++ or with ++ctrl+tab++. More about it: [Use the terminal](terminal.md).

Drag with the mouse to select, and double click to select a word or a path. On a Mac, ++ctrl+c++ and
++ctrl+l++ work as well as ++cmd+c++ and ++cmd+l++.

## Mouse

| Action | What it does |
| :-- | :-- |
| Right click | Show [what you can do](files.md#right-click) with it. The keys beside the entries work without the menu too |
| ++ctrl++ or ++shift++ and click on a row | Select several |
| Drag selected files | Move them to the folder where you let go |
| Double click on a desktop icon | Open the app or the file |
| Drag a desktop icon | Move it to another place |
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
