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
pub mod images;
pub mod results;
pub mod style_map;
mod xml;

use std::fmt;
use std::path::Path;

pub use images::ImageConverter;
pub use results::{ConversionResult, Message};
pub use style_map::{DocumentMatcher, HtmlPath, ParagraphMatcher, StyleMapping, StyleMatcher};

/// Conversion options.
#[derive(Clone)]
pub struct Options {
    /// Mappings checked before the default style map.
    pub style_map: Vec<StyleMapping>,
    /// Whether to fall back to mammoth's built-in style map.
    pub include_default_style_map: bool,
    /// Drop paragraphs with no content (the default) instead of writing `<p></p>`.
    pub ignore_empty_paragraphs: bool,
    /// Prepended to generated IDs (bookmarks, footnotes), to avoid clashes.
    pub id_prefix: String,
    /// How images become HTML. Defaults to [`images::data_uri`].
    pub convert_image: ImageConverter,
    /// Allow reading images the document links to on disk instead of
    /// embedding. Off by default, since a document could point anywhere.
    pub external_file_access: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            style_map: Vec::new(),
            include_default_style_map: true,
            ignore_empty_paragraphs: true,
            id_prefix: String::new(),
            convert_image: images::data_uri(),
            external_file_access: false,
        }
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("style_map", &self.style_map)
            .field("include_default_style_map", &self.include_default_style_map)
            .field("ignore_empty_paragraphs", &self.ignore_empty_paragraphs)
            .field("id_prefix", &self.id_prefix)
            .field("external_file_access", &self.external_file_access)
            .finish_non_exhaustive()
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
    docx::read(bytes, &docx::ReadOptions::default())
}

/// Convert the bytes of a .docx file to HTML.
///
/// Linked (non-embedded) images can't be resolved without knowing where the
/// file lives; use [`convert_file_to_html`] for those.
pub fn convert_to_html(
    bytes: Vec<u8>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    convert(bytes, None, options)
}

/// Convert a .docx file on disk to HTML.
pub fn convert_file_to_html(
    path: impl AsRef<Path>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    let path = path.as_ref();
    let base_dir = path
        .parent()
        .map(|dir| {
            if dir.as_os_str().is_empty() {
                Path::new(".")
            } else {
                dir
            }
        })
        .map(Path::to_path_buf);
    convert(std::fs::read(path)?, base_dir, options)
}

fn convert(
    bytes: Vec<u8>,
    base_dir: Option<std::path::PathBuf>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    let read_options = docx::ReadOptions {
        base_dir,
        external_file_access: options.external_file_access,
    };
    let document = docx::read(bytes, &read_options)?;

    let mut style_map = options.style_map.clone();
    if options.include_default_style_map {
        style_map.extend(style_map::default_style_map());
    }

    let html = conversion::convert_document(
        &document.value,
        conversion::ConvertOptions {
            style_map: &style_map,
            id_prefix: &options.id_prefix,
            ignore_empty_paragraphs: options.ignore_empty_paragraphs,
            convert_image: &options.convert_image,
        },
    );

    let mut messages = document.messages;
    messages.extend(html.messages);
    Ok(ConversionResult::new(html.value, messages))
}
