"""Opens the file with another program, openpyxl, when it is there."""

import sys

try:
    from openpyxl import load_workbook
except ImportError:
    sys.exit(0)

book = load_workbook("revenue.xlsx")
sheet = book["Branches"]
assert sheet["A1"].value == "Revenue 2026" and sheet["B2"].comment.text.startswith("Numbers from")
assert book["Best"]["B1"].value == "=MAX(Branches!B4:E4)"
sums = [cell for row in sheet.iter_rows() for cell in row if str(cell.value).startswith("=")]
assert len(sums) >= 9, [cell.coordinate for cell in sums]
for cell in sums:
    assert cell.font.b and cell.number_format == "#,##0", (cell.coordinate, cell.font.b, cell.number_format)
