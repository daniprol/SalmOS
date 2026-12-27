# Sheets

**Sheets** is for tables with formulas. It opens the CSV files of the workspace, also from **Files**. Excel files don't open yet.

![Sheets with a budget. The selected cells are also in two charts at the right](../images/sheets.png)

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

- **Formulas follow.** When you insert a row, sort or delete, every formula still means the same cells. What it needed and is gone
  shows as `#REF!`.
- **The names of functions are in English**, as in Excel files: `SUM`, `AVERAGE`, `IF`, `VLOOKUP`. A comma is between their arguments. About 500
  are there. [IronCalc](https://www.ironcalc.com) works them out.
- **The formula is in the file, not its result.** Other programs that open the CSV file as a table calculate it again. A program that only reads the
  text sees `=SUM(B2:B9)`.
- **Below the table** you see what the selected numbers come to: sum, average, count, smallest and largest.
- **An agent uses the same steps.** Ask it for a new column or for a table of your receipts. When it wants to change a file of yours, you see
  the rows before and after, unless you [chose otherwise](../agents/modes.md).

A file can have 10 MB. Colours, number formats and several sheets are not there yet: a CSV file can't keep them. The width of a column that you
dragged is only for this window.

Sheets is itself one Lua file, [`apps/sheets.lua`](https://github.com/daniprol/salmos/blob/main/apps/sheets.lua). You can tell the agent
what you want to have different in it.
