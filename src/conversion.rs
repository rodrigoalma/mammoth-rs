//! Converting the document model to HTML. Port of mammoth's `conversion.py`.

use crate::documents::{
    BreakType, Comment, Document, Element, Hyperlink, NoteType, Paragraph, Run, Table, TableCell,
    TableRow, VerticalAlignment,
};
use crate::html::{self, Attributes, Node};
use crate::images::ImageConverter;
use crate::results::{ConversionResult, Message};
use crate::style_map::{DocumentMatcher, HtmlPath, StyleMapping, path_element};

const UP_ARROW: &str = "↑";

pub(crate) struct ConvertOptions<'a> {
    pub style_map: &'a [StyleMapping],
    pub id_prefix: &'a str,
    pub ignore_empty_paragraphs: bool,
    pub convert_image: &'a ImageConverter,
}

struct Converter<'a> {
    options: ConvertOptions<'a>,
    document: &'a Document,
    messages: Vec<Message>,
    /// Inside a table's header rows, cells are written as `<th>`.
    is_table_header: bool,
    note_references: Vec<(NoteType, String)>,
    /// (label, comment) for each comment referenced so far.
    referenced_comments: Vec<(String, &'a Comment)>,
}

/// What a style mapping is being looked up for.
enum Target<'e> {
    Paragraph(&'e Paragraph),
    Run(&'e Run),
    Table(&'e Table),
    Bold,
    Italic,
    Underline,
    Strikethrough,
    AllCaps,
    SmallCaps,
    Highlight(&'e str),
    Break(BreakType),
    CommentReference,
}

pub(crate) fn convert_document(
    document: &Document,
    options: ConvertOptions,
) -> ConversionResult<String> {
    let mut converter = Converter {
        options,
        document,
        messages: Vec::new(),
        is_table_header: false,
        note_references: Vec::new(),
        referenced_comments: Vec::new(),
    };
    let nodes = converter.visit_document();
    let html = html::write(&html::collapse(html::strip_empty(nodes)));
    ConversionResult::new(html, converter.messages)
}

impl<'a> Converter<'a> {
    fn visit_document(&mut self) -> Vec<Node> {
        let mut nodes = self.visit_all(&self.document.children);

        // Notes are listed in the order they were first referenced.
        let references = self.note_references.clone();
        let mut note_items = Vec::new();
        for (note_type, note_id) in references {
            match self.document.find_note(note_type, &note_id) {
                Some(note) => {
                    let mut body = self.visit_all(&note.body);
                    body.push(
                        self.back_link(&self.reference_html_id(note_type.as_str(), &note_id)),
                    );
                    let mut attributes = Attributes::new();
                    attributes.insert(
                        "id".into(),
                        self.referent_html_id(note_type.as_str(), &note_id),
                    );
                    note_items.push(html::element("li", attributes, body));
                }
                None => self.messages.push(Message::warning(format!(
                    "Could not find {} with ID {note_id}",
                    note_type.as_str()
                ))),
            }
        }
        nodes.push(html::element("ol", Attributes::new(), note_items));

        let mut comment_nodes = Vec::new();
        let comments = self.referenced_comments.clone();
        for (label, comment) in comments {
            comment_nodes.extend(self.visit_comment(&label, comment));
        }
        nodes.push(html::element("dl", Attributes::new(), comment_nodes));

        nodes
    }

    /// The ` ↑` link at the end of a note or comment, back to its reference.
    fn back_link(&self, reference_id: &str) -> Node {
        let mut attributes = Attributes::new();
        attributes.insert("href".into(), format!("#{reference_id}"));
        html::collapsible_element(
            "p",
            Attributes::new(),
            vec![
                html::text(" "),
                html::element("a", attributes, vec![html::text(UP_ARROW)]),
            ],
        )
    }

    fn visit_all(&mut self, elements: &'a [Element]) -> Vec<Node> {
        elements
            .iter()
            .flat_map(|element| self.visit(element))
            .collect()
    }

    fn visit(&mut self, element: &'a Element) -> Vec<Node> {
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
            Element::Checkbox { checked } => {
                let mut attributes = Attributes::new();
                attributes.insert("type".into(), "checkbox".into());
                if *checked {
                    attributes.insert("checked".into(), "checked".into());
                }
                vec![html::element("input", attributes, Vec::new())]
            }
            Element::Image(image) => match (self.options.convert_image)(image) {
                Ok(nodes) => nodes,
                Err(message) => {
                    self.messages.push(Message::warning(message));
                    Vec::new()
                }
            },
            Element::Table(table) => self.visit_table(table),
            Element::TableRow(row) => self.visit_table_row(row),
            Element::TableCell(cell) | Element::TableCellUnmerged(cell, _) => {
                self.visit_table_cell(cell)
            }
            Element::NoteReference { note_type, note_id } => {
                self.visit_note_reference(*note_type, note_id)
            }
            Element::CommentReference { comment_id } => self.visit_comment_reference(comment_id),
        }
    }

    fn visit_paragraph(&mut self, paragraph: &'a Paragraph) -> Vec<Node> {
        let default = HtmlPath::element("p", true);
        let path = self.find_html_path(
            Target::Paragraph(paragraph),
            "paragraph",
            paragraph.style_id.as_deref(),
            paragraph.style_name.as_deref(),
            default,
        );
        let mut children = Vec::new();
        if !self.options.ignore_empty_paragraphs {
            children.push(Node::ForceWrite);
        }
        children.extend(self.visit_all(&paragraph.children));
        path.wrap(children)
    }

    fn visit_run(&mut self, run: &'a Run) -> Vec<Node> {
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

    fn visit_hyperlink(&mut self, hyperlink: &'a Hyperlink) -> Vec<Node> {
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

    // ---- Tables ----

    fn visit_table(&mut self, table: &'a Table) -> Vec<Node> {
        let default = HtmlPath::element("table", true);
        let path = match self.find_style(&Target::Table(table)) {
            Some(path) => path,
            None => default,
        };

        // Leading rows marked as headers go in <thead>.
        let body_index = table
            .children
            .iter()
            .position(|child| !matches!(child, Element::TableRow(row) if row.is_header))
            .unwrap_or(table.children.len());

        let was_header = self.is_table_header;
        let mut children = vec![Node::ForceWrite];
        if body_index == 0 {
            self.is_table_header = false;
            children.extend(self.visit_all(&table.children));
        } else {
            self.is_table_header = true;
            let head = self.visit_all(&table.children[..body_index]);
            self.is_table_header = false;
            let body = self.visit_all(&table.children[body_index..]);
            children.push(html::element("thead", Attributes::new(), head));
            children.push(html::element("tbody", Attributes::new(), body));
        }
        self.is_table_header = was_header;

        path.wrap(children)
    }

    fn visit_table_row(&mut self, row: &'a TableRow) -> Vec<Node> {
        let mut children = vec![Node::ForceWrite];
        children.extend(self.visit_all(&row.children));
        vec![html::element("tr", Attributes::new(), children)]
    }

    fn visit_table_cell(&mut self, cell: &'a TableCell) -> Vec<Node> {
        let tag_name = if self.is_table_header { "th" } else { "td" };
        let mut attributes = Attributes::new();
        if cell.colspan != 1 {
            attributes.insert("colspan".into(), cell.colspan.to_string());
        }
        if cell.rowspan != 1 {
            attributes.insert("rowspan".into(), cell.rowspan.to_string());
        }
        let mut children = vec![Node::ForceWrite];
        children.extend(self.visit_all(&cell.children));
        vec![html::element(tag_name, attributes, children)]
    }

    // ---- Notes and comments ----

    fn visit_note_reference(&mut self, note_type: NoteType, note_id: &str) -> Vec<Node> {
        self.note_references.push((note_type, note_id.to_string()));
        let note_number = self.note_references.len();
        let mut attributes = Attributes::new();
        attributes.insert(
            "href".into(),
            format!("#{}", self.referent_html_id(note_type.as_str(), note_id)),
        );
        attributes.insert(
            "id".into(),
            self.reference_html_id(note_type.as_str(), note_id),
        );
        vec![html::element(
            "sup",
            Attributes::new(),
            vec![html::element(
                "a",
                attributes,
                vec![html::text(format!("[{note_number}]"))],
            )],
        )]
    }

    fn visit_comment_reference(&mut self, comment_id: &str) -> Vec<Node> {
        // Comments are dropped unless a style mapping asks for them.
        let path = self
            .find_style(&Target::CommentReference)
            .unwrap_or(HtmlPath::Ignore);
        if path == HtmlPath::Ignore {
            return Vec::new();
        }

        let Some(comment) = self.document.find_comment(comment_id) else {
            self.messages.push(Message::warning(format!(
                "Could not find comment with ID {comment_id}"
            )));
            return Vec::new();
        };
        let count = self.referenced_comments.len() + 1;
        let label = format!(
            "[{}{count}]",
            comment.author_initials.as_deref().unwrap_or("")
        );
        self.referenced_comments.push((label.clone(), comment));

        let mut attributes = Attributes::new();
        attributes.insert(
            "href".into(),
            format!("#{}", self.referent_html_id("comment", comment_id)),
        );
        attributes.insert("id".into(), self.reference_html_id("comment", comment_id));
        path.wrap(vec![html::element(
            "a",
            attributes,
            vec![html::text(label)],
        )])
    }

    fn visit_comment(&mut self, label: &str, comment: &'a Comment) -> Vec<Node> {
        let mut body = self.visit_all(&comment.body);
        body.push(self.back_link(&self.reference_html_id("comment", &comment.comment_id)));
        let mut attributes = Attributes::new();
        attributes.insert(
            "id".into(),
            self.referent_html_id("comment", &comment.comment_id),
        );
        vec![
            html::element(
                "dt",
                attributes,
                vec![html::text(format!("Comment {label}"))],
            ),
            html::element("dd", Attributes::new(), body),
        ]
    }

    // ---- Style lookup ----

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
        self.options
            .style_map
            .iter()
            .find(|mapping| matches(&mapping.document_matcher, target))
            .map(|mapping| mapping.html_path.clone())
    }

    fn referent_html_id(&self, reference_type: &str, reference_id: &str) -> String {
        self.html_id(&format!("{reference_type}-{reference_id}"))
    }

    fn reference_html_id(&self, reference_type: &str, reference_id: &str) -> String {
        self.html_id(&format!("{reference_type}-ref-{reference_id}"))
    }

    fn html_id(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.options.id_prefix)
    }
}

fn matches(matcher: &DocumentMatcher, target: &Target) -> bool {
    match (matcher, target) {
        (DocumentMatcher::Paragraph(matcher), Target::Paragraph(paragraph)) => matcher.matches(
            paragraph.style_id.as_deref(),
            paragraph.style_name.as_deref(),
            paragraph.numbering.as_ref(),
        ),
        (DocumentMatcher::Run(style), Target::Run(run)) => {
            style.matches(run.style_id.as_deref(), run.style_name.as_deref())
        }
        (DocumentMatcher::Table(style), Target::Table(table)) => {
            style.matches(table.style_id.as_deref(), table.style_name.as_deref())
        }
        (DocumentMatcher::Bold, Target::Bold)
        | (DocumentMatcher::Italic, Target::Italic)
        | (DocumentMatcher::Underline, Target::Underline)
        | (DocumentMatcher::Strikethrough, Target::Strikethrough)
        | (DocumentMatcher::AllCaps, Target::AllCaps)
        | (DocumentMatcher::SmallCaps, Target::SmallCaps)
        | (DocumentMatcher::CommentReference, Target::CommentReference) => true,
        (DocumentMatcher::Highlight { color }, Target::Highlight(actual)) => {
            color.as_deref().is_none_or(|expected| expected == *actual)
        }
        (DocumentMatcher::Break(expected), Target::Break(actual)) => expected == actual,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::{NumberingLevel, Paragraph, Run};
    use crate::style_map::default_style_map;

    fn list_item(text: &str, level: u32, is_ordered: bool) -> Element {
        Element::Paragraph(Paragraph {
            children: vec![Element::Run(Run {
                children: vec![Element::Text(text.into())],
                ..Run::default()
            })],
            numbering: Some(NumberingLevel {
                level_index: level.to_string(),
                is_ordered,
            }),
            ..Paragraph::default()
        })
    }

    fn convert(children: Vec<Element>) -> ConversionResult<String> {
        let document = Document {
            children,
            ..Document::default()
        };
        let style_map = default_style_map();
        let convert_image = crate::images::data_uri();
        convert_document(
            &document,
            ConvertOptions {
                style_map: &style_map,
                id_prefix: "",
                ignore_empty_paragraphs: true,
                convert_image: &convert_image,
            },
        )
    }

    #[test]
    fn nested_and_mixed_lists_match_mammoth() {
        // Expected output taken from python-mammoth for the same document.
        let mut children = vec![
            list_item("a", 0, false),
            list_item("b", 1, false),
            list_item("c", 1, true),
            list_item("d", 0, true),
            list_item("e", 2, false),
        ];
        children.push(Element::Paragraph(Paragraph {
            children: vec![Element::Text("x".into())],
            ..Paragraph::default()
        }));
        let result = convert(children);
        assert_eq!(
            result.value,
            "<ul><li>a<ul><li>b</li></ul><ol><li>c</li></ol></li></ul>\
             <ol><li>d<ul><li><ul><li>e</li></ul></li></ul></li></ol><p>x</p>"
        );
        assert!(result.messages.is_empty());
    }
}
