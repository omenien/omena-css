//! Canonical `file://` URI and cross-platform path normalization authority.
//!
//! Every workspace crate that translates between filesystem paths and LSP/query
//! `file://` URIs delegates here so Windows verbatim prefixes (`\\?\`,
//! `\\?\UNC\`), drive-letter casing (`C:/...`), backslash normalization,
//! percent-encoding, and parent-directory canonicalization share one contract.

use std::borrow::Cow;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Parsed, normalized `file://` URI guaranteeing canonical slash, drive-letter,
/// percent-encoding, and verbatim-prefix stripping invariants.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalFileUriV0(String);

impl CanonicalFileUriV0 {
    pub fn parse(uri: &str) -> Option<Self> {
        canonical_file_uri(uri).map(Self)
    }

    pub fn from_path(path: &Path) -> Self {
        Self(path_to_file_uri(path))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn into_string(self) -> String {
        self.0
    }

    pub fn to_path_buf(&self) -> Option<PathBuf> {
        file_uri_to_path(self.0.as_str())
    }
}

pub fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub fn strip_windows_verbatim_prefix(path: &str) -> Cow<'_, str> {
    if let Some(unc_rest) = path.strip_prefix(r"\\?\UNC\") {
        Cow::Owned(format!(r"\\{unc_rest}"))
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        Cow::Borrowed(rest)
    } else if let Some(unc_rest) = path.strip_prefix("//?/UNC/") {
        Cow::Owned(format!("//{unc_rest}"))
    } else if let Some(rest) = path.strip_prefix("//?/") {
        Cow::Borrowed(rest)
    } else {
        Cow::Borrowed(path)
    }
}

pub fn normalize_windows_drive_letter(path: &str) -> String {
    if is_windows_drive_path(path) {
        let mut chars = path.chars();
        if let Some(drive) = chars.next() {
            let mut normalized = String::with_capacity(path.len());
            normalized.push(drive.to_ascii_uppercase());
            normalized.push_str(chars.as_str());
            return normalized;
        }
    }
    path.to_string()
}

pub fn normalize_windows_drive_slash_path(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    normalize_windows_drive_letter(replaced.as_str())
}

pub fn percent_encode_uri_path(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.as_bytes() {
        match *byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'/'
            | b'@'
            | b':'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'=' => encoded.push(*byte as char),
            _ => encoded.push_str(format!("%{byte:02X}").as_str()),
        }
    }
    encoded
}

pub fn percent_decode_uri_path(raw_path: &str) -> Option<String> {
    let bytes = raw_path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn normalize_path_lexical(path: PathBuf) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }
    normalized
}

fn canonicalize_path_stripped(path: &Path) -> std::io::Result<PathBuf> {
    fs::canonicalize(path).map(|canonical| {
        let lossy = canonical.to_string_lossy();
        let stripped = strip_windows_verbatim_prefix(lossy.as_ref());
        PathBuf::from(stripped.into_owned())
    })
}

pub fn canonicalize_existing_path_or_parent(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = canonicalize_path_stripped(path) {
        return Some(canonical);
    }

    let mut current = path.to_path_buf();
    let mut suffix = Vec::<OsString>::new();
    while let Some(parent) = current.parent() {
        if let Some(file_name) = current.file_name() {
            suffix.push(file_name.to_os_string());
        }
        if let Ok(mut canonical_parent) = canonicalize_path_stripped(parent) {
            suffix.reverse();
            for segment in suffix {
                canonical_parent.push(segment);
            }
            return Some(canonical_parent);
        }
        current = parent.to_path_buf();
    }
    None
}

pub fn normalize_path(path: PathBuf) -> PathBuf {
    if let Some(canonical) = canonicalize_existing_path_or_parent(path.as_path()) {
        return normalize_path_lexical(canonical);
    }
    normalize_path_lexical(path)
}

pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let raw_path = uri
        .strip_prefix("file://localhost")
        .or_else(|| uri.strip_prefix("file://"))?;
    let decoded = percent_decode_uri_path(raw_path)?;
    let stripped = strip_windows_verbatim_prefix(decoded.as_str());
    if let Some(rest) = stripped.strip_prefix('/')
        && is_windows_drive_path(rest)
    {
        return Some(PathBuf::from(normalize_windows_drive_slash_path(rest)));
    }
    Some(PathBuf::from(normalize_windows_drive_letter(
        stripped.as_ref(),
    )))
}

pub fn path_to_file_uri_from_normalized_path(normalized_path: &Path) -> String {
    let lossy = normalized_path.to_string_lossy();
    let stripped = strip_windows_verbatim_prefix(lossy.as_ref());
    let slash_path = normalize_windows_drive_slash_path(stripped.as_ref());
    let encoded = percent_encode_uri_path(slash_path.as_str());
    if is_windows_drive_path(slash_path.as_str()) {
        format!("file:///{encoded}")
    } else {
        format!("file://{encoded}")
    }
}

pub fn path_to_file_uri(path: &Path) -> String {
    let normalized = normalize_path(path.to_path_buf());
    path_to_file_uri_from_normalized_path(normalized.as_path())
}

pub fn canonical_file_uri(uri: &str) -> Option<String> {
    file_uri_to_path(uri).map(|path| path_to_file_uri(path.as_path()))
}

pub fn file_uri_equivalent(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    match (file_uri_to_path(left), file_uri_to_path(right)) {
        (Some(left_path), Some(right_path)) => {
            normalize_path(left_path) == normalize_path(right_path)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_verbatim_and_drive_file_uris() {
        assert_eq!(
            file_uri_to_path("file:///c%3A/Users/test/Button.module.scss"),
            Some(PathBuf::from("C:/Users/test/Button.module.scss"))
        );
        assert_eq!(
            file_uri_to_path("file://localhost/c:/Users/test/Button.module.scss"),
            Some(PathBuf::from("C:/Users/test/Button.module.scss"))
        );
        assert_eq!(
            path_to_file_uri(Path::new(r"\\?\c:\Users\test\Button.module.scss")),
            "file:///C:/Users/test/Button.module.scss"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(r"\\?\UNC\server\share\file.css").as_ref(),
            r"\\server\share\file.css"
        );
        assert_eq!(
            CanonicalFileUriV0::parse("file:///c%3A/Users/test/a/../Button.module.scss")
                .map(CanonicalFileUriV0::into_string),
            Some("file:///C:/Users/test/Button.module.scss".to_string())
        );
    }

    #[test]
    fn roundtrips_posix_percent_encoded_file_uris() {
        let uri = "file:///workspace/my%20app/src/Button.module.css";
        let path = file_uri_to_path(uri);
        assert_eq!(
            path,
            Some(PathBuf::from("/workspace/my app/src/Button.module.css"))
        );
        assert_eq!(path.as_deref().map(path_to_file_uri), Some(uri.to_string()));
    }
}
