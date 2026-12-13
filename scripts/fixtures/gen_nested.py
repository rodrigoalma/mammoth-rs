import sys, random
from docx import Document
from docx.oxml.ns import qn
from docx.oxml import OxmlElement
out = sys.argv[1]; random.seed(11)
def el(tag, **attrs):
    e = OxmlElement(tag)
    for k, v in attrs.items(): e.set(qn("w:" + k), v)
    return e
for n in range(3):
    d = Document()
    numbering = d.part.numbering_part.element
    for aid, fmts in [("90", ["bullet", "decimal", "bullet", "lowerLetter"]), ("91", ["decimal", "decimal", "bullet", "bullet"])]:
        a = el("w:abstractNum", abstractNumId=aid)
        for i, f in enumerate(fmts):
            l = el("w:lvl", ilvl=str(i)); l.append(el("w:numFmt", val=f)); a.append(l)
        numbering.insert(0, a)
    # numStyleLink indirection: abstract 92 links to style; skip style creation (tests missing-link path)
    a = el("w:abstractNum", abstractNumId="92"); a.append(el("w:numStyleLink", val="NoSuchStyle")); numbering.insert(0, a)
    for nid, aid in [("90", "90"), ("91", "91"), ("92", "92")]:
        nm = el("w:num", numId=nid); nm.append(el("w:abstractNumId", val=aid)); numbering.append(nm)
    level = 0
    for i in range(40):
        level = max(0, min(3, level + random.choice([-1, 0, 0, 1])))
        p = d.add_paragraph(f"item {i} level {level}")
        if random.random() < .1:
            continue
        pPr = p._p.get_or_add_pPr(); numPr = el("w:numPr")
        numPr.append(el("w:ilvl", val=str(level))); numPr.append(el("w:numId", val=random.choice(["90","90","91"])))
        pPr.append(numPr)
    d.save(f"{out}/nested{n}.docx")
