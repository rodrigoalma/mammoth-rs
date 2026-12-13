//! End-to-end tests ported from python-mammoth's `tests/mammoth_tests.py`.
//! Tests for features not yet ported are listed at the bottom as `#[ignore]`
//! so progress toward parity is visible with `cargo test -- --ignored`.

use mammoth::{DocumentMatcher, HtmlPath, Message, Options, StyleMapping};

fn convert(name: &str, options: &Options) -> mammoth::ConversionResult<String> {
    let path = format!("{}/tests/test-data/{name}", env!("CARGO_MANIFEST_DIR"));
    mammoth::convert_file_to_html(path, options).expect("conversion failed")
}

fn convert_default(name: &str) -> mammoth::ConversionResult<String> {
    convert(name, &Options::default())
}

#[test]
fn docx_containing_one_paragraph_is_converted_to_single_p_element() {
    let result = convert_default("single-paragraph.docx");
    assert_eq!(result.value, "<p>Walking on imported air</p>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn can_read_xml_files_with_utf8_bom() {
    let result = convert_default("utf8-bom.docx");
    assert_eq!(result.value, "<p>This XML has a byte order mark.</p>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn empty_paragraphs_are_ignored_by_default() {
    let result = convert_default("empty.docx");
    assert_eq!(result.value, "");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn empty_paragraphs_are_preserved_if_ignore_empty_paragraphs_is_false() {
    let options = Options {
        ignore_empty_paragraphs: false,
        ..Options::default()
    };
    let result = convert("empty.docx", &options);
    assert_eq!(result.value, "<p></p>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn text_boxes_are_read() {
    let result = convert_default("text-box.docx");
    assert_eq!(result.value, "<p>Datum plane</p>");
}

#[test]
fn underline_is_ignored_by_default() {
    let result = convert_default("underline.docx");
    assert_eq!(result.value, "<p><strong>The Sunset Tree</strong></p>");
}

#[test]
fn underline_can_be_configured_with_style_mapping() {
    // Equivalent to the style map `u => em`.
    let options = Options {
        style_map: vec![StyleMapping::new(
            DocumentMatcher::Underline,
            HtmlPath::element("em", false),
        )],
        ..Options::default()
    };
    let result = convert("underline.docx", &options);
    assert_eq!(
        result.value,
        "<p><strong>The <em>Sunset</em> Tree</strong></p>"
    );
}

#[test]
fn strikethrough_is_converted_to_s_element_by_default() {
    let result = convert_default("strikethrough.docx");
    assert_eq!(
        result.value,
        "<p><s>Today's Special: Salmon</s> Sold out</p>"
    );
}

#[test]
fn strikethrough_conversion_can_be_configured_with_style_mapping() {
    // Equivalent to the style map `strike => del`.
    let options = Options {
        style_map: vec![StyleMapping::new(
            DocumentMatcher::Strikethrough,
            HtmlPath::element("del", false),
        )],
        ..Options::default()
    };
    let result = convert("strikethrough.docx", &options);
    assert_eq!(
        result.value,
        "<p><del>Today's Special: Salmon</del> Sold out</p>"
    );
}

#[test]
fn can_read_strict_format() {
    let result = convert_default("strict-format.docx");
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, "<p>Test</p>");
}

#[test]
fn embedded_style_maps_can_be_disabled() {
    // Embedded style maps aren't read yet, so this matches mammoth with
    // include_embedded_style_map=False.
    let result = convert_default("embedded-style-map.docx");
    assert_eq!(result.value, "<p>Walking on imported air</p>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn invalid_file_is_an_error_not_a_panic() {
    let result = mammoth::convert_to_html(b"not a zip".to_vec(), &Options::default());
    assert!(result.is_err());
}

// ---- Not yet ported (later milestones) ----

#[test]
#[ignore = "milestone 3: numbering and lists"]
fn simple_list_is_converted_to_list_elements() {
    let result = convert_default("simple-list.docx");
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, "<ul><li>Apple</li><li>Banana</li></ul>");
}

#[test]
#[ignore = "milestone 2: images"]
fn inline_images_referenced_by_path_relative_to_part_are_included_in_output() {
    let result = convert_default("tiny-picture.docx");
    assert_eq!(
        result.value,
        r#"<p><img src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAIAAAACUFjqAAAAAXNSR0IArs4c6QAAAAlwSFlzAAAOvgAADr4B6kKxwAAAABNJREFUKFNj/M+ADzDhlWUYqdIAQSwBE8U+X40AAAAASUVORK5CYII=" /></p>"#
    );
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
#[ignore = "milestone 2: tables"]
fn word_tables_are_converted_to_html_tables() {
    let expected = "<p>Above</p>\
        <table>\
        <tr><td><p>Top left</p></td><td><p>Top right</p></td></tr>\
        <tr><td><p>Bottom left</p></td><td><p>Bottom right</p></td></tr>\
        </table>\
        <p>Below</p>";
    let result = convert_default("tables.docx");
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, expected);
}
