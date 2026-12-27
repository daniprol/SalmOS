"""What Word keeps in the file is still there: styles, the table, the footer and the bold name."""
import re
import zipfile

file = zipfile.ZipFile("documents/Agreement flat 3B.docx")
text = file.read("word/document.xml").decode()
assert "Canal Homes, Canal Street 8" in "".join(file.read(name).decode() for name in file.namelist() if "footer" in name)
assert text.count("<w:tbl>") == 1 and text.count("<w:tr>") + text.count("<w:tr ") == 4
assert text.count('w:val="Heading2"') == 4 and text.count('w:val="ListBullet"') == 2
runs = re.findall(r"<w:r[ >].*?</w:r>", text, re.S)
name = [run for run in runs if "Ferrer" in run and re.search(r"<w:b\s*/>", run)]
assert len(name) == 1, "the first name is bold, and the others are not"
