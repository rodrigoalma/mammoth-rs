use std::collections::HashMap;

use crate::xml::XmlElement;

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub style_id: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumberingStyle {
    pub style_id: String,
    pub num_id: Option<String>,
}

/// Style definitions from `word/styles.xml`, keyed by style ID.
#[derive(Debug, Clone, Default)]
pub struct Styles {
    pub paragraph: HashMap<String, Style>,
    pub character: HashMap<String, Style>,
    pub table: HashMap<String, Style>,
    pub numbering: HashMap<String, NumberingStyle>,
}

impl Styles {
    pub fn read(element: &XmlElement) -> Self {
        let mut styles = Styles::default();

        for style_element in element.find_children("w:style") {
            let Some(style_id) = style_element.attr("w:styleId") else {
                continue;
            };
            let style_id = style_id.to_string();

            // Per ECMA-376 17.7.4.17, when several definitions share a style
            // ID the first one wins, so later duplicates are ignored.
            match style_element.attr("w:type") {
                Some("numbering") => {
                    let num_id = style_element
                        .find_child_or_null("w:pPr")
                        .find_child_or_null("w:numPr")
                        .find_child_or_null("w:numId")
                        .attr("w:val")
                        .map(str::to_string);
                    styles
                        .numbering
                        .entry(style_id.clone())
                        .or_insert(NumberingStyle { style_id, num_id });
                }
                Some(kind) => {
                    let set = match kind {
                        "paragraph" => &mut styles.paragraph,
                        "character" => &mut styles.character,
                        "table" => &mut styles.table,
                        _ => continue,
                    };
                    let name = style_element
                        .find_child_or_null("w:name")
                        .attr("w:val")
                        .map(str::to_string);
                    set.entry(style_id.clone())
                        .or_insert(Style { style_id, name });
                }
                None => {}
            }
        }

        styles
    }
}
