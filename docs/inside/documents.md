# Inside: open documents

*For people who read or change the code. [`Document`](../apps/widgets.md#documentid-path-look) shows it from the side of an app.*

## The idea

An open document is plain data that SalmOS holds, and a **step** changes it. A step names a place, the lines that were there, and the
lines that are there now. Everything else follows from that:

| What | How |
| :-- | :-- |
| Undo | The same step, turned around |
| Two people in one text | A step moves out of the way of the ones that came before it |
| An agent in a file that you have open | It sends steps too, and a step works only while its old lines are still there |
| A long file | The screen gets the lines around the view, never all of them |

An app names a file and shows the widget. It never gets the text, and has no code for typing, saving or undo. This is why the
editor, `apps/code.lua`, is one file of Lua with folders, tabs and searching, and nothing about text.

A table is the same document with another look. A row is a line of a CSV file, and a cell that changes becomes a step for that line. So a
spreadsheet has undo, saving and work with others without any code of its own, and an editor can show the same file beside it.

Everything that somebody does in a table becomes such steps: a new column is a step for each line, and the formulas that follow are in the
same steps. `TableChange` has the words for it, the same for the keyboard, for apps and for agents, and `table/changes.rs` makes the steps before the
gate, so a question shows the rows before and after.

`os.fill` is for the small square and ++ctrl+e++. Lists, formulas and copies become the same steps at once. For different words beside other cells, the agent gets [one quick question](agents.md#three-tiers), and its cells become the steps.

The results of formulas are never in the document. They are derived, like colors, by the port `Calculator`: a second `salmos` program gets the lines and
answers with what the cells show (`os-adapters/src/table/`). It has ten seconds and a limit for memory, because one formula can take minutes. Until it has
answered, the old results stay on the screen beside their rows, and one that comes too late moves along with what was changed since then.

A page of a Markdown file works the same way: `os-core/src/document/markdown.rs` reads which line is a title and which words are bold, and the file has only
the signs. The other look of the same file still shows every sign. In a [Word file](#word-files) there are no signs, so the lines say themselves what they are.

## Files that are no text

A `FileFormat` in `RuntimeConfig` makes lines of the bytes of a file, and new bytes of the lines. The
engine does the rest in `formats.rs`, and keeps what it read in `original.rs`:

- Both run in the background, because they can take a second. The window opens at once and says "Opening…", and typing goes on while a
  file is saved. Whatever looks at files, such as an agent or a shell command, still gets what was typed: it waits for the save.
- `Line.origin` says which line of the file a line was. So the adapter can change the file only where a line is different, and leaves
  everything alone that it doesn't understand.
- **Every save starts from the bytes that were read**, also the tenth one. So a file never gets worse from save to save.
- **A save that would lose something is refused**, with a reason. The file stays as it was, the window says why, and the person can
  go on or undo. It is tried again after the next change.
- When another program changes the file, its version counts, and what was typed and not saved goes into it again. If a line for that is
  gone, the window says so. This is different from a text, where your version stays: nobody can mix two files that only an adapter
  understands.

## Excel files

**A workbook is one document.** It has the lines of all its sheets, one after the other: first the names that formulas can use, then for each
sheet a line with its title and a line for each row. So a new row on one sheet and the formulas that follow on another are one step and one undo, and there is no
second kind of document. A widget shows the rows from one title to the next (`document/sheets.rs`), and counts them from 1.

- `CELL` is between the cells of a row, and `BREAK` stands for a new line in a cell. Neither can be typed.
- `Line.cells` says how the cells look: bold, colors, number formats, large cells. It also has the comments, so they go along with their cells. On the line of a title, it says how wide the columns are.
- **A chart is a name too** (`document/charts.rs`), one line for each series, in the words of Excel: `=SERIES(name, labels, values, 1)`. So it follows new rows and new names of
  sheets like every formula. Nobody writes it back, because `os-xlsx` moves the real chart. `table/charts.rs` puts the numbers of now into it for apps.
- **Reading** (`table/reading.rs`) and **writing** (`table/writing.rs`) run in a second program, `salmos book`, because the file can come from anywhere. `office.rs` starts it, and the one for Word files.
- **Writing finds out by itself what happened.** It compares the lines with those of the original: sheets, rows and columns that came or went, by their `origin`, then looks and cells. From
  that it makes the steps for [`os-xlsx`](outside.md#excel-files). Nothing has to be remembered while the person works, and undo needs nothing special.
- **It reads the new file again.** Only when that gives the lines which the person sees, it is saved. Otherwise the save is refused.
- `table/styling.rs` has the changes that a CSV file has no place for. What `os-xlsx` would refuse for sure, such as words behind a large cell, is refused there at once.
- An agent reads such a file as text (`as_text.rs`). The question before a change shows the same text.

## Word files

**A paragraph is a line**, and so is a row of a table. `Seen.is_rich` says that the lines have their looks themselves: `kind`, `marks`, `list` and `align`.

- **A row** has the kind `Row`, with `CELL` between its cells and `PARAGRAPH` between the paragraphs in one. So typing, undo, copying and finding work in a table without knowing of
  it. `rows.rs` only takes care that the cells stay.
- **A cell knows its column in the file.** `CellLook::Origin` has it in each row. A step that adds or removes columns (`os-core/src/document/columns.rs`) is a change of all rows of
  the table, and with these numbers the file keeps everything about the columns that stay. Rows of a table with merged cells don't have them, so there it is refused.
  Buttons and agents use the words of a spreadsheet for it (`page_tables.rs`): `A1` is the first cell of the table with the caret.
- **What is no text is a letter.** A picture, a note or an equation is one letter that no text has (`objects.rs`). Somebody can move or delete it, and it is always clear which one
  it is. An agent sees `[picture 1]` instead (`plain.rs`), and its steps are read back the same way.
- **Pictures come after the lines** (`os-engine/src/documents/pictures.rs`). `FileFormat.pictures` finds them in a run of its own, so one that is broken or slow keeps no file from
  opening, and until then its name shows. `Seen.pictures` has those of its lines, shared and not copied. On the page, a picture is a letter that is as wide as the picture, and it makes
  its row higher. The PDF asks again, for more pixels.
- **A new picture is one that somebody moves.** `FileFormat.add_picture` gives the bytes of the file with the picture at the end, where no line has it, and its letter. All saves start
  from these bytes then, and the letter goes where the person is. One that isn't in the text when the file is saved leaves it again.
- **A letter means something only in its file.** Each file counts its pictures again, so `ChangeKind::Edited` knows the bytes that its lines came from. Undo refuses to bring back a
  picture from other bytes, because it could be another one.
- **A comment is in the line of its words** (`comments.rs`), with who wrote what and when. So undo, saving and working together know nothing of comments: a change of one is a step
  for its line, which `os-engine/src/documents/commenting.rs` makes before the gate. It also says who writes, because nobody says that themselves. A comment follows its words as the caret does, and a second copy of
  them has none. New ones count from 1,000,000, so they never get the number of one that the document doesn't show. For the screen it is one more mark, and an app gets the list
  with `document_outline`.
- **An agent writes only words.** `fs_ops edit` (`harness/edits.rs`) makes a step of lines without looks. `kept_looks.rs` gives each word its look back: one that
  is still there keeps it, and one that takes the place of another gets the look of that one. A row with too few or too many cells is refused, unless all rows of the table are
  written at once: then it has other columns.
- **Numbers are never in the text.** `lists.rs` counts them again for each picture, from `Line.list`.
- **A look that is chosen before its letters** is a mark without letters at the caret. It becomes a real one with the next key.
- `os-adapters/src/office.rs` starts a second program, `salmos word`, to read, to write and to find pictures. The work is in [`os-docx`](outside.md#word-files).

## Spelling

An app says only `spelling = "es"` in its widget. The rest is in one place for all apps, so the next one that wants it writes the same word.

- **What a word is** (`os-core/src/spelling.rs`): letters with apostrophes and hyphens between them, but no addresses, code, or words with numbers or only capitals.
- **What is known about a word** (`os-engine/src/spelling.rs`): right, wrong, or being looked up. It has nothing about documents. Whoever shows text gives it words with
  `check_words` and asks `wrong_in` for the marks. A word counts as right until there is an answer, and each is looked up once.
- **The documents** (`os-engine/src/documents/spelling.rs`) look up the words that are on the screen after every message, and mark the wrong ones when they are drawn. A mark is never in the document, so it is
  in no file and no PDF. With 1,000 paragraphs of 60 words, both together take 13 ms for each letter that somebody types. The word that somebody writes just now has none. An agent gets the wrong words as `spelled_wrong` with the widget.
- **Suggestions take up to 0.2 seconds**, so they are only made for the word where the person is, in the background. `Seen.word` has them, and the menu of the widget shows them when they come.
- **The person's own words** come with `os.learn_word`, which only the person can send, and are kept in the database.

[The dictionaries](outside.md#dictionaries) are an adapter.

## Where it is

| File | What it does |
| :-- | :-- |
| `os-core/src/document/` | `Line`, `Step`, what a key does to lines, and `Seen`: the part that a widget has |
| `os-core/src/document/cells.rs`, `block.rs`, `put_cells.rs` | A line as cells, and a block of cells that is copied or replaced |
| `os-engine/src/documents/document.rs` | One document, and steps by people who saw an older version |
| `os-engine/src/documents/editing.rs` | The messages and commands that change it |
| `os-engine/src/documents/keeping.rs` | Reading, saving, and what happens when another program changes the file |
| `os-engine/src/documents/formats.rs`, `original.rs`, `os-core/src/document/files.rs` | Files that are no text, and what a document keeps of one |
| `os-core/src/document/sheets.rs`, `looks.rs`, `large.rs` | The sheets of a workbook, how cells look, and cells made of several |
| `os-engine/src/documents/showing.rs` | What a widget gets, and what apps hear |
| `os-engine/src/documents/describing.rs` | What agents learn about the documents of a window, beside its widgets |
| `os-engine/src/documents/table.rs` | What a table has to know about the whole file, such as how wide its columns are |
| `os-core/src/document/table_change.rs`, `os-engine/src/documents/table/` | Rows and columns that come, go, move or go on, and the formulas that follow |
| `os-core/src/document/results.rs`, `os-engine/src/documents/calculating.rs` | The results of formulas, and when they are made |
| `os-core/src/document/words.rs`, `os-engine/src/documents/finding.rs` | Finding words and replacing them. The steps are made before the gate, so a question shows the lines |
| `os-engine/src/documents/comparing.rs` | What is different from another document. It is found again for every picture: 1 ms with 10,000 lines, 23 ms with 150,000 and 50 changes |
| `os-engine/src/documents/tracing.rs` | Undo after others have changed something |
| `os-core/src/document/markdown.rs` | What the signs of Markdown mean on a page |
| `os-core/src/document/style.rs`, `signs.rs` | Making words bold or a line a title. The answer is a step that writes the signs, so undo and everything else work as for a key |
| `os-core/src/document/rich.rs`, `lists.rs`, `rows.rs` | The same without signs, the numbers of lists, and typing in the rows of a table |
| `os-core/src/document/columns.rs`, `os-engine/src/documents/page_tables.rs` | Rows and columns in the tables of a page |
| `os-core/src/document/plain.rs`, `objects.rs`, `pasting.rs` | A Word file as plain words and back, what is no text, and copies with looks |
| `os-core/src/document/comments.rs`, `os-engine/src/documents/commenting.rs` | The comments of a Word file: where they go when the text changes, and what somebody can do with them |
| `os-engine/src/documents/styling.rs`, `exporting.rs` | The commands for styles, for the titles of a document, and for a PDF of it |
| `os-engine/src/documents/pictures.rs`, `os-adapters/src/picture/in_text.rs` | The pictures of a Word file: when they are looked for, and their pixels |
| `os-core/src/spelling.rs`, `os-engine/src/spelling.rs`, `os-engine/src/documents/spelling.rs` | Which words are wrong, and what to do about them |
| `os-adapters/src/ui/print/` | The PDF. It has the same layout as the page on the screen, cut into sheets of paper |
| `os-engine/src/documents/colors.rs`, `languages.rs` | The colors of code. A language is one entry in a table |
| `os-adapters/src/ui/layout/document/` | Which lines show, and where. It starts from the first line that shows |
| `os-adapters/src/ui/events/document/` | Keys and mouse, and what was typed but isn't in the desktop yet |

## The way of a letter

1. The screen makes a step of the key and shows it at once.
2. It sends the step as `os.edit`, with the version that it has seen.
3. The engine makes a command of it, `EditDocument`. The window needs the same permission as for writing the file.
4. If others changed the document since that version, the step moves to where its lines are now. When two people typed in the same line,
   both keep their letters.
5. The step goes into the history. Typing without a pause is one entry there.
6. The widget has a new version, and the screen forgets the steps that are in it.

## Rules

- **The disk is the truth.** What somebody types is saved about a second after the last key, and always before anything else
  happens: before another message, and before a command that looks at files. A document is read again when its file has changed.
  A file that is no text is not saved before every message, only before a command that looks at files.
- **Only what is open is held.** The text leaves the memory when no window needs it: after `cmd.close_document`, or when the window
  closes. A text that can't be saved stays.
- **Nobody's text gets lost.** When another program changed the same lines while you were typing, your text stays, and undo shows the other
  one. When a step doesn't fit any more, it is refused, and nothing is overwritten.
- **An agent reads parts.** `fs_ops` takes `lines`, and its answer says how many lines there are. An edit needs only the lines that it changes.
- **What is derived is never stored.** Colors, titles, bold words, numbers and visible lines come from the text each time.
- **Nothing looks at all lines** for a key or a picture. Whatever you add has to start from the lines around the view. The one exception:
  a table looks for quotes from the start, because a cell can have several lines. With 150,000 rows that takes about a millisecond.
- **What is typed in a cell** is only on that screen until the person leaves the cell, in whatever way. One place knows this:
  `leave_cell` in `events/document/sheet.rs`.
- **A document can be in an agent's copy.** Its path is then `copy-3:/src/main.rs`, and only `place_of` in `keeping.rs` knows where that is.
  Everything else is the same, so there is no second editor for a review. When the person has decided about the copy, the
  document says that it is not open any more.
- **Lines that are gone are not in the text.** The layout has them in a list of their own, `DocumentPart::gone`, so no key and no click
  has to know about them.
- **A style goes one way.** A key, a button and an agent all send the same command, and `with_style` makes a step of it before the gate, so
  a question shows the lines as they will be. It changes only the lines that are selected.
- `os.look` says which lines a screen needs and what is selected. It isn't logged.

## Limits

A file can have 10 MB, or 50 MB when it is no text, and a line 100,000 bytes. The colors know words, texts, numbers and comments of the usual languages, and don't
understand the program. A text without wrapping moves sideways only with the caret, and so does a table. The columns of a table are as wide
as what is in them, up to 40 letters, until the person drags their edge. An Excel file keeps that width, and in a CSV file it is only on this screen.
A copy of more rows than the screen has takes the results of formulas along, not the formulas.
A table is calculated as a whole after each change: 100,000 formulas take about a second, and nothing waits for them.
A line of more than 5000 bytes has no colors and no styles. The columns of a Markdown table are not drawn as a table.
A PDF has only links to web pages. A page of a Word file shows no headers and no fonts of the file, and a justified line stands at the left. A comment about several paragraphs is in the line
where it ends.
All pictures of a document together have 5 million pixels on the screen and 24 million in a PDF, and get less sharp when there are many. Somebody at another computer sees the pictures of
the documents in front, up to 7.5 million pixels, because each change of the desktop has to fit into one packet (`net/light.rs`). No picture turns, and what is transparent is white.
