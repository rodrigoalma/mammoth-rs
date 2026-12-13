use std::collections::HashMap;

use crate::xml::XmlElement;

/// The `.rels` file for a package part: relationship IDs and types to targets.
#[derive(Debug, Clone, Default)]
pub struct Relationships {
    targets_by_id: HashMap<String, String>,
    targets_by_type: HashMap<String, Vec<String>>,
}

impl Relationships {
    pub fn read(element: &XmlElement) -> Self {
        let mut relationships = Relationships::default();
        for child in element.find_children("relationships:Relationship") {
            let (Some(id), Some(target), Some(kind)) =
                (child.attr("Id"), child.attr("Target"), child.attr("Type"))
            else {
                continue;
            };
            relationships
                .targets_by_id
                .insert(id.to_string(), target.to_string());
            relationships
                .targets_by_type
                .entry(kind.to_string())
                .or_default()
                .push(target.to_string());
        }
        relationships
    }

    pub fn find_target_by_id(&self, id: &str) -> Option<&str> {
        self.targets_by_id.get(id).map(String::as_str)
    }

    pub fn find_targets_by_type(&self, kind: &str) -> &[String] {
        self.targets_by_type
            .get(kind)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}
