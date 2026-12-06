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
        if selector.contains('&') {
            return Err(format!(
                "canonical selector must not contain an unexpanded ampersand: {selector:?}"
            ));
        }
        Ok(Self(selector))
    }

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
}
