# Sheets

**Sheets** is for tables with formulas. It opens the Excel and CSV files of the workspace, also from **Files**.

![Sheets with an Excel file. A tab for each sheet is above the cells, the charts of the file are at the right, and the comment of the selected cell is below](../images/sheets.png)

There is nothing to save: a second after the last key, the file is written. ++ctrl+z++ takes back what you did.

| To do this | Do that |
| :-- | :-- |
| Write in a cell | Select it and type. ++enter++ goes down, ++tab++ to the right, and ++escape++ leaves the cell as it was |
| Change what is in it | ++f2++, a double click, or the line above the table |
| Write a formula | Start with `=`, as in `=SUM(B2:B9)`. While you write it, click a cell, or drag over several, to put their names in |
| Sum some numbers | Select them and press **Σ**. The sum goes below them, or beside them when they are in one row |
| Go on with a list, a formula or `1, 2, 3` | Drag the small square at the corner of the selection. ++ctrl+d++ fills down and ++ctrl+r++ to the right |
| Fill the rest of a column | Write a few by hand and press ++ctrl+e++. [More about it](#fill-the-rest-of-a-column) |
| Insert or delete rows and columns | **Insert** and **Delete** at the top, or a right click. As many come or go as you have selected |
| Sort | **A→Z** or **Z→A**. It sorts by the column that you are in. The names of the columns stay at the top, and what comes after an empty row stays where it is, such as the sums. With a block of cells selected, only these change their places |
| Make a column wider | Drag the line after its letter. A double click there makes it fit |
| See a chart | Select numbers and press the chart button. The first column gives the names |
| Find words, or put others in their place | ++ctrl+f++ and ++ctrl+h++. It looks in all sheets, at what you typed and at what formulas show. Only what is typed can be replaced |
| Try numbers | Select one and press the button after the line above the table. The slider goes from nothing to twice the number, and all formulas and charts follow when you let it go |
| Make text bold, italic or underlined | ++ctrl+b++, ++ctrl+i++ or ++ctrl+u++, or the buttons |
| Give cells a colour, or show numbers as money, percent or dates | **Fill**, **Letters** and **Numbers** |
| Make one large cell of several | **Cells** |
| See another sheet | Its tab above the table |
| Read a comment | Select a cell with a colored corner. The words are below the table |
| Make or delete a sheet, or give one another name | Right click in the table |

The last six are for Excel files. A CSV file has only one sheet, and no place for looks.

- **Formulas follow.** When you insert a row, sort or delete, every formula still means the same cells. What it needed and is gone
  shows as `#REF!`.
- **The names of functions are in English**, as in Excel files: `SUM`, `AVERAGE`, `IF`, `VLOOKUP`. A comma is between their arguments. About 500
  are there. [IronCalc](https://www.ironcalc.com) works them out.
- **In a CSV file is the formula, not its result.** Other programs that open the file as a table calculate it again. A program that only reads the
  text sees `=SUM(B2:B9)`.
- **Below the table** you see what the selected numbers come to: sum, average, count, smallest and largest.
- **An agent uses the same steps.** Ask it for a new column or for a table of your receipts. When it wants to change a file of yours, you see
  the rows before and after, unless you [chose otherwise](../agents/modes.md).

A CSV file can have 10 MB, and an Excel file 50 MB. In a CSV file, the width of a column that you dragged is only for this window.

## Fill the rest of a column

Write the first cells of a column yourself, such as the groups of three payments. Then press ++ctrl+e++, or select them and drag the small square down. The rest is filled in the same way:

![Sheets with payments. The groups of the first three are from the person, and the others have a green edge. One is orange, because the shop sells food and tools](../images/fill.png)

- **++ctrl+e++ fills only empty cells**, in the column that you are in, as far as the table goes. With some cells selected, only these. The name of the column is enough when it says what belongs there, such as *Country*
  beside a list of cities. A right click in the table offers the same.
- **The small square fills what you drag over.** Numbers, dates and formulas go on at once, and one cell or the same word is copied, all without an agent. Only different words beside
  other cells go to the [agent](../agents/overview.md). **Copy the cells instead** below its answer repeats them.
- **You see the new cells before they are there**, unless the [mode](../agents/modes.md) says otherwise. Afterwards they have [marks](../agents/marks.md), and those that the agent wasn't sure about are orange. What it can't know stays
  empty. ++ctrl+z++ takes back all of them at once.
- **For sums, write a formula.** The agent never writes one here, and a number from it is a guess from your examples. ++ctrl+e++ goes on with your formula in the empty cells.
- It fills up to 400 rows at a time, and the answer says how many are left. Ten rows take a few seconds, and 300 about 40. [How often it was right](../agents/tests.md#fill-the-rest-of-a-column).

## Your Excel files

SalmOS changes only the places of the file that you changed, and leaves everything else as it is. So a picture or a pivot table is still there
afterwards, although Sheets doesn't show it. [Why it works like this](../how-it-works/decisions.md#your-excel-or-word-file-changed-in-place).

- **When something can't be saved without a loss, it isn't saved.** The line at the bottom says why, and your file stays as it was. Press ++ctrl+z++, or change
  something else, and it tries again. This happens with new rows in the middle of a pivot table, for example.
- **Formulas follow in the whole file.** A new row on one sheet also moves the formulas on the others, and the names, tables and charts.
- **The charts of a sheet are beside it**, with the numbers of now. They are simple: bars or a line for each series, also where the file has a pie or an area. A new kind of
  Excel, such as a waterfall, doesn't show. A right click in the table hides them.
- **Comments are only for reading.** They go along with their cell, and an answer is a line below.
- **When you delete a sheet**, formulas about it show `#REF!`, as in Excel. It is refused when there is a pivot table on it or a macro in the file.
- **What you don't see:** pictures, pivot tables, colours that come from rules, and the stripes of tables. Hidden rows show like all
  others, rows have one height, and the first rows don't stay at the top when you scroll.
- **What doesn't work yet:** to move a sheet, to write a comment, to put a chart into the file, and new formulas that fill several cells, such as `FILTER`. Files with a password or a
  signature don't open, and those that count their days from 1904, as old ones from a Mac do, are only for reading.
- **An agent can read them** without opening a window. It gets each sheet as text, and formulas with their results.

Sheets is itself one Lua file, [`apps/sheets.lua`](https://github.com/daniprol/salmos/blob/main/apps/sheets.lua). You can tell the agent
what you want to have different in it.
