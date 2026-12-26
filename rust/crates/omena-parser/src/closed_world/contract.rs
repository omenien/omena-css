//! Closed-world contract types: module identity, instance keys, linked-module
//! facts, reachability, and the sealed bundle exposed to consumers.

use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    collections::BTreeMap,
    fmt::Formatter,
    hash::{Hash, Hasher},
    sync::Arc,
};

use omena_syntax::ident::AuthoredPropertyTextV0;
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleIdErrorV0 {
    Empty,
    ContainsNullByte,
    NotCanonical { raw: String, canonical: String },
}

impl std::fmt::Display for ModuleIdErrorV0 {
    #[allow(elided_lifetimes_in_paths)]
    fn fmt(&self, formatter: &mut Formatter) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "module id cannot be empty"),
            Self::ContainsNullByte => write!(formatter, "module id cannot contain NUL bytes"),
            Self::NotCanonical { raw, canonical } => write!(
                formatter,
                "module id {raw:?} is not canonical (expected {canonical:?})"
            ),
        }
    }
}

impl std::error::Error for ModuleIdErrorV0 {}

pub fn canonicalize_module_id_str_v0(raw: &str) -> String {
    let trimmed = raw.trim();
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
    if !scheme.is_empty() && body.trim_matches('/').trim().is_empty() {
        String::new()
    } else if scheme.is_empty() {
        body
    } else {
        format!("{scheme}{body}")
    }
}

pub const ATTESTED_MODULE_ID_ISSUER_V0: &str = "omena-resolver.v0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttestedModuleIdErrorV0 {
    InvalidModuleId(ModuleIdErrorV0),
    UnknownIssuer {
        actual: String,
    },
    ForgedDigest {
        canonical_id: String,
        expected: String,
        actual: String,
    },
}

impl std::fmt::Display for AttestedModuleIdErrorV0 {
    #[allow(elided_lifetimes_in_paths)]
    fn fmt(&self, formatter: &mut Formatter) -> std::fmt::Result {
        match self {
            Self::InvalidModuleId(err) => write!(formatter, "{err}"),
            Self::UnknownIssuer { actual } => {
                write!(formatter, "untrusted attested module id issuer {actual:?}")
            }
            Self::ForgedDigest {
                canonical_id,
                expected,
                actual,
            } => write!(
                formatter,
                "forged module id digest for {canonical_id:?}: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for AttestedModuleIdErrorV0 {}

pub fn compute_canonical_module_id_digest_v0(canonical_id: &str) -> String {
    module_identity_digest("omena-resolver.module.v0", &[canonical_id, "", "", ""])
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttestedModuleIdV0 {
    issuer: String,
    canonical_id: ModuleIdV0,
    canonical_digest: String,
}

impl AttestedModuleIdV0 {
    pub fn from_module_id(canonical_id: ModuleIdV0) -> Self {
        let canonical_digest = canonical_id.canonical_digest();
        Self {
            issuer: ATTESTED_MODULE_ID_ISSUER_V0.to_string(),
            canonical_id,
            canonical_digest,
        }
    }

    pub fn verify_parts(
        issuer: &str,
        canonical_id: ModuleIdV0,
        provided_digest: &str,
    ) -> Result<Self, AttestedModuleIdErrorV0> {
        if issuer != ATTESTED_MODULE_ID_ISSUER_V0 {
            return Err(AttestedModuleIdErrorV0::UnknownIssuer {
                actual: issuer.to_string(),
            });
        }
        let expected = canonical_id.canonical_digest();
        if provided_digest != expected.as_str() {
            return Err(AttestedModuleIdErrorV0::ForgedDigest {
                canonical_id: canonical_id.as_str().to_string(),
                expected,
                actual: provided_digest.to_string(),
            });
        }
        Ok(Self {
            issuer: issuer.to_string(),
            canonical_id,
            canonical_digest: expected,
        })
    }

    pub fn issuer(&self) -> &str {
        self.issuer.as_str()
    }

    pub fn module_id(&self) -> &ModuleIdV0 {
        &self.canonical_id
    }

    pub fn canonical_digest(&self) -> &str {
        self.canonical_digest.as_str()
    }
}

impl<'de> Deserialize<'de> for AttestedModuleIdV0 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawAttestedModuleId {
            issuer: String,
            canonical_id: ModuleIdV0,
            canonical_digest: String,
        }
        let raw = RawAttestedModuleId::deserialize(deserializer)?;
        Self::verify_parts(
            raw.issuer.as_str(),
            raw.canonical_id,
            raw.canonical_digest.as_str(),
        )
        .map_err(de::Error::custom)
    }
}

#[derive(Debug, Clone)]
pub struct ModuleIdV0(Arc<ModuleIdentityWireV0>);

impl Serialize for ModuleIdV0 {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.as_ref().serialize(serializer)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
struct ModuleIdentityWireV0 {
    schema_version: String,
    issuer: String,
    canonical_id: String,
    canonical_path: String,
    source_path: String,
    source_digest: String,
    package_root: Option<String>,
    package_name: Option<String>,
    export_name: Option<String>,
}

impl ModuleIdV0 {
    pub fn as_str(&self) -> &str {
        &self.0.canonical_path
    }
    pub fn canonical_digest(&self) -> String {
        self.0.canonical_id.clone()
    }
    pub fn to_attested(&self) -> AttestedModuleIdV0 {
        AttestedModuleIdV0::from_module_id(self.clone())
    }
    pub fn is_canonical_str(raw: &str) -> bool {
        is_normalized_module_path(raw)
    }
    /// Legacy display projection, never a way to deserialize an identity.
    pub fn serialize_path<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }

    pub fn source_path(&self) -> &str {
        &self.0.source_path
    }

    pub fn canonical_path(&self) -> &str {
        &self.0.canonical_path
    }

    fn identity_parts(&self) -> (&str, Option<&str>, Option<&str>, Option<&str>) {
        (
            &self.0.canonical_path,
            self.0.package_root.as_deref(),
            self.0.package_name.as_deref(),
            self.0.export_name.as_deref(),
        )
    }
}

impl PartialEq for ModuleIdV0 {
    fn eq(&self, other: &Self) -> bool {
        self.identity_parts() == other.identity_parts()
    }
}

impl Eq for ModuleIdV0 {}

impl PartialOrd for ModuleIdV0 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ModuleIdV0 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.identity_parts().cmp(&other.identity_parts())
    }
}

impl Hash for ModuleIdV0 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity_parts().hash(state);
    }
}

impl<'de> Deserialize<'de> for ModuleIdV0 {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = ModuleIdentityWireV0::deserialize(deserializer)?;
        if wire.schema_version != "0" || wire.issuer != "omena-resolver" {
            return Err(serde::de::Error::custom(
                "unknown module identity schema or issuer",
            ));
        }
        if !is_normalized_module_path(&wire.canonical_path)
            || wire.source_path.is_empty()
            || wire.source_path.contains('\0')
        {
            return Err(serde::de::Error::custom(
                "module identity has a non-normalized path",
            ));
        }
        match (&wire.package_root, &wire.package_name, &wire.export_name) {
            (None, None, None) => {}
            (Some(root), Some(name), Some(export))
                if (is_normalized_module_path(root) || root == "/" || root == ".")
                    && !name.is_empty()
                    && !name.contains('\0')
                    && is_normalized_module_path(export)
                    && !export.starts_with('/')
                    && !export.starts_with("../")
                    && export != ".."
                    && wire.canonical_path
                        == match root.as_str() {
                            "/" => format!("/{export}"),
                            "." => export.clone(),
                            _ => format!("{root}/{export}"),
                        } => {}
            _ => {
                return Err(serde::de::Error::custom(
                    "invalid normalized package identity",
                ));
            }
        }
        let expected = module_identity_digest(
            "omena-resolver.module.v0",
            &[
                &wire.canonical_path,
                wire.package_root.as_deref().unwrap_or(""),
                wire.package_name.as_deref().unwrap_or(""),
                wire.export_name.as_deref().unwrap_or(""),
            ],
        );
        if wire.canonical_id != expected {
            return Err(serde::de::Error::custom("module identity digest mismatch"));
        }
        if wire.source_digest
            != module_identity_digest(
                "omena-resolver.source.v0",
                &[&wire.canonical_id, &wire.source_path],
            )
        {
            return Err(serde::de::Error::custom("module source digest mismatch"));
        }
        Ok(Self(Arc::new(wire)))
    }
}

fn is_normalized_module_path(path: &str) -> bool {
    !path.trim_matches('/').is_empty()
        && !path.contains('\0')
        && !path.ends_with('/')
        && canonicalize_module_id_str_v0(path) == path
}

fn module_identity_digest(domain: &str, parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in std::iter::once(domain).chain(parts.iter().copied()) {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    format!(
        "sha256:{}",
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub struct ConfigurationHashV0(String);

impl TryFrom<String> for ConfigurationHashV0 {
    type Error = &'static str;
    fn try_from(raw: String) -> Result<Self, Self::Error> {
        if raw.trim().is_empty() || raw.contains('\0') {
            return Err("configuration must be non-empty and NUL-free");
        }
        Ok(Self(raw))
    }
}

impl ConfigurationHashV0 {
    pub const NONE: &'static str = "with:none";
    /// Use TryFrom for untrusted configuration keys.
    #[expect(
        clippy::expect_used,
        reason = "infallible construction is for known configuration signatures only"
    )]
    pub fn new(value: impl Into<String>) -> Self {
        Self::try_from(value.into()).expect("invalid configuration signature")
    }

    pub fn none() -> Self {
        Self::new(Self::NONE)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for ConfigurationHashV0 {
    fn default() -> Self {
        Self::none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleInstanceKeyV0 {
    module: ModuleIdV0,
    configuration: ConfigurationHashV0,
    canonical_id: String,
}

// The legacy SDK wire projects a path. Never deserialize it as authority.
#[derive(Serialize)]
struct InstancePath<'a> {
    module: &'a str,
    configuration: &'a str,
}

fn serialize_instance_paths<S: serde::Serializer>(
    instances: &[ModuleInstanceKeyV0],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(instances.iter().map(ModuleInstanceKeyV0::display_path))
}

impl ModuleInstanceKeyV0 {
    fn display_path(&self) -> InstancePath<'_> {
        InstancePath {
            module: self.module.as_str(),
            configuration: self.configuration.as_str(),
        }
    }

    pub fn serialize_paths<S: serde::Serializer>(
        paths: &[Self],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serialize_instance_paths(paths, serializer)
    }
    pub fn serialize_optional_path<S: serde::Serializer>(
        path: &Option<Self>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        path.as_ref().map(Self::display_path).serialize(serializer)
    }
    pub fn serialize_path<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.display_path().serialize(serializer)
    }

    pub fn new(module: ModuleIdV0, configuration: ConfigurationHashV0) -> Self {
        let canonical_id = module_identity_digest(
            "omena-resolver.module-instance.v0",
            &[&module.0.canonical_id, configuration.as_str()],
        );
        Self {
            module,
            configuration,
            canonical_id,
        }
    }

    pub fn unconfigured(module: ModuleIdV0) -> Self {
        Self::new(module, ConfigurationHashV0::none())
    }

    pub fn module(&self) -> &ModuleIdV0 {
        &self.module
    }

    pub fn configuration(&self) -> &ConfigurationHashV0 {
        &self.configuration
    }

    pub fn canonical_id(&self) -> &str {
        &self.canonical_id
    }
}

impl<'de> Deserialize<'de> for ModuleInstanceKeyV0 {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Wire {
            module: ModuleIdV0,
            configuration: ConfigurationHashV0,
            canonical_id: String,
        }
        let wire = Wire::deserialize(deserializer)?;
        let instance = Self::new(wire.module, wire.configuration);
        if instance.canonical_id != wire.canonical_id {
            return Err(serde::de::Error::custom("module instance digest mismatch"));
        }
        Ok(instance)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportDialectSemanticsV0 {
    Occurrence,
    Once,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportOccurrenceDialectV0 {
    CssImport,
    LessImportOnce,
    LessImportMultiple,
    SassUse,
    SassForward,
    SassImport,
    SassPlainCssImport,
}

impl ImportOccurrenceDialectV0 {
    pub const fn semantics(self) -> ImportDialectSemanticsV0 {
        match self {
            Self::CssImport
            | Self::LessImportMultiple
            | Self::SassImport
            | Self::SassPlainCssImport => ImportDialectSemanticsV0::Occurrence,
            Self::LessImportOnce | Self::SassUse | Self::SassForward => {
                ImportDialectSemanticsV0::Once
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOccurrenceContextV0 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default)]
    pub anonymous_layer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub less_options: Vec<String>,
}

impl ImportOccurrenceContextV0 {
    pub fn is_unqualified(&self) -> bool {
        self.layer.is_none()
            && !self.anonymous_layer
            && self.supports.is_none()
            && self.media.is_none()
            && self.less_options.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", try_from = "OccurrenceWire")]
pub struct ImportOccurrenceIdV0 {
    importer: ModuleInstanceKeyV0,
    range_start: u32,
    range_end: u32,
    ordinal: u32,
    dialect: ImportOccurrenceDialectV0,
    context: ImportOccurrenceContextV0,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OccurrenceWire {
    importer: ModuleInstanceKeyV0,
    range_start: u32,
    range_end: u32,
    ordinal: u32,
    dialect: ImportOccurrenceDialectV0,
    context: ImportOccurrenceContextV0,
}

impl TryFrom<OccurrenceWire> for ImportOccurrenceIdV0 {
    type Error = &'static str;
    fn try_from(w: OccurrenceWire) -> Result<Self, Self::Error> {
        Self::try_new(
            w.importer,
            w.range_start,
            w.range_end,
            w.ordinal,
            w.dialect,
            w.context,
        )
    }
}

impl ImportOccurrenceIdV0 {
    pub fn try_new(
        importer: ModuleInstanceKeyV0,
        range_start: u32,
        range_end: u32,
        ordinal: u32,
        dialect: ImportOccurrenceDialectV0,
        context: ImportOccurrenceContextV0,
    ) -> Result<Self, &'static str> {
        if range_start > range_end {
            return Err("import occurrence has a reversed range");
        }
        Ok(Self {
            importer,
            range_start,
            range_end,
            ordinal,
            dialect,
            context,
        })
    }
    #[expect(
        clippy::expect_used,
        reason = "parser-owned CST ranges are ordered, wire input uses try_new"
    )]
    pub fn new(
        importer: ModuleInstanceKeyV0,
        range_start: u32,
        range_end: u32,
        ordinal: u32,
        dialect: ImportOccurrenceDialectV0,
        context: ImportOccurrenceContextV0,
    ) -> Self {
        Self::try_new(importer, range_start, range_end, ordinal, dialect, context)
            .expect("ordered CST import range")
    }

    pub fn importer(&self) -> &ModuleInstanceKeyV0 {
        &self.importer
    }

    pub const fn range_start(&self) -> u32 {
        self.range_start
    }

    pub const fn range_end(&self) -> u32 {
        self.range_end
    }

    pub const fn ordinal(&self) -> u32 {
        self.ordinal
    }

    pub const fn dialect(&self) -> ImportOccurrenceDialectV0 {
        self.dialect
    }

    pub const fn semantics(&self) -> ImportDialectSemanticsV0 {
        self.dialect.semantics()
    }

    pub fn context(&self) -> &ImportOccurrenceContextV0 {
        &self.context
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOccurrenceDependencyV0 {
    pub occurrence: ImportOccurrenceIdV0,
    pub target: ModuleInstanceKeyV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldComposesEdgeV0 {
    #[serde(serialize_with = "ModuleInstanceKeyV0::serialize_path")]
    pub from_module: ModuleInstanceKeyV0,
    pub from_symbol: String,
    #[serde(serialize_with = "ModuleInstanceKeyV0::serialize_path")]
    pub to_module: ModuleInstanceKeyV0,
    pub to_symbol: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldLinkedModuleV0 {
    pub instance: ModuleInstanceKeyV0,
    pub dependencies: Vec<ModuleInstanceKeyV0>,
    pub composes_edges: Vec<ClosedWorldComposesEdgeV0>,
    pub composes_edge_observation_count: usize,
    pub class_names: Vec<String>,
    pub keyframe_names: Vec<String>,
    pub value_names: Vec<String>,
    pub custom_property_names: Vec<AuthoredPropertyTextV0>,
}

impl PartialEq for ClosedWorldLinkedModuleV0 {
    fn eq(&self, other: &Self) -> bool {
        self.instance == other.instance
            && self.dependencies == other.dependencies
            && self.composes_edges == other.composes_edges
            && self.composes_edge_observation_count == other.composes_edge_observation_count
            && self.class_names == other.class_names
            && self.keyframe_names == other.keyframe_names
            && self.value_names == other.value_names
            && authored_custom_property_sequences_same(
                &self.custom_property_names,
                &other.custom_property_names,
            )
    }
}

impl Eq for ClosedWorldLinkedModuleV0 {}

impl ClosedWorldLinkedModuleV0 {
    pub fn new(instance: ModuleInstanceKeyV0) -> Self {
        Self {
            instance,
            dependencies: Vec::new(),
            composes_edges: Vec::new(),
            composes_edge_observation_count: 0,
            class_names: Vec::new(),
            keyframe_names: Vec::new(),
            value_names: Vec::new(),
            custom_property_names: Vec::new(),
        }
    }

    pub fn with_dependency(mut self, dependency: ModuleInstanceKeyV0) -> Self {
        self.dependencies.push(dependency);
        self
    }

    pub fn with_composes_edge(mut self, edge: ClosedWorldComposesEdgeV0) -> Self {
        self.composes_edges.push(edge);
        self.composes_edge_observation_count =
            self.composes_edge_observation_count.saturating_add(1);
        self
    }

    pub fn with_class_name(mut self, name: impl Into<String>) -> Self {
        self.class_names.push(name.into());
        self
    }

    pub fn with_keyframe_name(mut self, name: impl Into<String>) -> Self {
        self.keyframe_names.push(name.into());
        self
    }

    pub fn with_value_name(mut self, name: impl Into<String>) -> Self {
        self.value_names.push(name.into());
        self
    }

    pub fn with_custom_property_name(mut self, name: AuthoredPropertyTextV0) -> Self {
        self.custom_property_names.push(name);
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldSourcePrecisionSummaryV0 {
    pub exact_source_count: usize,
    pub conservative_source_count: usize,
    pub heuristic_source_count: usize,
    pub unknown_source_count: usize,
}

impl ClosedWorldSourcePrecisionSummaryV0 {
    pub(crate) fn merge(&mut self, other: Self) {
        self.exact_source_count = self
            .exact_source_count
            .saturating_add(other.exact_source_count);
        self.conservative_source_count = self
            .conservative_source_count
            .saturating_add(other.conservative_source_count);
        self.heuristic_source_count = self
            .heuristic_source_count
            .saturating_add(other.heuristic_source_count);
        self.unknown_source_count = self
            .unknown_source_count
            .saturating_add(other.unknown_source_count);
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClosedWorldModuleReachabilityEvidenceV0 {
    Supplied,
    #[default]
    ModuleReachabilityInputAbsent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClosedWorldComposesScanStateV0 {
    ScannedClosed,
    #[default]
    SourceSetOpen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedWorldModuleMetadataV0 {
    module_instance: ModuleInstanceKeyV0,
    interface_hash: Option<String>,
    source_precision: Option<ClosedWorldSourcePrecisionSummaryV0>,
    reachability_evidence: ClosedWorldModuleReachabilityEvidenceV0,
    composes_scan_state: ClosedWorldComposesScanStateV0,
}

impl ClosedWorldModuleMetadataV0 {
    pub fn new(module_instance: ModuleInstanceKeyV0) -> Self {
        Self {
            module_instance,
            interface_hash: None,
            source_precision: None,
            reachability_evidence:
                ClosedWorldModuleReachabilityEvidenceV0::ModuleReachabilityInputAbsent,
            composes_scan_state: ClosedWorldComposesScanStateV0::SourceSetOpen,
        }
    }

    pub fn module_instance(&self) -> &ModuleInstanceKeyV0 {
        &self.module_instance
    }

    pub fn with_interface_hash(mut self, interface_hash: impl Into<String>) -> Self {
        self.interface_hash = Some(interface_hash.into());
        self
    }

    pub fn interface_hash(&self) -> Option<&str> {
        self.interface_hash.as_deref()
    }

    pub fn with_source_precision(
        mut self,
        source_precision: ClosedWorldSourcePrecisionSummaryV0,
    ) -> Self {
        self.source_precision = Some(source_precision);
        self
    }

    pub fn source_precision(&self) -> Option<ClosedWorldSourcePrecisionSummaryV0> {
        self.source_precision
    }

    pub fn with_reachability_evidence(
        mut self,
        reachability_evidence: ClosedWorldModuleReachabilityEvidenceV0,
    ) -> Self {
        self.reachability_evidence = reachability_evidence;
        self
    }

    pub fn reachability_evidence(&self) -> ClosedWorldModuleReachabilityEvidenceV0 {
        self.reachability_evidence
    }

    pub fn with_composes_scan_state(
        mut self,
        composes_scan_state: ClosedWorldComposesScanStateV0,
    ) -> Self {
        self.composes_scan_state = composes_scan_state;
        self
    }

    pub fn composes_scan_state(&self) -> ClosedWorldComposesScanStateV0 {
        self.composes_scan_state
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum ClosedWorldInterfaceHashAvailabilityV0 {
    Known { interface_hash: String },
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldInterfaceHashEntryV0 {
    #[serde(serialize_with = "ModuleInstanceKeyV0::serialize_path")]
    pub module_instance: ModuleInstanceKeyV0,
    pub availability: ClosedWorldInterfaceHashAvailabilityV0,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldInterfaceHashSetV0 {
    entries: Vec<ClosedWorldInterfaceHashEntryV0>,
}

impl ClosedWorldInterfaceHashSetV0 {
    pub(crate) fn new(entries: Vec<ClosedWorldInterfaceHashEntryV0>) -> Self {
        Self { entries }
    }

    pub fn entries(&self) -> &[ClosedWorldInterfaceHashEntryV0] {
        &self.entries
    }

    pub fn all_absent(&self) -> bool {
        self.entries.iter().all(|entry| {
            matches!(
                entry.availability,
                ClosedWorldInterfaceHashAvailabilityV0::Absent
            )
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleQualifiedSymbolSetV0 {
    #[serde(serialize_with = "ModuleInstanceKeyV0::serialize_path")]
    module_instance: ModuleInstanceKeyV0,
    reachable: bool,
    class_names: Vec<String>,
    keyframe_names: Vec<String>,
    value_names: Vec<String>,
    custom_property_names: Vec<AuthoredPropertyTextV0>,
}

impl PartialEq for ModuleQualifiedSymbolSetV0 {
    fn eq(&self, other: &Self) -> bool {
        self.module_instance == other.module_instance
            && self.reachable == other.reachable
            && self.class_names == other.class_names
            && self.keyframe_names == other.keyframe_names
            && self.value_names == other.value_names
            && authored_custom_property_sequences_same(
                &self.custom_property_names,
                &other.custom_property_names,
            )
    }
}

impl Eq for ModuleQualifiedSymbolSetV0 {}

impl ModuleQualifiedSymbolSetV0 {
    pub(crate) fn new(
        module_instance: ModuleInstanceKeyV0,
        reachable: bool,
        class_names: Vec<String>,
        keyframe_names: Vec<String>,
        value_names: Vec<String>,
        custom_property_names: Vec<AuthoredPropertyTextV0>,
    ) -> Self {
        Self {
            module_instance,
            reachable,
            class_names,
            keyframe_names,
            value_names,
            custom_property_names,
        }
    }

    pub fn module_instance(&self) -> &ModuleInstanceKeyV0 {
        &self.module_instance
    }

    pub fn is_reachable(&self) -> bool {
        self.reachable
    }

    pub fn class_names(&self) -> &[String] {
        &self.class_names
    }

    pub fn keyframe_names(&self) -> &[String] {
        &self.keyframe_names
    }

    pub fn value_names(&self) -> &[String] {
        &self.value_names
    }

    pub fn custom_property_names(&self) -> &[AuthoredPropertyTextV0] {
        &self.custom_property_names
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReachabilityIndexV0 {
    #[serde(serialize_with = "serialize_instance_paths")]
    module_instances: Vec<ModuleInstanceKeyV0>,
    module_qualified_symbols: Vec<ModuleQualifiedSymbolSetV0>,
    class_names: Vec<String>,
    keyframe_names: Vec<String>,
    value_names: Vec<String>,
    custom_property_names: Vec<AuthoredPropertyTextV0>,
}

impl PartialEq for ReachabilityIndexV0 {
    fn eq(&self, other: &Self) -> bool {
        self.module_instances == other.module_instances
            && self.module_qualified_symbols == other.module_qualified_symbols
            && self.class_names == other.class_names
            && self.keyframe_names == other.keyframe_names
            && self.value_names == other.value_names
            && authored_custom_property_sequences_same(
                &self.custom_property_names,
                &other.custom_property_names,
            )
    }
}

impl Eq for ReachabilityIndexV0 {}

impl ReachabilityIndexV0 {
    pub(crate) fn from_parts(
        module_instances: Vec<ModuleInstanceKeyV0>,
        module_qualified_symbols: Vec<ModuleQualifiedSymbolSetV0>,
        class_names: Vec<String>,
        keyframe_names: Vec<String>,
        value_names: Vec<String>,
        custom_property_names: Vec<AuthoredPropertyTextV0>,
    ) -> Self {
        Self {
            module_instances,
            module_qualified_symbols,
            class_names,
            keyframe_names,
            value_names,
            custom_property_names,
        }
    }

    pub fn module_instances(&self) -> &[ModuleInstanceKeyV0] {
        &self.module_instances
    }

    pub fn module_qualified_symbols(&self) -> &[ModuleQualifiedSymbolSetV0] {
        &self.module_qualified_symbols
    }

    pub fn symbols_for_module(
        &self,
        module_instance: &ModuleInstanceKeyV0,
    ) -> Option<&ModuleQualifiedSymbolSetV0> {
        self.module_qualified_symbols
            .binary_search_by(|entry| entry.module_instance().cmp(module_instance))
            .ok()
            .map(|index| &self.module_qualified_symbols[index])
    }

    pub fn class_names(&self) -> &[String] {
        &self.class_names
    }

    pub fn keyframe_names(&self) -> &[String] {
        &self.keyframe_names
    }

    pub fn value_names(&self) -> &[String] {
        &self.value_names
    }

    pub fn custom_property_names(&self) -> &[AuthoredPropertyTextV0] {
        &self.custom_property_names
    }
}

fn authored_custom_property_sequences_same(
    left: &[AuthoredPropertyTextV0],
    right: &[AuthoredPropertyTextV0],
) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.to_custom_key() == right.to_custom_key())
}

#[cfg(test)]
impl ModuleIdV0 {
    #[expect(
        clippy::expect_used,
        reason = "unit fixtures exercise the validating decoder"
    )]
    pub(super) fn fixture(path: impl AsRef<str>) -> Self {
        let original = path.as_ref();
        let canonical = canonicalize_module_id_str_v0(original);
        let id = compute_canonical_module_id_digest_v0(&canonical);
        let source = module_identity_digest("omena-resolver.source.v0", &[&id, original]);
        serde_json::from_value(serde_json::json!({
          "schemaVersion":"0", "issuer":"omena-resolver", "canonicalId": id,
          "canonicalPath": canonical, "sourcePath": original, "sourceDigest": source
        }))
        .expect("valid identity fixture")
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn instance() -> ModuleInstanceKeyV0 {
        ModuleInstanceKeyV0::unconfigured(ModuleIdV0::fixture("/workspace/app.module.css"))
    }

    #[test]
    fn closed_world_linked_module_identity_uses_custom_property_keys() {
        let module = |property: &str| {
            ClosedWorldLinkedModuleV0::new(instance())
                .with_custom_property_name(AuthoredPropertyTextV0::new(property))
        };

        assert_eq!(module(r"--f\6f o"), module("--foo"));
        assert_ne!(module("--foo"), module("--FOO"));
    }

    #[test]
    fn module_qualified_symbol_set_identity_uses_custom_property_keys() {
        let symbols = |property: &str| {
            ModuleQualifiedSymbolSetV0::new(
                instance(),
                true,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                vec![AuthoredPropertyTextV0::new(property)],
            )
        };

        assert_eq!(symbols(r"--f\6f o"), symbols("--foo"));
        assert_ne!(symbols("--foo"), symbols("--FOO"));
    }

    #[test]
    fn reachability_index_identity_uses_custom_property_keys() {
        let index = |property: &str| {
            ReachabilityIndexV0::from_parts(
                vec![instance()],
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                vec![AuthoredPropertyTextV0::new(property)],
            )
        };

        assert_eq!(index(r"--f\6f o"), index("--foo"));
        assert_ne!(index("--foo"), index("--FOO"));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldReachabilityBitsetParityReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub module_instance_count: usize,
    pub symbol_name_count: usize,
    pub module_qualified_symbols: Vec<ModuleQualifiedSymbolSetV0>,
    pub reachability_equal: bool,
    pub closure_hash_equal: bool,
    pub btreeset_closure_hash: String,
    pub bitset_closure_hash: String,
}

/// Closed-world bundle constructed from linked module facts.
///
/// External callers cannot use field-literal construction:
///
/// ```compile_fail
/// use omena_parser::ClosedWorldBundleV0;
///
/// let _bundle = ClosedWorldBundleV0 {
///     closure_hash: String::new(),
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWorldBundleV0 {
    #[serde(serialize_with = "serialize_instance_paths")]
    entrypoints: Vec<ModuleInstanceKeyV0>,
    #[serde(serialize_with = "serialize_instance_paths")]
    linked_modules: Vec<ModuleInstanceKeyV0>,
    reachability: ReachabilityIndexV0,
    closure_hash: String,
    #[serde(skip_serializing_if = "ClosedWorldInterfaceHashSetV0::all_absent")]
    interface_hashes: ClosedWorldInterfaceHashSetV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_precision: Option<ClosedWorldSourcePrecisionSummaryV0>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    composes_edges: Vec<ClosedWorldComposesEdgeV0>,
    #[serde(skip)]
    composes_scan_state: ClosedWorldComposesScanStateV0,
    #[serde(skip)]
    composes_edge_observation_count: usize,
    #[serde(skip)]
    composes_origin_class_names: BTreeMap<ModuleInstanceKeyV0, Vec<String>>,
    #[serde(skip)]
    module_reachability_evidence:
        BTreeMap<ModuleInstanceKeyV0, ClosedWorldModuleReachabilityEvidenceV0>,
}

pub(super) struct ClosedWorldBundleEvidenceV0 {
    pub(super) interface_hashes: ClosedWorldInterfaceHashSetV0,
    pub(super) source_precision: Option<ClosedWorldSourcePrecisionSummaryV0>,
    pub(super) composes_edges: Vec<ClosedWorldComposesEdgeV0>,
    pub(super) composes_scan_state: ClosedWorldComposesScanStateV0,
    pub(super) composes_edge_observation_count: usize,
    pub(super) composes_origin_class_names: BTreeMap<ModuleInstanceKeyV0, Vec<String>>,
    pub(super) module_reachability_evidence:
        BTreeMap<ModuleInstanceKeyV0, ClosedWorldModuleReachabilityEvidenceV0>,
}

impl ClosedWorldBundleV0 {
    pub(super) fn seal(
        entrypoints: Vec<ModuleInstanceKeyV0>,
        linked_modules: Vec<ModuleInstanceKeyV0>,
        reachability: ReachabilityIndexV0,
        closure_hash: String,
        evidence: ClosedWorldBundleEvidenceV0,
    ) -> Self {
        let ClosedWorldBundleEvidenceV0 {
            interface_hashes,
            source_precision,
            composes_edges,
            composes_scan_state,
            composes_edge_observation_count,
            composes_origin_class_names,
            module_reachability_evidence,
        } = evidence;
        Self {
            entrypoints,
            linked_modules,
            reachability,
            closure_hash,
            interface_hashes,
            source_precision,
            composes_edges,
            composes_scan_state,
            composes_edge_observation_count,
            composes_origin_class_names,
            module_reachability_evidence,
        }
    }

    pub fn entrypoints(&self) -> &[ModuleInstanceKeyV0] {
        &self.entrypoints
    }

    pub fn linked_modules(&self) -> &[ModuleInstanceKeyV0] {
        &self.linked_modules
    }

    pub fn reachability(&self) -> &ReachabilityIndexV0 {
        &self.reachability
    }

    pub fn closure_hash(&self) -> &str {
        &self.closure_hash
    }

    pub fn module_qualified_ownership_digest(&self) -> String {
        let mut digest = StableModuleOwnershipDigestV0::new();
        let mut modules = self
            .reachability
            .module_qualified_symbols()
            .iter()
            .filter(|symbols| symbols.is_reachable())
            .collect::<Vec<_>>();
        modules.sort_by(|left, right| left.module_instance().cmp(right.module_instance()));

        for symbols in modules {
            digest.module(symbols.module_instance());
            digest.symbol_names("class", symbols.class_names());
            digest.symbol_names("keyframe", symbols.keyframe_names());
            digest.symbol_names("value", symbols.value_names());
            digest.custom_property_names(symbols.custom_property_names());
        }

        digest.finish_hex()
    }

    pub fn interface_hashes(&self) -> &ClosedWorldInterfaceHashSetV0 {
        &self.interface_hashes
    }

    pub fn source_precision(&self) -> Option<ClosedWorldSourcePrecisionSummaryV0> {
        self.source_precision
    }

    pub fn composes_edges(&self) -> &[ClosedWorldComposesEdgeV0] {
        self.composes_edges.as_slice()
    }

    pub fn composes_scan_state(&self) -> ClosedWorldComposesScanStateV0 {
        self.composes_scan_state
    }

    pub fn composes_edge_observation_count(&self) -> usize {
        self.composes_edge_observation_count
    }

    pub fn composes_origin_symbol_is_reachable(
        &self,
        module_instance: &ModuleInstanceKeyV0,
        symbol: &str,
    ) -> Option<bool> {
        match self
            .module_reachability_evidence
            .get(module_instance)
            .copied()
        {
            Some(ClosedWorldModuleReachabilityEvidenceV0::Supplied) => Some(
                self.composes_origin_class_names
                    .get(module_instance)
                    .is_some_and(|class_names| class_names.iter().any(|name| name == symbol)),
            ),
            Some(ClosedWorldModuleReachabilityEvidenceV0::ModuleReachabilityInputAbsent) | None => {
                None
            }
        }
    }

    pub fn module_reachability_evidence(
        &self,
        module_instance: &ModuleInstanceKeyV0,
    ) -> ClosedWorldModuleReachabilityEvidenceV0 {
        self.module_reachability_evidence
            .get(module_instance)
            .copied()
            .unwrap_or_default()
    }
}

struct StableModuleOwnershipDigestV0(u64);

impl StableModuleOwnershipDigestV0 {
    fn new() -> Self {
        let mut digest = Self(0xcbf2_9ce4_8422_2325);
        digest.piece("omena-parser.module-qualified-ownership");
        digest
    }

    fn piece(&mut self, value: &str) {
        for byte in value.as_bytes().iter().copied().chain([0]) {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn module(&mut self, module_instance: &ModuleInstanceKeyV0) {
        self.piece("module");
        self.piece(module_instance.module().as_str());
        self.piece(module_instance.configuration().as_str());
    }

    fn symbol_names(&mut self, kind: &str, names: &[String]) {
        self.piece(kind);
        let names = names
            .iter()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        for name in names {
            self.piece(name);
        }
    }

    fn custom_property_names(&mut self, names: &[AuthoredPropertyTextV0]) {
        self.piece("custom-property");
        let names = names
            .iter()
            .map(AuthoredPropertyTextV0::to_custom_key)
            .collect::<std::collections::BTreeSet<_>>();
        for name in names {
            self.piece(name.as_str());
        }
    }

    fn finish_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWorldSnapshotV0 {
    reason: String,
}

impl OpenWorldSnapshotV0 {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClosedWorldBundleBuildErrorV0 {
    EmptyEntrypoints,
    MissingEntrypoint {
        module: ModuleInstanceKeyV0,
    },
    MissingDependency {
        module: ModuleInstanceKeyV0,
        dependency: ModuleInstanceKeyV0,
    },
}

#[cfg(test)]
mod module_id_tests {
    use super::*;

    #[test]
    fn module_id_normalizes_equivalent_spellings_and_rejects_uncanonical_deserialization()
    -> Result<(), Box<dyn std::error::Error>> {
        let canonical = ModuleIdV0::fixture("src/styles/app.module.css");
        let dotted = ModuleIdV0::fixture("./src/other/../styles/./app.module.css");
        let backslash = ModuleIdV0::fixture(r"src\styles\app.module.css");
        assert_eq!(canonical, dotted);
        assert_eq!(canonical, backslash);
        assert_eq!(canonical.as_str(), "src/styles/app.module.css");

        let serialized = serde_json::to_string(&canonical)?;
        let roundtrip: ModuleIdV0 = serde_json::from_str(serialized.as_str())?;
        assert_eq!(roundtrip, canonical);

        assert!(serde_json::from_str::<ModuleIdV0>("\"\"").is_err());
        assert!(serde_json::from_str::<ModuleIdV0>("\"src/../app.module.css\"").is_err());
        assert!(serde_json::from_str::<ModuleIdV0>("\"src\\\\app.module.css\"").is_err());
        assert!(serde_json::from_str::<ModuleIdV0>("\"src/a\\u0000b.css\"").is_err());
        assert!(ModuleIdV0::is_canonical_str(
            "file:///workspace/a.module.css"
        ));
        assert!(!ModuleIdV0::is_canonical_str(
            "file:///workspace/sub/../a.module.css"
        ));
        assert!(serde_json::from_str::<ModuleIdV0>(r#""src/styles/app.module.css""#).is_err());
        let mut forged = serde_json::to_value(&canonical)?;
        forged["sourcePath"] = "unobserved.css".into();
        assert!(serde_json::from_value::<ModuleIdV0>(forged).is_err());
        Ok(())
    }
}

#[cfg(test)]
mod identity_wire_checks {
    use super::*;
    #[test]
    fn wire_requires_real_paths_configurations_and_ordered_spans() -> Result<(), serde_json::Error>
    {
        for path in ["pkg:", "sass:", "file://", "file:///", "pkg:a/..", "."] {
            assert!(!ModuleIdV0::is_canonical_str(path));
            assert!(serde_json::from_value::<ModuleIdV0>(serde_json::json!(path)).is_err());
        }
        for key in ["", " ", "with:\0"] {
            assert!(serde_json::from_value::<ConfigurationHashV0>(serde_json::json!(key)).is_err());
        }
        let occ = ImportOccurrenceIdV0::new(
            ModuleInstanceKeyV0::unconfigured(ModuleIdV0::fixture("file:///root.css")),
            2,
            4,
            0,
            ImportOccurrenceDialectV0::CssImport,
            ImportOccurrenceContextV0::default(),
        );
        let mut wire = serde_json::to_value(&occ)?;
        assert_eq!(
            wire["importer"]["module"]["canonicalPath"],
            "file:///root.css"
        );
        assert_eq!(
            serde_json::from_value::<ImportOccurrenceIdV0>(wire.clone())?,
            occ
        );
        wire["rangeEnd"] = 1.into();
        assert!(serde_json::from_value::<ImportOccurrenceIdV0>(wire).is_err());
        Ok(())
    }
}
