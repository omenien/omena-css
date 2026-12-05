use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleCanonicalIdV0 {
    schema_version: &'static str,
    product: &'static str,
    feature_gate: &'static str,
    canonical_id: String,
    source_uri: String,
    package_name: Option<String>,
    export_name: Option<String>,
    layer_marker: &'static str,
}

impl ModuleCanonicalIdV0 {
    pub const fn schema_version(&self) -> &'static str {
        self.schema_version
    }

    pub const fn product(&self) -> &'static str {
        self.product
    }

    pub const fn feature_gate(&self) -> &'static str {
        self.feature_gate
    }

    pub fn canonical_id(&self) -> &str {
        self.canonical_id.as_str()
    }

    pub fn source_uri(&self) -> &str {
        self.source_uri.as_str()
    }

    pub fn package_name(&self) -> Option<&str> {
        self.package_name.as_deref()
    }

    pub fn export_name(&self) -> Option<&str> {
        self.export_name.as_deref()
    }

    pub const fn layer_marker(&self) -> &'static str {
        self.layer_marker
    }
}

pub fn normalize_module_canonical_uri_v0(raw_uri: &str) -> String {
    let trimmed = raw_uri.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let (scheme, remainder) = if let Some(rest) = trimmed.strip_prefix("file://") {
        ("file://", rest)
    } else if let Some(rest) = trimmed.strip_prefix("pkg:") {
        ("pkg:", rest)
    } else if let Some(rest) = trimmed.strip_prefix("sass:") {
        ("sass:", rest)
    } else {
        ("", trimmed)
    };
    let normalized_slashes = remainder.replace('\\', "/");
    let has_leading_slash = normalized_slashes.starts_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for segment in normalized_slashes.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            if !stack.is_empty() && stack[stack.len() - 1] != ".." {
                stack.truncate(stack.len() - 1);
                continue;
            }
            if !has_leading_slash {
                stack.push("..");
            }
            continue;
        }
        stack.push(segment);
    }
    let joined = stack.join("/");
    let body = if has_leading_slash {
        format!("/{joined}")
    } else {
        joined
    };
    if scheme.is_empty() {
        body
    } else {
        format!("{scheme}{body}")
    }
}

pub fn canonicalize_module_id_v0(source_uri: impl Into<String>) -> ModuleCanonicalIdV0 {
    let source_uri = source_uri.into();
    let canonical_id = normalize_module_canonical_uri_v0(source_uri.as_str());
    ModuleCanonicalIdV0 {
        schema_version: "0",
        product: "omena-resolver.module-canonical-id",
        feature_gate: "frame-rule",
        canonical_id,
        source_uri,
        package_name: None,
        export_name: None,
        layer_marker: "frame-rule",
    }
}

pub fn canonicalize_module_id_with_context_v0(
    source_uri: impl Into<String>,
    resolved_canonical_target: Option<&str>,
    package_name: Option<String>,
    export_name: Option<String>,
) -> ModuleCanonicalIdV0 {
    let source_uri = source_uri.into();
    let canonical_id = match resolved_canonical_target {
        Some(target) if !target.trim().is_empty() => normalize_module_canonical_uri_v0(target),
        _ => normalize_module_canonical_uri_v0(source_uri.as_str()),
    };
    ModuleCanonicalIdV0 {
        schema_version: "0",
        product: "omena-resolver.module-canonical-id",
        feature_gate: "frame-rule",
        canonical_id,
        source_uri,
        package_name,
        export_name,
        layer_marker: "frame-rule",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_canonical_id_uses_frame_rule_layer_marker_and_normalizes_uri() {
        let direct = canonicalize_module_id_v0("file:///workspace/a.module.css");
        let dotted = canonicalize_module_id_v0("file:///workspace/sub/.././a.module.css");
        let backslash = canonicalize_module_id_v0(r"file:///workspace\sub\..\a.module.css");

        assert_eq!(direct.schema_version(), "0");
        assert_eq!(direct.product(), "omena-resolver.module-canonical-id");
        assert_eq!(direct.feature_gate(), "frame-rule");
        assert_eq!(direct.layer_marker(), "frame-rule");
        assert_eq!(direct.canonical_id(), "file:///workspace/a.module.css");
        assert_eq!(direct.canonical_id(), dotted.canonical_id());
        assert_eq!(direct.canonical_id(), backslash.canonical_id());
        assert_ne!(direct.source_uri(), dotted.source_uri());
    }

    #[test]
    fn module_canonical_id_with_context_collapses_alias_and_symlink_targets() {
        let via_alias = canonicalize_module_id_with_context_v0(
            "@tokens/colors.scss",
            Some("file:///workspace/packages/tokens/src/colors.scss"),
            Some("@acme/tokens".to_string()),
            Some("./colors".to_string()),
        );
        let via_symlink = canonicalize_module_id_with_context_v0(
            "file:///workspace/links/colors.scss",
            Some("file:///workspace/packages/tokens/src/./colors.scss"),
            Some("@acme/tokens".to_string()),
            Some("./colors".to_string()),
        );

        assert_eq!(via_alias.canonical_id(), via_symlink.canonical_id());
        assert_eq!(
            via_alias.canonical_id(),
            "file:///workspace/packages/tokens/src/colors.scss"
        );
        assert_eq!(via_alias.package_name(), Some("@acme/tokens"));
        assert_eq!(via_alias.export_name(), Some("./colors"));
        assert_ne!(via_alias.source_uri(), via_symlink.source_uri());
    }

    #[test]
    fn pkg_and_sass_schemes_collapse_lexical_segments() {
        let pkg_a = canonicalize_module_id_v0("pkg:design-tokens/./colors/../tokens.scss");
        let pkg_b = canonicalize_module_id_v0("pkg:design-tokens/tokens.scss");
        assert_eq!(pkg_a.canonical_id(), "pkg:design-tokens/tokens.scss");
        assert_eq!(pkg_a.canonical_id(), pkg_b.canonical_id());
    }
}
