//! Converting the document model to HTML. Port of mammoth's `conversion.py`.

use crate::documents::{
    BreakType, Document, Element, Hyperlink, Paragraph, Run, VerticalAlignment,
};
use crate::html::{self, Attributes, Node};
use crate::results::{ConversionResult, Message};
use crate::style_map::{DocumentMatcher, HtmlPath, StyleMapping, path_element};

pub(crate) struct Converter<'a> {
    style_map: &'a [StyleMapping],
    id_prefix: &'a str,
    ignore_empty_paragraphs: bool,
    messages: Vec<Message>,
}

/// What a style mapping is being looked up for.
enum Target<'e> {
    Paragraph(&'e Paragraph),
    Run(&'e Run),
    Bold,
    Italic,
    Underline,
    Strikethrough,
    AllCaps,
    SmallCaps,
    Highlight(&'e str),
    Break(BreakType),
}

pub(crate) fn convert_document(
    document: &Document,
    style_map: &[StyleMapping],
    id_prefix: &str,
    ignore_empty_paragraphs: bool,
) -> ConversionResult<String> {
    let mut converter = Converter {
        style_map,
        id_prefix,
        ignore_empty_paragraphs,
        messages: Vec::new(),
    };
    let nodes = converter.visit_all(&document.children);
    let html = html::write(&html::collapse(html::strip_empty(nodes)));
    ConversionResult::new(html, converter.messages)
}

impl Converter<'_> {
    fn visit_all(&mut self, elements: &[Element]) -> Vec<Node> {
        elements
            .iter()
            .flat_map(|element| self.visit(element))
            .collect()
    }

    fn visit(&mut self, element: &Element) -> Vec<Node> {
        match element {
            Element::Paragraph(paragraph) => self.visit_paragraph(paragraph),
            Element::Run(run) => self.visit_run(run),
            Element::Text(value) => vec![html::text(value.clone())],
            Element::Tab => vec![html::text("\t")],
            Element::Break(break_type) => self.visit_break(*break_type),
            Element::Hyperlink(hyperlink) => self.visit_hyperlink(hyperlink),
            Element::Bookmark { name } => {
                let mut attributes = Attributes::new();
                attributes.insert("id".into(), self.html_id(name));
                vec![html::collapsible_element(
                    "a",
                    attributes,
                    vec![Node::ForceWrite],
                )]
            }
        }
    }

    fn visit_paragraph(&mut self, paragraph: &Paragraph) -> Vec<Node> {
        let default = HtmlPath::element("p", true);
        let path = self.find_html_path(
            Target::Paragraph(paragraph),
            "paragraph",
            paragraph.style_id.as_deref(),
            paragraph.style_name.as_deref(),
            default,
        );
        let mut children = Vec::new();
        if !self.ignore_empty_paragraphs {
            children.push(Node::ForceWrite);
        }
        children.extend(self.visit_all(&paragraph.children));
        path.wrap(children)
    }

    fn visit_run(&mut self, run: &Run) -> Vec<Node> {
        // Paths earlier in this list end up innermost.
        let mut paths = Vec::new();
        if let Some(color) = &run.highlight
            && let Some(path) = self.find_style(&Target::Highlight(color))
        {
            paths.push(path);
        }
        if run.is_small_caps {
            paths.push(self.run_property_path(Target::SmallCaps, None));
        }
        if run.is_all_caps {
            paths.push(self.run_property_path(Target::AllCaps, None));
        }
        if run.is_strikethrough {
            paths.push(self.run_property_path(Target::Strikethrough, Some("s")));
        }
        if run.is_underline {
            paths.push(self.run_property_path(Target::Underline, None));
        }
        match run.vertical_alignment {
            VerticalAlignment::Subscript => paths.push(HtmlPath::element("sub", false)),
            VerticalAlignment::Superscript => paths.push(HtmlPath::element("sup", false)),
            VerticalAlignment::Baseline => {}
        }
        if run.is_italic {
            paths.push(self.run_property_path(Target::Italic, Some("em")));
        }
        if run.is_bold {
            paths.push(self.run_property_path(Target::Bold, Some("strong")));
        }
        paths.push(self.find_html_path(
            Target::Run(run),
            "run",
            run.style_id.as_deref(),
            run.style_name.as_deref(),
            HtmlPath::empty(),
        ));

        let mut nodes = self.visit_all(&run.children);
        for path in &paths {
            nodes = path.wrap(nodes);
        }
        nodes
    }

    fn visit_break(&mut self, break_type: BreakType) -> Vec<Node> {
        let path = match self.find_style(&Target::Break(break_type)) {
            Some(path) => path,
            None if break_type == BreakType::Line => {
                HtmlPath::Elements(vec![path_element(&["br"], true)])
            }
            None => HtmlPath::empty(),
        };
        path.wrap(Vec::new())
    }

    fn visit_hyperlink(&mut self, hyperlink: &Hyperlink) -> Vec<Node> {
        let href = match &hyperlink.anchor {
            Some(anchor) => format!("#{}", self.html_id(anchor)),
            None => hyperlink.href.clone().unwrap_or_default(),
        };
        let mut attributes = Attributes::new();
        attributes.insert("href".into(), href);
        if let Some(target_frame) = &hyperlink.target_frame {
            attributes.insert("target".into(), target_frame.clone());
        }
        let children = self.visit_all(&hyperlink.children);
        vec![html::collapsible_element("a", attributes, children)]
    }

    fn run_property_path(&self, target: Target, default: Option<&str>) -> HtmlPath {
        match self.find_style(&target) {
            Some(path) => path,
            None => match default {
                Some(tag) => HtmlPath::element(tag, false),
                None => HtmlPath::empty(),
            },
        }
    }

    fn find_html_path(
        &mut self,
        target: Target,
        element_type: &str,
        style_id: Option<&str>,
        style_name: Option<&str>,
        default: HtmlPath,
    ) -> HtmlPath {
        if let Some(path) = self.find_style(&target) {
            return path;
        }
        if let Some(style_id) = style_id {
            self.messages.push(Message::warning(format!(
                "Unrecognised {element_type} style: {} (Style ID: {style_id})",
                style_name.unwrap_or("None"),
            )));
        }
        default
    }

    fn find_style(&self, target: &Target) -> Option<HtmlPath> {
        self.style_map
            .iter()
            .find(|mapping| matches(&mapping.document_matcher, target))
            .map(|mapping| mapping.html_path.clone())
    }

    fn html_id(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.id_prefix)
    }
}

fn matches(matcher: &DocumentMatcher, target: &Target) -> bool {
    match (matcher, target) {
        (DocumentMatcher::Paragraph(style), Target::Paragraph(paragraph)) => style.matches(
            paragraph.style_id.as_deref(),
            paragraph.style_name.as_deref(),
        ),
        (DocumentMatcher::Run(style), Target::Run(run)) => {
            style.matches(run.style_id.as_deref(), run.style_name.as_deref())
        }
        (DocumentMatcher::Bold, Target::Bold)
        | (DocumentMatcher::Italic, Target::Italic)
        | (DocumentMatcher::Underline, Target::Underline)
        | (DocumentMatcher::Strikethrough, Target::Strikethrough)
        | (DocumentMatcher::AllCaps, Target::AllCaps)
        | (DocumentMatcher::SmallCaps, Target::SmallCaps) => true,
        (DocumentMatcher::Highlight { color }, Target::Highlight(actual)) => {
            color.as_deref().is_none_or(|expected| expected == *actual)
        }
        (DocumentMatcher::Break(expected), Target::Break(actual)) => expected == actual,
        _ => false,
    }
}
