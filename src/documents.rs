//! The document model mammoth reads a .docx into before converting it.

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Paragraph(Paragraph),
    Run(Run),
    Text(String),
    Tab,
    Break(BreakType),
    Hyperlink(Hyperlink),
    Bookmark { name: String },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    pub children: Vec<Element>,
    pub style_id: Option<String>,
    pub style_name: Option<String>,
    pub alignment: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerticalAlignment {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Run {
    pub children: Vec<Element>,
    pub style_id: Option<String>,
    pub style_name: Option<String>,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underline: bool,
    pub is_strikethrough: bool,
    pub is_all_caps: bool,
    pub is_small_caps: bool,
    pub vertical_alignment: VerticalAlignment,
    pub font: Option<String>,
    pub font_size: Option<f64>,
    pub highlight: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakType {
    Line,
    Page,
    Column,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hyperlink {
    pub children: Vec<Element>,
    pub href: Option<String>,
    pub anchor: Option<String>,
    pub target_frame: Option<String>,
}
