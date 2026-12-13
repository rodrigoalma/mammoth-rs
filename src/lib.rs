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
mod markdown;
mod raw_text;
pub mod results;
pub mod style_map;
pub mod transforms;
mod xml;

use std::fmt;
use std::path::Path;

pub use images::ImageConverter;
pub use results::{ConversionResult, Message};
pub use style_map::{
    DocumentMatcher, HtmlPath, ParagraphMatcher, StyleMapping, StyleMatcher, parse_style_map,
};

/// What [`convert`] produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Html,
    /// Simple Markdown. Like mammoth, prefer HTML plus a dedicated
    /// HTML-to-Markdown converter when output quality matters.
    Markdown,
}

/// Conversion options.
#[derive(Clone)]
pub struct Options {
    /// Custom mappings in mammoth's style map language, one per line, e.g.
    /// `p[style-name='Aside'] => aside`. Checked first. Lines that don't
    /// parse are skipped with a warning.
    pub style_map_text: String,
    /// Custom mappings built in code. Checked after `style_map_text`.
    pub style_map: Vec<StyleMapping>,
    /// Use a style map embedded in the document (see [`embed_style_map`]),
    /// checked after the custom mappings.
    pub include_embedded_style_map: bool,
    /// Whether to fall back to mammoth's built-in style map.
    pub include_default_style_map: bool,
    /// Drop paragraphs with no content (the default) instead of writing `<p></p>`.
    pub ignore_empty_paragraphs: bool,
    /// Prepended to generated IDs (bookmarks, footnotes), to avoid clashes.
    pub id_prefix: String,
    /// How images become HTML. Defaults to [`images::data_uri`].
    pub convert_image: ImageConverter,
    /// Applied to the document after reading and before converting.
    /// See [`transforms`].
    pub transform_document: Option<transforms::DocumentTransform>,
    /// HTML (the default) or Markdown.
    pub output_format: OutputFormat,
    /// Allow reading images the document links to on disk instead of
    /// embedding. Off by default, since a document could point anywhere.
    pub external_file_access: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            style_map_text: String::new(),
            style_map: Vec::new(),
            include_embedded_style_map: true,
            include_default_style_map: true,
            ignore_empty_paragraphs: true,
            id_prefix: String::new(),
            convert_image: images::data_uri(),
            transform_document: None,
            output_format: OutputFormat::Html,
            external_file_access: false,
        }
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("style_map_text", &self.style_map_text)
            .field("style_map", &self.style_map)
            .field(
                "include_embedded_style_map",
                &self.include_embedded_style_map,
            )
            .field("include_default_style_map", &self.include_default_style_map)
            .field("ignore_empty_paragraphs", &self.ignore_empty_paragraphs)
            .field("id_prefix", &self.id_prefix)
            .field("output_format", &self.output_format)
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

/// Return a copy of a .docx with a style map embedded in it. Conversions of
/// the new file use the embedded map unless
/// [`Options::include_embedded_style_map`] is off.
pub fn embed_style_map(docx: &[u8], style_map: &str) -> Result<Vec<u8>, Error> {
    docx::embedded_style_map::write_style_map(docx, style_map)
}

/// The style map embedded in a .docx, if any.
pub fn read_embedded_style_map(docx: &[u8]) -> Result<Option<String>, Error> {
    docx::embedded_style_map::read_style_map(docx)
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
    let options = Options {
        output_format: OutputFormat::Html,
        ..options.clone()
    };
    convert_bytes(bytes, None, &options)
}

/// Convert the bytes of a .docx file in the format chosen by
/// [`Options::output_format`].
pub fn convert(bytes: Vec<u8>, options: &Options) -> Result<ConversionResult<String>, Error> {
    convert_bytes(bytes, None, options)
}

/// Convert the bytes of a .docx file to Markdown.
pub fn convert_to_markdown(
    bytes: Vec<u8>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    let options = Options {
        output_format: OutputFormat::Markdown,
        ..options.clone()
    };
    convert_bytes(bytes, None, &options)
}

/// The document's plain text, each paragraph followed by a blank line.
pub fn extract_raw_text(bytes: Vec<u8>) -> Result<ConversionResult<String>, Error> {
    let document = read_document(bytes)?;
    Ok(ConversionResult::new(
        raw_text::extract_raw_text(&document.value),
        document.messages,
    ))
}

/// Convert a .docx file on disk to HTML.
pub fn convert_file_to_html(
    path: impl AsRef<Path>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    let options = Options {
        output_format: OutputFormat::Html,
        ..options.clone()
    };
    convert_file(path, &options)
}

/// Convert a .docx file on disk in the format chosen by
/// [`Options::output_format`].
pub fn convert_file(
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
    convert_bytes(std::fs::read(path)?, base_dir, options)
}

fn convert_bytes(
    bytes: Vec<u8>,
    base_dir: Option<std::path::PathBuf>,
    options: &Options,
) -> Result<ConversionResult<String>, Error> {
    let read_options = docx::ReadOptions {
        base_dir,
        external_file_access: options.external_file_access,
    };
    let custom = style_map::parse_style_map(&options.style_map_text);
    let embedded = if options.include_embedded_style_map {
        let text = docx::embedded_style_map::read_style_map(&bytes)?.unwrap_or_default();
        style_map::parse_style_map(&text)
    } else {
        ConversionResult::new(Vec::new(), Vec::new())
    };

    let mut messages = custom.messages;
    messages.extend(embedded.messages);

    let mut style_map = custom.value;
    style_map.extend(options.style_map.iter().cloned());
    style_map.extend(embedded.value);
    if options.include_default_style_map {
        style_map.extend(style_map::default_style_map());
    }

    let mut document = docx::read(bytes, &read_options)?;
    if let Some(transform) = &options.transform_document {
        document.value = transform(document.value);
    }

    let html = conversion::convert_document(
        &document.value,
        conversion::ConvertOptions {
            style_map: &style_map,
            id_prefix: &options.id_prefix,
            ignore_empty_paragraphs: options.ignore_empty_paragraphs,
            convert_image: &options.convert_image,
            output_format: options.output_format,
        },
    );

    messages.extend(document.messages);
    messages.extend(html.messages);
    Ok(ConversionResult::new(html.value, messages))
}
