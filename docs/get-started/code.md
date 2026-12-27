# Code

**Code** is for programs and all other text files. At the left is the workspace with its folders, and at the right are the open
files in tabs. Texts and code that you open in **Files** open here, `.txt` files in Notes, `.md` files in [Write](write.md), and
tables in [Sheets](sheets.md).

![Code with a folder at the left and a program at the right. The words that were looked for are marked](../images/code.png)

There is nothing to save: a second after the last key, the file is written. ++ctrl+z++ takes back what is in the files, and
never closes one.

| To do this | Do that |
| :-- | :-- |
| Open a file or a folder | One click, or ++enter++ |
| Find words in the file | ++ctrl+f++. ++enter++ and ++f3++ go to the next place, ++shift+f3++ to the one before |
| Replace words | ++ctrl+h++. **Replace all** is one step for undo |
| Find words in all files | Write them at the top left. Each line that has them is in the list |
| Go to a line | ++ctrl+g++ |
| Make a file or a folder | The two buttons at the left of the toolbar. It goes into the folder that is selected |
| Rename or delete something | ++f2++ and ++delete++ in the tree. What you delete goes to the [bin](files.md#the-bin) |
| Close a file | The cross beside the tabs, or ++alt+w++ |
| Work on one project | Right click on its folder, **Show only this folder** |

- **Small letters find both.** `milk` finds `Milk` too. With a capital letter, only exactly these words are found.
- **A CSV file shows as a table**, and a Markdown file can show as a page. The button in the toolbar changes between
  that and the text. It is the same file, so you lose nothing.
- **An agent can work in the same file while you write.** You see its changes at once, and nothing that you typed
  gets lost.
- **What an agent did on a [copy](../agents/copies.md#correct-it-first)** shows between the lines, and you can correct it before you keep
  it.
- Select some lines and press ++ctrl+k++ to ask the agent about them.
- The next time, Code opens with the same files.

A file can have 10 MB. Code shows no mistakes in a program, completes no words and starts no programs: use the
[Terminal](terminal.md) for that, or ask the agent.

Code is itself one Lua file, [`apps/code.lua`](https://github.com/daniprol/salmos/blob/main/apps/code.lua). You can tell the agent
what you want to have different in it.
