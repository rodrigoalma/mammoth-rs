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
| 2. Body parser | Tables (merged cells, header rows), images, footnotes, endnotes, comments, complex fields, checkboxes, symbols | Next |
| 3. Numbering | Lists and nesting from `numbering.xml` | Planned |
| 4. Style map language | Parser for `p[style-name='Heading 1'] => h1:fresh`, embedded style maps | Planned |
| 5. Parity | All python-mammoth tests ported and passing, raw text extraction | Planned |
| 6. Release | crates.io, WASM build, Markdown via `htmd`, markitdown-rs integration | Planned |

Fixture parity with python-mammoth today: 9 of 17 documents produce identical HTML. The rest use features from later milestones.

Run `cargo test -- --ignored` to see the ported tests still waiting on later milestones.

## Differences from mammoth

- A hyperlink whose relationship ID is missing from the document produces a warning instead of an exception.

## License

BSD 2-Clause, the same license as mammoth. See [LICENSE](LICENSE). The test documents in `tests/test-data` come from python-mammoth.
