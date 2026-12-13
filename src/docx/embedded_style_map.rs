//! Style maps stored inside the .docx itself, at `mammoth/style-map`.
//! Port of mammoth's `docx/style_map.py`.

use std::io::{Cursor, Read, Write};

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::Error;

const STYLE_MAP_PATH: &str = "mammoth/style-map";
const STYLE_MAP_ABSOLUTE_PATH: &str = "/mammoth/style-map";
const RELATIONSHIPS_PATH: &str = "word/_rels/document.xml.rels";
const CONTENT_TYPES_PATH: &str = "[Content_Types].xml";

/// Read the style map embedded in a .docx, if there is one.
pub fn read_style_map(docx: &[u8]) -> Result<Option<String>, Error> {
    let mut archive = open(docx)?;
    let Ok(mut entry) = archive.by_name(STYLE_MAP_PATH) else {
        return Ok(None);
    };
    let mut text = String::new();
    entry.read_to_string(&mut text)?;
    Ok(Some(text))
}

/// Return a copy of the .docx with `style_map` embedded, replacing any
/// existing embedded style map. Other files are copied unchanged.
pub fn write_style_map(docx: &[u8], style_map: &str) -> Result<Vec<u8>, Error> {
    let mut archive = open(docx)?;

    let relationships = add_or_update_element(
        &read_entry(&mut archive, RELATIONSHIPS_PATH)?,
        "Relationship",
        ("Id", "rMammothStyleMap"),
        &[
            ("Type", "http://schemas.zwobble.org/mammoth/style-map"),
            ("Target", STYLE_MAP_ABSOLUTE_PATH),
        ],
    )?;
    let content_types = add_or_update_element(
        &read_entry(&mut archive, CONTENT_TYPES_PATH)?,
        "Override",
        ("PartName", STYLE_MAP_ABSOLUTE_PATH),
        &[("ContentType", "text/prs.mammoth.style-map")],
    )?;
    let replacements: [(&str, &[u8]); 3] = [
        (STYLE_MAP_PATH, style_map.as_bytes()),
        (RELATIONSHIPS_PATH, &relationships),
        (CONTENT_TYPES_PATH, &content_types),
    ];

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(zip_error)?;
        if replacements.iter().any(|(name, _)| *name == entry.name()) {
            continue;
        }
        writer.raw_copy_file(entry).map_err(zip_error)?;
    }
    for (name, contents) in replacements {
        writer.start_file(name, options).map_err(zip_error)?;
        writer.write_all(contents)?;
    }
    Ok(writer.finish().map_err(zip_error)?.into_inner())
}

fn open(docx: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, Error> {
    ZipArchive::new(Cursor::new(docx))
        .map_err(|error| Error::InvalidDocx(format!("not a zip file: {error}")))
}

fn read_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, Error> {
    let mut entry = archive
        .by_name(name)
        .map_err(|error| Error::InvalidDocx(format!("could not open {name}: {error}")))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn zip_error(error: zip::result::ZipError) -> Error {
    Error::InvalidDocx(error.to_string())
}

/// Rewrite `xml`, replacing the first `<element_name>` whose `identifier`
/// attribute matches, or appending one to the root element if none does.
fn add_or_update_element(
    xml: &[u8],
    element_name: &str,
    identifier: (&str, &str),
    attributes: &[(&str, &str)],
) -> Result<Vec<u8>, Error> {
    let xml_error = |error: &dyn std::fmt::Display| Error::Xml(error.to_string());
    let mut reader = Reader::from_reader(xml);
    let mut writer = Writer::new(Vec::new());
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut root_prefix: Option<String> = None;
    let mut done = false;
    // Depth at which a replaced element started, while skipping its content.
    let mut skipping: Option<usize> = None;

    let new_element = |prefix: &str| {
        let mut start = BytesStart::new(format!("{prefix}{element_name}"));
        start.push_attribute(identifier);
        for attribute in attributes {
            start.push_attribute(*attribute);
        }
        start
    };
    let is_target = |start: &BytesStart| -> bool {
        start.local_name().as_ref() == element_name.as_bytes()
            && start.attributes().flatten().any(|attribute| {
                attribute.key.as_ref() == identifier.0.as_bytes()
                    && attribute.value.as_ref() == identifier.1.as_bytes()
            })
    };

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| xml_error(&e))?;
        if let Some(skip_depth) = skipping {
            match &event {
                Event::Start(_) => depth += 1,
                Event::End(_) => {
                    depth -= 1;
                    if depth == skip_depth {
                        skipping = None;
                    }
                }
                _ => {}
            }
            buf.clear();
            continue;
        }
        match event {
            Event::Eof => break,
            Event::Start(start) => {
                if root_prefix.is_none() {
                    let name = String::from_utf8_lossy(start.name().as_ref()).into_owned();
                    root_prefix = Some(match name.split_once(':') {
                        Some((prefix, _)) => format!("{prefix}:"),
                        None => String::new(),
                    });
                }
                if !done && depth > 0 && is_target(&start) {
                    let prefix = root_prefix.clone().unwrap_or_default();
                    writer
                        .write_event(Event::Empty(new_element(&prefix)))
                        .map_err(|e| xml_error(&e))?;
                    done = true;
                    skipping = Some(depth);
                    depth += 1;
                } else {
                    writer
                        .write_event(Event::Start(start))
                        .map_err(|e| xml_error(&e))?;
                    depth += 1;
                }
            }
            Event::Empty(start) if depth == 0 => {
                // A self-closing root: expand it to hold the new element.
                let name = String::from_utf8_lossy(start.name().as_ref()).into_owned();
                let prefix = match name.split_once(':') {
                    Some((prefix, _)) => format!("{prefix}:"),
                    None => String::new(),
                };
                let end = start.to_end().into_owned();
                writer
                    .write_event(Event::Start(start))
                    .map_err(|e| xml_error(&e))?;
                writer
                    .write_event(Event::Empty(new_element(&prefix)))
                    .map_err(|e| xml_error(&e))?;
                writer
                    .write_event(Event::End(end))
                    .map_err(|e| xml_error(&e))?;
                done = true;
            }
            Event::Empty(start) if !done && depth > 0 && is_target(&start) => {
                let prefix = root_prefix.clone().unwrap_or_default();
                writer
                    .write_event(Event::Empty(new_element(&prefix)))
                    .map_err(|e| xml_error(&e))?;
                done = true;
            }
            Event::End(end) => {
                depth -= 1;
                if depth == 0 && !done {
                    let prefix = root_prefix.clone().unwrap_or_default();
                    writer
                        .write_event(Event::Empty(new_element(&prefix)))
                        .map_err(|e| xml_error(&e))?;
                    done = true;
                }
                writer
                    .write_event(Event::End(end))
                    .map_err(|e| xml_error(&e))?;
            }
            other => writer.write_event(other).map_err(|e| xml_error(&e))?,
        }
        buf.clear();
    }
    Ok(writer.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    const RELATIONSHIPS: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
        "</Relationships>"
    );
    const CONTENT_TYPES: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="png" ContentType="image/png"/>"#,
        "</Types>"
    );

    fn normal_docx() -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        for (name, contents) in [
            ("placeholder", "placeholder"),
            (RELATIONSHIPS_PATH, RELATIONSHIPS),
            (CONTENT_TYPES_PATH, CONTENT_TYPES),
        ] {
            writer.start_file(name, options).unwrap();
            writer.write_all(contents.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn entry(docx: &[u8], name: &str) -> String {
        let mut archive = open(docx).unwrap();
        String::from_utf8(read_entry(&mut archive, name).unwrap()).unwrap()
    }

    fn entry_names(docx: &[u8]) -> Vec<String> {
        let archive = open(docx).unwrap();
        archive.file_names().map(str::to_string).collect()
    }

    /// (element name, attributes) for each child of the root.
    fn children(xml_text: &str) -> Vec<(String, Vec<(String, String)>)> {
        let root = xml::parse(xml_text.as_bytes(), &[]).unwrap();
        root.child_elements()
            .map(|child| {
                (
                    child.name.rsplit('}').next().unwrap().to_string(),
                    child
                        .attributes
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                )
            })
            .collect()
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut pairs: Vec<(String, String)> = items
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pairs.sort();
        pairs
    }

    fn expected_relationships() -> Vec<(String, Vec<(String, String)>)> {
        vec![
            (
                "Relationship".into(),
                pairs(&[
                    ("Id", "rId3"),
                    ("Target", "settings.xml"),
                    (
                        "Type",
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings",
                    ),
                ]),
            ),
            (
                "Relationship".into(),
                pairs(&[
                    ("Id", "rMammothStyleMap"),
                    ("Target", "/mammoth/style-map"),
                    ("Type", "http://schemas.zwobble.org/mammoth/style-map"),
                ]),
            ),
        ]
    }

    fn expected_content_types() -> Vec<(String, Vec<(String, String)>)> {
        vec![
            (
                "Default".into(),
                pairs(&[("ContentType", "image/png"), ("Extension", "png")]),
            ),
            (
                "Override".into(),
                pairs(&[
                    ("ContentType", "text/prs.mammoth.style-map"),
                    ("PartName", "/mammoth/style-map"),
                ]),
            ),
        ]
    }

    #[test]
    fn reading_document_without_embedded_style_map_returns_none() {
        assert_eq!(read_style_map(&normal_docx()).unwrap(), None);
    }

    #[test]
    fn writing_preserves_unrelated_files() {
        let docx = write_style_map(&normal_docx(), "p => h1").unwrap();
        assert_eq!(entry(&docx, "placeholder"), "placeholder");
    }

    #[test]
    fn style_map_can_be_read_after_being_written() {
        let docx = write_style_map(&normal_docx(), "p => h1").unwrap();
        assert_eq!(read_style_map(&docx).unwrap().as_deref(), Some("p => h1"));
        assert_eq!(entry(&docx, "mammoth/style-map"), "p => h1");
    }

    #[test]
    fn style_map_is_referenced_in_relationships_and_content_types() {
        let docx = write_style_map(&normal_docx(), "p => h1").unwrap();
        assert_eq!(
            children(&entry(&docx, RELATIONSHIPS_PATH)),
            expected_relationships()
        );
        assert_eq!(
            children(&entry(&docx, CONTENT_TYPES_PATH)),
            expected_content_types()
        );
    }

    #[test]
    fn existing_style_map_can_be_overwritten() {
        let once = write_style_map(&normal_docx(), "p => h1").unwrap();
        let twice = write_style_map(&once, "p => h2").unwrap();
        assert_eq!(read_style_map(&twice).unwrap().as_deref(), Some("p => h2"));
        let mut names = entry_names(&twice);
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "duplicate zip entries");
        assert_eq!(
            children(&entry(&twice, RELATIONSHIPS_PATH)),
            expected_relationships()
        );
        assert_eq!(
            children(&entry(&twice, CONTENT_TYPES_PATH)),
            expected_content_types()
        );
    }
}
