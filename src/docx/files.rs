use std::path::PathBuf;

/// Access to files that a document links to rather than embeds, resolved
/// relative to the document's own directory.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub base: Option<PathBuf>,
    pub external_file_access: bool,
}

impl Files {
    pub fn open(&self, uri: &str) -> Result<Vec<u8>, String> {
        if !self.external_file_access {
            return Err(format!(
                "could not open external image '{uri}', external file access is disabled"
            ));
        }

        let open_error = |error: &dyn std::fmt::Display| {
            format!(
                "could not open external image: '{uri}' (document directory: '{}')\n{error}",
                self.base
                    .as_ref()
                    .map_or("None".to_string(), |base| base.display().to_string())
            )
        };

        if let Some(scheme) = url_scheme(uri) {
            if scheme.eq_ignore_ascii_case("file") {
                let path = uri.trim_start_matches("file://");
                return std::fs::read(path).map_err(|error| open_error(&error));
            }
            return Err(open_error(&"remote images are not supported"));
        }

        match &self.base {
            Some(base) => std::fs::read(base.join(uri)).map_err(|error| open_error(&error)),
            None => Err(format!(
                "could not find external image '{uri}', fileobj has no name"
            )),
        }
    }
}

/// The URL scheme, if `uri` has one (`scheme:` per RFC 3986).
fn url_scheme(uri: &str) -> Option<&str> {
    let (scheme, _) = uri.split_once(':')?;
    let mut chars = scheme.chars();
    let valid = chars.next()?.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then_some(scheme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_access_is_disabled_by_default() {
        let error = Files::default().open("image.png").unwrap_err();
        assert_eq!(
            error,
            "could not open external image 'image.png', external file access is disabled"
        );
    }

    #[test]
    fn relative_path_without_base_is_an_error() {
        let files = Files {
            base: None,
            external_file_access: true,
        };
        assert_eq!(
            files.open("image.png").unwrap_err(),
            "could not find external image 'image.png', fileobj has no name"
        );
    }

    #[test]
    fn scheme_detection() {
        assert_eq!(url_scheme("http://example.com/a.png"), Some("http"));
        assert_eq!(url_scheme("media/a.png"), None);
    }
}
