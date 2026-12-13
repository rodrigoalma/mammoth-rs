# mammoth-rs

Convert Word documents (.docx) to clean, semantic HTML, in Rust.

This is a port of [mammoth](https://github.com/mwilliamson/python-mammoth) by Michael Williamson. Like mammoth, it maps document *structure* to HTML (a paragraph styled "Heading 1" becomes `<h1>`, bold text becomes `<strong>`, a bulleted list becomes `<ul>`) instead of copying Word's visual formatting. That makes the output a good input for Markdown converters, search indexing and LLM pipelines.

This started as a learning project: port a well-tested library to Rust, test by test, and prove the port matches the original byte for byte. The interesting part is the verification (see [Verification](#verification)): a differential test harness that runs this port and python-mammoth side by side on the same documents, which also turned up a crash in mammoth itself.

If you need a published crate, use [DaniilPak/mammoth-rs](https://github.com/DaniilPak/mammoth-rs) ([crates.io](https://crates.io/crates/mammoth-rs)), an independent port of mammoth.js released before this one. This repo is not published to crates.io to avoid splitting the ecosystem.

## Status

Feature-complete against python-mammoth 1.13.1, and verified against it: on every test document, the Rust CLI produces byte-identical output and warnings to mammoth's CLI, for HTML and Markdown, with the default style map and with a custom one. See [Verification](#verification).

| Milestone | Scope | Status |
|---|---|---|
| 1. Skeleton | Package reading, styles, paragraphs, runs (bold, italic, underline, strikethrough, caps, super/subscript, highlight), hyperlinks, bookmarks, breaks, tabs, text boxes, deleted paragraphs, HTML clean-up and writer, CLI | Done |
| 2. Body parser | Tables (merged cells, header rows), images (embedded, linked, custom converters), footnotes, endnotes, comments, field-code hyperlinks, checkboxes, Wingdings/Symbol characters | Done |
| 3. Numbering | Lists and nesting from `numbering.xml` (numbering styles, paragraph-style lists, mixed bullet/numbered nesting), paragraph indents | Done |
| 4. Style map language | Parser for the full style map language, embedded style maps (read and write), CLI `--style-map` and `--output-dir` | Done |
| 5. Parity | Markdown output, raw text extraction, document transforms, remaining python-mammoth tests | Done |
| 6. Upstream | Reported the numbering crash ([python-mammoth#180](https://github.com/mwilliamson/python-mammoth/issues/180)), offered the differential harness to [DaniilPak/mammoth-rs#1](https://github.com/DaniilPak/mammoth-rs/issues/1) | Done |

## Usage

### Command line

```sh
mammoth document.docx                          # HTML to stdout, warnings to stderr
mammoth document.docx out.html
mammoth document.docx --style-map custom.map   # custom style mappings
mammoth document.docx --output-dir out/        # out/document.html plus image files
mammoth document.docx --output-format markdown
```

Install from a clone with `cargo install --path .`. The options match mammoth's own CLI.

### Library

```rust
let result = mammoth::convert_file_to_html("document.docx", &mammoth::Options::default())?;
println!("{}", result.value);
for message in &result.messages {
    eprintln!("{message}");
}
```

Also available: `convert_to_html` (from bytes), `convert_to_markdown`, `extract_raw_text`, `read_document` (the parsed document model), `embed_style_map` and `read_embedded_style_map`.

### Style maps

Custom mappings use mammoth's [style map language](https://github.com/mwilliamson/python-mammoth#writing-style-maps):

```rust
let options = mammoth::Options {
    style_map_text: "p[style-name='Aside'] => aside:fresh\nr[style-name='Code'] => code".into(),
    ..Default::default()
};
```

Mappings can also be built in code (`Options::style_map`), or embedded in the .docx itself with `embed_style_map`. Embedded maps use mammoth's format, so either library can read a style map embedded by the other.

### Images

Images are embedded as data URIs by default. Pass `convert_image` to handle them differently, e.g. write them to files:

```rust
let options = mammoth::Options {
    convert_image: mammoth::images::img_element(|image| {
        // save image.data somewhere, then point src at it
        Ok([("src".to_string(), "images/1.png".to_string())].into())
    }),
    ..Default::default()
};
```

### Transforms

Change the document before it's converted:

```rust
use mammoth::{documents::Element, transforms};

// Treat centred paragraphs with no style as subheadings.
let options = mammoth::Options {
    transform_document: Some(transforms::paragraphs(|mut paragraph| {
        if paragraph.alignment.as_deref() == Some("center") && paragraph.style_id.is_none() {
            paragraph.style_id = Some("Heading2".into());
        }
        Element::Paragraph(paragraph)
    })),
    ..Default::default()
};
```

## Verification

- **Tests:** 185 tests, most ported one-for-one from python-mammoth's own suite (body reader, conversion, numbering, style map parser and tokeniser, Markdown writer, embedded style maps, package reading, CLI), using mammoth's test documents.
- **Differential testing:** [`scripts/compare_with_python.sh`](scripts/compare_with_python.sh) runs both CLIs on mammoth's 17 test documents plus 13 generated ones (mixed formatting, merged and nested tables, links, images, lists nested four levels deep) and compares output and warnings byte for byte. Current result against python-mammoth 1.13.1:

  ```
  html                         30 / 30 identical
  html + custom map            30 / 30 identical
  markdown                     30 / 30 identical
  markdown + custom map        30 / 30 identical
  ```

  Raw text extraction and `--output-dir` image files also match.

## Differences from mammoth

- A list that links to a numbering style missing from the document is read as plain paragraphs. python-mammoth 1.13.1 raises an `AttributeError` on such files, and mammoth.js has the same code path. Minimal reproduction: [`scripts/repro_numbering_crash.py`](scripts/repro_numbering_crash.py).
- A hyperlink whose relationship ID is missing from the document produces a warning instead of an exception.
- Linked images on remote URLs (http/https) are not downloaded; they produce a warning. Local linked images work with `external_file_access`.
- `convert_to_html` takes bytes, so linked images need `convert_file_to_html` (mammoth's equivalent is passing a file object with no name).

## License

BSD 2-Clause, the same license as mammoth. See [LICENSE](LICENSE). The test documents in `tests/test-data` and the symbol table in `src/docx/dingbats.rs` come from python-mammoth.
