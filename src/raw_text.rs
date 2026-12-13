//! Plain text extraction. Port of mammoth's `raw_text.py`.

use crate::documents::{Document, Element};

/// The document's text, with each paragraph followed by a blank line.
/// Formatting, images and notes are dropped.
pub fn extract_raw_text(document: &Document) -> String {
    document.children.iter().map(extract_from_element).collect()
}

pub fn extract_from_element(element: &Element) -> String {
    match element {
        Element::Text(value) => value.clone(),
        Element::Tab => "\t".to_string(),
        Element::Paragraph(paragraph) => {
            let mut text: String = paragraph
                .children
                .iter()
                .map(extract_from_element)
                .collect();
            text.push_str("\n\n");
            text
        }
        other => other
            .children()
            .map(|children| children.iter().map(extract_from_element).collect())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::{Paragraph, Run};

    fn paragraph(children: Vec<Element>) -> Element {
        Element::Paragraph(Paragraph {
            children,
            ..Paragraph::default()
        })
    }

    fn run(children: Vec<Element>) -> Element {
        Element::Run(Run {
            children,
            ..Run::default()
        })
    }

    fn text(value: &str) -> Element {
        Element::Text(value.into())
    }

    #[test]
    fn text_tab_and_paragraphs() {
        assert_eq!(extract_from_element(&text("Hello.")), "Hello.");
        assert_eq!(extract_from_element(&Element::Tab), "\t");
        assert_eq!(
            extract_from_element(&paragraph(vec![text("Hello.")])),
            "Hello.\n\n"
        );
    }

    #[test]
    fn children_are_recursively_converted() {
        let document = Document {
            children: vec![
                paragraph(vec![run(vec![text("Hello "), text("world.")])]),
                paragraph(vec![run(vec![text("Goodbye.")])]),
            ],
            ..Document::default()
        };
        assert_eq!(extract_raw_text(&document), "Hello world.\n\nGoodbye.\n\n");
    }

    #[test]
    fn non_text_element_without_children_is_empty() {
        assert_eq!(
            extract_from_element(&Element::Checkbox { checked: true }),
            ""
        );
    }
}
