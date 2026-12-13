use std::collections::HashMap;

use crate::xml::XmlElement;

/// `[Content_Types].xml`: MIME types by extension, with per-part overrides.
#[derive(Debug, Clone, Default)]
pub struct ContentTypes {
    extension_defaults: HashMap<String, String>,
    overrides: HashMap<String, String>,
}

impl ContentTypes {
    pub fn read(element: &XmlElement) -> Self {
        let mut content_types = ContentTypes::default();
        for default in element.find_children("content-types:Default") {
            if let (Some(extension), Some(content_type)) =
                (default.attr("Extension"), default.attr("ContentType"))
            {
                content_types
                    .extension_defaults
                    .insert(extension.to_string(), content_type.to_string());
            }
        }
        for item in element.find_children("content-types:Override") {
            if let (Some(part_name), Some(content_type)) =
                (item.attr("PartName"), item.attr("ContentType"))
            {
                content_types.overrides.insert(
                    part_name.trim_start_matches('/').to_string(),
                    content_type.to_string(),
                );
            }
        }
        content_types
    }

    pub fn find_content_type(&self, path: &str) -> Option<String> {
        if let Some(content_type) = self.overrides.get(path) {
            return Some(content_type.clone());
        }

        let extension = path
            .rsplit_once('.')
            .map_or(path, |(_, extension)| extension);
        if let Some(content_type) = self.extension_defaults.get(extension) {
            return Some(content_type.clone());
        }

        let image_type = match extension.to_lowercase().as_str() {
            "png" => "png",
            "gif" => "gif",
            "jpeg" | "jpg" => "jpeg",
            "tif" | "tiff" => "tiff",
            "bmp" => "bmp",
            _ => return None,
        };
        Some(format!("image/{image_type}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::XmlNode;

    fn element(name: &str, attrs: &[(&str, &str)]) -> XmlNode {
        let mut element = XmlElement::new(name);
        for (k, v) in attrs {
            element.attributes.insert(k.to_string(), v.to_string());
        }
        XmlNode::Element(element)
    }

    fn read(children: Vec<XmlNode>) -> ContentTypes {
        let mut root = XmlElement::new("content-types:Types");
        root.children = children;
        ContentTypes::read(&root)
    }

    #[test]
    fn content_type_is_read_from_default_for_extension() {
        let types = read(vec![element(
            "content-types:Default",
            &[("Extension", "png"), ("ContentType", "image/png")],
        )]);
        assert_eq!(
            types.find_content_type("word/media/hat.png").as_deref(),
            Some("image/png")
        );
    }

    #[test]
    fn override_wins_over_default() {
        let types = read(vec![
            element(
                "content-types:Default",
                &[("Extension", "png"), ("ContentType", "image/png")],
            ),
            element(
                "content-types:Override",
                &[
                    ("PartName", "/word/media/hat.png"),
                    ("ContentType", "image/hat"),
                ],
            ),
        ]);
        assert_eq!(
            types.find_content_type("word/media/hat.png").as_deref(),
            Some("image/hat")
        );
    }

    #[test]
    fn fallback_image_types_are_case_insensitive() {
        let types = ContentTypes::default();
        assert_eq!(
            types.find_content_type("a.JPG").as_deref(),
            Some("image/jpeg")
        );
        assert_eq!(types.find_content_type("a.txt"), None);
    }
}
