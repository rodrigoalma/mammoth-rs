//! The HTML tree produced by conversion, plus the clean-up passes
//! (strip empty elements, collapse adjacent matching elements) and the writer.

use std::collections::BTreeMap;

pub type Attributes = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    /// The first name is the one written; the others are names this tag may
    /// collapse into (e.g. `ul|ol`).
    pub tag_names: Vec<String>,
    pub attributes: Attributes,
    pub collapsible: bool,
    pub separator: Option<String>,
}

impl Tag {
    pub fn new(tag_names: &[&str], attributes: Attributes, collapsible: bool) -> Self {
        Tag {
            tag_names: tag_names.iter().map(|name| name.to_string()).collect(),
            attributes,
            collapsible,
            separator: None,
        }
    }

    pub fn tag_name(&self) -> &str {
        &self.tag_names[0]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlElement {
    pub tag: Tag,
    pub children: Vec<Node>,
}

const VOID_TAG_NAMES: &[&str] = &["br", "hr", "img", "input"];

impl HtmlElement {
    pub fn is_void(&self) -> bool {
        self.children.is_empty() && VOID_TAG_NAMES.contains(&self.tag.tag_name())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Text(String),
    Element(HtmlElement),
    /// Keeps an otherwise empty element from being stripped.
    ForceWrite,
}

pub fn text(value: impl Into<String>) -> Node {
    Node::Text(value.into())
}

pub fn element(tag_name: &str, attributes: Attributes, children: Vec<Node>) -> Node {
    Node::Element(HtmlElement {
        tag: Tag::new(&[tag_name], attributes, false),
        children,
    })
}

pub fn collapsible_element(tag_name: &str, attributes: Attributes, children: Vec<Node>) -> Node {
    Node::Element(HtmlElement {
        tag: Tag::new(&[tag_name], attributes, true),
        children,
    })
}

/// Remove empty text nodes and elements that end up with no content.
pub fn strip_empty(nodes: Vec<Node>) -> Vec<Node> {
    nodes.into_iter().filter_map(strip_empty_node).collect()
}

fn strip_empty_node(node: Node) -> Option<Node> {
    match node {
        Node::Text(value) if value.is_empty() => None,
        Node::Element(element) => {
            let stripped = HtmlElement {
                children: strip_empty(element.children),
                tag: element.tag,
            };
            if stripped.children.is_empty() && !stripped.is_void() {
                None
            } else {
                Some(Node::Element(stripped))
            }
        }
        other => Some(other),
    }
}

/// Merge each collapsible element into the previous sibling when it matches,
/// e.g. two adjacent `<strong>` runs become one.
pub fn collapse(nodes: Vec<Node>) -> Vec<Node> {
    let mut collapsed = Vec::with_capacity(nodes.len());
    for node in nodes {
        collapsing_add(&mut collapsed, node);
    }
    collapsed
}

fn collapse_node(node: Node) -> Node {
    match node {
        Node::Element(element) => Node::Element(HtmlElement {
            children: collapse(element.children),
            tag: element.tag,
        }),
        other => other,
    }
}

fn collapsing_add(collapsed: &mut Vec<Node>, node: Node) {
    let node = collapse_node(node);
    if let Node::Element(new) = node {
        let can_merge = new.tag.collapsible
            && matches!(collapsed.last(), Some(Node::Element(last)) if is_match(last, &new));
        if can_merge {
            if let Some(Node::Element(last)) = collapsed.last_mut() {
                if let Some(separator) = &new.tag.separator {
                    last.children.push(text(separator.clone()));
                }
                for child in new.children {
                    collapsing_add(&mut last.children, child);
                }
            }
        } else {
            collapsed.push(Node::Element(new));
        }
    } else {
        collapsed.push(node);
    }
}

fn is_match(first: &HtmlElement, second: &HtmlElement) -> bool {
    second
        .tag
        .tag_names
        .iter()
        .any(|name| name == first.tag.tag_name())
        && first.tag.attributes == second.tag.attributes
}

/// Receives the HTML tree as a stream of events. [`HtmlWriter`] produces
/// HTML; a Markdown writer is used for [`crate::OutputFormat::Markdown`].
pub trait Writer {
    fn text(&mut self, text: &str);
    fn start(&mut self, name: &str, attributes: &Attributes);
    fn end(&mut self, name: &str);
    fn self_closing(&mut self, name: &str, attributes: &Attributes);
    fn finish(self) -> String;
}

/// Feed nodes to a writer.
pub fn write_to<W: Writer>(nodes: &[Node], writer: &mut W) {
    for node in nodes {
        match node {
            Node::Text(value) => writer.text(value),
            Node::ForceWrite => {}
            Node::Element(element) => {
                let name = element.tag.tag_name();
                if element.is_void() {
                    writer.self_closing(name, &element.tag.attributes);
                } else {
                    writer.start(name, &element.tag.attributes);
                    write_to(&element.children, writer);
                    writer.end(name);
                }
            }
        }
    }
}

/// Serialise nodes to an HTML string.
pub fn write(nodes: &[Node]) -> String {
    let mut writer = HtmlWriter::default();
    write_to(nodes, &mut writer);
    writer.finish()
}

#[derive(Debug, Default)]
pub struct HtmlWriter {
    out: String,
}

impl HtmlWriter {
    fn open_tag(&mut self, name: &str, attributes: &Attributes) {
        self.out.push('<');
        self.out.push_str(name);
        for (key, value) in attributes {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            escape_into(value, &mut self.out);
            self.out.push('"');
        }
    }
}

impl Writer for HtmlWriter {
    fn text(&mut self, text: &str) {
        escape_into(text, &mut self.out);
    }

    fn start(&mut self, name: &str, attributes: &Attributes) {
        self.open_tag(name, attributes);
        self.out.push('>');
    }

    fn end(&mut self, name: &str) {
        self.out.push_str("</");
        self.out.push_str(name);
        self.out.push('>');
    }

    fn self_closing(&mut self, name: &str, attributes: &Attributes) {
        self.open_tag(name, attributes);
        self.out.push_str(" />");
    }

    fn finish(self) -> String {
        self.out
    }
}

pub(crate) fn escape_into(value: &str, out: &mut String) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(pairs: &[(&str, &str)]) -> Attributes {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn empty_text_and_elements_are_stripped() {
        let nodes = vec![element("p", attrs(&[]), vec![text("")]), text("x")];
        assert_eq!(strip_empty(nodes), vec![text("x")]);
    }

    #[test]
    fn void_elements_are_kept() {
        let nodes = vec![element("br", attrs(&[]), vec![])];
        assert_eq!(write(&strip_empty(nodes)), "<br />");
    }

    #[test]
    fn force_write_keeps_empty_elements() {
        let nodes = vec![element("p", attrs(&[]), vec![Node::ForceWrite])];
        assert_eq!(write(&strip_empty(nodes)), "<p></p>");
    }

    #[test]
    fn adjacent_collapsible_elements_merge() {
        let nodes = vec![
            collapsible_element("strong", attrs(&[]), vec![text("a")]),
            collapsible_element("strong", attrs(&[]), vec![text("b")]),
        ];
        assert_eq!(write(&collapse(nodes)), "<strong>ab</strong>");
    }

    #[test]
    fn elements_with_different_attributes_do_not_merge() {
        let nodes = vec![
            collapsible_element("a", attrs(&[("href", "1")]), vec![text("a")]),
            collapsible_element("a", attrs(&[("href", "2")]), vec![text("b")]),
        ];
        assert_eq!(
            write(&collapse(nodes)),
            "<a href=\"1\">a</a><a href=\"2\">b</a>"
        );
    }

    #[test]
    fn text_and_attributes_are_escaped() {
        let nodes = vec![element(
            "a",
            attrs(&[("title", "\"x\"")]),
            vec![text("<&>")],
        )];
        assert_eq!(
            write(&nodes),
            "<a title=\"&quot;x&quot;\">&lt;&amp;&gt;</a>"
        );
    }
}
