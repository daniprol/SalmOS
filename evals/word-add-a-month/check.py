"""June is a row of the table, before the total, and the rest of the file is as it was."""
import re
import zipfile

file = zipfile.ZipFile("documents/Visitors.docx")
text = file.read("word/document.xml").decode()
rows = re.findall(r"<w:tr[ >].*?</w:tr>", text, re.S)
cells = [["".join(re.findall(r"<w:t[^>]*>([^<]*)</w:t>", cell)) for cell in re.findall(r"<w:tc>.*?</w:tc>", row, re.S)] for row in rows]
assert [row[0].strip() for row in cells] == ["Month", "April", "May", "June", "Together"], cells
assert [cell.strip() for cell in cells[3]] == ["June", "34,200", "2,480"], cells
assert [cell.strip() for cell in cells[4]] == ["Together", "95,500", "9,650"], cells
assert text.count('w:val="Heading2"') == 3 and text.count('w:val="ListBullet"') == 2
bold = [run for run in re.findall(r"<w:r[ >].*?</w:r>", text, re.S) if re.search(r"<w:b\s*/>", run)]
assert any("95,500" in run for run in bold), "the number in the first sentence is bold"
