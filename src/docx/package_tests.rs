//! Package-level tests, ported from python-mammoth's `tests/docx/docx_tests.py`,
//! `document_xml_tests.py`, `notes_xml_tests.py`, `comments_xml_tests.py`,
//! `styles_xml_tests.py`, `relationships_xml_tests.py` and `office_xml_tests.py`.

use std::io::Write;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::documents::{Element, Paragraph, Run};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

fn create_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, contents) in files {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(contents.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn package_rels(target: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="{PACKAGE_RELS}">
    <Relationship Type="{OFFICE_DOCUMENT}" Target="{target}" Id="rId1"/>
</Relationships>"#
    )
}

fn document_xml(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8" ?>
<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#
    )
}

fn hello_paragraph(value: &str) -> Element {
    Element::Paragraph(Paragraph {
        children: vec![Element::Run(Run {
            children: vec![Element::Text(value.into())],
            ..Run::default()
        })],
        ..Paragraph::default()
    })
}

fn read_bytes(bytes: Vec<u8>) -> Result<ConversionResult<Document>, Error> {
    read(bytes, &ReadOptions::default())
}

#[test]
fn can_read_document_with_single_paragraph() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/test-data/single-paragraph.docx"
    ))
    .unwrap();
    let document = read_bytes(bytes).unwrap().value;
    assert_eq!(
        document.children,
        vec![hello_paragraph("Walking on imported air")]
    );
}

#[test]
fn main_document_is_found_using_package_relationships() {
    let bytes = create_zip(&[
        (
            "word/document2.xml",
            &document_xml("<w:p><w:r><w:t>Hello.</w:t></w:r></w:p>"),
        ),
        ("_rels/.rels", &package_rels("/word/document2.xml")),
    ]);
    assert_eq!(
        read_bytes(bytes).unwrap().value.children,
        vec![hello_paragraph("Hello.")]
    );
}

#[test]
fn error_when_main_document_part_does_not_exist() {
    let bytes = create_zip(&[("_rels/.rels", &package_rels("/word/document2.xml"))]);
    match read_bytes(bytes) {
        Err(Error::InvalidDocx(message)) => assert_eq!(
            message,
            "Could not find main document part. Are you sure this is a valid .docx file?"
        ),
        other => panic!("expected error, got {other:?}"),
    }
}

#[test]
fn error_when_body_element_is_missing() {
    let bytes = create_zip(&[(
        "word/document.xml",
        &format!(r#"<w:document xmlns:w="{W}"></w:document>"#),
    )]);
    match read_bytes(bytes) {
        Err(Error::InvalidDocx(message)) => {
            assert!(message.contains("Could not find the body element"))
        }
        other => panic!("expected error, got {other:?}"),
    }
}

// ---- Part paths ----

fn part_paths(files: &[(&str, &str)]) -> PartPaths {
    let docx = DocxFile::open(create_zip(files)).unwrap();
    find_part_paths(&docx).unwrap()
}

#[test]
fn main_document_part_path() {
    let paths = part_paths(&[
        ("word/document2.xml", " "),
        ("_rels/.rels", &package_rels("/word/document2.xml")),
    ]);
    assert_eq!(paths.main_document, "word/document2.xml");
    let paths = part_paths(&[("word/document.xml", " ")]);
    assert_eq!(paths.main_document, "word/document.xml");
}

#[test]
fn other_parts_are_found_using_main_document_relationships_or_fallbacks() {
    let names = ["comments", "endnotes", "footnotes", "numbering", "styles"];
    let get = |paths: &PartPaths, name: &str| -> String {
        match name {
            "comments" => paths.comments.clone(),
            "endnotes" => paths.endnotes.clone(),
            "footnotes" => paths.footnotes.clone(),
            "numbering" => paths.numbering.clone(),
            _ => paths.styles.clone(),
        }
    };
    for name in names {
        let rels = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="{PACKAGE_RELS}">
    <Relationship Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{name}" Target="target-path.xml" Id="rId2"/>
</Relationships>"#
        );
        let package = package_rels("/word/document.xml");
        let found = part_paths(&[
            ("_rels/.rels", &package),
            ("word/document.xml", " "),
            ("word/_rels/document.xml.rels", &rels),
            ("word/target-path.xml", " "),
        ]);
        assert_eq!(get(&found, name), "word/target-path.xml", "{name}");

        let fallback = part_paths(&[("_rels/.rels", &package), ("word/document.xml", " ")]);
        assert_eq!(get(&fallback, name), format!("word/{name}.xml"), "{name}");
    }
}

// ---- Notes and comments ----

fn read_with_part(part_name: &str, part_xml: &str, body: &str) -> Document {
    read_bytes(create_zip(&[
        ("word/document.xml", &document_xml(body)),
        (part_name, part_xml),
    ]))
    .unwrap()
    .value
}

#[test]
fn footnotes_are_read_and_separators_ignored() {
    let footnotes = format!(
        r#"<w:footnotes xmlns:w="{W}">
<w:footnote w:id="0" w:type="separator"><w:p/></w:footnote>
<w:footnote w:id="1" w:type="continuationSeparator"><w:p/></w:footnote>
<w:footnote w:id="2"><w:p><w:r><w:t>Hello</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#
    );
    let document = read_with_part("word/footnotes.xml", &footnotes, "");
    assert_eq!(
        document.notes,
        vec![Note {
            note_type: NoteType::Footnote,
            note_id: "2".into(),
            body: vec![hello_paragraph("Hello")],
        }]
    );
}

#[test]
fn comment_attributes_are_read_with_blanks_as_none() {
    let comments = format!(
        r#"<w:comments xmlns:w="{W}">
<w:comment w:id="1"><w:p/></w:comment>
<w:comment w:id="2" w:author=" " w:initials=" "><w:p/></w:comment>
<w:comment w:id="3" w:author="The Piemaker" w:initials="TP"><w:p><w:r><w:t>Hi</w:t></w:r></w:p></w:comment>
</w:comments>"#
    );
    let document = read_with_part("word/comments.xml", &comments, "");
    let authors: Vec<_> = document
        .comments
        .iter()
        .map(|c| {
            (
                c.comment_id.as_str(),
                c.author_name.as_deref(),
                c.author_initials.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        authors,
        vec![
            ("1", None, None),
            ("2", None, None),
            ("3", Some("The Piemaker"), Some("TP"))
        ]
    );
    assert_eq!(document.comments[2].body, vec![hello_paragraph("Hi")]);
}

// ---- Styles ----

fn styles(xml: &str) -> Styles {
    Styles::read(&xml::parse(xml.as_bytes(), NAMESPACES).unwrap())
}

#[test]
fn styles_are_found_by_id_and_kept_distinct() {
    let styles = styles(&format!(
        r#"<w:styles xmlns:w="{W}">
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="Heading 1"/></w:style>
<w:style w:type="character" w:styleId="Heading1Char"><w:name w:val="Heading 1 Char"/></w:style>
<w:style w:type="table" w:styleId="TableNormal"><w:name w:val="Normal Table"/></w:style>
<w:style w:type="paragraph" w:styleId="NoName"/>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="Duplicate"/></w:style>
<w:style w:type="numbering" w:styleId="List1"><w:pPr><w:numPr><w:numId w:val="42"/></w:numPr></w:pPr></w:style>
<w:style w:type="numbering" w:styleId="List2"/>
</w:styles>"#
    ));
    assert_eq!(
        styles.paragraph["Heading1"].name.as_deref(),
        Some("Heading 1")
    );
    assert_eq!(
        styles.character["Heading1Char"].name.as_deref(),
        Some("Heading 1 Char")
    );
    assert_eq!(
        styles.table["TableNormal"].name.as_deref(),
        Some("Normal Table")
    );
    assert!(!styles.paragraph.contains_key("Heading1Char"));
    assert!(!styles.character.contains_key("Heading1"));
    assert!(!styles.paragraph.contains_key("Missing"));
    assert_eq!(styles.paragraph["NoName"].name, None);
    assert_eq!(styles.numbering["List1"].num_id.as_deref(), Some("42"));
    assert_eq!(styles.numbering["List2"].num_id, None);
    assert!(!styles.numbering.contains_key("List3"));
}

// ---- Relationships ----

#[test]
fn relationships_by_id_and_type() {
    let root = xml::parse(
        format!(
            r#"<Relationships xmlns="{PACKAGE_RELS}">
<Relationship Id="rId8" Type="http://example.com/a" Target="one.xml"/>
<Relationship Id="rId9" Type="http://example.com/a" Target="two.xml"/>
<Relationship Id="rId10" Type="http://example.com/b" Target="three.xml"/>
</Relationships>"#
        )
        .as_bytes(),
        NAMESPACES,
    )
    .unwrap();
    let relationships = Relationships::read(&root);
    assert_eq!(relationships.find_target_by_id("rId8"), Some("one.xml"));
    assert_eq!(
        relationships.find_targets_by_type("http://example.com/a"),
        ["one.xml".to_string(), "two.xml".to_string()]
    );
    assert!(
        relationships
            .find_targets_by_type("http://example.com/c")
            .is_empty()
    );
}

// ---- Alternate content ----

#[test]
fn alternate_content_is_replaced_by_its_fallback() {
    let mc = "http://schemas.openxmlformats.org/markup-compatibility/2006";
    let mut root = xml::parse(
        format!(
            r#"<w:body xmlns:w="{W}" xmlns:mc="{mc}">
<mc:AlternateContent><mc:Choice><w:p><w:r><w:t>choice</w:t></w:r></w:p></mc:Choice>
<mc:Fallback><w:p><w:r><w:t>fallback</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent>
<mc:AlternateContent><mc:Choice><w:p/></mc:Choice></mc:AlternateContent>
</w:body>"#
        )
        .as_bytes(),
        NAMESPACES,
    )
    .unwrap();
    collapse_alternate_content(&mut root);
    let names: Vec<&str> = root.child_elements().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["w:p"]);
    assert_eq!(root.inner_text().trim(), "fallback");
}

// ---- Path helpers ----

#[test]
fn join_path_handles_absolute_parts() {
    assert_eq!(join_path(&["word", "media/a.png"]), "word/media/a.png");
    assert_eq!(join_path(&["word", "/media/a.png"]), "/media/a.png");
    assert_eq!(join_path(&["", "word/document.xml"]), "word/document.xml");
}

#[test]
fn relationships_path() {
    assert_eq!(
        relationships_path_for("word/document.xml"),
        "word/_rels/document.xml.rels"
    );
    assert_eq!(
        relationships_path_for("document.xml"),
        "_rels/document.xml.rels"
    );
}
