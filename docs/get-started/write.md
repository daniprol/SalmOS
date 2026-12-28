# Write

**Write** is for letters, reports and plans: text with titles, lists and styles. A document is a Markdown file, which every other
program and every agent can read too, or a [Word file](#word-files).

![Write with a plan for a trip. Its titles are at the left](../images/write.png)

There is nothing to save: a second after the last key, the file is written. ++ctrl+z++ takes back what you did.

| To do this | Do that |
| :-- | :-- |
| Start a document | **New document**, or ++ctrl+n++. **New Word file** makes a `.docx`. Both go into the folder `documents` |
| Open one from elsewhere | A double click in **Files**. Write remembers the last ten |
| Make words bold or italic | Select them and press ++ctrl+b++ or ++ctrl+i++, or use the buttons |
| Make a title | The box at the top, or ++ctrl+1++, ++ctrl+2++ and ++ctrl+3++. The same key makes it a text again |
| Make a list or a quote | The buttons at the top, or write `- `, `1. ` or `> ` at the start of a line. ++enter++ goes on with a list |
| Go to a part of the document | Its title at the left |
| Find and replace words | ++ctrl+f++ and ++ctrl+h++. **Replace all** is one step for undo |
| Correct a word | A right click on one with dots below it. **Add to my words** leaves it as it is, in every document |
| Check the spelling in another language | ++f7++ |
| Give it to somebody | **PDF**, or ++ctrl+p++. The file goes beside the document, and never takes the place of another one |
| Rename or delete it | ++f2++, or a right click. What you delete goes to the [bin](files.md#the-bin) |

## Word files

Write opens the `.docx` and `.docm` files of the workspace, also with a double click in **Files**. Besides everything above, they have
underlined words, lines at the left, in the middle or at the right, lists with levels, and tables.

| To do this | Do that |
| :-- | :-- |
| Underline words | ++ctrl+u++ |
| Move a line of a list in or out | ++tab++ and ++shift+tab++ |
| Begin a new line in the same paragraph | ++shift+enter++ |
| Make a table | The button with the table, and then how many columns. Cells that you copied in Sheets become a table too |
| Go through a table | ++tab++. After the last cell it adds a row |
| Insert a picture | The button with the picture. It lists the pictures of the workspace, and the one that you choose goes where you were writing |
| Insert or delete rows and columns | Click in the table, and then **Table** at the top, or a right click. A new column is like the one beside it, and the table stays as wide |

**SalmOS changes only the paragraphs that you changed**, and leaves everything else as it is. So comments, headers, footnotes, page sizes and pictures are
still there afterwards, also when Write doesn't show them. [Why it works like this](../how-it-works/decisions.md#your-excel-or-word-file-changed-in-place).

- **When something can't be saved without a loss, it isn't saved.** The line at the bottom says why, and your file stays as it was. Press ++ctrl+z++, or
  change something else, and it tries again.
- **What you see is the text, not the page as Word prints it.** It has the letters and colors of SalmOS. Headers, footers, comments and text boxes don't show.
- **Pictures show in the text and in the PDF.** You can move or delete one like a letter. A new one is as large as it is,
  and at most as wide as the text. One that words flow around in Word has a row of its own here.
  Drawings in the formats of Windows (WMF, EMF) and groups of pictures are a name, `[Picture]`, and so are a footnote or an equation.
- **Your changes are not tracked**, even when Word has that switched on for this file. What others have deleted that way doesn't show, and stays.
- **What doesn't work yet:** a picture can't get larger or smaller here, and a Markdown page shows none. One in a narrow cell of a table
  fits here and in the PDF, but another program can cut it off or make the column wider. columns of a table can't get wider, and in a table with merged cells they can't come or go. Files with a signature or a protection are only for reading.
- **When a file doesn't open**, Write says why: it has a password, it is damaged, or it has the format of an Office before 2007 (`.doc`).

## Spelling

Words that are not in the dictionary have dots below them. Write begins with the language of SalmOS, and remembers what you choose for each document.
Everything happens on your computer: no word goes anywhere.

- **English, Spanish, French and Portuguese** are there from the beginning.
- **German, Italian and Galician** have a licence, the GPL, that keeps them out of SalmOS. Write offers to download the dictionary once, and says before how
  large it is, where it comes from and which licence it has. **Not now** means that it doesn't ask again. ++f7++ still has the language.
- **British and American English** are both right, also in one document. The Portuguese is that of Portugal.
- **Not checked** are addresses, code, words in capitals and words with numbers in them. Nothing checks the grammar.

[Who made the dictionaries](https://github.com/daniprol/salmos/blob/main/crates/os-adapters/dictionaries/licenses/README.md), and their licences.

## Good to know

- **The signs of Markdown** show only in the line that you are writing in, such as `**` around bold words.
- **A PDF has selectable text**, links that work, and its titles as bookmarks. The paper is A4, or Letter where people use that.
- **An agent uses the same steps.** Ask it to write a first version, or select some lines and press ++ctrl+k++ to have them changed.
  You see its changes at once, and nothing that you typed gets lost.

A Markdown file can have 10 MB, and a Word file 50 MB. New pictures, page numbers, comments and other fonts are not there yet.

Write is itself one Lua file, [`apps/write.lua`](https://github.com/daniprol/salmos/blob/main/apps/write.lua). You can tell the agent
what you want to have different in it.
