//! Ported from python-mammoth's `tests/conversion_tests.py`. Like those
//! tests, these use only the style mappings given (no default style map).

use super::*;
use crate::documents::{Image, NumberingLevel, Paragraph, Run};
use crate::html::{self as h, Attributes};
use crate::images::{self, ImageConverter};
use crate::style_map::{default_style_map, parse_style_mapping};

struct Setup {
    style_map: Vec<StyleMapping>,
    id_prefix: &'static str,
    convert_image: ImageConverter,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            style_map: Vec::new(),
            id_prefix: "",
            convert_image: images::data_uri(),
        }
    }
}

fn mappings(lines: &[&str]) -> Vec<StyleMapping> {
    lines
        .iter()
        .map(|line| parse_style_mapping(line).expect("valid mapping"))
        .collect()
}

fn convert_document_with(document: &Document, setup: &Setup) -> ConversionResult<String> {
    convert_document(
        document,
        ConvertOptions {
            style_map: &setup.style_map,
            id_prefix: setup.id_prefix,
            ignore_empty_paragraphs: true,
            convert_image: &setup.convert_image,
            output_format: crate::OutputFormat::Html,
        },
    )
}

fn convert_with(elements: Vec<Element>, setup: &Setup) -> ConversionResult<String> {
    let document = Document {
        children: elements,
        ..Document::default()
    };
    convert_document_with(&document, setup)
}

fn html_of(element: Element) -> String {
    convert_with(vec![element], &Setup::default()).value
}

fn html_with_map(element: Element, lines: &[&str]) -> String {
    let setup = Setup {
        style_map: mappings(lines),
        ..Setup::default()
    };
    convert_with(vec![element], &setup).value
}

// ---- Builders ----

fn text(value: &str) -> Element {
    Element::Text(value.into())
}

fn run_with(children: Vec<Element>, configure: impl FnOnce(&mut Run)) -> Element {
    let mut run = Run {
        children,
        ..Run::default()
    };
    configure(&mut run);
    Element::Run(run)
}

fn run_with_text(value: &str) -> Element {
    run_with(vec![text(value)], |_| {})
}

fn hello_run(configure: impl FnOnce(&mut Run)) -> Element {
    run_with(vec![text("Hello")], configure)
}

fn paragraph_with(children: Vec<Element>, configure: impl FnOnce(&mut Paragraph)) -> Element {
    let mut paragraph = Paragraph {
        children,
        ..Paragraph::default()
    };
    configure(&mut paragraph);
    Element::Paragraph(paragraph)
}

fn paragraph_with_text(value: &str) -> Element {
    paragraph_with(vec![run_with_text(value)], |_| {})
}

fn hyperlink(
    href: Option<&str>,
    anchor: Option<&str>,
    target: Option<&str>,
    value: &str,
) -> Element {
    Element::Hyperlink(crate::documents::Hyperlink {
        children: vec![text(value)],
        href: href.map(str::to_string),
        anchor: anchor.map(str::to_string),
        target_frame: target.map(str::to_string),
    })
}

fn table(rows: Vec<Element>) -> Element {
    Element::Table(Table {
        children: rows,
        ..Table::default()
    })
}

fn row(cells: Vec<Element>, is_header: bool) -> Element {
    Element::TableRow(TableRow {
        children: cells,
        is_header,
    })
}

fn cell(children: Vec<Element>) -> Element {
    cell_spanning(children, 1, 1)
}

fn cell_spanning(children: Vec<Element>, colspan: u32, rowspan: u32) -> Element {
    Element::TableCell(TableCell {
        children,
        colspan,
        rowspan,
    })
}

fn image(alt_text: Option<&str>) -> Element {
    Element::Image(Image {
        alt_text: alt_text.map(str::to_string),
        content_type: Some("image/png".into()),
        data: Ok(b"abc".to_vec()),
    })
}

// ---- Paragraphs ----

#[test]
fn paragraphs() {
    assert_eq!(html_of(paragraph_with_text("Hello")), "<p>Hello</p>");
    assert_eq!(
        convert_with(
            vec![paragraph_with_text("Hello"), paragraph_with_text("there")],
            &Setup::default()
        )
        .value,
        "<p>Hello</p><p>there</p>"
    );
    assert_eq!(html_of(paragraph_with_text("")), "");
}

fn tips_paragraph(style_name: Option<&str>) -> Element {
    paragraph_with(vec![run_with_text("Tip")], |p| {
        p.style_id = Some("TipsParagraph".into());
        p.style_name = style_name.map(str::to_string);
    })
}

#[test]
fn paragraph_style_mappings() {
    assert_eq!(
        html_with_map(tips_paragraph(None), &["p.TipsParagraph => p.tip"]),
        r#"<p class="tip">Tip</p>"#
    );
    assert_eq!(
        html_with_map(
            tips_paragraph(Some("Tips Paragraph")),
            &["p[style-name='Tips Paragraph'] => p.tip"]
        ),
        r#"<p class="tip">Tip</p>"#
    );
    assert_eq!(
        html_with_map(
            tips_paragraph(Some("Tips Paragraph")),
            &["p[style-name='tips paragraph'] => p.tip"]
        ),
        r#"<p class="tip">Tip</p>"#
    );
    assert_eq!(html_of(tips_paragraph(None)), "<p>Tip</p>");
    assert_eq!(
        html_with_map(tips_paragraph(None), &["p => p.tip"]),
        r#"<p class="tip">Tip</p>"#
    );
}

#[test]
fn unrecognised_paragraph_style_warns() {
    let heading = paragraph_with(vec![run_with_text("Tip")], |p| {
        p.style_id = Some("Heading1".into());
        p.style_name = Some("Heading 1".into());
    });
    assert_eq!(
        convert_with(vec![heading], &Setup::default()).messages,
        vec![Message::warning(
            "Unrecognised paragraph style: Heading 1 (Style ID: Heading1)"
        )]
    );
    assert!(
        convert_with(vec![paragraph_with_text("Tip")], &Setup::default())
            .messages
            .is_empty()
    );
}

#[test]
fn bulleted_paragraphs_use_matching_styles() {
    let bulleted = paragraph_with(vec![run_with_text("Hello")], |p| {
        p.numbering = Some(NumberingLevel {
            level_index: "0".into(),
            is_ordered: false,
        });
    });
    let map = ["p:unordered-list(1) => ul > li:fresh"];
    assert_eq!(html_with_map(bulleted, &map), "<ul><li>Hello</li></ul>");
    assert_eq!(
        html_with_map(paragraph_with_text("Hello"), &map),
        "<p>Hello</p>"
    );
}

// ---- Runs ----

#[test]
fn run_formatting_defaults_and_mappings() {
    assert_eq!(
        html_of(hello_run(|r| r.is_bold = true)),
        "<strong>Hello</strong>"
    );
    assert_eq!(
        html_with_map(hello_run(|r| r.is_bold = true), &["b => em"]),
        "<em>Hello</em>"
    );
    assert_eq!(html_of(hello_run(|r| r.is_italic = true)), "<em>Hello</em>");
    assert_eq!(
        html_with_map(hello_run(|r| r.is_italic = true), &["i => strong"]),
        "<strong>Hello</strong>"
    );
    assert_eq!(html_of(hello_run(|r| r.is_underline = true)), "Hello");
    assert_eq!(
        html_with_map(hello_run(|r| r.is_underline = true), &["u => em"]),
        "<em>Hello</em>"
    );
    assert_eq!(
        html_with_map(
            hello_run(|r| {
                r.is_underline = true;
                r.is_bold = true;
            }),
            &["u => em"]
        ),
        "<strong><em>Hello</em></strong>"
    );
    assert_eq!(
        html_of(hello_run(|r| r.is_strikethrough = true)),
        "<s>Hello</s>"
    );
    assert_eq!(
        html_with_map(hello_run(|r| r.is_strikethrough = true), &["strike => del"]),
        "<del>Hello</del>"
    );
    assert_eq!(html_of(hello_run(|r| r.is_all_caps = true)), "Hello");
    assert_eq!(
        html_with_map(hello_run(|r| r.is_all_caps = true), &["all-caps => span"]),
        "<span>Hello</span>"
    );
    assert_eq!(html_of(hello_run(|r| r.is_small_caps = true)), "Hello");
    assert_eq!(
        html_with_map(
            hello_run(|r| r.is_small_caps = true),
            &["small-caps => span"]
        ),
        "<span>Hello</span>"
    );
}

#[test]
fn highlights() {
    let yellow = || hello_run(|r| r.highlight = Some("yellow".into()));
    assert_eq!(html_of(yellow()), "Hello");
    assert_eq!(
        html_with_map(yellow(), &["highlight => mark"]),
        "<mark>Hello</mark>"
    );

    let paragraph = paragraph_with(
        vec![
            run_with(vec![text("Yellow")], |r| {
                r.highlight = Some("yellow".into())
            }),
            run_with(vec![text("Red")], |r| r.highlight = Some("red".into())),
        ],
        |_| {},
    );
    assert_eq!(
        html_with_map(
            paragraph,
            &[
                "highlight[color='yellow'] => mark.yellow",
                "highlight => mark"
            ]
        ),
        r#"<p><mark class="yellow">Yellow</mark><mark>Red</mark></p>"#
    );
}

#[test]
fn vertical_alignment_and_run_styles() {
    assert_eq!(
        html_of(hello_run(
            |r| r.vertical_alignment = VerticalAlignment::Superscript
        )),
        "<sup>Hello</sup>"
    );
    assert_eq!(
        html_of(hello_run(
            |r| r.vertical_alignment = VerticalAlignment::Subscript
        )),
        "<sub>Hello</sub>"
    );
    assert_eq!(
        html_with_map(
            run_with(vec![text("Tip")], |r| r.style_id = Some("TipsRun".into())),
            &["r.TipsRun => span.tip"]
        ),
        r#"<span class="tip">Tip</span>"#
    );
}

// ---- Links, checkboxes, bookmarks, tabs ----

#[test]
fn hyperlinks() {
    assert_eq!(
        html_of(hyperlink(Some("http://example.com"), None, None, "Hello")),
        r#"<a href="http://example.com">Hello</a>"#
    );
    assert_eq!(
        convert_with(
            vec![
                hyperlink(Some("http://example.com"), None, None, "Hello "),
                hyperlink(Some("http://example.com"), None, None, "world"),
            ],
            &Setup::default()
        )
        .value,
        r#"<a href="http://example.com">Hello world</a>"#
    );
    let setup = Setup {
        id_prefix: "doc-42-",
        ..Setup::default()
    };
    assert_eq!(
        convert_with(vec![hyperlink(None, Some("start"), None, "Hello")], &setup).value,
        r##"<a href="#doc-42-start">Hello</a>"##
    );
    assert_eq!(
        html_of(hyperlink(None, Some("start"), Some("_blank"), "Hello")),
        r##"<a href="#start" target="_blank">Hello</a>"##
    );
}

#[test]
fn checkboxes_bookmarks_and_tabs() {
    assert_eq!(
        html_of(Element::Checkbox { checked: false }),
        r#"<input type="checkbox" />"#
    );
    assert_eq!(
        html_of(Element::Checkbox { checked: true }),
        r#"<input checked="checked" type="checkbox" />"#
    );
    let setup = Setup {
        id_prefix: "doc-42-",
        ..Setup::default()
    };
    assert_eq!(
        convert_with(
            vec![Element::Bookmark {
                name: "start".into()
            }],
            &setup
        )
        .value,
        r#"<a id="doc-42-start"></a>"#
    );
    assert_eq!(html_of(Element::Tab), "\t");
}

// ---- Tables ----

#[test]
fn tables() {
    assert_eq!(
        html_of(table(vec![
            row(
                vec![
                    cell(vec![paragraph_with_text("Top left")]),
                    cell(vec![paragraph_with_text("Top right")])
                ],
                false
            ),
            row(
                vec![
                    cell(vec![paragraph_with_text("Bottom left")]),
                    cell(vec![paragraph_with_text("Bottom right")])
                ],
                false
            ),
        ])),
        "<table><tr><td><p>Top left</p></td><td><p>Top right</p></td></tr>\
         <tr><td><p>Bottom left</p></td><td><p>Bottom right</p></td></tr></table>"
    );

    let unmerged = Element::TableCellUnmerged(
        TableCell {
            children: vec![paragraph_with_text("Cell")],
            colspan: 1,
            rowspan: 1,
        },
        false,
    );
    assert_eq!(
        html_of(table(vec![row(vec![unmerged], false)])),
        "<table><tr><td><p>Cell</p></td></tr></table>"
    );

    let styled = Element::Table(Table {
        children: vec![],
        style_id: None,
        style_name: Some("Normal Table".into()),
    });
    assert_eq!(
        html_with_map(
            styled,
            &["table[style-name='Normal Table'] => table.normal-table:fresh"]
        ),
        r#"<table class="normal-table"></table>"#
    );
}

#[test]
fn table_headers() {
    assert_eq!(
        html_of(table(vec![
            row(vec![cell(vec![])], true),
            row(vec![cell(vec![])], true),
            row(vec![cell(vec![])], false),
        ])),
        "<table><thead><tr><th></th></tr><tr><th></th></tr></thead>\
         <tbody><tr><td></td></tr></tbody></table>"
    );
    assert_eq!(
        html_of(table(vec![row(vec![cell(vec![])], true)])),
        "<table><thead><tr><th></th></tr></thead></table>"
    );
}

#[test]
fn table_edge_cases() {
    assert_eq!(html_of(table(vec![Element::Tab])), "<table>\t</table>");
    assert_eq!(
        html_of(table(vec![row(
            vec![
                cell(vec![paragraph_with_text("")]),
                cell(vec![paragraph_with_text("Top right")])
            ],
            false
        )])),
        "<table><tr><td></td><td><p>Top right</p></td></tr></table>"
    );
    assert_eq!(
        html_of(table(vec![
            row(vec![cell(vec![paragraph_with_text("Row 1")])], false),
            row(vec![], false),
        ])),
        "<table><tr><td><p>Row 1</p></td></tr><tr></tr></table>"
    );
    assert_eq!(
        html_of(table(vec![row(
            vec![
                cell_spanning(vec![paragraph_with_text("Top left")], 2, 1),
                cell(vec![paragraph_with_text("Top right")])
            ],
            false
        )])),
        r#"<table><tr><td colspan="2"><p>Top left</p></td><td><p>Top right</p></td></tr></table>"#
    );
    assert_eq!(
        html_of(table(vec![row(vec![cell_spanning(vec![], 1, 2)], false)])),
        r#"<table><tr><td rowspan="2"></td></tr></table>"#
    );
}

// ---- Breaks ----

#[test]
fn breaks() {
    assert_eq!(html_of(Element::Break(BreakType::Line)), "<br />");
    assert_eq!(html_of(Element::Break(BreakType::Page)), "");
    assert_eq!(
        html_with_map(
            run_with(
                vec![
                    Element::Break(BreakType::Page),
                    Element::Break(BreakType::Line)
                ],
                |_| {}
            ),
            &["br[type='page'] => hr", "br[type='line'] => br.line-break"]
        ),
        r#"<hr /><br class="line-break" />"#
    );
}

// ---- Images ----

#[test]
fn images() {
    assert_eq!(
        html_of(image(None)),
        r#"<img src="data:image/png;base64,YWJj" />"#
    );
    assert_eq!(
        html_of(image(Some("It's a hat"))),
        r#"<img alt="It's a hat" src="data:image/png;base64,YWJj" />"#
    );

    let custom: ImageConverter = std::sync::Arc::new(|image: &Image| {
        let bytes = image.data.as_ref().map_err(Clone::clone)?;
        let mut attributes = Attributes::new();
        attributes.insert("alt".into(), String::from_utf8_lossy(bytes).into_owned());
        Ok(vec![h::element("img", attributes, vec![])])
    });
    let setup = Setup {
        convert_image: custom,
        ..Setup::default()
    };
    assert_eq!(
        convert_with(vec![image(None)], &setup).value,
        r#"<img alt="abc" />"#
    );
}

// ---- Notes and comments ----

fn footnote_reference() -> Element {
    Element::NoteReference {
        note_type: NoteType::Footnote,
        note_id: "4".into(),
    }
}

fn knock_knock(reference: Element) -> Vec<Element> {
    vec![paragraph_with(
        vec![
            run_with_text("Knock knock"),
            run_with(vec![reference], |_| {}),
        ],
        |_| {},
    )]
}

#[test]
fn footnotes() {
    let setup = Setup {
        id_prefix: "doc-42-",
        ..Setup::default()
    };
    assert_eq!(
        convert_with(vec![footnote_reference()], &setup).value,
        r##"<sup><a href="#doc-42-footnote-4" id="doc-42-footnote-ref-4">[1]</a></sup>"##
    );

    let document = Document {
        children: knock_knock(footnote_reference()),
        notes: vec![crate::documents::Note {
            note_type: NoteType::Footnote,
            note_id: "4".into(),
            body: vec![paragraph_with_text("Who's there?")],
        }],
        comments: vec![],
    };
    assert_eq!(
        convert_document_with(&document, &setup).value,
        concat!(
            r##"<p>Knock knock<sup><a href="#doc-42-footnote-4" id="doc-42-footnote-ref-4">[1]</a></sup></p>"##,
            r##"<ol><li id="doc-42-footnote-4"><p>Who's there? <a href="#doc-42-footnote-ref-4">↑</a></p></li></ol>"##
        )
    );
}

fn comment_document(author_initials: Option<&str>) -> Document {
    Document {
        children: knock_knock(Element::CommentReference {
            comment_id: "4".into(),
        }),
        notes: vec![],
        comments: vec![Comment {
            comment_id: "4".into(),
            body: vec![paragraph_with_text("Who's there?")],
            author_name: Some("The Piemaker".into()),
            author_initials: author_initials.map(str::to_string),
        }],
    }
}

#[test]
fn comments_are_ignored_by_default() {
    let setup = Setup {
        id_prefix: "doc-42-",
        ..Setup::default()
    };
    assert_eq!(
        convert_document_with(&comment_document(Some("TP")), &setup).value,
        "<p>Knock knock</p>"
    );
}

#[test]
fn comment_references_link_to_comments_after_the_body() {
    let setup = Setup {
        id_prefix: "doc-42-",
        style_map: mappings(&["comment-reference => sup"]),
        ..Setup::default()
    };
    assert_eq!(
        convert_document_with(&comment_document(Some("TP")), &setup).value,
        concat!(
            r##"<p>Knock knock<sup><a href="#doc-42-comment-4" id="doc-42-comment-ref-4">[TP1]</a></sup></p>"##,
            r##"<dl><dt id="doc-42-comment-4">Comment [TP1]</dt><dd><p>Who's there? <a href="#doc-42-comment-ref-4">↑</a></p></dd></dl>"##
        )
    );
    // Blank initials give a label of just the number.
    assert!(
        convert_document_with(&comment_document(None), &setup)
            .value
            .contains(">[1]</a>")
    );
}

// ---- Lists with the default style map ----

fn list_item(text_value: &str, level: u32, is_ordered: bool) -> Element {
    paragraph_with(vec![run_with_text(text_value)], |p| {
        p.numbering = Some(NumberingLevel {
            level_index: level.to_string(),
            is_ordered,
        });
    })
}

#[test]
fn nested_and_mixed_lists_match_mammoth() {
    // Expected output taken from python-mammoth for the same document.
    let setup = Setup {
        style_map: default_style_map(),
        ..Setup::default()
    };
    let result = convert_with(
        vec![
            list_item("a", 0, false),
            list_item("b", 1, false),
            list_item("c", 1, true),
            list_item("d", 0, true),
            list_item("e", 2, false),
            paragraph_with(vec![text("x")], |_| {}),
        ],
        &setup,
    );
    assert_eq!(
        result.value,
        "<ul><li>a<ul><li>b</li></ul><ol><li>c</li></ol></li></ul>\
         <ol><li>d<ul><li><ul><li>e</li></ul></li></ul></li></ol><p>x</p>"
    );
    assert!(result.messages.is_empty());
}
