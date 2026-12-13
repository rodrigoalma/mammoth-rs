//! The document model mammoth reads a .docx into before converting it.

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub children: Vec<Element>,
    /// Footnotes and endnotes, in the order they appear in their parts.
    pub notes: Vec<Note>,
    pub comments: Vec<Comment>,
}

impl Document {
    pub fn find_note(&self, note_type: NoteType, note_id: &str) -> Option<&Note> {
        self.notes
            .iter()
            .find(|note| note.note_type == note_type && note.note_id == note_id)
    }

    pub fn find_comment(&self, comment_id: &str) -> Option<&Comment> {
        self.comments
            .iter()
            .find(|comment| comment.comment_id == comment_id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Paragraph(Paragraph),
    Run(Run),
    Text(String),
    Tab,
    Break(BreakType),
    Hyperlink(Hyperlink),
    Bookmark {
        name: String,
    },
    Checkbox {
        checked: bool,
    },
    Image(Image),
    Table(Table),
    TableRow(TableRow),
    TableCell(TableCell),
    NoteReference {
        note_type: NoteType,
        note_id: String,
    },
    CommentReference {
        comment_id: String,
    },
    /// A table cell before vertical merges are resolved. Only exists while
    /// a table is being read; never present in a returned [`Document`].
    #[doc(hidden)]
    TableCellUnmerged(TableCell, bool),
}

impl Element {
    /// The child elements of container elements.
    pub fn children(&self) -> Option<&Vec<Element>> {
        match self {
            Element::Paragraph(e) => Some(&e.children),
            Element::Run(e) => Some(&e.children),
            Element::Hyperlink(e) => Some(&e.children),
            Element::Table(e) => Some(&e.children),
            Element::TableRow(e) => Some(&e.children),
            Element::TableCell(e) | Element::TableCellUnmerged(e, _) => Some(&e.children),
            _ => None,
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Element>> {
        match self {
            Element::Paragraph(e) => Some(&mut e.children),
            Element::Run(e) => Some(&mut e.children),
            Element::Hyperlink(e) => Some(&mut e.children),
            Element::Table(e) => Some(&mut e.children),
            Element::TableRow(e) => Some(&mut e.children),
            Element::TableCell(e) | Element::TableCellUnmerged(e, _) => Some(&mut e.children),
            _ => None,
        }
    }
}

/// Apply `transform` to every element, children before their parents
/// (mirrors mammoth's `transforms._each_element`).
pub fn transform_each(element: Element, transform: &mut impl FnMut(Element) -> Element) -> Element {
    let mut element = element;
    if let Some(children) = element.children_mut() {
        let taken = std::mem::take(children);
        *children = taken
            .into_iter()
            .map(|child| transform_each(child, transform))
            .collect();
    }
    transform(element)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    pub children: Vec<Element>,
    pub style_id: Option<String>,
    pub style_name: Option<String>,
    /// Set when the paragraph is a list item.
    pub numbering: Option<NumberingLevel>,
    pub alignment: Option<String>,
    pub indent: ParagraphIndent,
}

/// A list level: which nesting level (as Word's 0-based index string) and
/// whether the list is numbered or bulleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberingLevel {
    pub level_index: String,
    pub is_ordered: bool,
}

/// Paragraph indents, as Word's raw twentieths-of-a-point strings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParagraphIndent {
    pub start: Option<String>,
    pub end: Option<String>,
    pub first_line: Option<String>,
    pub hanging: Option<String>,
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

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub alt_text: Option<String>,
    pub content_type: Option<String>,
    /// The image bytes, or the reason they could not be read (reported as a
    /// warning if the image is converted).
    pub data: Result<Vec<u8>, String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub children: Vec<Element>,
    pub style_id: Option<String>,
    pub style_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableRow {
    pub children: Vec<Element>,
    pub is_header: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub children: Vec<Element>,
    pub colspan: u32,
    pub rowspan: u32,
}

impl Default for TableCell {
    fn default() -> Self {
        TableCell {
            children: Vec::new(),
            colspan: 1,
            rowspan: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteType {
    Footnote,
    Endnote,
}

impl NoteType {
    pub fn as_str(self) -> &'static str {
        match self {
            NoteType::Footnote => "footnote",
            NoteType::Endnote => "endnote",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub note_type: NoteType,
    pub note_id: String,
    pub body: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub comment_id: String,
    pub body: Vec<Element>,
    pub author_name: Option<String>,
    pub author_initials: Option<String>,
}
