//! End-to-end tests ported from python-mammoth's `tests/mammoth_tests.py`.
//! Tests for features not yet ported are listed at the bottom as `#[ignore]`
//! so progress toward parity is visible with `cargo test -- --ignored`.

use base64::Engine;
use mammoth::{DocumentMatcher, HtmlPath, Message, Options, StyleMapping, html, images};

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

fn with_style_map(text: &str) -> Options {
    Options {
        style_map_text: text.into(),
        ..Options::default()
    }
}

#[test]
fn embedded_style_map_is_used_if_present() {
    let result = convert_default("embedded-style-map.docx");
    assert_eq!(result.value, "<h1>Walking on imported air</h1>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn explicit_style_map_takes_precedence_over_embedded_style_map() {
    let result = convert("embedded-style-map.docx", &with_style_map("p => p"));
    assert_eq!(result.value, "<p>Walking on imported air</p>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn explicit_style_map_is_combined_with_embedded_style_map() {
    let result = convert("embedded-style-map.docx", &with_style_map("r => strong"));
    assert_eq!(
        result.value,
        "<h1><strong>Walking on imported air</strong></h1>"
    );
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn embedded_style_maps_can_be_disabled() {
    let options = Options {
        include_embedded_style_map: false,
        ..Options::default()
    };
    let result = convert("embedded-style-map.docx", &options);
    assert_eq!(result.value, "<p>Walking on imported air</p>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn embedded_style_map_can_be_written_and_then_read() {
    let original = std::fs::read(test_data("single-paragraph.docx")).unwrap();
    let docx = mammoth::embed_style_map(&original, "p => h1").unwrap();
    assert_eq!(
        mammoth::read_embedded_style_map(&docx).unwrap().as_deref(),
        Some("p => h1")
    );
    let options = Options {
        ignore_empty_paragraphs: false,
        ..Options::default()
    };
    let result = mammoth::convert_to_html(docx, &options).unwrap();
    assert_eq!(result.value, "<h1>Walking on imported air</h1>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn warning_if_style_mapping_is_not_understood() {
    let result = convert("single-paragraph.docx", &with_style_map("\n!!!!\np => h1"));
    assert_eq!(result.value, "<h1>Walking on imported air</h1>");
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "Did not understand this style mapping, so ignored it: !!!!"
        )]
    );
}

#[test]
fn style_map_text_works_for_run_properties() {
    let underline = convert("underline.docx", &with_style_map("u => em"));
    assert_eq!(
        underline.value,
        "<p><strong>The <em>Sunset</em> Tree</strong></p>"
    );
    let strike = convert("strikethrough.docx", &with_style_map("strike => del"));
    assert_eq!(
        strike.value,
        "<p><del>Today's Special: Salmon</del> Sold out</p>"
    );
}

#[test]
fn invalid_file_is_an_error_not_a_panic() {
    let result = mammoth::convert_to_html(b"not a zip".to_vec(), &Options::default());
    assert!(result.is_err());
}

const TINY_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAIAAAACUFjqAAAAAXNSR0IArs4c6QAAAAlwSFlzAAAOvgAADr4B6kKxwAAAABNJREFUKFNj/M+ADzDhlWUYqdIAQSwBE8U+X40AAAAASUVORK5CYII=";

fn tiny_png_html() -> String {
    format!(r#"<p><img src="data:image/png;base64,{TINY_PNG}" /></p>"#)
}

fn test_data(name: &str) -> String {
    format!("{}/tests/test-data/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn inline_images_referenced_by_path_relative_to_part_are_included_in_output() {
    let result = convert_default("tiny-picture.docx");
    assert_eq!(result.value, tiny_png_html());
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn inline_images_referenced_by_path_relative_to_base_are_included_in_output() {
    let result = convert_default("tiny-picture-target-base-relative.docx");
    assert_eq!(result.value, tiny_png_html());
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn when_external_file_access_is_enabled_external_images_are_included() {
    let options = Options {
        external_file_access: true,
        ..Options::default()
    };
    let result = convert("external-picture.docx", &options);
    assert_eq!(result.value, tiny_png_html());
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn external_images_need_a_file_path_to_be_resolved() {
    let options = Options {
        external_file_access: true,
        ..Options::default()
    };
    let bytes = std::fs::read(test_data("external-picture.docx")).unwrap();
    let result = mammoth::convert_to_html(bytes, &options).unwrap();
    assert_eq!(result.value, "");
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "could not find external image 'tiny-picture.png', fileobj has no name"
        )]
    );
}

#[test]
fn external_file_access_is_disabled_by_default() {
    let result = convert_default("external-picture.docx");
    assert_eq!(result.value, "");
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "could not open external image 'tiny-picture.png', external file access is disabled"
        )]
    );
}

#[test]
fn missing_external_images_produce_a_warning() {
    let dir = std::env::temp_dir().join(format!("mammoth-rs-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let document_path = dir.join("document.docx");
    std::fs::copy(test_data("external-picture.docx"), &document_path).unwrap();

    let options = Options {
        external_file_access: true,
        ..Options::default()
    };
    let result = mammoth::convert_file_to_html(&document_path, &options).unwrap();
    std::fs::remove_dir_all(&dir).ok();

    assert_eq!(result.value, "");
    assert_eq!(result.messages.len(), 1);
    let Message::Warning(message) = &result.messages[0];
    assert!(
        message.starts_with("could not open external image: 'tiny-picture.png'"),
        "message was: {message}"
    );
}

#[test]
fn image_conversion_can_be_customised() {
    let options = Options {
        convert_image: images::img_element(|image| {
            let bytes = image.data.as_ref().map_err(Clone::clone)?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            let mut attributes = html::Attributes::new();
            attributes.insert(
                "src".into(),
                format!(
                    "{},{}",
                    &encoded[..2],
                    image.content_type.as_deref().unwrap_or("")
                ),
            );
            Ok(attributes)
        }),
        ..Options::default()
    };
    let result = convert("tiny-picture.docx", &options);
    assert_eq!(result.value, r#"<p><img src="iV,image/png" /></p>"#);
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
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

fn with_id_prefix() -> Options {
    Options {
        id_prefix: "doc-42-".into(),
        ..Options::default()
    }
}

#[test]
fn footnotes_are_appended_to_text() {
    let expected = concat!(
        "<p>Ouch",
        r##"<sup><a href="#doc-42-footnote-1" id="doc-42-footnote-ref-1">[1]</a></sup>."##,
        r##"<sup><a href="#doc-42-footnote-2" id="doc-42-footnote-ref-2">[2]</a></sup></p>"##,
        r##"<ol><li id="doc-42-footnote-1"><p> A tachyon walks into a bar. <a href="#doc-42-footnote-ref-1">↑</a></p></li>"##,
        r##"<li id="doc-42-footnote-2"><p> Fin. <a href="#doc-42-footnote-ref-2">↑</a></p></li></ol>"##,
    );
    let result = convert("footnotes.docx", &with_id_prefix());
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, expected);
}

#[test]
fn endnotes_are_appended_to_text() {
    let expected = concat!(
        "<p>Ouch",
        r##"<sup><a href="#doc-42-endnote-2" id="doc-42-endnote-ref-2">[1]</a></sup>."##,
        r##"<sup><a href="#doc-42-endnote-3" id="doc-42-endnote-ref-3">[2]</a></sup></p>"##,
        r##"<ol><li id="doc-42-endnote-2"><p> A tachyon walks into a bar. <a href="#doc-42-endnote-ref-2">↑</a></p></li>"##,
        r##"<li id="doc-42-endnote-3"><p> Fin. <a href="#doc-42-endnote-ref-3">↑</a></p></li></ol>"##,
    );
    let result = convert("endnotes.docx", &with_id_prefix());
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, expected);
}

#[test]
fn relationships_are_handled_properly_in_footnotes() {
    let expected = concat!(
        r##"<p><sup><a href="#doc-42-footnote-1" id="doc-42-footnote-ref-1">[1]</a></sup></p>"##,
        r##"<ol><li id="doc-42-footnote-1"><p> <a href="http://www.example.com">Example</a> <a href="#doc-42-footnote-ref-1">↑</a></p></li></ol>"##,
    );
    let result = convert("footnote-hyperlink.docx", &with_id_prefix());
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, expected);
}

#[test]
fn comments_are_included_when_comment_references_are_mapped() {
    let expected = concat!(
        "<p>Ouch",
        r##"<sup><a href="#doc-42-comment-0" id="doc-42-comment-ref-0">[MW1]</a></sup>."##,
        r##"<sup><a href="#doc-42-comment-2" id="doc-42-comment-ref-2">[MW2]</a></sup></p>"##,
        r##"<dl><dt id="doc-42-comment-0">Comment [MW1]</dt><dd><p>A tachyon walks into a bar. <a href="#doc-42-comment-ref-0">↑</a></p></dd>"##,
        r##"<dt id="doc-42-comment-2">Comment [MW2]</dt><dd><p>Fin. <a href="#doc-42-comment-ref-2">↑</a></p></dd></dl>"##,
    );
    // Equivalent to the style map `comment-reference => sup`.
    let options = Options {
        style_map: vec![StyleMapping::new(
            DocumentMatcher::CommentReference,
            HtmlPath::element("sup", false),
        )],
        ..with_id_prefix()
    };
    let result = convert("comments.docx", &options);
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, expected);
}

#[test]
fn simple_list_is_converted_to_list_elements() {
    let result = convert_default("simple-list.docx");
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, "<ul><li>Apple</li><li>Banana</li></ul>");
}

// ---- Markdown, raw text and transforms ----

#[test]
fn docx_containing_one_paragraph_can_be_converted_to_markdown() {
    let bytes = std::fs::read(test_data("single-paragraph.docx")).unwrap();
    let result = mammoth::convert_to_markdown(bytes, &Options::default()).unwrap();
    assert_eq!(result.value, "Walking on imported air\n\n");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn can_extract_raw_text() {
    let bytes = std::fs::read(test_data("simple-list.docx")).unwrap();
    let result = mammoth::extract_raw_text(bytes).unwrap();
    assert_eq!(result.messages, Vec::<Message>::new());
    assert_eq!(result.value, "Apple\n\nBanana\n\n");
}

#[test]
fn transform_document_is_applied_before_conversion() {
    let options = Options {
        transform_document: Some(std::sync::Arc::new(
            |mut document: mammoth::documents::Document| {
                if let Some(mammoth::documents::Element::Paragraph(paragraph)) =
                    document.children.first_mut()
                {
                    paragraph.style_id = Some("Heading1".into());
                }
                document
            },
        )),
        ..Options::default()
    };
    let result = convert("single-paragraph.docx", &options);
    assert_eq!(result.value, "<h1>Walking on imported air</h1>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

#[test]
fn paragraph_transform_only_transforms_paragraphs() {
    let options = Options {
        transform_document: Some(mammoth::transforms::paragraphs(|mut paragraph| {
            paragraph.style_id = Some("Heading1".into());
            mammoth::documents::Element::Paragraph(paragraph)
        })),
        ..Options::default()
    };
    let result = convert("single-paragraph.docx", &options);
    assert_eq!(result.value, "<h1>Walking on imported air</h1>");
    assert_eq!(result.messages, Vec::<Message>::new());
}

// ---- Options ----

#[test]
fn custom_style_mappings_come_before_the_default_map() {
    let result = convert("single-paragraph.docx", &with_style_map("p => h2"));
    assert_eq!(result.value, "<h2>Walking on imported air</h2>");
}

#[test]
fn default_style_map_can_be_turned_off() {
    let options = Options {
        include_default_style_map: false,
        ..Options::default()
    };
    // Lists only exist in the default style map.
    let result = convert("simple-list.docx", &options);
    assert_eq!(result.value, "<p>Apple</p><p>Banana</p>");
}
