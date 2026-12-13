//! Style mappings: which document elements turn into which HTML.
//!
//! Mammoth describes these with a small text language
//! (`p[style-name='Heading 1'] => h1:fresh`). The parser for that language is
//! a later milestone; for now mappings are built in code, and the default
//! style map below mirrors mammoth's built-in one (minus lists, which arrive
//! with numbering support).

mod parser;

pub use parser::{ParseError, parse_style_map, parse_style_mapping};

use crate::documents::{BreakType, NumberingLevel};
use crate::html::{Attributes, Node, Tag};

/// How a style name in a mapping is compared with the document's style name.
#[derive(Debug, Clone, PartialEq)]
pub enum StringMatcher {
    /// Case-insensitive equality.
    EqualTo(String),
    /// Case-insensitive prefix match.
    StartsWith(String),
}

impl StringMatcher {
    pub fn matches(&self, other: &str) -> bool {
        match self {
            StringMatcher::EqualTo(value) => value.to_uppercase() == other.to_uppercase(),
            StringMatcher::StartsWith(value) => {
                other.to_uppercase().starts_with(&value.to_uppercase())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleMatcher {
    pub style_id: Option<String>,
    pub style_name: Option<StringMatcher>,
}

impl StyleMatcher {
    pub fn any() -> Self {
        Self::default()
    }

    pub fn id(style_id: &str) -> Self {
        StyleMatcher {
            style_id: Some(style_id.to_string()),
            style_name: None,
        }
    }

    pub fn name(style_name: &str) -> Self {
        StyleMatcher {
            style_id: None,
            style_name: Some(StringMatcher::EqualTo(style_name.to_string())),
        }
    }

    pub(crate) fn matches(&self, style_id: Option<&str>, style_name: Option<&str>) -> bool {
        let id_matches = match &self.style_id {
            None => true,
            Some(expected) => style_id == Some(expected.as_str()),
        };
        let name_matches = match &self.style_name {
            None => true,
            Some(matcher) => style_name.is_some_and(|name| matcher.matches(name)),
        };
        id_matches && name_matches
    }
}

/// Matches paragraphs by style and, optionally, list level.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParagraphMatcher {
    pub style: StyleMatcher,
    pub numbering: Option<NumberingLevel>,
}

impl ParagraphMatcher {
    /// List items at a 1-based nesting `level`.
    pub fn list(level: u32, is_ordered: bool) -> Self {
        ParagraphMatcher {
            style: StyleMatcher::any(),
            numbering: Some(NumberingLevel {
                level_index: (level.saturating_sub(1)).to_string(),
                is_ordered,
            }),
        }
    }

    pub(crate) fn matches(
        &self,
        style_id: Option<&str>,
        style_name: Option<&str>,
        numbering: Option<&NumberingLevel>,
    ) -> bool {
        self.style.matches(style_id, style_name)
            && self
                .numbering
                .as_ref()
                .is_none_or(|expected| Some(expected) == numbering)
    }
}

impl From<StyleMatcher> for ParagraphMatcher {
    fn from(style: StyleMatcher) -> Self {
        ParagraphMatcher {
            style,
            numbering: None,
        }
    }
}

/// The left-hand side of a style mapping.
#[derive(Debug, Clone, PartialEq)]
pub enum DocumentMatcher {
    Paragraph(ParagraphMatcher),
    Run(StyleMatcher),
    Table(StyleMatcher),
    Bold,
    Italic,
    Underline,
    Strikethrough,
    AllCaps,
    SmallCaps,
    Highlight { color: Option<String> },
    CommentReference,
    Break(BreakType),
}

/// The right-hand side of a style mapping.
#[derive(Debug, Clone, PartialEq)]
pub enum HtmlPath {
    /// Wrap content in these elements, outermost first. An empty list means
    /// "keep the content, add no wrapper".
    Elements(Vec<Tag>),
    /// Drop the content entirely.
    Ignore,
}

impl HtmlPath {
    pub fn empty() -> Self {
        HtmlPath::Elements(Vec::new())
    }

    /// A single element. `fresh` elements never merge with a matching neighbour.
    pub fn element(tag_name: &str, fresh: bool) -> Self {
        HtmlPath::Elements(vec![path_element(&[tag_name], fresh)])
    }

    /// Nested elements, outermost first. Each element is a list of
    /// alternative tag names (the first is written) and whether it's fresh.
    pub fn elements(elements: &[(&[&str], bool)]) -> Self {
        HtmlPath::Elements(
            elements
                .iter()
                .map(|(names, fresh)| path_element(names, *fresh))
                .collect(),
        )
    }

    pub fn wrap(&self, nodes: Vec<Node>) -> Vec<Node> {
        match self {
            HtmlPath::Ignore => Vec::new(),
            HtmlPath::Elements(tags) => tags.iter().rev().fold(nodes, |children, tag| {
                vec![Node::Element(crate::html::HtmlElement {
                    tag: tag.clone(),
                    children,
                })]
            }),
        }
    }
}

pub fn path_element(tag_names: &[&str], fresh: bool) -> Tag {
    Tag::new(tag_names, Attributes::new(), !fresh)
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleMapping {
    pub document_matcher: DocumentMatcher,
    pub html_path: HtmlPath,
}

impl StyleMapping {
    pub fn new(document_matcher: DocumentMatcher, html_path: HtmlPath) -> Self {
        StyleMapping {
            document_matcher,
            html_path,
        }
    }
}

/// Mammoth's built-in style map, in mammoth's own text format.
pub const DEFAULT_STYLE_MAP: &str = r#"
p.Heading1 => h1:fresh
p.Heading2 => h2:fresh
p.Heading3 => h3:fresh
p.Heading4 => h4:fresh
p.Heading5 => h5:fresh
p.Heading6 => h6:fresh
p[style-name='Heading 1'] => h1:fresh
p[style-name='Heading 2'] => h2:fresh
p[style-name='Heading 3'] => h3:fresh
p[style-name='Heading 4'] => h4:fresh
p[style-name='Heading 5'] => h5:fresh
p[style-name='Heading 6'] => h6:fresh
p[style-name='heading 1'] => h1:fresh
p[style-name='heading 2'] => h2:fresh
p[style-name='heading 3'] => h3:fresh
p[style-name='heading 4'] => h4:fresh
p[style-name='heading 5'] => h5:fresh
p[style-name='heading 6'] => h6:fresh

# Apple Pages
p.Heading => h1:fresh
p[style-name='Heading'] => h1:fresh

r[style-name='Strong'] => strong

p[style-name='footnote text'] => p:fresh
r[style-name='footnote reference'] =>
p[style-name='endnote text'] => p:fresh
r[style-name='endnote reference'] =>
p[style-name='annotation text'] => p:fresh
r[style-name='annotation reference'] =>

# LibreOffice
p[style-name='Footnote'] => p:fresh
r[style-name='Footnote anchor'] =>
p[style-name='Endnote'] => p:fresh
r[style-name='Endnote anchor'] =>

p:unordered-list(1) => ul > li:fresh
p:unordered-list(2) => ul|ol > li > ul > li:fresh
p:unordered-list(3) => ul|ol > li > ul|ol > li > ul > li:fresh
p:unordered-list(4) => ul|ol > li > ul|ol > li > ul|ol > li > ul > li:fresh
p:unordered-list(5) => ul|ol > li > ul|ol > li > ul|ol > li > ul|ol > li > ul > li:fresh
p:ordered-list(1) => ol > li:fresh
p:ordered-list(2) => ul|ol > li > ol > li:fresh
p:ordered-list(3) => ul|ol > li > ul|ol > li > ol > li:fresh
p:ordered-list(4) => ul|ol > li > ul|ol > li > ul|ol > li > ol > li:fresh
p:ordered-list(5) => ul|ol > li > ul|ol > li > ul|ol > li > ul|ol > li > ol > li:fresh

r[style-name='Hyperlink'] =>

p[style-name='Normal'] => p:fresh

# Apple Pages
p.Body => p:fresh
p[style-name='Body'] => p:fresh
"#;

/// Mammoth's built-in style map, checked after any custom mappings.
pub fn default_style_map() -> Vec<StyleMapping> {
    static DEFAULT: std::sync::OnceLock<Vec<StyleMapping>> = std::sync::OnceLock::new();
    DEFAULT
        .get_or_init(|| parse_style_map(DEFAULT_STYLE_MAP).value)
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_names_match_case_insensitively() {
        assert!(StyleMatcher::name("heading 1").matches(None, Some("Heading 1")));
        assert!(!StyleMatcher::name("heading 1").matches(None, None));
    }

    #[test]
    fn prefix_matcher() {
        assert!(StringMatcher::StartsWith("Head".into()).matches("heading 2"));
    }

    #[test]
    fn ignore_path_drops_content() {
        assert!(
            HtmlPath::Ignore
                .wrap(vec![crate::html::text("x")])
                .is_empty()
        );
    }
}
