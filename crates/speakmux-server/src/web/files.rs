//! The files of the page: embedded from `web/dist` with the feature
//! `web-ui`, or none without it.

/// A file of the page.
#[derive(Debug, Clone, Copy)]
pub(crate) struct File {
    /// Its path in the page, without the leading `/`.
    pub(crate) name: &'static str,
    /// Its bytes.
    pub(crate) bytes: &'static [u8],
    /// The Brotli copy the build wrote next to it, if any.
    pub(crate) brotli: Option<&'static [u8]>,
    /// The first 16 hex digits of its SHA-256.
    pub(crate) hash: &'static str,
    /// Its media type.
    pub(crate) media_type: &'static str,
}

/// Whether the web app is built into this binary: the feature `web-ui` was
/// on and `web/dist` held the built page when the binary was compiled.
#[must_use]
pub fn built() -> bool {
    find("/index.html").is_some()
}

/// The page shown when the web app is not built into this binary.
pub(crate) const NOT_BUILT: &str = "<!doctype html>
<html lang=\"en\"><head><meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>speakmux</title></head>
<body>
<h1>The speakmux gateway is running</h1>
<p>This build has no web page. To add it, run <code>cargo xtask web</code> in the repository,
then build the gateway again. The API at <code>/v1</code> works without it.</p>
</body></html>
";

/// The media type of a file name, by its extension. Only the embedded files
/// need it, so a build without them does not use it.
#[cfg_attr(not(feature = "web-ui"), allow(dead_code))]
pub(crate) fn media_type(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension.to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "wav" => "audio/wav",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(feature = "web-ui")]
mod embedded {
    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::sync::OnceLock;

    use rust_embed::RustEmbed;

    use super::{File, media_type};

    #[derive(RustEmbed)]
    #[folder = "../../web/dist"]
    #[allow_missing = true]
    struct Dist;

    /// Every file by its name, read once. Brotli copies are attached to
    /// their file and are not files of their own.
    pub(super) fn files() -> &'static HashMap<String, File> {
        static FILES: OnceLock<HashMap<String, File>> = OnceLock::new();
        FILES.get_or_init(|| {
            let mut files = HashMap::new();
            for name in Dist::iter() {
                if name.ends_with(".br") {
                    continue;
                }
                let Some(file) = Dist::get(&name) else {
                    continue;
                };
                let brotli = Dist::get(&format!("{name}.br")).map(|copy| leak(copy.data));
                let mut hash = String::with_capacity(16);
                for byte in &file.metadata.sha256_hash()[..8] {
                    let _ = write!(hash, "{byte:02x}");
                }
                let name: &'static str = Box::leak(name.into_owned().into_boxed_str());
                files.insert(
                    name.to_owned(),
                    File {
                        name,
                        bytes: leak(file.data),
                        brotli,
                        hash: Box::leak(hash.into_boxed_str()),
                        media_type: media_type(name),
                    },
                );
            }
            files
        })
    }

    /// The embedded bytes for the life of the program. They are borrowed
    /// from the binary already; an owned copy happens only in debug reads.
    fn leak(data: std::borrow::Cow<'static, [u8]>) -> &'static [u8] {
        match data {
            std::borrow::Cow::Borrowed(bytes) => bytes,
            std::borrow::Cow::Owned(bytes) => Box::leak(bytes.into_boxed_slice()),
        }
    }
}

/// The file at `path`, a path of the page such as `/assets/index.js`.
pub(crate) fn find(path: &str) -> Option<File> {
    let name = path.strip_prefix('/')?;
    let name = if name.is_empty() { "index.html" } else { name };
    if name.ends_with(".br") {
        return None;
    }
    lookup(name)
}

#[cfg(feature = "web-ui")]
fn lookup(name: &str) -> Option<File> {
    embedded::files().get(name).copied()
}

#[cfg(not(feature = "web-ui"))]
fn lookup(_name: &str) -> Option<File> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_file_has_its_media_type() {
        assert_eq!(media_type("index.html"), "text/html; charset=utf-8");
        assert_eq!(
            media_type("assets/app-1a2b.JS"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(media_type("assets/font.woff2"), "font/woff2");
        assert_eq!(media_type("samples/en-weather.wav"), "audio/wav");
        assert_eq!(media_type("LICENSE"), "application/octet-stream");
    }

    #[test]
    fn a_brotli_copy_is_never_a_file_of_its_own() {
        assert!(find("/index.html.br").is_none());
        assert!(find("no-leading-slash").is_none());
    }
}
