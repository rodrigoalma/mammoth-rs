//! List definitions from `word/numbering.xml`. Port of mammoth's
//! `docx/numbering_xml.py`.
//!
//! Word stores lists in two layers: a `w:num` (what paragraphs refer to)
//! points at a `w:abstractNum`, which defines each indentation level. An
//! abstract num may instead link to a numbering style, which in turn names
//! another `w:num`.

use std::collections::{HashMap, HashSet};

use crate::documents::NumberingLevel;
use crate::xml::XmlElement;

use super::styles::Styles;

#[derive(Debug, Clone)]
struct AbstractNumLevel {
    level_index: String,
    is_ordered: bool,
    paragraph_style_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct AbstractNum {
    /// Insertion-ordered (level index, level), like the Python dict.
    levels: Vec<(String, AbstractNumLevel)>,
    num_style_link: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Numbering {
    abstract_nums: HashMap<String, AbstractNum>,
    /// num ID -> abstract num ID
    nums: HashMap<String, String>,
    levels_by_paragraph_style_id: HashMap<String, NumberingLevel>,
    /// numbering style ID -> num ID
    num_style_links: HashMap<String, Option<String>>,
}

impl Numbering {
    pub fn read(element: &XmlElement, styles: &Styles) -> Self {
        let mut abstract_num_order: Vec<String> = Vec::new();
        let mut abstract_nums: HashMap<String, AbstractNum> = HashMap::new();
        for abstract_num in element.find_children("w:abstractNum") {
            let id = abstract_num
                .attr("w:abstractNumId")
                .unwrap_or_default()
                .to_string();
            let value = AbstractNum {
                levels: read_levels(abstract_num),
                num_style_link: abstract_num
                    .find_child_or_null("w:numStyleLink")
                    .attr("w:val")
                    .map(str::to_string),
            };
            if abstract_nums.insert(id.clone(), value).is_none() {
                abstract_num_order.push(id);
            }
        }

        // Later definitions win, as when mammoth builds its dict.
        let mut levels_by_paragraph_style_id = HashMap::new();
        for id in &abstract_num_order {
            for (_, level) in &abstract_nums[id].levels {
                if let Some(style_id) = &level.paragraph_style_id {
                    levels_by_paragraph_style_id
                        .insert(style_id.clone(), to_numbering_level(level));
                }
            }
        }

        let mut nums = HashMap::new();
        for num in element.find_children("w:num") {
            let (Some(num_id), Some(abstract_num_id)) = (
                num.attr("w:numId"),
                num.find_child_or_null("w:abstractNumId").attr("w:val"),
            ) else {
                continue;
            };
            nums.insert(num_id.to_string(), abstract_num_id.to_string());
        }

        let num_style_links = styles
            .numbering
            .iter()
            .map(|(style_id, style)| (style_id.clone(), style.num_id.clone()))
            .collect();

        Numbering {
            abstract_nums,
            nums,
            levels_by_paragraph_style_id,
            num_style_links,
        }
    }

    pub fn find_level(&self, num_id: &str, level: &str) -> Option<NumberingLevel> {
        let mut seen = HashSet::new();
        let mut num_id = num_id.to_string();
        loop {
            // A numbering style can link back to itself; stop rather than loop.
            if !seen.insert(num_id.clone()) {
                return None;
            }
            let abstract_num = self.abstract_nums.get(self.nums.get(&num_id)?)?;
            match &abstract_num.num_style_link {
                None => {
                    return abstract_num
                        .levels
                        .iter()
                        .find(|(index, _)| index == level)
                        .map(|(_, level)| to_numbering_level(level));
                }
                Some(style_id) => {
                    num_id = self.num_style_links.get(style_id)?.clone()?;
                }
            }
        }
    }

    pub fn find_level_by_paragraph_style_id(&self, style_id: &str) -> Option<NumberingLevel> {
        self.levels_by_paragraph_style_id.get(style_id).cloned()
    }
}

fn read_levels(abstract_num: &XmlElement) -> Vec<(String, AbstractNumLevel)> {
    let mut levels: Vec<(String, AbstractNumLevel)> = Vec::new();

    // Some malformed documents define a level without an index and refer to
    // it with a w:numPr that has no w:ilvl. Treat such a level as level 0,
    // unless the list already has a real level 0.
    let mut level_without_index: Option<AbstractNumLevel> = None;

    for element in abstract_num.find_children("w:lvl") {
        let level = AbstractNumLevel {
            level_index: element.attr("w:ilvl").unwrap_or("0").to_string(),
            is_ordered: element.find_child_or_null("w:numFmt").attr("w:val") != Some("bullet"),
            paragraph_style_id: element
                .find_child_or_null("w:pStyle")
                .attr("w:val")
                .map(str::to_string),
        };
        if element.attr("w:ilvl").is_none() {
            level_without_index = Some(level);
        } else {
            match levels
                .iter_mut()
                .find(|(index, _)| *index == level.level_index)
            {
                Some(existing) => existing.1 = level,
                None => levels.push((level.level_index.clone(), level)),
            }
        }
    }

    if let Some(level) = level_without_index
        && !levels.iter().any(|(index, _)| index == "0")
    {
        levels.push(("0".to_string(), level));
    }

    levels
}

fn to_numbering_level(level: &AbstractNumLevel) -> NumberingLevel {
    NumberingLevel {
        level_index: level.level_index.clone(),
        is_ordered: level.is_ordered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docx::styles::NumberingStyle;
    use crate::xml::XmlNode;

    fn x(name: &str, attrs: &[(&str, &str)], children: Vec<XmlNode>) -> XmlNode {
        let mut element = XmlElement::new(name);
        for (k, v) in attrs {
            element.attributes.insert(k.to_string(), v.to_string());
        }
        element.children = children;
        XmlNode::Element(element)
    }

    fn read(children: Vec<XmlNode>) -> Numbering {
        read_with_styles(children, &Styles::default())
    }

    fn read_with_styles(children: Vec<XmlNode>, styles: &Styles) -> Numbering {
        let mut root = XmlElement::new("w:numbering");
        root.children = children;
        Numbering::read(&root, styles)
    }

    fn lvl(ilvl: Option<&str>, fmt: Option<&str>) -> XmlNode {
        let attrs: Vec<(&str, &str)> = ilvl.map(|i| ("w:ilvl", i)).into_iter().collect();
        let children = fmt
            .map(|f| x("w:numFmt", &[("w:val", f)], vec![]))
            .into_iter()
            .collect();
        x("w:lvl", &attrs, children)
    }

    fn num(num_id: &str, abstract_num_id: &str) -> XmlNode {
        x(
            "w:num",
            &[("w:numId", num_id)],
            vec![x("w:abstractNumId", &[("w:val", abstract_num_id)], vec![])],
        )
    }

    fn abstract_num(id: &str, children: Vec<XmlNode>) -> XmlNode {
        x("w:abstractNum", &[("w:abstractNumId", id)], children)
    }

    fn sample() -> Numbering {
        read(vec![
            abstract_num(
                "42",
                vec![
                    lvl(Some("0"), Some("bullet")),
                    lvl(Some("1"), Some("decimal")),
                ],
            ),
            num("47", "42"),
        ])
    }

    #[test]
    fn find_level_returns_none_if_num_cannot_be_found() {
        assert_eq!(read(vec![]).find_level("47", "0"), None);
    }

    #[test]
    fn level_includes_level_index() {
        assert_eq!(sample().find_level("47", "0").unwrap().level_index, "0");
        assert_eq!(sample().find_level("47", "1").unwrap().level_index, "1");
    }

    #[test]
    fn bullets_are_unordered_and_decimals_ordered() {
        assert!(!sample().find_level("47", "0").unwrap().is_ordered);
        assert!(sample().find_level("47", "1").unwrap().is_ordered);
    }

    #[test]
    fn list_is_ordered_if_there_is_no_explicit_format() {
        let numbering = read(vec![
            abstract_num("42", vec![lvl(Some("0"), None)]),
            num("47", "42"),
        ]);
        assert!(numbering.find_level("47", "0").unwrap().is_ordered);
    }

    #[test]
    fn find_level_returns_none_if_level_cannot_be_found() {
        assert_eq!(sample().find_level("47", "2"), None);
    }

    #[test]
    fn num_referencing_missing_abstract_num_is_ignored() {
        assert_eq!(read(vec![num("47", "42")]).find_level("47", "0"), None);
    }

    #[test]
    fn level_missing_ilvl_is_level_0_when_there_is_no_other() {
        let numbering = read(vec![
            abstract_num("42", vec![lvl(None, Some("decimal"))]),
            num("47", "42"),
        ]);
        assert!(numbering.find_level("47", "0").unwrap().is_ordered);
    }

    #[test]
    fn level_missing_ilvl_is_ignored_when_a_real_level_0_exists() {
        for levels in [
            vec![lvl(Some("0"), Some("bullet")), lvl(None, Some("decimal"))],
            vec![lvl(None, Some("decimal")), lvl(Some("0"), Some("bullet"))],
        ] {
            let numbering = read(vec![abstract_num("42", levels), num("47", "42")]);
            assert!(!numbering.find_level("47", "0").unwrap().is_ordered);
        }
    }

    fn styles_with_list1(num_id: &str) -> Styles {
        let mut styles = Styles::default();
        styles.numbering.insert(
            "List1".into(),
            NumberingStyle {
                style_id: "List1".into(),
                num_id: Some(num_id.into()),
            },
        );
        styles
    }

    #[test]
    fn num_style_link_is_followed() {
        let numbering = read_with_styles(
            vec![
                abstract_num("100", vec![lvl(Some("0"), Some("decimal"))]),
                abstract_num(
                    "101",
                    vec![x("w:numStyleLink", &[("w:val", "List1")], vec![])],
                ),
                num("200", "100"),
                num("201", "101"),
            ],
            &styles_with_list1("200"),
        );
        assert!(numbering.find_level("201", "0").unwrap().is_ordered);
    }

    #[test]
    fn self_recursive_num_style_link_finds_nothing() {
        let numbering = read_with_styles(
            vec![
                abstract_num(
                    "100",
                    vec![x("w:numStyleLink", &[("w:val", "List1")], vec![])],
                ),
                num("200", "100"),
            ],
            &styles_with_list1("200"),
        );
        assert_eq!(numbering.find_level("200", "0"), None);
    }

    #[test]
    fn level_can_be_found_by_paragraph_style_id() {
        let numbering = read(vec![
            abstract_num("42", vec![lvl(Some("0"), Some("bullet"))]),
            abstract_num(
                "43",
                vec![x(
                    "w:lvl",
                    &[("w:ilvl", "0")],
                    vec![
                        x("w:pStyle", &[("w:val", "List")], vec![]),
                        x("w:numFmt", &[("w:val", "decimal")], vec![]),
                    ],
                )],
            ),
        ]);
        assert!(
            numbering
                .find_level_by_paragraph_style_id("List")
                .unwrap()
                .is_ordered
        );
        assert_eq!(
            numbering.find_level_by_paragraph_style_id("Paragraph"),
            None
        );
    }
}
