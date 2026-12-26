use std::fmt;

use serde::{Deserialize, Serialize};

/// Selector text before the parser/query boundary has expanded nesting.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct RawSelector(String);

impl RawSelector {
    pub fn new(selector: impl Into<String>) -> Self {
        Self(selector.into())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for RawSelector {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl AsRef<str> for RawSelector {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Selector text after the parser/query boundary has expanded nesting and
/// normalized the selector enough for cascade-context comparison.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct CanonicalSelector(String);

impl CanonicalSelector {
    pub fn try_from_canonical(selector: impl Into<String>) -> Result<Self, String> {
        let selector = selector.into();
        if !omena_parser::is_expanded_selector_branch(&selector) {
            return Err(format!(
                "expected one complete expanded selector branch: {selector:?}"
            ));
        }
        Ok(Self(selector))
    }

    /// For statically verified fixtures. Use try_from_canonical for external input.
    ///
    /// # Panics
    /// Panics if the selector is not a complete expanded branch.
    #[allow(clippy::expect_used)]
    pub fn from_canonical(selector: impl Into<String>) -> Self {
        Self::try_from_canonical(selector).expect("invalid canonical selector")
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl<'de> Deserialize<'de> for CanonicalSelector {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::try_from_canonical(raw).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for CanonicalSelector {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl AsRef<str> for CanonicalSelector {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_selector_rejects_unexpanded_ampersand_in_constructor_and_serde() {
        assert!(CanonicalSelector::try_from_canonical(".btn").is_ok());
        assert!(CanonicalSelector::try_from_canonical("&:hover").is_err());
        let decoded: Result<CanonicalSelector, _> = serde_json::from_str("\"& .child\"");
        assert!(
            decoded.is_err(),
            "serde Deserialize must reject unexpanded `&` in CanonicalSelector"
        );
        let valid: Result<CanonicalSelector, _> = serde_json::from_str("\".card .child\"");
        assert_eq!(
            valid.ok().map(|s| s.into_string()),
            Some(".card .child".to_string())
        );
    }

    #[test]
    fn external_branch_and_parser_admission_agree() {
        for (expected, cases) in [
            (
                true,
                &[
                    r#".card[data-label="&"].icon\&tail"#,
                    r".a\26 b",
                    ".a/* & */:has(> .x)",
                    ":not(.x,.y)",
                    ":nth-child(2n + 1 of .x)",
                    r#"[data-x="]div[y"].btn"#,
                    "svg|a",
                ][..],
            ),
            (
                false,
                &[
                    "",
                    "&",
                    ":is(.a, &)",
                    ".x,.y",
                    ".a,,.b",
                    ".x{} .y",
                    ".x;",
                    ".a!",
                    ".x.{}",
                    "[name=]",
                    "#123",
                    ">.x",
                    ".x>",
                    ".x/*",
                    ":not(.a",
                    ":is()",
                    ".x()",
                    "a#a*",
                    ".x//",
                    ".x[foo=x v]",
                    ".x > + .b",
                    "  .x",
                    ".x ",
                    ".x\0",
                ] as &[&str],
            ),
        ] {
            for &s in cases {
                let value = CanonicalSelector::try_from_canonical(s);
                let decoded = serde_json::from_value::<CanonicalSelector>(
                    serde_json::Value::String(s.into()),
                );
                assert_eq!(value.is_ok(), expected, "{s}: {value:?}");
                assert_eq!(decoded.ok(), value.ok(), "{s}");
            }
        }
    }
}
