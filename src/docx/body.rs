//! Reads the body of a document part (`w:body`, a footnote, a comment...)
//! into document elements. Port of mammoth's `docx/body_xml.py`.

use std::collections::HashMap;

use crate::documents::{
    self, BreakType, Element, Hyperlink, Image, NoteType, NumberingLevel, Paragraph,
    ParagraphIndent, Run, Table, TableCell, TableRow, VerticalAlignment,
};
use crate::results::Message;
use crate::xml::{NULL_ELEMENT, XmlElement, XmlNode};

use super::DocxFile;
use super::content_types::ContentTypes;
use super::dingbats;
use super::files::Files;
use super::numbering::Numbering;
use super::relationships::Relationships;
use super::styles::{Style, Styles};

/// Elements that carry no content of their own, or whose content mammoth
/// deliberately drops (deleted text, properties already read elsewhere).
const IGNORED_ELEMENTS: &[&str] = &[
    "office-word:wrap",
    "v:shadow",
    "v:shapetype",
    "w:annotationRef",
    "w:bookmarkEnd",
    "w:sectPr",
    "w:proofErr",
    "w:lastRenderedPageBreak",
    "w:commentRangeStart",
    "w:commentRangeEnd",
    "w:del",
    "w:footnoteRef",
    "w:endnoteRef",
    "w:moveFrom",
    "w:pPr",
    "w:rPr",
    "w:tblPr",
    "w:tblGrid",
    "w:trPr",
    "w:tcPr",
];

/// Containers whose children are read as if they sat directly in the parent.
const TRANSPARENT_ELEMENTS: &[&str] = &[
    "w:customXml",
    "w:ins",
    "w:moveFromRangeEnd",
    "w:moveFromRangeStart",
    "w:moveTo",
    "w:moveToRangeEnd",
    "w:moveToRangeStart",
    "w:object",
    "w:smartTag",
    "w:drawing",
    "v:group",
    "v:rect",
    "v:roundrect",
    "v:shape",
    "v:textbox",
    "w:txbxContent",
];

const BROWSER_IMAGE_TYPES: &[&str] = &[
    "image/png",
    "image/gif",
    "image/jpeg",
    "image/svg+xml",
    "image/tiff",
];

/// The result of reading some XML: the elements read, "extra" elements that
/// must be lifted out to the enclosing paragraph level (e.g. text box
/// paragraphs), and any warnings.
#[derive(Debug, Default)]
pub(crate) struct ReadResult {
    pub elements: Vec<Element>,
    pub extra: Vec<Element>,
    pub messages: Vec<Message>,
}

impl ReadResult {
    fn success(element: Element) -> Self {
        ReadResult {
            elements: vec![element],
            ..Default::default()
        }
    }

    fn empty() -> Self {
        Self::default()
    }

    fn warning(message: impl Into<String>) -> Self {
        ReadResult {
            messages: vec![Message::warning(message)],
            ..Default::default()
        }
    }

    fn extend(&mut self, other: ReadResult) {
        self.elements.extend(other.elements);
        self.extra.extend(other.extra);
        self.messages.extend(other.messages);
    }

    /// Replace the elements read with a single element built from them.
    fn wrap(self, build: impl FnOnce(Vec<Element>) -> Element) -> Self {
        ReadResult {
            elements: vec![build(self.elements)],
            extra: self.extra,
            messages: self.messages,
        }
    }

    /// Move everything read into `extra`.
    fn into_extra(mut self) -> Self {
        let mut extra = std::mem::take(&mut self.extra);
        extra.append(&mut self.elements);
        self.extra = extra;
        self
    }

    /// Put any `extra` elements after the elements read.
    fn append_extra(mut self) -> Self {
        let extra = std::mem::take(&mut self.extra);
        self.elements.extend(extra);
        self
    }
}

/// Field codes (`w:fldChar` begin/separate/end plus `w:instrText`) that
/// mammoth understands.
#[derive(Debug, Clone)]
enum ComplexField {
    /// Started, instructions not yet parsed. Keeps the `w:fldChar` element,
    /// which holds form field data for checkboxes.
    Begin(XmlElement),
    Hyperlink {
        href: Option<String>,
        anchor: Option<String>,
    },
    Checkbox {
        checked: bool,
    },
    Unknown,
}

/// Everything a body reader needs from the rest of the package.
pub(crate) struct PartContext<'a> {
    pub styles: &'a Styles,
    pub numbering: &'a Numbering,
    pub relationships: &'a Relationships,
    pub content_types: &'a ContentTypes,
    pub docx: Option<&'a DocxFile>,
    pub files: &'a Files,
}

pub(crate) struct BodyReader<'a> {
    context: PartContext<'a>,
    /// Contents of paragraphs marked as deleted, which Word merges into the
    /// following paragraph (ECMA-376 17.13.5.15).
    deleted_paragraph_contents: Vec<XmlNode>,
    current_instr_text: Vec<String>,
    complex_field_stack: Vec<ComplexField>,
}

impl<'a> BodyReader<'a> {
    pub fn new(context: PartContext<'a>) -> Self {
        BodyReader {
            context,
            deleted_paragraph_contents: Vec::new(),
            current_instr_text: Vec::new(),
            complex_field_stack: Vec::new(),
        }
    }

    /// Read a list of sibling nodes. Text nodes between elements are skipped.
    pub fn read_all(&mut self, nodes: &[XmlNode]) -> ReadResult {
        let mut result = ReadResult::empty();
        for node in nodes {
            if let XmlNode::Element(element) = node {
                result.extend(self.read(element));
            }
        }
        result
    }

    fn read(&mut self, element: &XmlElement) -> ReadResult {
        let name = element.name.as_str();
        match name {
            "w:t" => ReadResult::success(Element::Text(element.inner_text())),
            "w:r" => self.run(element),
            "w:p" => self.paragraph(element),
            "w:fldChar" => self.fld_char(element),
            "w:instrText" => {
                self.current_instr_text.push(element.inner_text());
                ReadResult::empty()
            }
            "w:tab" => ReadResult::success(Element::Tab),
            "w:noBreakHyphen" => ReadResult::success(Element::Text("\u{2011}".into())),
            "w:softHyphen" => ReadResult::success(Element::Text("\u{00ad}".into())),
            "w:sym" => self.symbol(element),
            "w:tbl" => self.table(element),
            "w:tr" => self.table_row(element),
            "w:tc" => self.table_cell(element),
            "w:br" => self.break_(element),
            "w:hyperlink" => self.hyperlink(element),
            "w:bookmarkStart" => self.bookmark_start(element),
            "w:pict" => self.read_all(&element.children).into_extra(),
            "wp:inline" | "wp:anchor" => self.inline_image(element),
            "v:imagedata" => self.imagedata(element),
            "w:footnoteReference" => self.note_reference(element, NoteType::Footnote),
            "w:endnoteReference" => self.note_reference(element, NoteType::Endnote),
            "w:commentReference" => match element.attr("w:id") {
                Some(id) => ReadResult::success(Element::CommentReference {
                    comment_id: id.to_string(),
                }),
                None => {
                    ReadResult::warning("A w:commentReference element without an ID was ignored")
                }
            },
            "mc:AlternateContent" => {
                self.read_all(&element.find_child_or_null("mc:Fallback").children)
            }
            "w:sdt" => self.sdt(element),
            _ if TRANSPARENT_ELEMENTS.contains(&name) => self.read_all(&element.children),
            _ if IGNORED_ELEMENTS.contains(&name) => ReadResult::empty(),
            _ => ReadResult::warning(format!("An unrecognised element was ignored: {name}")),
        }
    }

    // ---- Paragraphs and runs ----

    fn paragraph(&mut self, element: &XmlElement) -> ReadResult {
        let properties = element.find_child_or_null("w:pPr");

        let is_deleted = properties
            .find_child_or_null("w:rPr")
            .find_child("w:del")
            .is_some();
        if is_deleted {
            self.deleted_paragraph_contents
                .extend(element.children.iter().cloned());
            return ReadResult::empty();
        }

        let mut children_xml = std::mem::take(&mut self.deleted_paragraph_contents);
        children_xml.extend(element.children.iter().cloned());

        let alignment = properties
            .find_child_or_null("w:jc")
            .attr("w:val")
            .map(str::to_string);

        let (style_id, style_name, messages) = self.read_style(
            properties,
            "w:pStyle",
            "Paragraph",
            &self.context.styles.paragraph,
        );
        let numbering = self.read_numbering_properties(
            style_id.as_deref(),
            properties.find_child_or_null("w:numPr"),
        );
        let indent = read_paragraph_indent(properties.find_child_or_null("w:ind"));
        let children = self.read_all(&children_xml);

        with_leading_messages(messages, children)
            .wrap(|children| {
                Element::Paragraph(Paragraph {
                    children,
                    style_id,
                    style_name,
                    numbering,
                    alignment,
                    indent,
                })
            })
            .append_extra()
    }

    fn read_numbering_properties(
        &self,
        paragraph_style_id: Option<&str>,
        element: &XmlElement,
    ) -> Option<NumberingLevel> {
        let numbering = self.context.numbering;
        let num_id = element.find_child_or_null("w:numId").attr("w:val");
        let level_index = element.find_child_or_null("w:ilvl").attr("w:val");

        if let (Some(num_id), Some(level_index)) = (num_id, level_index) {
            return numbering.find_level(num_id, level_index);
        }

        if let Some(level) =
            paragraph_style_id.and_then(|id| numbering.find_level_by_paragraph_style_id(id))
        {
            return Some(level);
        }

        // Malformed documents may omit w:ilvl; assume level 0.
        num_id.and_then(|num_id| numbering.find_level(num_id, "0"))
    }

    fn run(&mut self, element: &XmlElement) -> ReadResult {
        let properties = element.find_child_or_null("w:rPr");

        let vertical_alignment = match properties.find_child_or_null("w:vertAlign").attr("w:val") {
            Some("superscript") => VerticalAlignment::Superscript,
            Some("subscript") => VerticalAlignment::Subscript,
            _ => VerticalAlignment::Baseline,
        };
        let font = properties
            .find_child_or_null("w:rFonts")
            .attr("w:ascii")
            .map(str::to_string);
        // w:sz is in half points.
        let font_size = properties
            .find_child_or_null("w:sz")
            .attr("w:val")
            .and_then(|value| value.parse::<i64>().ok())
            .map(|half_points| half_points as f64 / 2.0);
        let highlight = match properties.find_child_or_null("w:highlight").attr("w:val") {
            None | Some("") | Some("none") => None,
            Some(color) => Some(color.to_string()),
        };

        let (style_id, style_name, messages) = self.read_style(
            properties,
            "w:rStyle",
            "Run",
            &self.context.styles.character,
        );
        let mut children = self.read_all(&element.children);

        // Runs inside a HYPERLINK field become links. Checked after reading
        // the children, since they may open or close the field.
        if let Some((href, anchor)) = self.current_hyperlink() {
            let elements = std::mem::take(&mut children.elements);
            children.elements = vec![Element::Hyperlink(Hyperlink {
                children: elements,
                href,
                anchor,
                target_frame: None,
            })];
        }

        let run = Run {
            children: Vec::new(),
            style_id,
            style_name,
            is_bold: read_boolean_element(properties.find_child("w:b")),
            is_italic: read_boolean_element(properties.find_child("w:i")),
            is_underline: read_underline_element(properties.find_child("w:u")),
            is_strikethrough: read_boolean_element(properties.find_child("w:strike")),
            is_all_caps: read_boolean_element(properties.find_child("w:caps")),
            is_small_caps: read_boolean_element(properties.find_child("w:smallCaps")),
            vertical_alignment,
            font,
            font_size,
            highlight,
        };
        with_leading_messages(messages, children)
            .wrap(|children| Element::Run(Run { children, ..run }))
    }

    fn read_style(
        &self,
        properties: &XmlElement,
        style_tag_name: &str,
        style_type: &str,
        styles: &HashMap<String, Style>,
    ) -> (Option<String>, Option<String>, Vec<Message>) {
        let Some(style_id) = properties.find_child_or_null(style_tag_name).attr("w:val") else {
            return (None, None, Vec::new());
        };

        match styles.get(style_id) {
            Some(style) => (Some(style_id.to_string()), style.name.clone(), Vec::new()),
            None => (
                Some(style_id.to_string()),
                None,
                vec![Message::warning(format!(
                    "{style_type} style with ID {style_id} was referenced but not defined in the document"
                ))],
            ),
        }
    }

    // ---- Complex fields ----

    fn current_hyperlink(&self) -> Option<(Option<String>, Option<String>)> {
        self.complex_field_stack
            .iter()
            .rev()
            .find_map(|field| match field {
                ComplexField::Hyperlink { href, anchor } => Some((href.clone(), anchor.clone())),
                _ => None,
            })
    }

    fn fld_char(&mut self, element: &XmlElement) -> ReadResult {
        match element.attr("w:fldCharType") {
            Some("begin") => {
                self.complex_field_stack
                    .push(ComplexField::Begin(element.clone()));
                self.current_instr_text.clear();
            }
            Some("end") => {
                let Some(field) = self.complex_field_stack.pop() else {
                    return ReadResult::warning(
                        "Ignoring complex field end character without corresponding start character",
                    );
                };
                let field = match field {
                    ComplexField::Begin(fld_char) => self.parse_current_instr_text(&fld_char),
                    other => other,
                };
                if let ComplexField::Checkbox { checked } = field {
                    return ReadResult::success(Element::Checkbox { checked });
                }
            }
            Some("separate") => {
                let Some(field) = self.complex_field_stack.pop() else {
                    return ReadResult::warning(
                        "Ignoring complex field separator character without corresponding start character",
                    );
                };
                let parsed = match &field {
                    ComplexField::Begin(fld_char) => self.parse_current_instr_text(fld_char),
                    _ => self.parse_current_instr_text(&NULL_ELEMENT),
                };
                self.complex_field_stack.push(parsed);
            }
            _ => {}
        }
        ReadResult::empty()
    }

    fn parse_current_instr_text(&self, fld_char: &XmlElement) -> ComplexField {
        let instr_text = self.current_instr_text.concat();

        if let Some((location, is_anchor)) = parse_hyperlink_instruction(&instr_text) {
            return if is_anchor {
                ComplexField::Hyperlink {
                    href: None,
                    anchor: Some(location),
                }
            } else {
                ComplexField::Hyperlink {
                    href: Some(location),
                    anchor: None,
                }
            };
        }

        if instr_text.trim_start().starts_with("FORMCHECKBOX") {
            let checkbox = fld_char
                .find_child_or_null("w:ffData")
                .find_child_or_null("w:checkBox");
            let checked = match checkbox.find_child("w:checked") {
                Some(checked) => read_boolean_element(Some(checked)),
                None => read_boolean_element(checkbox.find_child("w:default")),
            };
            return ComplexField::Checkbox { checked };
        }

        ComplexField::Unknown
    }

    // ---- Small inline elements ----

    fn symbol(&mut self, element: &XmlElement) -> ReadResult {
        // ECMA-376 17.3.3.30 sym (Symbol Character)
        let font = element.attr("w:font").unwrap_or("");
        let char_code = element.attr("w:char").unwrap_or("");

        let mut code_point = u32::from_str_radix(char_code, 16)
            .ok()
            .and_then(|code| dingbats::lookup(font, code));
        if code_point.is_none() && char_code.len() == 4 && char_code.starts_with("F0") {
            code_point = u32::from_str_radix(&char_code[2..], 16)
                .ok()
                .and_then(|code| dingbats::lookup(font, code));
        }

        match code_point.and_then(char::from_u32) {
            Some(c) => ReadResult::success(Element::Text(c.to_string())),
            None => ReadResult::warning(format!(
                "A w:sym element with an unsupported character was ignored: char {char_code} in font {font}"
            )),
        }
    }

    fn break_(&mut self, element: &XmlElement) -> ReadResult {
        match element.attr("w:type") {
            None | Some("") | Some("textWrapping") => {
                ReadResult::success(Element::Break(BreakType::Line))
            }
            Some("page") => ReadResult::success(Element::Break(BreakType::Page)),
            Some("column") => ReadResult::success(Element::Break(BreakType::Column)),
            Some(other) => ReadResult::warning(format!("Unsupported break type: {other}")),
        }
    }

    fn hyperlink(&mut self, element: &XmlElement) -> ReadResult {
        let relationship_id = element.attr("r:id");
        let anchor = element.attr("w:anchor");
        let target_frame = element
            .attr("w:tgtFrame")
            .filter(|frame| !frame.is_empty())
            .map(str::to_string);
        let mut children = self.read_all(&element.children);

        let (href, anchor) = match (relationship_id, anchor) {
            (Some(id), anchor) => {
                let Some(target) = self.context.relationships.find_target_by_id(id) else {
                    children.messages.push(Message::warning(format!(
                        "Could not find relationship for hyperlink: {id}"
                    )));
                    return children;
                };
                let href = match anchor {
                    Some(anchor) => replace_fragment(target, anchor),
                    None => target.to_string(),
                };
                (Some(href), None)
            }
            (None, Some(anchor)) => (None, Some(anchor.to_string())),
            (None, None) => return children,
        };

        children.wrap(|children| {
            Element::Hyperlink(Hyperlink {
                children,
                href,
                anchor,
                target_frame,
            })
        })
    }

    fn bookmark_start(&mut self, element: &XmlElement) -> ReadResult {
        match element.attr("w:name") {
            None | Some("_GoBack") => ReadResult::empty(),
            Some(name) => ReadResult::success(Element::Bookmark {
                name: name.to_string(),
            }),
        }
    }

    fn note_reference(&mut self, element: &XmlElement, note_type: NoteType) -> ReadResult {
        match element.attr("w:id") {
            Some(id) => ReadResult::success(Element::NoteReference {
                note_type,
                note_id: id.to_string(),
            }),
            None => ReadResult::warning(format!(
                "A w:{}Reference element without an ID was ignored",
                note_type.as_str()
            )),
        }
    }

    // ---- Structured document tags ----

    fn sdt(&mut self, element: &XmlElement) -> ReadResult {
        let mut content = self.read_all(&element.find_child_or_null("w:sdtContent").children);

        // [MS-DOCX] checkbox content controls: the content is a single
        // character (plus, optionally, deleted text) showing the box.
        let Some(checkbox) = element
            .find_child_or_null("w:sdtPr")
            .find_child("wordml:checkbox")
        else {
            return content;
        };
        let checked = checkbox
            .find_child("wordml:checked")
            .is_some_and(|checked| read_boolean_attribute_value(checked.attr("wordml:val")));

        let mut has_checkbox = false;
        let elements = std::mem::take(&mut content.elements);
        content.elements = elements
            .into_iter()
            .map(|element| {
                documents::transform_each(element, &mut |element| match element {
                    Element::Text(value) if !value.is_empty() && !has_checkbox => {
                        has_checkbox = true;
                        Element::Checkbox { checked }
                    }
                    other => other,
                })
            })
            .collect();

        if !has_checkbox {
            content.elements = vec![Element::Checkbox { checked }];
        }
        content
    }

    // ---- Tables ----

    fn table(&mut self, element: &XmlElement) -> ReadResult {
        let properties = element.find_child_or_null("w:tblPr");
        let (style_id, style_name, mut messages) = self.read_style(
            properties,
            "w:tblStyle",
            "Table",
            &self.context.styles.table,
        );
        let children = self.read_all(&element.children);
        let rows = calculate_row_spans(children.elements);
        messages.extend(children.messages);
        messages.extend(rows.messages);

        ReadResult {
            elements: rows.elements,
            extra: children.extra,
            messages,
        }
        .wrap(|children| {
            Element::Table(Table {
                children,
                style_id,
                style_name,
            })
        })
    }

    fn table_row(&mut self, element: &XmlElement) -> ReadResult {
        let properties = element.find_child_or_null("w:trPr");
        // ECMA-376 17.13.5.12 del (Deleted Table Row)
        if properties.find_child("w:del").is_some() {
            return ReadResult::empty();
        }
        let is_header = properties.find_child("w:tblHeader").is_some();
        self.read_all(&element.children).wrap(|children| {
            Element::TableRow(TableRow {
                children,
                is_header,
            })
        })
    }

    fn table_cell(&mut self, element: &XmlElement) -> ReadResult {
        let properties = element.find_child_or_null("w:tcPr");
        let colspan = properties
            .find_child_or_null("w:gridSpan")
            .attr("w:val")
            .and_then(|value| value.parse().ok())
            .unwrap_or(1);
        let vmerge = match properties.find_child("w:vMerge") {
            None => false,
            Some(vmerge) => matches!(vmerge.attr("w:val"), None | Some("") | Some("continue")),
        };
        self.read_all(&element.children).wrap(|children| {
            Element::TableCellUnmerged(
                TableCell {
                    children,
                    colspan,
                    rowspan: 1,
                },
                vmerge,
            )
        })
    }

    // ---- Images ----

    fn inline_image(&mut self, element: &XmlElement) -> ReadResult {
        let properties = element.find_child_or_null("wp:docPr");
        let alt_text = match properties.attr("descr") {
            Some(description) if !description.trim().is_empty() => Some(description.to_string()),
            _ => properties.attr("title").map(str::to_string),
        };

        let href = properties
            .find_child_or_null("a:hlinkClick")
            .attr("r:id")
            .filter(|id| !id.is_empty())
            .and_then(|id| self.context.relationships.find_target_by_id(id))
            .map(str::to_string);

        let blips: Vec<&XmlElement> = element
            .find_children("a:graphic")
            .flat_map(|e| e.find_children("a:graphicData"))
            .flat_map(|e| e.find_children("pic:pic"))
            .flat_map(|e| e.find_children("pic:blipFill"))
            .flat_map(|e| e.find_children("a:blip"))
            .collect();

        let mut result = ReadResult::empty();
        for blip in blips {
            result.extend(self.blip(blip, alt_text.clone(), href.clone()));
        }
        result
    }

    fn blip(
        &mut self,
        blip: &XmlElement,
        alt_text: Option<String>,
        href: Option<String>,
    ) -> ReadResult {
        let image = if let Some(id) = blip.attr("r:embed") {
            self.embedded_image(id)
        } else if let Some(id) = blip.attr("r:link") {
            self.linked_image(id)
        } else {
            None
        };
        let Some((path, data)) = image else {
            return ReadResult::warning("Could not find image file for a:blip element");
        };

        let result = self.image(&path, data, alt_text);
        match href {
            None => result,
            Some(href) => result.wrap(|children| {
                Element::Hyperlink(Hyperlink {
                    children,
                    href: Some(href),
                    anchor: None,
                    target_frame: None,
                })
            }),
        }
    }

    fn embedded_image(&self, relationship_id: &str) -> Option<(String, Result<Vec<u8>, String>)> {
        let target = self
            .context
            .relationships
            .find_target_by_id(relationship_id)?;
        let path = uri_to_zip_entry_name("word", target);
        let data = match self.context.docx {
            Some(docx) => docx.read_bytes(&path).map_err(|error| error.to_string()),
            None => Err(format!("could not find image '{path}'")),
        };
        Some((path, data))
    }

    fn linked_image(&self, relationship_id: &str) -> Option<(String, Result<Vec<u8>, String>)> {
        let target = self
            .context
            .relationships
            .find_target_by_id(relationship_id)?;
        Some((target.to_string(), self.context.files.open(target)))
    }

    fn imagedata(&mut self, element: &XmlElement) -> ReadResult {
        let Some(id) = element.attr("r:id") else {
            return ReadResult::warning(
                "A v:imagedata element without a relationship ID was ignored",
            );
        };
        let title = element.attr("o:title").map(str::to_string);
        match self.embedded_image(id) {
            Some((path, data)) => self.image(&path, data, title),
            None => ReadResult::warning("Could not find image file for v:imagedata element"),
        }
    }

    fn image(
        &self,
        path: &str,
        data: Result<Vec<u8>, String>,
        alt_text: Option<String>,
    ) -> ReadResult {
        let content_type = self.context.content_types.find_content_type(path);
        let mut result = ReadResult::success(Element::Image(Image {
            alt_text,
            content_type: content_type.clone(),
            data,
        }));
        if !content_type
            .as_deref()
            .is_some_and(|content_type| BROWSER_IMAGE_TYPES.contains(&content_type))
        {
            result.messages.push(Message::warning(format!(
                "Image of type {} is unlikely to display in web browsers",
                content_type.as_deref().unwrap_or("None")
            )));
        }
        result
    }
}

fn with_leading_messages(mut messages: Vec<Message>, mut result: ReadResult) -> ReadResult {
    messages.append(&mut result.messages);
    result.messages = messages;
    result
}

/// Turn `TableCellUnmerged` cells into real cells, folding vertically merged
/// cells into the rowspan of the cell above them.
fn calculate_row_spans(rows: Vec<Element>) -> ReadResult {
    if rows.iter().any(|row| !matches!(row, Element::TableRow(_))) {
        return ReadResult {
            elements: remove_unmerged_table_cells(rows),
            extra: Vec::new(),
            messages: vec![Message::warning(
                "unexpected non-row element in table, cell merging may be incorrect",
            )],
        };
    }
    let all_cells = rows.iter().all(|row| {
        row.children().is_some_and(|cells| {
            cells
                .iter()
                .all(|cell| matches!(cell, Element::TableCellUnmerged(..)))
        })
    });
    if !all_cells {
        return ReadResult {
            elements: remove_unmerged_table_cells(rows),
            extra: Vec::new(),
            messages: vec![Message::warning(
                "unexpected non-cell element in table row, cell merging may be incorrect",
            )],
        };
    }

    // Unpack into rows of (cell, vmerge) so cells can be addressed by index.
    let mut table: Vec<(bool, Vec<(TableCell, bool)>)> = rows
        .into_iter()
        .map(|row| match row {
            Element::TableRow(row) => (
                row.is_header,
                row.children
                    .into_iter()
                    .map(|cell| match cell {
                        Element::TableCellUnmerged(cell, vmerge) => (cell, vmerge),
                        _ => unreachable!("checked above"),
                    })
                    .collect(),
            ),
            _ => unreachable!("checked above"),
        })
        .collect();

    // Column index -> (row index, cell index) of the cell that starts there.
    let mut columns: HashMap<u32, (usize, usize)> = HashMap::new();
    for row_index in 0..table.len() {
        let mut column = 0;
        for cell_index in 0..table[row_index].1.len() {
            let (colspan, vmerge) = {
                let (cell, vmerge) = &table[row_index].1[cell_index];
                (cell.colspan, *vmerge)
            };
            match columns.get(&column) {
                Some(&(above_row, above_cell)) if vmerge => {
                    table[above_row].1[above_cell].0.rowspan += 1;
                }
                _ => {
                    columns.insert(column, (row_index, cell_index));
                    table[row_index].1[cell_index].1 = false;
                }
            }
            column += colspan;
        }
    }

    let elements = table
        .into_iter()
        .map(|(is_header, cells)| {
            Element::TableRow(TableRow {
                is_header,
                children: cells
                    .into_iter()
                    .filter(|(_, vmerge)| !vmerge)
                    .map(|(cell, _)| Element::TableCell(cell))
                    .collect(),
            })
        })
        .collect();
    ReadResult {
        elements,
        ..Default::default()
    }
}

fn remove_unmerged_table_cells(elements: Vec<Element>) -> Vec<Element> {
    elements
        .into_iter()
        .map(|element| {
            documents::transform_each(element, &mut |element| match element {
                Element::TableCellUnmerged(cell, _) => Element::TableCell(cell),
                other => other,
            })
        })
        .collect()
}

/// Parse `HYPERLINK "url"` or `HYPERLINK \l "anchor"` field instructions,
/// matching mammoth's regex `^\s*HYPERLINK\s+(\\l\s+)?(?:"(.*)"|([^\\]\S*))`.
/// Returns the location and whether it is an internal anchor.
fn parse_hyperlink_instruction(instr_text: &str) -> Option<(String, bool)> {
    let rest = instr_text.trim_start().strip_prefix("HYPERLINK")?;
    let trimmed = rest.trim_start();
    if trimmed.len() == rest.len() {
        return None; // needs whitespace after HYPERLINK
    }
    let mut rest = trimmed;

    let mut is_anchor = false;
    if let Some(after_switch) = rest.strip_prefix("\\l") {
        let after_whitespace = after_switch.trim_start();
        if after_whitespace.len() < after_switch.len() {
            is_anchor = true;
            rest = after_whitespace;
        }
    }

    // `"(.*)"`: greedy up to the last quote on the line.
    if let Some(quoted) = rest.strip_prefix('"') {
        let line = quoted.split('\n').next().unwrap_or("");
        if let Some(end) = line.rfind('"') {
            return Some((line[..end].to_string(), is_anchor));
        }
    }

    // `([^\\]\S*)`: a run of non-whitespace not starting with a backslash.
    let first = rest.chars().next()?;
    if first == '\\' || first == '\n' {
        return None;
    }
    let end = rest[first.len_utf8()..]
        .find(char::is_whitespace)
        .map(|index| index + first.len_utf8())
        .unwrap_or(rest.len());
    Some((rest[..end].to_string(), is_anchor))
}

fn read_paragraph_indent(element: &XmlElement) -> ParagraphIndent {
    let either = |first: &str, second: &str| {
        element
            .attr(first)
            .filter(|value| !value.is_empty())
            .or_else(|| element.attr(second))
            .map(str::to_string)
    };
    ParagraphIndent {
        start: either("w:start", "w:left"),
        end: either("w:end", "w:right"),
        first_line: element.attr("w:firstLine").map(str::to_string),
        hanging: element.attr("w:hanging").map(str::to_string),
    }
}

fn read_boolean_element(element: Option<&XmlElement>) -> bool {
    element.is_some_and(|element| read_boolean_attribute_value(element.attr("w:val")))
}

fn read_boolean_attribute_value(value: Option<&str>) -> bool {
    !matches!(value, Some("false") | Some("0"))
}

fn read_underline_element(element: Option<&XmlElement>) -> bool {
    element.is_some_and(|element| {
        !matches!(
            element.attr("w:val"),
            None | Some("false") | Some("0") | Some("none")
        )
    })
}

fn replace_fragment(uri: &str, fragment: &str) -> String {
    let base = uri.split('#').next().unwrap_or(uri);
    format!("{base}#{fragment}")
}

fn uri_to_zip_entry_name(base: &str, uri: &str) -> String {
    match uri.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None => format!("{base}/{uri}"),
    }
}

#[cfg(test)]
#[path = "body_tests.rs"]
mod tests;
