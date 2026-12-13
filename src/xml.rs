//! A small XML tree, parsed with quick-xml, using mammoth's naming scheme:
//! known namespaces become `prefix:local` (e.g. `w:p`), unknown ones become
//! `{uri}local`, and names with no namespace stay as `local`.

use std::collections::BTreeMap;

use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};

use crate::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlElement {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<XmlNode>,
}

/// Stand-in for a missing element, so lookups can be chained without
/// unwrapping at every step (mirrors mammoth's `null_xml_element`).
pub static NULL_ELEMENT: XmlElement = XmlElement {
    name: String::new(),
    attributes: BTreeMap::new(),
    children: Vec::new(),
};

impl XmlElement {
    #[cfg(test)]
    pub fn new(name: &str) -> Self {
        XmlElement {
            name: name.to_string(),
            ..Default::default()
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    pub fn find_child(&self, name: &str) -> Option<&XmlElement> {
        self.child_elements().find(|child| child.name == name)
    }

    pub fn find_child_or_null(&self, name: &str) -> &XmlElement {
        self.find_child(name).unwrap_or(&NULL_ELEMENT)
    }

    pub fn find_children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlElement> {
        self.child_elements()
            .filter(move |child| child.name == name)
    }

    pub fn child_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.children.iter().filter_map(|node| match node {
            XmlNode::Element(element) => Some(element),
            XmlNode::Text(_) => None,
        })
    }

    pub fn inner_text(&self) -> String {
        let mut text = String::new();
        collect_text(&self.children, &mut text);
        text
    }
}

fn collect_text(nodes: &[XmlNode], out: &mut String) {
    for node in nodes {
        match node {
            XmlNode::Text(value) => out.push_str(value),
            XmlNode::Element(element) => collect_text(&element.children, out),
        }
    }
}

/// Parse an XML document, mapping namespace URIs to the given prefixes.
pub fn parse(bytes: &[u8], namespaces: &[(&str, &str)]) -> Result<XmlElement, Error> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut reader = NsReader::from_reader(bytes);
    reader.config_mut().trim_text(false);

    let mut stack: Vec<XmlElement> = Vec::new();
    let mut root: Option<XmlElement> = None;
    let mut buf = Vec::new();

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_error)?;
        match event {
            Event::Start(start) => {
                let element = read_start(&reader, &start, namespaces)?;
                stack.push(element);
            }
            Event::Empty(start) => {
                let element = read_start(&reader, &start, namespaces)?;
                add_child(&mut stack, &mut root, XmlNode::Element(element));
            }
            Event::End(_) => {
                let element = stack
                    .pop()
                    .ok_or_else(|| Error::Xml("unexpected closing tag".into()))?;
                add_child(&mut stack, &mut root, XmlNode::Element(element));
            }
            Event::Text(text) => {
                if let Some(parent) = stack.last_mut() {
                    let value = text.unescape().map_err(xml_error)?;
                    parent.children.push(XmlNode::Text(value.into_owned()));
                }
            }
            Event::CData(data) => {
                if let Some(parent) = stack.last_mut() {
                    let value = String::from_utf8_lossy(&data).into_owned();
                    parent.children.push(XmlNode::Text(value));
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    root.ok_or_else(|| Error::Xml("document has no root element".into()))
}

fn add_child(stack: &mut [XmlElement], root: &mut Option<XmlElement>, node: XmlNode) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => {
            if let XmlNode::Element(element) = node {
                *root = Some(element);
            }
        }
    }
}

fn read_start(
    reader: &NsReader<&[u8]>,
    start: &BytesStart,
    namespaces: &[(&str, &str)],
) -> Result<XmlElement, Error> {
    let (ns, local) = reader.resolve_element(start.name());
    let name = convert_name(ns, local.as_ref(), namespaces);

    let mut attributes = BTreeMap::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        if attribute.key.as_namespace_binding().is_some() {
            continue;
        }
        let (ns, local) = reader.resolve_attribute(attribute.key);
        let key = convert_name(ns, local.as_ref(), namespaces);
        let value = attribute.unescape_value().map_err(xml_error)?.into_owned();
        attributes.insert(key, value);
    }

    Ok(XmlElement {
        name,
        attributes,
        children: Vec::new(),
    })
}

fn convert_name(ns: ResolveResult, local: &[u8], namespaces: &[(&str, &str)]) -> String {
    let local = String::from_utf8_lossy(local);
    match ns {
        ResolveResult::Bound(Namespace(uri)) => {
            let uri = String::from_utf8_lossy(uri);
            match namespaces.iter().find(|(_, known)| *known == uri) {
                Some((prefix, _)) => format!("{prefix}:{local}"),
                None => format!("{{{uri}}}{local}"),
            }
        }
        _ => local.into_owned(),
    }
}

fn xml_error(error: impl std::fmt::Display) -> Error {
    Error::Xml(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &[(&str, &str)] = &[("w", "urn:w")];

    #[test]
    fn known_namespaces_become_prefixes() {
        let root = parse(br#"<w:doc xmlns:w="urn:w" w:val="1" plain="2"/>"#, NS).unwrap();
        assert_eq!(root.name, "w:doc");
        assert_eq!(root.attr("w:val"), Some("1"));
        assert_eq!(root.attr("plain"), Some("2"));
    }

    #[test]
    fn unknown_namespaces_are_kept_in_braces() {
        let root = parse(br#"<x:doc xmlns:x="urn:other"/>"#, NS).unwrap();
        assert_eq!(root.name, "{urn:other}doc");
    }

    #[test]
    fn text_and_entities_are_read() {
        let root = parse(br#"<a> one &amp; <b>two</b></a>"#, NS).unwrap();
        assert_eq!(root.inner_text(), " one & two");
    }

    #[test]
    fn elements_attributes_and_children() {
        let root = parse(br#"<body/>"#, NS).unwrap();
        assert_eq!((root.name.as_str(), root.children.len()), ("body", 0));
        let root = parse(br#"<body></body>"#, NS).unwrap();
        assert!(root.children.is_empty());
        let root = parse(br#"<body name="bob"/>"#, NS).unwrap();
        assert_eq!(root.attr("name"), Some("bob"));
        let root = parse(br#"<body>Hello!</body>"#, NS).unwrap();
        assert_eq!(root.children, vec![XmlNode::Text("Hello!".into())]);
        let root = parse(br#"<body>Hello!<br/></body>"#, NS).unwrap();
        assert_eq!(root.children.len(), 2);
        let root = parse(br#"<body><a/><b/></body>"#, NS).unwrap();
        let names: Vec<&str> = root.child_elements().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
    }

    #[test]
    fn whitespace_between_declaration_and_root_is_ignored() {
        let root = parse(b"<?xml version=\"1.0\" ?>\n  <body/>", NS).unwrap();
        assert_eq!(root.name, "body");
    }

    #[test]
    fn badly_formed_xml_is_an_error() {
        assert!(parse(b"<a><b></a>", NS).is_err());
        assert!(parse(b"", NS).is_err());
    }

    #[test]
    fn find_child_returns_first_match_and_ignores_text() {
        let root = parse(br#"<r>text<a n="1"/><b/><a n="2"/></r>"#, NS).unwrap();
        assert_eq!(root.find_child("a").and_then(|a| a.attr("n")), Some("1"));
        assert!(root.find_child("c").is_none());
        assert!(parse(b"<r/>", NS).unwrap().find_child("a").is_none());
    }

    #[test]
    fn byte_order_mark_is_ignored() {
        let root = parse(b"\xEF\xBB\xBF<a/>", NS).unwrap();
        assert_eq!(root.name, "a");
    }
}
