# mammoth-rs

Convert Word documents (.docx) to clean, semantic HTML, in Rust.

This is a port of [mammoth](https://github.com/mwilliamson/python-mammoth) by Michael Williamson. Like mammoth, it maps document *structure* to HTML (a paragraph styled "Heading 1" becomes `<h1>`, bold text becomes `<strong>`) instead of copying Word's visual formatting. That makes the output a good input for Markdown converters, search indexing and LLM pipelines.

Why a Rust port: the existing Rust .docx crates read and write the file format, but none of them do mammoth's job of turning Word styles into meaningful HTML. Rust document-to-Markdown tools ([markitdown-rs](https://github.com/uhobnil/markitdown-rs), [mdkit](https://crates.io/crates/mdkit)) currently lose headings, lists and links on .docx files for that reason.

## Usage

```sh
cargo run --release -- document.docx            # HTML to stdout, warnings to stderr
cargo run --release -- document.docx out.html
```

```rust
let result = mammoth::convert_file_to_html("document.docx", &mammoth::Options::default())?;
println!("{}", result.value);
for message in &result.messages {
    eprintln!("{message}");
}
```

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

Custom style mappings are built in code for now (the style map text language is coming in milestone 4):

```rust
use mammoth::{DocumentMatcher, HtmlPath, Options, StyleMapping};

let options = Options {
    // Same as mammoth's `strike => del`
    style_map: vec![StyleMapping::new(DocumentMatcher::Strikethrough, HtmlPath::element("del", false))],
    ..Options::default()
};
```

## Status

Ported test by test from python-mammoth, using its own test documents. Output is checked against the Python library on every fixture.

| Milestone | Scope | Status |
|---|---|---|
| 1. Skeleton | Package reading, styles, paragraphs, runs (bold, italic, underline, strikethrough, caps, super/subscript, highlight), hyperlinks, bookmarks, breaks, tabs, text boxes, deleted paragraphs, default style map, HTML clean-up and writer, CLI | Done |
| 2. Body parser | Tables (merged cells, header rows), images (embedded, linked, custom converters), footnotes, endnotes, comments, field-code hyperlinks, checkboxes, Wingdings/Symbol characters | Done |
| 3. Numbering | Lists and nesting from `numbering.xml` (numbering styles, paragraph-style lists, mixed bullet/numbered nesting), paragraph indents | Done |
| 4. Style map language | Parser for `p[style-name='Heading 1'] => h1:fresh`, embedded style maps | Next |
| 5. Parity | All python-mammoth tests ported and passing, raw text extraction | Planned |
| 6. Release | crates.io, WASM build, Markdown via `htmd`, markitdown-rs integration | Planned |

Parity with python-mammoth today (HTML and warnings both compared): 16 of 17 fixture documents, plus 13 of 13 generated documents covering mixed formatting, merged and nested tables, links, images, and lists nested up to four levels deep. The remaining fixture needs embedded style maps (milestone 4).

Run `cargo test -- --ignored` to see the ported tests still waiting on later milestones.

## Differences from mammoth

- A hyperlink whose relationship ID is missing from the document produces a warning instead of an exception.
- A list that links to a numbering style missing from the document is read as plain paragraphs. python-mammoth raises an `AttributeError` on such files.
- Linked images on remote URLs (http/https) are not downloaded; they produce a warning. Local linked images work with `external_file_access`.
- `convert_to_html` takes bytes, so linked images need `convert_file_to_html` (mammoth's equivalent is passing a file object with no name).

## License

BSD 2-Clause, the same license as mammoth. See [LICENSE](LICENSE). The test documents in `tests/test-data` come from python-mammoth.
