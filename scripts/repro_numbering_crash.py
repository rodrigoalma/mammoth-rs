# Minimal reproduction: python-mammoth crashes when a list links to a
# numbering style that the document does not define.
#   pip install mammoth && python scripts/repro_numbering_crash.py
# Expected: <p>List item</p> (what mammoth-rs outputs)
# Actual (mammoth 1.13.1): AttributeError: NoneType object has no attribute num_id
import io, zipfile
import mammoth

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
document = f"""<w:document xmlns:w="{W}"><w:body>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>
<w:r><w:t>List item</w:t></w:r></w:p>
</w:body></w:document>"""
# abstractNum 0 links to a numbering style that styles.xml doesn't define.
numbering = f"""<w:numbering xmlns:w="{W}">
<w:abstractNum w:abstractNumId="0"><w:numStyleLink w:val="MissingStyle"/></w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>"""

buffer = io.BytesIO()
with zipfile.ZipFile(buffer, "w") as docx:
    docx.writestr("word/document.xml", document)
    docx.writestr("word/numbering.xml", numbering)
buffer.seek(0)

print(mammoth.convert_to_html(buffer).value)
