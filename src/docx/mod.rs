//! Reading a .docx package into a [`Document`]. Port of mammoth's `docx/__init__.py`.

mod body;
mod relationships;
mod styles;

use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::Error;
use crate::documents::Document;
use crate::results::ConversionResult;
use crate::xml::{self, XmlElement, XmlNode};

use body::BodyReader;
use relationships::Relationships;
use styles::Styles;

const NAMESPACES: &[(&str, &str)] = &[
    // Transitional format
    (
        "w",
        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    ),
    (
        "r",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    ),
    (
        "wp",
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
    ),
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    (
        "pic",
        "http://schemas.openxmlformats.org/drawingml/2006/picture",
    ),
    // Strict format
    ("w", "http://purl.oclc.org/ooxml/wordprocessingml/main"),
    (
        "r",
        "http://purl.oclc.org/ooxml/officeDocument/relationships",
    ),
    (
        "wp",
        "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing",
    ),
    ("a", "http://purl.oclc.org/ooxml/drawingml/main"),
    ("pic", "http://purl.oclc.org/ooxml/drawingml/picture"),
    // Common
    (
        "content-types",
        "http://schemas.openxmlformats.org/package/2006/content-types",
    ),
    (
        "relationships",
        "http://schemas.openxmlformats.org/package/2006/relationships",
    ),
    (
        "mc",
        "http://schemas.openxmlformats.org/markup-compatibility/2006",
    ),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("office-word", "urn:schemas-microsoft-com:office:word"),
    // [MS-DOCX] Word extensions
    (
        "wordml",
        "http://schemas.microsoft.com/office/word/2010/wordml",
    ),
];

const RELATIONSHIP_TYPE_PREFIX: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

struct DocxFile {
    archive: ZipArchive<Cursor<Vec<u8>>>,
}

impl DocxFile {
    fn open(bytes: Vec<u8>) -> Result<Self, Error> {
        let archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|error| Error::InvalidDocx(format!("not a zip file: {error}")))?;
        Ok(DocxFile { archive })
    }

    fn exists(&self, name: &str) -> bool {
        self.archive.index_for_name(name).is_some()
    }

    fn read_bytes(&mut self, name: &str) -> Result<Vec<u8>, Error> {
        let mut entry = self
            .archive
            .by_name(name)
            .map_err(|error| Error::InvalidDocx(format!("could not open {name}: {error}")))?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Read an XML part, with `mc:AlternateContent` replaced by its fallback.
    fn read_xml(&mut self, name: &str) -> Result<XmlElement, Error> {
        let bytes = self.read_bytes(name)?;
        let mut root = xml::parse(&bytes, NAMESPACES)?;
        collapse_alternate_content(&mut root);
        Ok(root)
    }

    fn try_read_xml(&mut self, name: &str) -> Result<Option<XmlElement>, Error> {
        if self.exists(name) {
            self.read_xml(name).map(Some)
        } else {
            Ok(None)
        }
    }

    fn read_relationships(&mut self, name: &str) -> Result<Relationships, Error> {
        Ok(self
            .try_read_xml(name)?
            .map(|root| Relationships::read(&root))
            .unwrap_or_default())
    }
}

fn collapse_alternate_content(element: &mut XmlElement) {
    let children = std::mem::take(&mut element.children);
    for child in children {
        match child {
            XmlNode::Element(child) if child.name == "mc:AlternateContent" => {
                let fallback = child
                    .find_child("mc:Fallback")
                    .map(|fallback| fallback.children.clone())
                    .unwrap_or_default();
                for mut node in fallback {
                    if let XmlNode::Element(inner) = &mut node {
                        collapse_alternate_content(inner);
                    }
                    element.children.push(node);
                }
            }
            XmlNode::Element(mut child) => {
                collapse_alternate_content(&mut child);
                element.children.push(XmlNode::Element(child));
            }
            text => element.children.push(text),
        }
    }
}

pub(crate) fn read(bytes: Vec<u8>) -> Result<ConversionResult<Document>, Error> {
    let mut docx = DocxFile::open(bytes)?;

    let package_relationships = docx.read_relationships("_rels/.rels")?;
    let document_path = find_part_path(
        &docx,
        &package_relationships,
        "officeDocument",
        "",
        "word/document.xml",
    );
    if !docx.exists(&document_path) {
        return Err(Error::InvalidDocx(
            "Could not find main document part. Are you sure this is a valid .docx file?".into(),
        ));
    }

    let (document_dir, _) = split_path(&document_path);
    let document_relationships =
        docx.read_relationships(&relationships_path_for(&document_path))?;

    let styles_path = find_part_path(
        &docx,
        &document_relationships,
        "styles",
        document_dir,
        "word/styles.xml",
    );
    let styles = docx
        .try_read_xml(&styles_path)?
        .map(|root| Styles::read(&root))
        .unwrap_or_default();

    let root = docx.read_xml(&document_path)?;
    let body = root.find_child("w:body").ok_or_else(|| {
        Error::InvalidDocx(
            "Could not find the body element: are you sure this is a docx file?".into(),
        )
    })?;

    let mut reader = BodyReader::new(&styles, &document_relationships);
    let result = reader.read_all(&body.children);

    Ok(ConversionResult::new(
        Document {
            children: result.elements,
        },
        result.messages,
    ))
}

fn find_part_path(
    docx: &DocxFile,
    relationships: &Relationships,
    relationship_name: &str,
    base_path: &str,
    fallback_path: &str,
) -> String {
    let relationship_type = format!("{RELATIONSHIP_TYPE_PREFIX}{relationship_name}");
    relationships
        .find_targets_by_type(&relationship_type)
        .iter()
        .map(|target| {
            join_path(&[base_path, target])
                .trim_start_matches('/')
                .to_string()
        })
        .find(|target| docx.exists(target))
        .unwrap_or_else(|| fallback_path.to_string())
}

fn relationships_path_for(name: &str) -> String {
    let (dir, base) = split_path(name);
    join_path(&[dir, "_rels", &format!("{base}.rels")])
}

fn split_path(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((dir, base)) => (dir, base),
        None => ("", path),
    }
}

/// Join zip paths; an absolute component discards everything before it.
fn join_path(parts: &[&str]) -> String {
    let mut relevant: Vec<&str> = Vec::new();
    for part in parts.iter().filter(|part| !part.is_empty()) {
        if part.starts_with('/') {
            relevant.clear();
        }
        relevant.push(part);
    }
    relevant.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
