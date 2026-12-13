//! Reading a .docx package into a [`Document`]. Port of mammoth's `docx/__init__.py`.

mod body;
mod content_types;
mod dingbats;
pub(crate) mod embedded_style_map;
mod files;
mod numbering;
mod relationships;
mod styles;

use std::cell::RefCell;
use std::io::{Cursor, Read};
use std::path::PathBuf;

use zip::ZipArchive;

use crate::Error;
use crate::documents::{Comment, Document, Note, NoteType};
use crate::results::{ConversionResult, Message};
use crate::xml::{self, XmlElement, XmlNode};

use body::{BodyReader, PartContext};
use content_types::ContentTypes;
use files::Files;
use numbering::Numbering;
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

/// How to read a .docx.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReadOptions {
    /// The directory the .docx lives in, for resolving linked images.
    pub base_dir: Option<PathBuf>,
    pub external_file_access: bool,
}

pub(crate) struct DocxFile {
    archive: RefCell<ZipArchive<Cursor<Vec<u8>>>>,
}

impl DocxFile {
    fn open(bytes: Vec<u8>) -> Result<Self, Error> {
        let archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|error| Error::InvalidDocx(format!("not a zip file: {error}")))?;
        Ok(DocxFile {
            archive: RefCell::new(archive),
        })
    }

    fn exists(&self, name: &str) -> bool {
        self.archive.borrow().index_for_name(name).is_some()
    }

    pub(crate) fn read_bytes(&self, name: &str) -> Result<Vec<u8>, Error> {
        let mut archive = self.archive.borrow_mut();
        let mut entry = archive
            .by_name(name)
            .map_err(|error| Error::InvalidDocx(format!("could not open {name}: {error}")))?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Read an XML part, with `mc:AlternateContent` replaced by its fallback.
    fn read_xml(&self, name: &str) -> Result<XmlElement, Error> {
        let bytes = self.read_bytes(name)?;
        let mut root = xml::parse(&bytes, NAMESPACES)?;
        collapse_alternate_content(&mut root);
        Ok(root)
    }

    fn try_read_xml(&self, name: &str) -> Result<Option<XmlElement>, Error> {
        if self.exists(name) {
            self.read_xml(name).map(Some)
        } else {
            Ok(None)
        }
    }

    fn read_relationships(&self, name: &str) -> Result<Relationships, Error> {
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

/// Paths of the parts mammoth reads, found via the package relationships.
struct PartPaths {
    main_document: String,
    comments: String,
    endnotes: String,
    footnotes: String,
    numbering: String,
    styles: String,
}

/// Shared state for reading the parts that contain document content.
struct PackageReader {
    docx: DocxFile,
    styles: Styles,
    numbering: Numbering,
    content_types: ContentTypes,
    files: Files,
}

impl PackageReader {
    /// Read a part with a fresh body reader using that part's relationships.
    fn read_part<T>(
        &self,
        name: &str,
        read: impl FnOnce(&XmlElement, &mut BodyReader) -> Result<ConversionResult<T>, Error>,
    ) -> Result<Option<ConversionResult<T>>, Error> {
        let Some(root) = self.docx.try_read_xml(name)? else {
            return Ok(None);
        };
        let relationships = self
            .docx
            .read_relationships(&relationships_path_for(name))?;
        let mut reader = BodyReader::new(PartContext {
            styles: &self.styles,
            numbering: &self.numbering,
            relationships: &relationships,
            content_types: &self.content_types,
            docx: Some(&self.docx),
            files: &self.files,
        });
        read(&root, &mut reader).map(Some)
    }
}

pub(crate) fn read(
    bytes: Vec<u8>,
    options: &ReadOptions,
) -> Result<ConversionResult<Document>, Error> {
    let docx = DocxFile::open(bytes)?;
    let part_paths = find_part_paths(&docx)?;

    let content_types = docx
        .try_read_xml("[Content_Types].xml")?
        .map(|root| ContentTypes::read(&root))
        .unwrap_or_default();
    let styles = docx
        .try_read_xml(&part_paths.styles)?
        .map(|root| Styles::read(&root))
        .unwrap_or_default();

    let numbering = docx
        .try_read_xml(&part_paths.numbering)?
        .map(|root| Numbering::read(&root, &styles))
        .unwrap_or_default();

    let package = PackageReader {
        docx,
        styles,
        numbering,
        content_types,
        files: Files {
            base: options.base_dir.clone(),
            external_file_access: options.external_file_access,
        },
    };

    let mut messages: Vec<Message> = Vec::new();
    let mut notes: Vec<Note> = Vec::new();

    for (path, note_type) in [
        (&part_paths.footnotes, NoteType::Footnote),
        (&part_paths.endnotes, NoteType::Endnote),
    ] {
        if let Some(result) =
            package.read_part(path, |root, reader| Ok(read_notes(root, reader, note_type)))?
        {
            notes.extend(result.value);
            messages.extend(result.messages);
        }
    }

    let comments = match package.read_part(&part_paths.comments, |root, reader| {
        Ok(read_comments(root, reader))
    })? {
        Some(result) => {
            messages.extend(result.messages);
            result.value
        }
        None => Vec::new(),
    };

    let body = package
        .read_part(&part_paths.main_document, |root, reader| {
            let body = root.find_child("w:body").ok_or_else(|| {
                Error::InvalidDocx(
                    "Could not find the body element: are you sure this is a docx file?".into(),
                )
            })?;
            let result = reader.read_all(&body.children);
            Ok(ConversionResult::new(result.elements, result.messages))
        })?
        .ok_or_else(|| Error::InvalidDocx("Could not find main document part.".into()))?;
    messages.extend(body.messages);

    Ok(ConversionResult::new(
        Document {
            children: body.value,
            notes,
            comments,
        },
        messages,
    ))
}

fn read_notes(
    root: &XmlElement,
    reader: &mut BodyReader,
    note_type: NoteType,
) -> ConversionResult<Vec<Note>> {
    let mut notes = Vec::new();
    let mut messages = Vec::new();
    let tag = format!("w:{}", note_type.as_str());
    for element in root.find_children(&tag) {
        // Separators are part of the page layout, not notes.
        if matches!(
            element.attr("w:type"),
            Some("continuationSeparator") | Some("separator")
        ) {
            continue;
        }
        let Some(note_id) = element.attr("w:id") else {
            continue;
        };
        let body = reader.read_all(&element.children);
        messages.extend(body.messages);
        notes.push(Note {
            note_type,
            note_id: note_id.to_string(),
            body: body.elements,
        });
    }
    ConversionResult::new(notes, messages)
}

fn read_comments(root: &XmlElement, reader: &mut BodyReader) -> ConversionResult<Vec<Comment>> {
    let mut comments = Vec::new();
    let mut messages = Vec::new();
    for element in root.find_children("w:comment") {
        let Some(comment_id) = element.attr("w:id") else {
            continue;
        };
        let optional = |name: &str| {
            element
                .attr(name)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        };
        let body = reader.read_all(&element.children);
        messages.extend(body.messages);
        comments.push(Comment {
            comment_id: comment_id.to_string(),
            body: body.elements,
            author_name: optional("w:author"),
            author_initials: optional("w:initials"),
        });
    }
    ConversionResult::new(comments, messages)
}

fn find_part_paths(docx: &DocxFile) -> Result<PartPaths, Error> {
    let package_relationships = docx.read_relationships("_rels/.rels")?;
    let main_document = find_part_path(
        docx,
        &package_relationships,
        "officeDocument",
        "",
        "word/document.xml",
    );
    if !docx.exists(&main_document) {
        return Err(Error::InvalidDocx(
            "Could not find main document part. Are you sure this is a valid .docx file?".into(),
        ));
    }

    let (document_dir, _) = split_path(&main_document);
    let document_relationships =
        docx.read_relationships(&relationships_path_for(&main_document))?;
    let find = |name: &str| {
        find_part_path(
            docx,
            &document_relationships,
            name,
            document_dir,
            &format!("word/{name}.xml"),
        )
    };

    Ok(PartPaths {
        comments: find("comments"),
        endnotes: find("endnotes"),
        footnotes: find("footnotes"),
        numbering: find("numbering"),
        styles: find("styles"),
        main_document: main_document.clone(),
    })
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
