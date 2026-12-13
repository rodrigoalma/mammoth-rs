import sys, random
from docx import Document
from docx.shared import Pt, Inches
from docx.enum.text import WD_BREAK, WD_COLOR_INDEX
from docx.oxml.ns import qn
from docx.oxml import OxmlElement

out = sys.argv[1]; png = sys.argv[2]
random.seed(7)

def add_hyperlink(paragraph, url, text):
    part = paragraph.part
    r_id = part.relate_to(url, "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink", is_external=True)
    h = OxmlElement("w:hyperlink"); h.set(qn("r:id"), r_id)
    r = OxmlElement("w:r"); t = OxmlElement("w:t"); t.text = text; r.append(t); h.append(r)
    paragraph._p.append(h)

words = "alpha beta gamma delta <tag> & \"quoted\" café naïve 日本 ümlaut".split()
for n in range(6):
    d = Document()
    for lvl in range(1, 4):
        d.add_heading(f"Heading {lvl} doc {n}", level=lvl)
    d.add_paragraph("Title style", style="Title")
    d.add_paragraph("Quote style", style="Quote")
    for i in range(8):
        p = d.add_paragraph()
        for j in range(6):
            r = p.add_run(random.choice(words) + " ")
            r.bold = random.random() < .3; r.italic = random.random() < .3
            r.underline = random.random() < .2
            r.font.strike = random.random() < .1
            r.font.all_caps = random.random() < .1; r.font.small_caps = random.random() < .1
            r.font.subscript = random.random() < .05; r.font.superscript = random.random() < .05
            if random.random() < .1: r.font.highlight_color = WD_COLOR_INDEX.YELLOW
            if random.random() < .1: r.add_tab()
            if random.random() < .1: r.add_break()
            if random.random() < .05: r.add_break(WD_BREAK.PAGE)
        if i % 3 == 0: add_hyperlink(p, "https://example.com/?a=1&b=2", "a link")
    t = d.add_table(rows=4, cols=3)
    for ri, row in enumerate(t.rows):
        for ci, c in enumerate(row.cells): c.text = f"r{ri}c{ci}"
    t.cell(0, 0).merge(t.cell(0, 1))
    t.cell(1, 2).merge(t.cell(3, 2))
    trPr = t.rows[0]._tr.get_or_add_trPr(); h = OxmlElement("w:tblHeader"); trPr.append(h)
    inner = t.cell(2, 0).add_table(rows=1, cols=2); inner.cell(0, 0).text = "nested"
    d.add_picture(png, width=Inches(0.5))
    d.add_paragraph("")
    d.add_paragraph("after empty paragraph")
    d.save(f"{out}/gen{n}.docx")
