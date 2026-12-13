//! Unit tests for the body reader, ported from python-mammoth's
//! `tests/docx/body_xml_tests.py`.

use super::*;
use crate::documents::{Element, Paragraph, Run, Table, TableCell, TableRow};
use crate::xml::XmlNode;

// ---- XML builders ----

fn x(name: &str, attrs: &[(&str, &str)], children: Vec<XmlNode>) -> XmlNode {
    let mut element = XmlElement::new(name);
    for (k, v) in attrs {
        element.attributes.insert(k.to_string(), v.to_string());
    }
    element.children = children;
    XmlNode::Element(element)
}

fn t(value: &str) -> XmlNode {
    XmlNode::Text(value.to_string())
}

fn run_with_text(value: &str) -> XmlNode {
    x("w:r", &[], vec![x("w:t", &[], vec![t(value)])])
}

fn fld_char(kind: &str) -> XmlNode {
    x(
        "w:r",
        &[],
        vec![x("w:fldChar", &[("w:fldCharType", kind)], vec![])],
    )
}

fn instr_text(value: &str) -> XmlNode {
    x("w:instrText", &[], vec![t(value)])
}

fn tr(cells: Vec<XmlNode>) -> XmlNode {
    x("w:tr", &[], cells)
}

fn tc(properties: Vec<XmlNode>) -> XmlNode {
    x("w:tc", &[], vec![x("w:tcPr", &[], properties)])
}

fn vmerge(value: Option<&str>) -> XmlNode {
    match value {
        Some(value) => x("w:vMerge", &[("w:val", value)], vec![]),
        None => x("w:vMerge", &[], vec![]),
    }
}

fn gridspan(value: &str) -> XmlNode {
    x("w:gridSpan", &[("w:val", value)], vec![])
}

// ---- Reading ----

fn read_with(node: XmlNode, styles: &Styles) -> ReadResult {
    let numbering = Numbering::default();
    let relationships = Relationships::default();
    let content_types = ContentTypes::default();
    let files = Files::default();
    let mut reader = BodyReader::new(PartContext {
        styles,
        numbering: &numbering,
        relationships: &relationships,
        content_types: &content_types,
        docx: None,
        files: &files,
    });
    reader.read_all(&[node])
}

fn read(node: XmlNode) -> ReadResult {
    read_with(node, &Styles::default())
}

fn read_single(node: XmlNode) -> Element {
    let mut result = read(node);
    assert_eq!(result.elements.len(), 1, "expected one element: {result:?}");
    result.elements.remove(0)
}

// ---- Expected-value builders ----

fn text(value: &str) -> Element {
    Element::Text(value.to_string())
}

fn run(children: Vec<Element>) -> Element {
    Element::Run(Run {
        children,
        ..Run::default()
    })
}

fn paragraph(children: Vec<Element>) -> Element {
    Element::Paragraph(Paragraph {
        children,
        ..Paragraph::default()
    })
}

fn linked_run(href: Option<&str>, anchor: Option<&str>, children: Vec<Element>) -> Element {
    run(vec![Element::Hyperlink(Hyperlink {
        children,
        href: href.map(str::to_string),
        anchor: anchor.map(str::to_string),
        target_frame: None,
    })])
}

fn uri_run(children: Vec<Element>) -> Element {
    linked_run(Some(URI), None, children)
}

fn table(rows: Vec<Element>) -> Element {
    Element::Table(Table {
        children: rows,
        ..Table::default()
    })
}

fn row(cells: Vec<Element>) -> Element {
    Element::TableRow(TableRow {
        children: cells,
        is_header: false,
    })
}

fn cell(children: Vec<Element>, colspan: u32, rowspan: u32) -> Element {
    Element::TableCell(TableCell {
        children,
        colspan,
        rowspan,
    })
}

fn checkbox(checked: bool) -> Element {
    Element::Checkbox { checked }
}

const URI: &str = "http://example.com";

// ---- Complex fields ----

fn hyperlink_paragraph(instruction: &str) -> XmlNode {
    x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(instruction),
            fld_char("separate"),
            run_with_text("this is a hyperlink"),
            fld_char("end"),
        ],
    )
}

#[test]
fn complex_field_hyperlink_with_quoted_location_is_external() {
    assert_eq!(
        read_single(hyperlink_paragraph(r#" HYPERLINK "http://example.com""#)),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            uri_run(vec![text("this is a hyperlink")]),
            run(vec![]),
        ])
    );
}

#[test]
fn complex_field_hyperlink_with_unquoted_location_is_external() {
    assert_eq!(
        read_single(hyperlink_paragraph(" HYPERLINK http://example.com")),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            uri_run(vec![text("this is a hyperlink")]),
            run(vec![]),
        ])
    );
}

#[test]
fn complex_field_hyperlink_with_l_switch_is_internal() {
    for instruction in [
        r#" HYPERLINK \l "InternalLink""#,
        r" HYPERLINK \l InternalLink",
    ] {
        assert_eq!(
            read_single(hyperlink_paragraph(instruction)),
            paragraph(vec![
                run(vec![]),
                linked_run(None, Some("InternalLink"), vec![]),
                linked_run(
                    None,
                    Some("InternalLink"),
                    vec![text("this is a hyperlink")]
                ),
                run(vec![]),
            ])
        );
    }
}

#[test]
fn runs_after_a_hyperlink_field_are_not_links() {
    let element = x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(r#" HYPERLINK "http://example.com""#),
            fld_char("separate"),
            fld_char("end"),
            run_with_text("this will not be a hyperlink"),
        ],
    );
    assert_eq!(
        read_single(element),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            run(vec![]),
            run(vec![text("this will not be a hyperlink")]),
        ])
    );
}

#[test]
fn split_instr_text_elements_are_joined() {
    let element = x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(" HYPE"),
            instr_text(r#"RLINK "http://example.com""#),
            fld_char("separate"),
            run_with_text("this is a hyperlink"),
            fld_char("end"),
        ],
    );
    assert_eq!(
        read_single(element),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            uri_run(vec![text("this is a hyperlink")]),
            run(vec![]),
        ])
    );
}

#[test]
fn hyperlink_is_not_ended_by_end_of_nested_field() {
    let element = x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(r#" HYPERLINK "http://example.com""#),
            fld_char("separate"),
            fld_char("begin"),
            instr_text(r#" AUTHOR "John Doe""#),
            fld_char("separate"),
            fld_char("end"),
            run_with_text("this is a hyperlink"),
            fld_char("end"),
        ],
    );
    assert_eq!(
        read_single(element),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![text("this is a hyperlink")]),
            run(vec![]),
        ])
    );
}

#[test]
fn field_nested_within_hyperlink_field_is_wrapped_with_the_hyperlink() {
    let element = x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(r#" HYPERLINK "http://example.com""#),
            fld_char("separate"),
            fld_char("begin"),
            instr_text(r#" AUTHOR "John Doe""#),
            fld_char("separate"),
            run_with_text("John Doe"),
            fld_char("end"),
            fld_char("end"),
        ],
    );
    assert_eq!(
        read_single(element),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![text("John Doe")]),
            uri_run(vec![]),
            run(vec![]),
        ])
    );
}

#[test]
fn field_without_separate_is_ignored() {
    let element = x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(r#" HYPERLINK "http://example.com""#),
            fld_char("separate"),
            fld_char("begin"),
            fld_char("end"),
            run_with_text("this is a hyperlink"),
            fld_char("end"),
        ],
    );
    assert_eq!(
        read_single(element),
        paragraph(vec![
            run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![]),
            uri_run(vec![text("this is a hyperlink")]),
            run(vec![]),
        ])
    );
}

#[test]
fn unmatched_separate_and_end_characters_warn() {
    for (kind, word) in [("separate", "separator"), ("end", "end")] {
        let result = read(x("w:p", &[], vec![fld_char(kind)]));
        assert_eq!(result.elements, vec![paragraph(vec![run(vec![])])]);
        assert_eq!(
            result.messages,
            vec![Message::warning(format!(
                "Ignoring complex field {word} character without corresponding start character"
            ))]
        );
    }
}

#[test]
fn hyperlink_instruction_parsing() {
    assert_eq!(
        parse_hyperlink_instruction(r#" HYPERLINK "a b" "#),
        Some(("a b".to_string(), false))
    );
    assert_eq!(
        parse_hyperlink_instruction(r#"HYPERLINK "a" \o "tip""#),
        Some((r#"a" \o "tip"#.to_string(), false)),
        "greedy match up to the last quote, like mammoth's regex"
    );
    assert_eq!(parse_hyperlink_instruction("HYPERLINKx"), None);
    assert_eq!(parse_hyperlink_instruction(" AUTHOR x"), None);
}

// ---- Checkboxes ----

fn checkbox_field_paragraph(ff_data_children: Vec<XmlNode>) -> XmlNode {
    x(
        "w:p",
        &[],
        vec![
            x(
                "w:r",
                &[],
                vec![x(
                    "w:fldChar",
                    &[("w:fldCharType", "begin")],
                    vec![x("w:ffData", &[], ff_data_children)],
                )],
            ),
            instr_text(" FORMCHECKBOX "),
            fld_char("separate"),
            fld_char("end"),
        ],
    )
}

#[test]
fn complex_field_checkbox_without_separate_is_read() {
    let element = x(
        "w:p",
        &[],
        vec![
            fld_char("begin"),
            instr_text(" FORMCHECKBOX "),
            fld_char("end"),
        ],
    );
    assert_eq!(
        read_single(element),
        paragraph(vec![run(vec![]), run(vec![checkbox(false)])])
    );
}

#[test]
fn complex_field_checkbox_checked_state() {
    let cases: Vec<(Vec<XmlNode>, bool)> = vec![
        (vec![x("w:checkBox", &[], vec![])], false),
        (
            vec![x(
                "w:checkBox",
                &[],
                vec![x("w:default", &[("w:val", "0")], vec![])],
            )],
            false,
        ),
        (
            vec![x(
                "w:checkBox",
                &[],
                vec![x("w:default", &[("w:val", "1")], vec![])],
            )],
            true,
        ),
        (
            vec![x(
                "w:checkBox",
                &[],
                vec![
                    x("w:default", &[("w:val", "1")], vec![]),
                    x("w:checked", &[("w:val", "0")], vec![]),
                ],
            )],
            false,
        ),
        (
            vec![x(
                "w:checkBox",
                &[],
                vec![
                    x("w:default", &[("w:val", "0")], vec![]),
                    x("w:checked", &[("w:val", "1")], vec![]),
                ],
            )],
            true,
        ),
    ];
    for (ff_data, checked) in cases {
        assert_eq!(
            read_single(checkbox_field_paragraph(ff_data)),
            paragraph(vec![run(vec![]), run(vec![]), run(vec![checkbox(checked)])])
        );
    }
}

fn sdt_checkbox(checked: Option<&str>, content: Vec<XmlNode>) -> XmlNode {
    let checked_children = match checked {
        Some(value) => vec![x("wordml:checked", &[("wordml:val", value)], vec![])],
        None => vec![],
    };
    x(
        "w:sdt",
        &[],
        vec![
            x(
                "w:sdtPr",
                &[],
                vec![x("wordml:checkbox", &[], checked_children)],
            ),
            x("w:sdtContent", &[], content),
        ],
    )
}

#[test]
fn sdt_checkbox_checked_state() {
    for (checked, expected) in [(None, false), (Some("0"), false), (Some("1"), true)] {
        assert_eq!(
            read_single(sdt_checkbox(checked, vec![])),
            checkbox(expected)
        );
    }
}

#[test]
fn sdt_checkbox_replaces_single_character_and_ignores_deleted_content() {
    let content = vec![x(
        "w:tc",
        &[],
        vec![x(
            "w:p",
            &[],
            vec![
                run_with_text("☐"),
                x("w:del", &[], vec![run_with_text("☐")]),
            ],
        )],
    )];
    let element = x(
        "w:tbl",
        &[],
        vec![tr(vec![sdt_checkbox(Some("1"), content)])],
    );
    assert_eq!(
        read_single(element),
        table(vec![row(vec![cell(
            vec![paragraph(vec![run(vec![checkbox(true)])])],
            1,
            1
        )])])
    );
}

#[test]
fn sdt_is_read_using_sdt_content() {
    let element = x(
        "w:sdt",
        &[],
        vec![x(
            "w:sdtContent",
            &[],
            vec![x("w:t", &[], vec![t("Blackdown")])],
        )],
    );
    assert_eq!(read_single(element), text("Blackdown"));
}

// ---- Symbols ----

#[test]
fn w_sym_in_ascii_range_is_converted() {
    let element = x(
        "w:sym",
        &[("w:font", "Wingdings"), ("w:char", "28")],
        vec![],
    );
    assert_eq!(read_single(element), text("🕿"));
}

#[test]
fn w_sym_in_private_use_area_is_converted() {
    let element = x(
        "w:sym",
        &[("w:font", "Wingdings"), ("w:char", "F028")],
        vec![],
    );
    assert_eq!(read_single(element), text("🕿"));
}

#[test]
fn unsupported_w_sym_warns() {
    let result = read(x(
        "w:sym",
        &[("w:font", "Dingwings"), ("w:char", "28")],
        vec![],
    ));
    assert!(result.elements.is_empty());
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "A w:sym element with an unsupported character was ignored: char 28 in font Dingwings"
        )]
    );
}

// ---- Tables ----

#[test]
fn table_style_warning_when_undefined() {
    let element = x(
        "w:tbl",
        &[],
        vec![x(
            "w:tblPr",
            &[],
            vec![x("w:tblStyle", &[("w:val", "TableNormal")], vec![])],
        )],
    );
    let result = read(element);
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "Table style with ID TableNormal was referenced but not defined in the document"
        )]
    );
}

#[test]
fn tbl_header_marks_row_as_header() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            x(
                "w:tr",
                &[],
                vec![x("w:trPr", &[], vec![x("w:tblHeader", &[], vec![])])],
            ),
            x("w:tr", &[], vec![]),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![
            Element::TableRow(TableRow {
                children: vec![],
                is_header: true
            }),
            row(vec![]),
        ])
    );
}

#[test]
fn gridspan_is_colspan() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            tr(vec![tc(vec![gridspan("2")])]),
            tr(vec![tc(vec![]), tc(vec![])]),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![
            row(vec![cell(vec![], 2, 1)]),
            row(vec![cell(vec![], 1, 1), cell(vec![], 1, 1)]),
        ])
    );
}

#[test]
fn vmerge_is_rowspan() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            tr(vec![tc(vec![])]),
            tr(vec![tc(vec![vmerge(Some("restart"))])]),
            tr(vec![tc(vec![vmerge(Some("continue"))])]),
            tr(vec![tc(vec![vmerge(Some("continue"))])]),
            tr(vec![tc(vec![])]),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![
            row(vec![cell(vec![], 1, 1)]),
            row(vec![cell(vec![], 1, 3)]),
            row(vec![]),
            row(vec![]),
            row(vec![cell(vec![], 1, 1)]),
        ])
    );
}

#[test]
fn vmerge_without_val_is_continue() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            tr(vec![tc(vec![vmerge(Some("restart"))])]),
            tr(vec![tc(vec![vmerge(None)])]),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![row(vec![cell(vec![], 1, 2)]), row(vec![])])
    );
}

#[test]
fn vmerge_accounts_for_cells_spanning_columns() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            tr(vec![
                tc(vec![]),
                tc(vec![]),
                tc(vec![vmerge(Some("restart"))]),
            ]),
            tr(vec![
                tc(vec![gridspan("2")]),
                tc(vec![vmerge(Some("continue"))]),
            ]),
            tr(vec![
                tc(vec![]),
                tc(vec![]),
                tc(vec![vmerge(Some("continue"))]),
            ]),
            tr(vec![tc(vec![]), tc(vec![]), tc(vec![])]),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![
            row(vec![
                cell(vec![], 1, 1),
                cell(vec![], 1, 1),
                cell(vec![], 1, 3)
            ]),
            row(vec![cell(vec![], 2, 1)]),
            row(vec![cell(vec![], 1, 1), cell(vec![], 1, 1)]),
            row(vec![
                cell(vec![], 1, 1),
                cell(vec![], 1, 1),
                cell(vec![], 1, 1)
            ]),
        ])
    );
}

#[test]
fn no_vertical_merge_if_cells_do_not_line_up() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            tr(vec![
                tc(vec![gridspan("2")]),
                tc(vec![vmerge(Some("restart"))]),
            ]),
            tr(vec![tc(vec![]), tc(vec![vmerge(Some("continue"))])]),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![
            row(vec![cell(vec![], 2, 1), cell(vec![], 1, 1)]),
            row(vec![cell(vec![], 1, 1), cell(vec![], 1, 1)]),
        ])
    );
}

#[test]
fn deleted_rows_are_ignored() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            tr(vec![tc(vec![])]),
            x(
                "w:tr",
                &[],
                vec![x("w:trPr", &[], vec![x("w:del", &[], vec![])])],
            ),
        ],
    );
    assert_eq!(
        read_single(element),
        table(vec![row(vec![cell(vec![], 1, 1)])])
    );
}

#[test]
fn non_row_in_table_warns_and_keeps_content() {
    let element = x(
        "w:tbl",
        &[],
        vec![
            x(
                "w:tr",
                &[],
                vec![x(
                    "w:tc",
                    &[],
                    vec![x("w:p", &[], vec![run_with_text("Row 1")])],
                )],
            ),
            x("w:p", &[], vec![]),
            x(
                "w:tr",
                &[],
                vec![x(
                    "w:tc",
                    &[],
                    vec![x("w:p", &[], vec![run_with_text("Row 2")])],
                )],
            ),
        ],
    );
    let result = read(element);
    assert_eq!(
        result.elements,
        vec![table(vec![
            row(vec![cell(
                vec![paragraph(vec![run(vec![text("Row 1")])])],
                1,
                1
            )]),
            paragraph(vec![]),
            row(vec![cell(
                vec![paragraph(vec![run(vec![text("Row 2")])])],
                1,
                1
            )]),
        ])]
    );
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "unexpected non-row element in table, cell merging may be incorrect"
        )]
    );
}

#[test]
fn non_cell_in_row_warns_and_keeps_content() {
    let element = x(
        "w:tbl",
        &[],
        vec![tr(vec![
            x(
                "w:tc",
                &[],
                vec![x("w:p", &[], vec![run_with_text("Cell 1")])],
            ),
            x("w:p", &[], vec![]),
            x(
                "w:tc",
                &[],
                vec![x("w:p", &[], vec![run_with_text("Cell 2")])],
            ),
        ])],
    );
    let result = read(element);
    assert_eq!(
        result.elements,
        vec![table(vec![row(vec![
            cell(vec![paragraph(vec![run(vec![text("Cell 1")])])], 1, 1),
            paragraph(vec![]),
            cell(vec![paragraph(vec![run(vec![text("Cell 2")])])], 1, 1),
        ])])]
    );
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "unexpected non-cell element in table row, cell merging may be incorrect"
        )]
    );
}

// ---- Paragraphs and runs (milestone 1) ----

fn run_of(element: &Element) -> &Run {
    match element {
        Element::Run(run) => run,
        other => panic!("expected run, got {other:?}"),
    }
}

#[test]
fn bold_is_read_and_can_be_turned_off() {
    let on = read_single(x(
        "w:r",
        &[],
        vec![x("w:rPr", &[], vec![x("w:b", &[], vec![])])],
    ));
    assert!(run_of(&on).is_bold);
    let off = read_single(x(
        "w:r",
        &[],
        vec![x("w:rPr", &[], vec![x("w:b", &[("w:val", "0")], vec![])])],
    ));
    assert!(!run_of(&off).is_bold);
}

#[test]
fn underline_needs_a_value() {
    let none = read_single(x(
        "w:r",
        &[],
        vec![x("w:rPr", &[], vec![x("w:u", &[], vec![])])],
    ));
    assert!(!run_of(&none).is_underline);
    let single = read_single(x(
        "w:r",
        &[],
        vec![x(
            "w:rPr",
            &[],
            vec![x("w:u", &[("w:val", "single")], vec![])],
        )],
    ));
    assert!(run_of(&single).is_underline);
}

#[test]
fn font_size_is_halved() {
    let element = read_single(x(
        "w:r",
        &[],
        vec![x("w:rPr", &[], vec![x("w:sz", &[("w:val", "28")], vec![])])],
    ));
    assert_eq!(run_of(&element).font_size, Some(14.0));
}

#[test]
fn text_nodes_are_ignored_when_reading_children() {
    assert_eq!(read_single(x("w:r", &[], vec![t("[text]")])), run(vec![]));
}

#[test]
fn unknown_elements_warn() {
    let result = read(x("w:mystery", &[], vec![]));
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "An unrecognised element was ignored: w:mystery"
        )]
    );
}

#[test]
fn move_from_is_ignored() {
    assert!(
        read(x("w:moveFrom", &[], vec![run_with_text("Blackdown")]))
            .elements
            .is_empty()
    );
}

#[test]
fn undefined_paragraph_style_warns() {
    let result = read(x(
        "w:p",
        &[],
        vec![x(
            "w:pPr",
            &[],
            vec![x("w:pStyle", &[("w:val", "Fancy")], vec![])],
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
    let deleted = x(
        "w:p",
        &[],
        vec![
            x(
                "w:pPr",
                &[],
                vec![x("w:rPr", &[], vec![x("w:del", &[], vec![])])],
            ),
            run_with_text("One"),
        ],
    );
    let next = x("w:p", &[], vec![run_with_text("Two")]);
    let styles = Styles::default();
    let numbering = Numbering::default();
    let relationships = Relationships::default();
    let content_types = ContentTypes::default();
    let files = Files::default();
    let mut reader = BodyReader::new(PartContext {
        styles: &styles,
        numbering: &numbering,
        relationships: &relationships,
        content_types: &content_types,
        docx: None,
        files: &files,
    });
    let result = reader.read_all(&[deleted, next]);
    assert_eq!(
        result.elements,
        vec![paragraph(vec![
            run(vec![text("One")]),
            run(vec![text("Two")])
        ])]
    );
}

#[test]
fn text_box_paragraphs_are_lifted_after_the_paragraph() {
    let inner = x("w:p", &[], vec![run_with_text("Box")]);
    let outer = x(
        "w:p",
        &[],
        vec![x(
            "w:r",
            &[],
            vec![x(
                "w:pict",
                &[],
                vec![x(
                    "v:shape",
                    &[],
                    vec![x(
                        "v:textbox",
                        &[],
                        vec![x("w:txbxContent", &[], vec![inner])],
                    )],
                )],
            )],
        )],
    );
    assert_eq!(
        read(outer).elements,
        vec![
            paragraph(vec![run(vec![])]),
            paragraph(vec![run(vec![text("Box")])]),
        ]
    );
}

#[test]
fn replace_fragment_swaps_existing_fragment() {
    assert_eq!(replace_fragment("http://a/b#c", "d"), "http://a/b#d");
    assert_eq!(replace_fragment("http://a/b", "d"), "http://a/b#d");
}

// ---- Numbering ----

fn numbering_xml() -> Numbering {
    let mut root = XmlElement::new("w:numbering");
    root.children = vec![
        x(
            "w:abstractNum",
            &[("w:abstractNumId", "1")],
            vec![
                x(
                    "w:lvl",
                    &[("w:ilvl", "0")],
                    vec![x("w:numFmt", &[("w:val", "decimal")], vec![])],
                ),
                x(
                    "w:lvl",
                    &[("w:ilvl", "1")],
                    vec![x("w:numFmt", &[("w:val", "bullet")], vec![])],
                ),
            ],
        ),
        x(
            "w:abstractNum",
            &[("w:abstractNumId", "2")],
            vec![x(
                "w:lvl",
                &[("w:ilvl", "0")],
                vec![
                    x("w:pStyle", &[("w:val", "List")], vec![]),
                    x("w:numFmt", &[("w:val", "decimal")], vec![]),
                ],
            )],
        ),
        x(
            "w:num",
            &[("w:numId", "42")],
            vec![x("w:abstractNumId", &[("w:val", "1")], vec![])],
        ),
    ];
    Numbering::read(&root, &Styles::default())
}

fn read_paragraph_numbering(properties: Vec<XmlNode>) -> Option<NumberingLevel> {
    let numbering = numbering_xml();
    let styles = Styles::default();
    let relationships = Relationships::default();
    let content_types = ContentTypes::default();
    let files = Files::default();
    let mut reader = BodyReader::new(PartContext {
        styles: &styles,
        numbering: &numbering,
        relationships: &relationships,
        content_types: &content_types,
        docx: None,
        files: &files,
    });
    let result = reader.read_all(&[x("w:p", &[], vec![x("w:pPr", &[], properties)])]);
    match &result.elements[0] {
        Element::Paragraph(paragraph) => paragraph.numbering.clone(),
        other => panic!("expected paragraph, got {other:?}"),
    }
}

fn num_pr(children: Vec<XmlNode>) -> XmlNode {
    x("w:numPr", &[], children)
}

fn level(index: &str, is_ordered: bool) -> Option<NumberingLevel> {
    Some(NumberingLevel {
        level_index: index.into(),
        is_ordered,
    })
}

#[test]
fn paragraph_has_no_numbering_without_numbering_properties() {
    assert_eq!(read_paragraph_numbering(vec![]), None);
}

#[test]
fn paragraph_numbering_is_read_from_paragraph_properties() {
    assert_eq!(
        read_paragraph_numbering(vec![num_pr(vec![
            x("w:ilvl", &[("w:val", "1")], vec![]),
            x("w:numId", &[("w:val", "42")], vec![]),
        ])]),
        level("1", false)
    );
}

#[test]
fn paragraph_numbering_is_read_from_paragraph_style() {
    assert_eq!(
        read_paragraph_numbering(vec![x("w:pStyle", &[("w:val", "List")], vec![])]),
        level("0", true)
    );
}

#[test]
fn numbering_properties_take_precedence_over_paragraph_style() {
    assert_eq!(
        read_paragraph_numbering(vec![
            x("w:pStyle", &[("w:val", "List")], vec![]),
            num_pr(vec![
                x("w:ilvl", &[("w:val", "1")], vec![]),
                x("w:numId", &[("w:val", "42")], vec![]),
            ]),
        ]),
        level("1", false)
    );
}

#[test]
fn missing_level_in_numbering_properties_means_level_0() {
    assert_eq!(
        read_paragraph_numbering(vec![num_pr(vec![x("w:numId", &[("w:val", "42")], vec![])])]),
        level("0", true)
    );
}

#[test]
fn numbering_properties_are_ignored_without_num_id() {
    assert_eq!(
        read_paragraph_numbering(vec![num_pr(vec![x("w:ilvl", &[("w:val", "1")], vec![])])]),
        None
    );
}

#[test]
fn indents_are_read_with_fallbacks() {
    let indent = |attrs: &[(&str, &str)]| {
        let element = match x("w:ind", attrs, vec![]) {
            XmlNode::Element(element) => element,
            _ => unreachable!(),
        };
        read_paragraph_indent(&element)
    };
    assert_eq!(
        indent(&[("w:start", "720"), ("w:left", "40")])
            .start
            .as_deref(),
        Some("720")
    );
    assert_eq!(indent(&[("w:left", "40")]).start.as_deref(), Some("40"));
    assert_eq!(
        indent(&[("w:end", "720"), ("w:right", "40")])
            .end
            .as_deref(),
        Some("720")
    );
    assert_eq!(indent(&[("w:right", "40")]).end.as_deref(), Some("40"));
    assert_eq!(
        indent(&[("w:firstLine", "1")]).first_line.as_deref(),
        Some("1")
    );
    assert_eq!(indent(&[("w:hanging", "2")]).hanging.as_deref(), Some("2"));
    assert_eq!(indent(&[]), ParagraphIndent::default());
}
