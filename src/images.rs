//! How images become HTML. The default embeds each image as a data URI;
//! pass your own [`ImageConverter`] to, say, write images to files instead.

use std::sync::Arc;

use base64::Engine;

use crate::documents::Image;
use crate::html::{self, Attributes, Node};

/// Converts an image to HTML nodes. Returning `Err` drops the image and
/// records the message as a warning.
pub type ImageConverter = Arc<dyn Fn(&Image) -> Result<Vec<Node>, String> + Send + Sync>;

/// Build an `<img>` converter from a function returning its attributes
/// (usually just `src`). `alt` is filled in from the image's alt text.
pub fn img_element<F>(attributes: F) -> ImageConverter
where
    F: Fn(&Image) -> Result<Attributes, String> + Send + Sync + 'static,
{
    Arc::new(move |image: &Image| {
        let mut all_attributes = Attributes::new();
        if let Some(alt_text) = image.alt_text.as_deref().filter(|alt| !alt.is_empty()) {
            all_attributes.insert("alt".into(), alt_text.to_string());
        }
        all_attributes.extend(attributes(image)?);
        Ok(vec![html::element("img", all_attributes, Vec::new())])
    })
}

/// The default: embed the image bytes in the `src` as a base64 data URI.
pub fn data_uri() -> ImageConverter {
    img_element(|image| {
        let bytes = image.data.as_ref().map_err(Clone::clone)?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        let content_type = image.content_type.as_deref().unwrap_or("None");
        let mut attributes = Attributes::new();
        attributes.insert(
            "src".into(),
            format!("data:{content_type};base64,{encoded}"),
        );
        Ok(attributes)
    })
}
