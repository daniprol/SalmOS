# Sheets

**Sheets** is for tables with formulas. It opens the Excel and CSV files of the workspace, also from **Files**.

![Sheets with an Excel file. A tab for each sheet is above the cells, and a chart of the selected ones at the right](../images/sheets.png)

There is nothing to save: a second after the last key, the file is written. ++ctrl+z++ takes back what you did.

| To do this | Do that |
| :-- | :-- |
| Write in a cell | Select it and type. ++enter++ goes down, ++tab++ to the right, and ++escape++ leaves the cell as it was |
| Change what is in it | ++f2++, a double click, or the line above the table |
| Write a formula | Start with `=`, as in `=SUM(B2:B9)`. While you write it, click a cell, or drag over several, to put their names in |
| Sum some numbers | Select them and press **Σ**. The sum goes below them, or beside them when they are in one row |
| Go on with a list, a formula or `1, 2, 3` | Drag the small square at the corner of the selection. ++ctrl+d++ fills down and ++ctrl+r++ to the right |
| Insert or delete rows and columns | **Insert** and **Delete** at the top, or a right click. As many come or go as you have selected |
| Sort | **A→Z** or **Z→A**. It sorts by the column that you are in. The names of the columns stay at the top, and what comes after an empty row stays where it is, such as the sums. With a block of cells selected, only these change their places |
| Make a column wider | Drag the line after its letter. A double click there makes it fit |
| See a chart | Select numbers and press the chart button. The first column gives the names |
| Make text bold, italic or underlined | ++ctrl+b++, ++ctrl+i++ or ++ctrl+u++, or the buttons |
| Give cells a colour, or show numbers as money, percent or dates | **Fill**, **Letters** and **Numbers** |
| Make one large cell of several | **Cells** |
| See another sheet | Its tab above the table |
| Make a sheet, or give one another name | Right click in the table |

The last five are for Excel files. A CSV file has only one sheet, and no place for looks.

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

## Your Excel files

SalmOS changes only the places of the file that you changed, and leaves everything else as it is. So a chart, a comment or a pivot table is still there
afterwards, also when Sheets doesn't show it. [Why it works like this](../how-it-works/decisions.md#your-excel-or-word-file-changed-in-place).

- **When something can't be saved without a loss, it isn't saved.** The line at the bottom says why, and your file stays as it was. Press ++ctrl+z++, or change
  something else, and it tries again. This happens with new rows in the middle of a pivot table, for example.
- **Formulas follow in the whole file.** A new row on one sheet also moves the formulas on the others, and the names, tables and charts.
- **What you don't see:** charts, pictures and comments of the file, colours that come from rules, and the stripes of tables. Hidden rows show like all
  others, rows have one height, and the first rows don't stay at the top when you scroll.
- **What doesn't work yet:** to delete or move a sheet, and new formulas that fill several cells, such as `FILTER`. Files with a password or a
  signature don't open, and those that count their days from 1904, as old ones from a Mac do, are only for reading.
- **An agent can read them** without opening a window. It gets each sheet as text, and formulas with their results.

Sheets is itself one Lua file, [`apps/sheets.lua`](https://github.com/daniprol/salmos/blob/main/apps/sheets.lua). You can tell the agent
what you want to have different in it.
