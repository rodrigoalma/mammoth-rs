import sys, random
from docx import Document
from docx.oxml.ns import qn
from docx.oxml import OxmlElement
out = sys.argv[1]; random.seed(3)
d0 = Document()
num_ids = [n.get(qn("w:numId")) for n in d0.part.numbering_part.element.findall(qn("w:num"))]
print("num ids in template:", num_ids[:10], len(num_ids))
def numbered(doc, text, num_id, ilvl):
    p = doc.add_paragraph(text)
    pPr = p._p.get_or_add_pPr(); numPr = OxmlElement("w:numPr")
    a = OxmlElement("w:ilvl"); a.set(qn("w:val"), str(ilvl)); numPr.append(a)
    b = OxmlElement("w:numId"); b.set(qn("w:val"), num_id); numPr.append(b)
    pPr.append(numPr)
for n in range(4):
    d = Document()
    for s in ["List Bullet", "List Number", "List Bullet 2", "List Number 2", "List Paragraph"]:
        d.add_paragraph(f"styled {s}", style=s)
    for i in range(25):
        if random.random() < .2:
            d.add_paragraph(f"plain {i}")
        else:
            numbered(d, f"item {i}", random.choice(num_ids), random.choice([0,0,0,1,1,2,3]))
    t = d.add_table(rows=1, cols=1)
    numbered_cell = t.cell(0,0).paragraphs[0]; numbered_cell.text = "in cell"
    d.save(f"{out}/list{n}.docx")
