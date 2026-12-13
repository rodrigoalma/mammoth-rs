//! Reads the body of a document part (`w:body`, a footnote, a comment...)
//! into document elements. Port of mammoth's `docx/body_xml.py`.

use crate::documents::{BreakType, Element, Hyperlink, Paragraph, Run, VerticalAlignment};
use crate::results::Message;
use crate::xml::{XmlElement, XmlNode};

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

    fn warning(message: String) -> Self {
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

pub(crate) struct BodyReader<'a> {
    styles: &'a Styles,
    relationships: &'a Relationships,
    /// Contents of paragraphs marked as deleted, which Word merges into the
    /// following paragraph (ECMA-376 17.13.5.15).
    deleted_paragraph_contents: Vec<XmlNode>,
}

impl<'a> BodyReader<'a> {
    pub fn new(styles: &'a Styles, relationships: &'a Relationships) -> Self {
        BodyReader {
            styles,
            relationships,
            deleted_paragraph_contents: Vec::new(),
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
            "w:tab" => ReadResult::success(Element::Tab),
            "w:noBreakHyphen" => ReadResult::success(Element::Text("\u{2011}".into())),
            "w:softHyphen" => ReadResult::success(Element::Text("\u{00ad}".into())),
            "w:br" => self.break_(element),
            "w:hyperlink" => self.hyperlink(element),
            "w:bookmarkStart" => self.bookmark_start(element),
            "w:pict" => self.read_all(&element.children).into_extra(),
            "mc:AlternateContent" => {
                self.read_all(&element.find_child_or_null("mc:Fallback").children)
            }
            // Checkbox content controls are handled in a later milestone;
            // for now read the control's content as-is.
            "w:sdt" => self.read_all(&element.find_child_or_null("w:sdtContent").children),
            _ if TRANSPARENT_ELEMENTS.contains(&name) => self.read_all(&element.children),
            _ if IGNORED_ELEMENTS.contains(&name) => ReadResult::empty(),
            _ => ReadResult::warning(format!("An unrecognised element was ignored: {name}")),
        }
    }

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

        let (style_id, style_name, mut messages) =
            self.read_style(properties, "w:pStyle", "Paragraph", &self.styles.paragraph);
        let children = self.read_all(&children_xml);
        messages.extend(children.messages);

        ReadResult {
            elements: vec![Element::Paragraph(Paragraph {
                children: children.elements,
                style_id,
                style_name,
                alignment,
            })],
            extra: children.extra,
            messages,
        }
        .append_extra()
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

        let (style_id, style_name, mut messages) =
            self.read_style(properties, "w:rStyle", "Run", &self.styles.character);
        let children = self.read_all(&element.children);
        messages.extend(children.messages);

        ReadResult {
            elements: vec![Element::Run(Run {
                children: children.elements,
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
            })],
            extra: children.extra,
            messages,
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
                let Some(target) = self.relationships.find_target_by_id(id) else {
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

        ReadResult {
            elements: vec![Element::Hyperlink(Hyperlink {
                children: children.elements,
                href,
                anchor,
                target_frame,
            })],
            extra: children.extra,
            messages: children.messages,
        }
    }

    fn bookmark_start(&mut self, element: &XmlElement) -> ReadResult {
        match element.attr("w:name") {
            None | Some("_GoBack") => ReadResult::empty(),
            Some(name) => ReadResult::success(Element::Bookmark {
                name: name.to_string(),
            }),
        }
    }

    fn read_style(
        &self,
        properties: &XmlElement,
        style_tag_name: &str,
        style_type: &str,
        styles: &std::collections::HashMap<String, Style>,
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
}

fn read_boolean_element(element: Option<&XmlElement>) -> bool {
    match element {
        None => false,
        Some(element) => !matches!(element.attr("w:val"), Some("false") | Some("0")),
    }
}

fn read_underline_element(element: Option<&XmlElement>) -> bool {
    match element {
        None => false,
        Some(element) => !matches!(
            element.attr("w:val"),
            None | Some("false") | Some("0") | Some("none")
        ),
    }
}

fn replace_fragment(uri: &str, fragment: &str) -> String {
    let base = uri.split('#').next().unwrap_or(uri);
    format!("{base}#{fragment}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::XmlNode;

    fn el(name: &str, attrs: &[(&str, &str)], children: Vec<XmlNode>) -> XmlNode {
        let mut element = XmlElement::new(name);
        for (k, v) in attrs {
            element.attributes.insert(k.to_string(), v.to_string());
        }
        element.children = children;
        XmlNode::Element(element)
    }

    fn text(value: &str) -> XmlNode {
        XmlNode::Text(value.to_string())
    }

    fn read(node: XmlNode) -> ReadResult {
        let styles = Styles::default();
        let relationships = Relationships::default();
        let mut reader = BodyReader::new(&styles, &relationships);
        reader.read_all(&[node])
    }

    fn run_of(result: &ReadResult) -> &Run {
        match &result.elements[0] {
            Element::Run(run) => run,
            other => panic!("expected run, got {other:?}"),
        }
    }

    #[test]
    fn bold_is_read_and_can_be_turned_off() {
        let on = read(el(
            "w:r",
            &[],
            vec![el("w:rPr", &[], vec![el("w:b", &[], vec![])])],
        ));
        assert!(run_of(&on).is_bold);
        let off = read(el(
            "w:r",
            &[],
            vec![el("w:rPr", &[], vec![el("w:b", &[("w:val", "0")], vec![])])],
        ));
        assert!(!run_of(&off).is_bold);
    }

    #[test]
    fn underline_needs_a_value() {
        let none = read(el(
            "w:r",
            &[],
            vec![el("w:rPr", &[], vec![el("w:u", &[], vec![])])],
        ));
        assert!(!run_of(&none).is_underline);
        let single = read(el(
            "w:r",
            &[],
            vec![el(
                "w:rPr",
                &[],
                vec![el("w:u", &[("w:val", "single")], vec![])],
            )],
        ));
        assert!(run_of(&single).is_underline);
    }

    #[test]
    fn font_size_is_halved() {
        let result = read(el(
            "w:r",
            &[],
            vec![el(
                "w:rPr",
                &[],
                vec![el("w:sz", &[("w:val", "28")], vec![])],
            )],
        ));
        assert_eq!(run_of(&result).font_size, Some(14.0));
    }

    #[test]
    fn unknown_elements_warn() {
        let result = read(el("w:mystery", &[], vec![]));
        assert_eq!(
            result.messages,
            vec![Message::warning(
                "An unrecognised element was ignored: w:mystery"
            )]
        );
    }

    #[test]
    fn undefined_paragraph_style_warns() {
        let result = read(el(
            "w:p",
            &[],
            vec![el(
                "w:pPr",
                &[],
                vec![el("w:pStyle", &[("w:val", "Fancy")], vec![])],
            )],
        ));
        assert_eq!(
            result.messages,
            vec![Message::warning(
                "Paragraph style with ID Fancy was referenced but not defined in the document"
            )]
        );
    }

    #[test]
    fn deleted_paragraph_contents_join_the_next_paragraph() {
        let deleted = el(
            "w:p",
            &[],
            vec![
                el(
                    "w:pPr",
                    &[],
                    vec![el("w:rPr", &[], vec![el("w:del", &[], vec![])])],
                ),
                el("w:r", &[], vec![el("w:t", &[], vec![text("One")])]),
            ],
        );
        let next = el(
            "w:p",
            &[],
            vec![el("w:r", &[], vec![el("w:t", &[], vec![text("Two")])])],
        );
        let styles = Styles::default();
        let relationships = Relationships::default();
        let mut reader = BodyReader::new(&styles, &relationships);
        let result = reader.read_all(&[deleted, next]);
        assert_eq!(result.elements.len(), 1);
        let Element::Paragraph(paragraph) = &result.elements[0] else {
            panic!()
        };
        assert_eq!(paragraph.children.len(), 2);
    }

    #[test]
    fn text_box_paragraphs_are_lifted_after_the_paragraph() {
        let inner = el(
            "w:p",
            &[],
            vec![el("w:r", &[], vec![el("w:t", &[], vec![text("Box")])])],
        );
        let outer = el(
            "w:p",
            &[],
            vec![el(
                "w:r",
                &[],
                vec![el(
                    "w:pict",
                    &[],
                    vec![el(
                        "v:shape",
                        &[],
                        vec![el(
                            "v:textbox",
                            &[],
                            vec![el("w:txbxContent", &[], vec![inner])],
                        )],
                    )],
                )],
            )],
        );
        let result = read(outer);
        assert_eq!(result.elements.len(), 2);
    }

    #[test]
    fn replace_fragment_swaps_existing_fragment() {
        assert_eq!(replace_fragment("http://a/b#c", "d"), "http://a/b#d");
        assert_eq!(replace_fragment("http://a/b", "d"), "http://a/b#d");
    }
}
