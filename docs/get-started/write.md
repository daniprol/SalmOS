# Write

**Write** is for letters, reports and plans: text with titles, lists and styles. A document is a Markdown file, so every other
program and every agent can read it too. Word files don't open yet.

![Write with a plan for a trip. Its titles are at the left](../images/write.png)

There is nothing to save: a second after the last key, the file is written. ++ctrl+z++ takes back what you did.

| To do this | Do that |
| :-- | :-- |
| Start a document | **New document**, or ++ctrl+n++. It goes into the folder `documents` |
| Open one from elsewhere | A double click in **Files**. Write remembers the last ten |
| Make words bold or italic | Select them and press ++ctrl+b++ or ++ctrl+i++, or use the buttons |
| Make a title | The box at the top, or ++ctrl+1++, ++ctrl+2++ and ++ctrl+3++. The same key makes it a text again |
| Make a list or a quote | The buttons at the top, or write `- `, `1. ` or `> ` at the start of a line. ++enter++ goes on with a list |
| Go to a part of the document | Its title at the left |
| Find and replace words | ++ctrl+f++ and ++ctrl+h++. **Replace all** is one step for undo |
| Give it to somebody | **PDF**, or ++ctrl+p++. The file goes beside the document, and never takes the place of another one |
| Rename or delete it | ++f2++, or a right click. What you delete goes to the [bin](files.md#the-bin) |

- **The signs of Markdown** show only in the line that you are writing in, such as `**` around bold words.
- **A PDF has selectable text**, links that work, and its titles as bookmarks. The paper is A4, or Letter where people use that.
- **An agent uses the same steps.** Ask it to write a first version, or select some lines and press ++ctrl+k++ to have them changed.
  You see its changes at once, and nothing that you typed gets lost.

A file can have 10 MB. Pictures, tables, page numbers, comments and other fonts are not there yet, and nothing checks your spelling.

Write is itself one Lua file, [`apps/write.lua`](https://github.com/daniprol/salmos/blob/main/apps/write.lua). You can tell the agent
what you want to have different in it.
