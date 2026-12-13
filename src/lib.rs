//! Convert Word documents (.docx) to clean, semantic HTML.
//!
//! A Rust port of [mammoth](https://github.com/mwilliamson/python-mammoth)
//! by Michael Williamson. Like mammoth, it maps document structure (headings,
//! lists, emphasis) to HTML rather than copying Word's visual formatting.
//!
//! ```no_run
//! let result = mammoth::convert_file_to_html("document.docx", &mammoth::Options::default())?;
//! println!("{}", result.value);
//! for message in &result.messages {
//!     eprintln!("{message}");
//! }
//! # Ok::<(), mammoth::Error>(())
//! ```

mod conversion;
pub mod documents;
mod docx;
pub mod html;
pub mod results;
pub mod style_map;
mod xml;

use std::fmt;
use std::path::Path;

pub use results::{ConversionResult, Message};
pub use style_map::{DocumentMatcher, HtmlPath, StyleMapping};

/// Conversion options.
#[derive(Debug, Clone)]
pub struct Options {
    /// Mappings checked before the default style map.
    pub style_map: Vec<StyleMapping>,
    /// Whether to fall back to mammoth's built-in style map.
    pub include_default_style_map: bool,
    /// Drop paragraphs with no content (the default) instead of writing `<p></p>`.
    pub ignore_empty_paragraphs: bool,
    /// Prepended to generated IDs (bookmarks, footnotes), to avoid clashes.
    pub id_prefix: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            style_map: Vec::new(),
            include_default_style_map: true,
            ignore_empty_paragraphs: true,
            id_prefix: String::new(),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Xml(String),
    InvalidDocx(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "I/O error: {error}"),
            Error::Xml(message) => write!(f, "XML error: {message}"),
            Error::InvalidDocx(message) => write!(f, "invalid .docx: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}

/// Read a .docx into mammoth's document model without converting it.
pub fn read_document(bytes: Vec<u8>) -> Result<ConversionResult<documents::Document>, Error> {
    docx::read(bytes)
}

/// Convert the bytes of a .docx file to HTML.
pub fn convert_to_html(
    bytes: Vec<u8>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    let document = docx::read(bytes)?;

    let mut style_map = options.style_map.clone();
    if options.include_default_style_map {
        style_map.extend(style_map::default_style_map());
    }

    let html = conversion::convert_document(
        &document.value,
        &style_map,
        &options.id_prefix,
        options.ignore_empty_paragraphs,
    );

    let mut messages = document.messages;
    messages.extend(html.messages);
    Ok(ConversionResult::new(html.value, messages))
}

/// Convert a .docx file on disk to HTML.
pub fn convert_file_to_html(
    path: impl AsRef<Path>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    convert_to_html(std::fs::read(path)?, options)
}
