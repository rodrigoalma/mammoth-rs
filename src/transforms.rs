//! Changing the document before conversion. Port of mammoth's `transforms.py`.
//!
//! ```
//! use mammoth::documents::Element;
//! use mammoth::transforms;
//!
//! // Treat every centred paragraph as a heading.
//! let options = mammoth::Options {
//!     transform_document: Some(transforms::paragraphs(|mut paragraph| {
//!         if paragraph.alignment.as_deref() == Some("center") && paragraph.style_id.is_none() {
//!             paragraph.style_id = Some("Heading2".into());
//!         }
//!         Element::Paragraph(paragraph)
//!     })),
//!     ..Default::default()
//! };
//! ```

use std::sync::Arc;

use crate::documents::{self, Document, Element, Paragraph, Run};

/// A function applied to the whole document before it's converted.
pub type DocumentTransform = Arc<dyn Fn(Document) -> Document + Send + Sync>;

/// Apply `transform` to every element in the document body, children first.
pub fn each_element<F>(transform: F) -> DocumentTransform
where
    F: Fn(Element) -> Element + Send + Sync + 'static,
{
    Arc::new(move |mut document: Document| {
        let mut apply = |element| transform(element);
        document.children = document
            .children
            .into_iter()
            .map(|element| documents::transform_each(element, &mut apply))
            .collect();
        document
    })
}

/// Transform every paragraph. The function may return any element.
pub fn paragraphs<F>(transform: F) -> DocumentTransform
where
    F: Fn(Paragraph) -> Element + Send + Sync + 'static,
{
    each_element(move |element| match element {
        Element::Paragraph(paragraph) => transform(paragraph),
        other => other,
    })
}

/// Transform every run. The function may return any element.
pub fn runs<F>(transform: F) -> DocumentTransform
where
    F: Fn(Run) -> Element + Send + Sync + 'static,
{
    each_element(move |element| match element {
        Element::Run(run) => transform(run),
        other => other,
    })
}

/// All descendants of `element`, each listed after its own descendants.
pub fn get_descendants(element: &Element) -> Vec<&Element> {
    let mut descendants = Vec::new();
    collect_descendants(element, &mut descendants);
    descendants
}

fn collect_descendants<'a>(element: &'a Element, out: &mut Vec<&'a Element>) {
    if let Some(children) = element.children() {
        for child in children {
            collect_descendants(child, out);
            out.push(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn apply(transform: DocumentTransform, element: Element) -> Element {
        let document = Document {
            children: vec![element],
            ..Document::default()
        };
        transform(document).children.remove(0)
    }

    #[test]
    fn paragraph_transform_only_touches_paragraphs() {
        let to_tab = || paragraphs(|_| Element::Tab);
        assert_eq!(apply(to_tab(), paragraph(vec![])), Element::Tab);
        assert_eq!(apply(to_tab(), run(vec![])), run(vec![]));
    }

    #[test]
    fn run_transform_only_touches_runs() {
        let to_tab = || runs(|_| Element::Tab);
        assert_eq!(apply(to_tab(), run(vec![])), Element::Tab);
        assert_eq!(apply(to_tab(), paragraph(vec![])), paragraph(vec![]));
    }

    #[test]
    fn all_descendants_are_transformed_children_first() {
        // Number each run in visiting order using its style ID.
        let counter = std::sync::atomic::AtomicUsize::new(0);
        let numbered = each_element(move |element| match element {
            Element::Run(mut run) => {
                let n = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                run.style_id = Some(n.to_string());
                Element::Run(run)
            }
            other => other,
        });
        let result = apply(numbered, run(vec![run(vec![run(vec![])])]));
        let ids: Vec<String> = std::iter::once(&result)
            .chain(get_descendants(&result))
            .filter_map(|element| match element {
                Element::Run(run) => run.style_id.clone(),
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["3", "1", "2"]);
    }

    #[test]
    fn descendants() {
        assert!(get_descendants(&Element::Tab).is_empty());
        assert!(get_descendants(&paragraph(vec![])).is_empty());
        let children = vec![
            Element::Text("child 1".into()),
            Element::Text("child 2".into()),
        ];
        let element = paragraph(children.clone());
        assert_eq!(
            get_descendants(&element),
            children.iter().collect::<Vec<_>>()
        );

        let grandchild = Element::Text("grandchild".into());
        let child = run(vec![grandchild.clone()]);
        let element = paragraph(vec![child.clone()]);
        assert_eq!(get_descendants(&element), vec![&grandchild, &child]);

        let element = paragraph(vec![Element::Tab, run(vec![])]);
        let runs: Vec<_> = get_descendants(&element)
            .into_iter()
            .filter(|element| matches!(element, Element::Run(_)))
            .collect();
        assert_eq!(runs, vec![&run(vec![])]);
    }
}
