use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use omena_parser::{ConfigurationHashV0, ModuleIdV0, ModuleInstanceKeyV0};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    OmenaResolverStyleModuleCandidateConfirmationV0, OmenaResolverStylePackageManifestV0,
    canonicalize_omena_resolver_style_identity_path,
};

#[derive(Debug, Clone, Serialize)]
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
    module_instance: ModuleInstanceKeyV0,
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
    pub const fn layer_marker(&self) -> &'static str {
        self.layer_marker
    }
    pub fn canonical_id(&self) -> &str {
        &self.canonical_id
    }
    pub fn source_uri(&self) -> &str {
        &self.source_uri
    }
    pub fn package_name(&self) -> Option<&str> {
        self.package_name.as_deref()
    }
    pub fn export_name(&self) -> Option<&str> {
        self.export_name.as_deref()
    }
    pub fn module_id(&self) -> &ModuleIdV0 {
        self.module_instance.module()
    }
    pub fn module_instance(&self) -> &ModuleInstanceKeyV0 {
        &self.module_instance
    }
    pub fn into_module_instance(self) -> ModuleInstanceKeyV0 {
        self.module_instance
    }
}

impl PartialEq for ModuleCanonicalIdV0 {
    fn eq(&self, other: &Self) -> bool {
        self.module_instance == other.module_instance
    }
}
impl Eq for ModuleCanonicalIdV0 {}
impl PartialOrd for ModuleCanonicalIdV0 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ModuleCanonicalIdV0 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.module_instance.cmp(&other.module_instance)
    }
}
impl std::hash::Hash for ModuleCanonicalIdV0 {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.module_instance.hash(state);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleIdentityIssuanceErrorV0 {
    UnconfirmedCandidate,
    InvalidPackageManifest { package_json_path: String },
    ConflictingPackageIdentity { canonical_root: String },
    InvalidNormalizedIdentity { reason: String },
}

impl std::fmt::Display for ModuleIdentityIssuanceErrorV0 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnconfirmedCandidate => {
                formatter.write_str("module identity requires a confirmed candidate")
            }
            Self::InvalidPackageManifest { package_json_path } => write!(
                formatter,
                "invalid package identity manifest: {package_json_path}"
            ),
            Self::ConflictingPackageIdentity { canonical_root } => write!(
                formatter,
                "conflicting package identity at {canonical_root}"
            ),
            Self::InvalidNormalizedIdentity { reason } => formatter.write_str(reason),
        }
    }
}
impl std::error::Error for ModuleIdentityIssuanceErrorV0 {}

pub fn canonicalize_module_id_v0(
    confirmation: &OmenaResolverStyleModuleCandidateConfirmationV0,
    package_manifests: &[OmenaResolverStylePackageManifestV0],
    configuration: ConfigurationHashV0,
) -> Result<ModuleCanonicalIdV0, ModuleIdentityIssuanceErrorV0> {
    let (source_path, kind) = confirmation.checked_source()?;
    let snapshot = kind == "snapshot";
    let canonical_path = identity_path(source_path, snapshot)?;
    issue_identity(
        source_path,
        &canonical_path,
        package_manifests,
        configuration,
        snapshot,
    )
}

impl OmenaResolverStyleModuleCandidateConfirmationV0 {
    pub fn snapshot_module_id(
        &self,
        manifests: &[OmenaResolverStylePackageManifestV0],
    ) -> Result<ModuleIdV0, ModuleIdentityIssuanceErrorV0> {
        let (path, _) = self.checked_source()?;
        issue_module(path, &identity_path(path, true)?, manifests, true).map(|i| i.0)
    }
    fn checked_source(&self) -> Result<(&String, &'static str), ModuleIdentityIssuanceErrorV0> {
        let (source_path, kind) = self
            .confirmed_identity
            .as_ref()
            .ok_or(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate)?;
        if self.resolved_style_path.as_ref() != Some(source_path) || self.confirmation_kind != *kind
        {
            return Err(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate);
        }
        Ok((source_path, kind))
    }
}

/// Normalize an observed source name. Only physical confirmations can
/// follow symlinks. A file URI encodes individual components, never path
/// separators, remote hosts or NUL bytes. A native path is already decoded.
fn identity_path(raw: &str, snapshot: bool) -> Result<String, ModuleIdentityIssuanceErrorV0> {
    if raw.is_empty() || raw.contains('\0') || raw.trim() != raw {
        return Err(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate);
    }
    let path = crate::style_resolution::local_identity_path(raw)
        .ok_or(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate)?;
    let normalized = if snapshot {
        omena_parser::canonicalize_module_id_str_v0(&path)
    } else {
        canonicalize_omena_resolver_style_identity_path(raw)
    };
    Ok(normalized)
}

/// A snapshot source must be supplied with its observed contents, parsed
/// input, or prior resolver id. This does not confer write or removal rights.
/// A decoded value is only a portable description until matched to an entry.
pub struct SnapshotModuleV0<'a> {
    path: &'a str,
    input: SnapshotInput<'a>,
}
enum SnapshotInput<'a> {
    Source(&'a str),
    Parsed(&'a omena_parser::ParsedStyleFacts),
    Admitted(&'a ModuleIdV0),
}
impl<'a> SnapshotModuleV0<'a> {
    pub fn from_source(path: &'a str, source: &'a str) -> Self {
        Self {
            path,
            input: SnapshotInput::Source(source),
        }
    }
    pub fn from_facts(path: &'a str, facts: &'a omena_parser::ParsedStyleFacts) -> Self {
        Self {
            path,
            input: SnapshotInput::Parsed(facts),
        }
    }
    pub fn from_admitted(id: &'a ModuleIdV0) -> Self {
        Self {
            path: id.source_path(),
            input: SnapshotInput::Admitted(id),
        }
    }
    pub fn resolve(
        &self,
        manifests: &[OmenaResolverStylePackageManifestV0],
    ) -> Result<ModuleIdV0, ModuleIdentityIssuanceErrorV0> {
        let canonical = identity_path(self.path, true)?;
        if let SnapshotInput::Admitted(id) = &self.input {
            if id.canonical_path() != canonical {
                return Err(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate);
            }
            if manifests.is_empty() {
                return Ok((*id).clone());
            }
        }
        Ok(issue_module(self.path, &canonical, manifests, true)?.0)
    }
    /// Bind a wire id to the exact member and revision being consumed.
    pub fn confirms_source(
        &self,
        id: &ModuleIdV0,
        source: &str,
        manifests: &[OmenaResolverStylePackageManifestV0],
    ) -> bool {
        matches!(self.input, SnapshotInput::Source(bytes) if bytes == source)
            && self.path == id.source_path()
            && self
                .resolve(manifests)
                .is_ok_and(|expected| expected == *id)
    }
    pub fn confirms_facts(&self, facts: &omena_parser::ParsedStyleFacts) -> bool {
        matches!(self.input, SnapshotInput::Parsed(input) if input == facts)
    }
}

/// A token preimage is relative to a checked workspace root. It is derived
/// from a confirmed instance and never used to authorize source access.
pub fn project_token_instance_v0(
    module_instance: &omena_parser::ModuleInstanceKeyV0,
    workspace_root: &str,
) -> Result<omena_parser::ModuleInstanceKeyV0, String> {
    if workspace_root.trim().is_empty() {
        return Err(
            "CSS Modules token identity requires a non-empty caller workspace root".to_string(),
        );
    }
    let normalized_root = omena_parser::canonicalize_module_id_str_v0(workspace_root);
    let normalized_root = if normalized_root.is_empty() {
        ".".to_string()
    } else {
        normalized_root
    };
    let normalized_module =
        omena_parser::canonicalize_module_id_str_v0(module_instance.module().as_str());
    let module_is_absolute = normalized_module.starts_with('/')
        || normalized_module
            .as_bytes()
            .get(1)
            .is_some_and(|separator| *separator == b':');
    let relative_module = if module_is_absolute {
        let module_path = Path::new(&normalized_module);
        let relative = module_path
            .strip_prefix(Path::new(&normalized_root))
            .ok()
            .map(Path::to_path_buf)
            .or_else(|| {
                workspace_root_link_target(&normalized_root).and_then(|link_target| {
                    module_path
                        .strip_prefix(link_target)
                        .ok()
                        .map(Path::to_path_buf)
                })
            });
        let relative = if let Some(relative) = relative {
            relative
        } else {
            let canonical_root = canonicalize_path_allowing_missing_tail(&normalized_root)?;
            let canonical_module = canonicalize_path_allowing_missing_tail(&normalized_module)?;
            canonical_module
                .strip_prefix(&canonical_root)
                .map(Path::to_path_buf)
                .map_err(|_| {
                    format!(
                        "CSS Modules token identity module {normalized_module:?} is outside caller workspace root {normalized_root:?}"
                    )
                })?
        };
        omena_parser::canonicalize_module_id_str_v0(relative.to_string_lossy().as_ref())
    } else {
        if normalized_module == ".." || normalized_module.starts_with("../") {
            return Err(format!(
                "CSS Modules token identity module {normalized_module:?} escapes caller workspace root {normalized_root:?}"
            ));
        }
        normalized_module
    };
    if relative_module.is_empty() {
        return Err(format!(
            "CSS Modules token identity module {:?} resolves to the caller workspace root",
            module_instance.module().as_str()
        ));
    }
    let relative = relative_module.as_str();
    Ok(omena_parser::ModuleInstanceKeyV0::new(
        issue_module(relative, relative, &[], true)
            .map_err(|error| error.to_string())?
            .0,
        module_instance.configuration().clone(),
    ))
}

fn workspace_root_link_target(path: &str) -> Option<PathBuf> {
    let target = std::fs::read_link(path).ok()?;
    let target = if target.is_absolute() {
        target
    } else {
        Path::new(path).parent()?.join(target)
    };
    Some(PathBuf::from(omena_parser::canonicalize_module_id_str_v0(
        target.to_string_lossy().as_ref(),
    )))
}

fn canonicalize_path_allowing_missing_tail(path: &str) -> Result<PathBuf, String> {
    let input = Path::new(path);
    let mut existing = input;
    let mut missing = Vec::<OsString>::new();
    while !existing.exists() {
        let name = existing.file_name().ok_or_else(|| {
            format!("CSS Modules token identity path {path:?} has no canonical filesystem root")
        })?;
        missing.push(name.to_os_string());
        existing = existing.parent().ok_or_else(|| {
            format!("CSS Modules token identity path {path:?} has no canonical parent")
        })?;
    }
    let mut canonical = std::fs::canonicalize(existing).map_err(|error| {
        format!("CSS Modules token identity could not canonicalize {path:?}: {error}")
    })?;
    for component in missing.iter().rev() {
        canonical.push(component);
    }
    Ok(canonical)
}

fn issue_identity(
    source_path: &str,
    canonical_path: &str,
    package_manifests: &[OmenaResolverStylePackageManifestV0],
    configuration: ConfigurationHashV0,
    snapshot: bool,
) -> Result<ModuleCanonicalIdV0, ModuleIdentityIssuanceErrorV0> {
    let (module, package_name, export_name) =
        issue_module(source_path, canonical_path, package_manifests, snapshot)?;
    let module_instance = ModuleInstanceKeyV0::new(module, configuration);
    Ok(ModuleCanonicalIdV0 {
        schema_version: "0",
        product: "omena-resolver.module-canonical-id",
        feature_gate: "frame-rule",
        canonical_id: module_instance.canonical_id().to_string(),
        source_uri: source_path.to_owned(),
        package_name,
        export_name,
        layer_marker: "frame-rule",
        module_instance,
    })
}

type IssuedModule = (ModuleIdV0, Option<String>, Option<String>);
fn issue_module(
    source_path: &str,
    canonical_path: &str,
    package_manifests: &[OmenaResolverStylePackageManifestV0],
    snapshot: bool,
) -> Result<IssuedModule, ModuleIdentityIssuanceErrorV0> {
    let package = normalized_package_identity(canonical_path, package_manifests, snapshot)?;
    let (package_root, package_name, export_name) = package
        .map(|(root, name, export)| (Some(root), Some(name), Some(export)))
        .unwrap_or((None, None, None));
    let canonical_id = module_identity_digest(
        "omena-resolver.module.v0",
        &[
            canonical_path,
            package_root.as_deref().unwrap_or(""),
            package_name.as_deref().unwrap_or(""),
            export_name.as_deref().unwrap_or(""),
        ],
    );
    let source_digest =
        module_identity_digest("omena-resolver.source.v0", &[&canonical_id, source_path]);
    let module: ModuleIdV0 = serde_json::from_value(serde_json::json!({
        "schemaVersion": "0", "issuer": "omena-resolver", "canonicalId": canonical_id,
        "canonicalPath": canonical_path, "sourcePath": source_path, "sourceDigest": source_digest,
        "packageRoot": package_root, "packageName": package_name, "exportName": export_name,
    }))
    .map_err(
        |error| ModuleIdentityIssuanceErrorV0::InvalidNormalizedIdentity {
            reason: error.to_string(),
        },
    )?;
    Ok((module, package_name, export_name))
}

fn normalized_package_identity(
    canonical_path: &str,
    manifests: &[OmenaResolverStylePackageManifestV0],
    snapshot: bool,
) -> Result<Option<(String, String, String)>, ModuleIdentityIssuanceErrorV0> {
    let mut owners = Vec::new();
    for manifest in manifests {
        let manifest_path =
            crate::style_resolution::local_identity_path(&manifest.package_json_path)
                .ok_or(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate)?;
        let manifest_path = manifest_path.replace('\\', "/");
        let Some(parent) = Path::new(&manifest_path).parent() else {
            continue;
        };
        // A bare `package.json` has an empty lexical parent, but its package
        // lives in the current directory. Resolve that directory before matching.
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let root = identity_path(&parent.to_string_lossy(), snapshot)?;
        let root = if root.is_empty() && snapshot {
            ".".to_owned()
        } else {
            root
        };
        let export = if root == "."
            && !canonical_path.starts_with("../")
            && !canonical_path.starts_with('/')
            && !crate::file_uri::is_windows_drive_path(canonical_path)
        {
            Path::new(canonical_path)
        } else if let Ok(export) = Path::new(canonical_path).strip_prefix(Path::new(&root)) {
            export
        } else {
            continue;
        };
        if export.as_os_str().is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(&manifest.package_json_source)
            .map_err(|_| ModuleIdentityIssuanceErrorV0::InvalidPackageManifest {
                package_json_path: manifest.package_json_path.clone(),
            })?;
        let Some(object) = value.as_object() else {
            return Err(ModuleIdentityIssuanceErrorV0::InvalidPackageManifest {
                package_json_path: manifest.package_json_path.clone(),
            });
        };
        let name = object
            .get("name")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| root.clone());
        owners.push((root, name, export.to_string_lossy().replace('\\', "/")));
    }
    owners.sort_by(|left, right| {
        right
            .0
            .len()
            .cmp(&left.0.len())
            .then_with(|| left.cmp(right))
    });
    let Some(owner) = owners.first() else {
        return Ok(None);
    };
    if owners
        .iter()
        .any(|candidate| candidate.0 == owner.0 && candidate != owner)
    {
        return Err(ModuleIdentityIssuanceErrorV0::ConflictingPackageIdentity {
            canonical_root: owner.0.clone(),
        });
    }
    Ok(Some(owner.clone()))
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

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::{
        OmenaResolverBundlerPathAliasMappingV0,
        OmenaResolverStyleModuleConfirmationIdentityIndexV0,
        OmenaResolverStyleModuleConfirmationOptionsV0, OmenaResolverTsconfigPathMappingV0,
        confirm_omena_resolver_style_module_candidate_with_options,
        summarize_omena_resolver_style_module_resolution_with_confirmation_inputs,
    };

    #[test]
    fn snapshots_preserve_lexical_paths_and_the_package_selected_by_the_owner()
    -> Result<(), Box<dyn std::error::Error>> {
        let path = "/ws/my app/dist/base.module.css";
        let uri = "file:///ws/my%20app/dist/base.module.css";
        let manifests = [OmenaResolverStylePackageManifestV0 {
            package_json_path: "file:///ws/my%20app/package.json".into(),
            package_json_source: r#"{"name":"theme"}"#.into(),
        }];
        let member = SnapshotModuleV0::from_source(uri, ".a{}");
        let overlay = member.resolve(&manifests)?;
        assert_eq!(overlay.source_path(), uri);
        assert_eq!(overlay.canonical_path(), path);
        assert!(member.confirms_source(&overlay, ".a{}", &manifests));
        assert!(!member.confirms_source(&overlay, ".b{}", &manifests));
        assert!(!member.confirms_source(&overlay, ".a{}", &[]));
        let sources = BTreeMap::from([(path.to_owned(), ".a{}".to_owned())]);
        let result = crate::resolve_omena_resolver_style_module_from_snapshot(
            "/ws/my app/dist/app.module.css",
            "./base.module.css",
            &sources,
            &manifests,
            &[],
            &[],
            Vec::new,
            |_| None,
        );
        assert_eq!(
            &overlay,
            result
                .canonical_module_id(&manifests, Default::default())?
                .module_id()
        );
        let path_member = SnapshotModuleV0::from_source(path, ".a{}");
        assert_eq!(overlay, path_member.resolve(&manifests)?);
        assert!(!path_member.confirms_source(&overlay, ".a{}", &manifests));
        let native = SnapshotModuleV0::from_source("/ws/a%20b.css", "").resolve(&[])?;
        assert_eq!(native.canonical_path(), "/ws/a%20b.css");
        assert_eq!(
            SnapshotModuleV0::from_source("file:///ws/a%2520b.css", "").resolve(&[])?,
            native
        );
        for invalid in [
            "file://remote/ws/a.css",
            "file:///ws/a%2fb.css",
            "file:///ws/a%5Cb.css",
            "file:///ws/a%00b.css",
            "file:///ws/a%zz.css",
        ] {
            assert!(
                SnapshotModuleV0::from_source(invalid, "")
                    .resolve(&[])
                    .is_err(),
                "{invalid}"
            );
        }
        for (manifest, path, root) in [
            ("/package.json", "/src/lib.scss", "/"),
            (r"C:\ws\package.json", r"C:\ws\src\lib.scss", "C:/ws"),
            ("package.json", "src/lib.scss", "."),
        ] {
            let id = SnapshotModuleV0::from_source(path, "").resolve(&[
                OmenaResolverStylePackageManifestV0 {
                    package_json_path: manifest.to_string(),
                    package_json_source: r#"{"name":"theme"}"#.into(),
                },
            ])?;
            let wire = serde_json::to_value(id)?;
            assert_eq!(wire["packageRoot"], root);
            assert_eq!(wire["exportName"], "src/lib.scss");
        }
        for spec in ["./a%2fb.css", "./a%5cb.css", "./a%00b.css"] {
            let candidates =
                crate::collect_omena_resolver_style_module_source_candidates_with_load_path_roots(
                    "/ws/app.css",
                    spec,
                    &[],
                    &[],
                    &[],
                    &[],
                );
            assert!(
                !candidates
                    .iter()
                    .any(|c| c.contains("a/b") || c.contains('\0'))
            );
        }
        Ok(())
    }
    #[test]
    fn canonical_identity_collapses_resolver_routing_spellings()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = "/identity-fixture/node_modules/theme/dist/theme.scss";
        let available = BTreeSet::from([target]);
        let manifests = [OmenaResolverStylePackageManifestV0 {
            package_json_path: "/identity-fixture/node_modules/theme/package.json".into(),
            package_json_source: r#"{"name":"theme","exports":{".":{"sass":"./dist/theme.scss","style":"./dist/theme.scss"},"./colors":{"sass":"./dist/theme.scss","style":"./dist/theme.scss"}}}"#.into(),
        }];
        let aliases = [OmenaResolverBundlerPathAliasMappingV0 {
            pattern: "@theme".into(),
            target_path: target.into(),
        }];
        let mappings = [OmenaResolverTsconfigPathMappingV0 {
            base_path: "/identity-fixture".into(),
            pattern: "#theme".into(),
            target_patterns: vec!["node_modules/theme/dist/theme.scss".into()],
        }];
        let mut identities = Vec::new();
        for source in [
            "../node_modules/theme/dist/theme.scss",
            "theme",
            "theme/colors",
            "pkg:theme",
            "@theme",
            "#theme",
        ] {
            let resolution =
                summarize_omena_resolver_style_module_resolution_with_confirmation_inputs(
                    "/identity-fixture/src/app.scss",
                    source,
                    &available,
                    &[],
                    &manifests,
                    &aliases,
                    &mappings,
                    &[],
                    OmenaResolverStyleModuleConfirmationOptionsV0::default(),
                );
            let identity = resolution
                .canonical_module_id(&manifests, Default::default())
                .map_err(|error| format!("missing canonical identity for {source}: {error}"))?;
            assert_eq!(identity.module_id().canonical_path(), target);
            assert_eq!(identity.package_name(), Some("theme"));
            assert_eq!(identity.export_name(), Some("dist/theme.scss"));
            identities.push(identity.clone());
        }
        assert_eq!(identities.len(), 6);
        assert!(identities.windows(2).all(|pair| pair[0] == pair[1]));
        assert_ne!(identities[0].canonical_id(), target);
        Ok(())
    }

    #[test]
    fn module_identity_relative_package_parent() -> Result<(), Box<dyn std::error::Error>> {
        if std::env::var_os("OMENA_RELATIVE_PACKAGE_IDENTITY_CHILD").is_some() {
            let current = std::env::current_dir()?;
            let source = "theme.scss".to_string();
            let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                std::slice::from_ref(&source),
                &BTreeSet::from([source.as_str()]),
                &[],
                Default::default(),
            );
            let sibling = OmenaResolverStylePackageManifestV0 {
                package_json_path: current
                    .parent()
                    .ok_or("missing fixture parent")?
                    .join("theme-other/package.json")
                    .to_string_lossy()
                    .into_owned(),
                package_json_source: "{\"name\":\"sibling\"}".into(),
            };
            let ids = [
                "package.json".to_string(),
                "./package.json".to_string(),
                current.join("package.json").to_string_lossy().into_owned(),
            ]
            .iter()
            .map(|path| {
                canonicalize_module_id_v0(
                    &confirmation,
                    &[
                        sibling.clone(),
                        OmenaResolverStylePackageManifestV0 {
                            package_json_path: path.clone(),
                            package_json_source: "{\"name\":\"theme\"}".into(),
                        },
                    ],
                    Default::default(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
            assert!(
                ids.windows(2).all(|pair| pair[0] == pair[1]),
                "relative manifest spellings must collapse"
            );
            assert_eq!(ids[0].package_name(), Some("theme"));
            assert_eq!(ids[0].export_name(), Some("theme.scss"));
            let wire = serde_json::to_value(ids[0].module_id())?;
            assert_eq!(wire["packageRoot"], current.to_string_lossy().as_ref());
            let unrelated = canonicalize_module_id_v0(
                &confirmation,
                std::slice::from_ref(&sibling),
                Default::default(),
            )?;
            assert_eq!(
                unrelated.package_name(),
                None,
                "sibling prefix must not capture another package"
            );
            let sibling_source = current
                .parent()
                .ok_or("missing fixture parent")?
                .join("theme-other/theme.scss")
                .to_string_lossy()
                .into_owned();
            let sibling_confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                std::slice::from_ref(&sibling_source),
                &BTreeSet::from([sibling_source.as_str()]),
                &[],
                Default::default(),
            );
            let same_name_sibling = canonicalize_module_id_v0(
                &sibling_confirmation,
                &[
                    OmenaResolverStylePackageManifestV0 {
                        package_json_source: "{\"name\":\"theme\"}".into(),
                        ..sibling
                    },
                    OmenaResolverStylePackageManifestV0 {
                        package_json_path: "package.json".into(),
                        package_json_source: "{\"name\":\"theme\"}".into(),
                    },
                ],
                Default::default(),
            )?;
            assert_eq!(same_name_sibling.package_name(), Some("theme"));
            assert_ne!(
                ids[0], same_name_sibling,
                "separate installations must retain different identities"
            );
            let nested_source = "nested/theme.scss".to_string();
            let nested_confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                std::slice::from_ref(&nested_source),
                &BTreeSet::from([nested_source.as_str()]),
                &[],
                Default::default(),
            );
            let nested = canonicalize_module_id_v0(
                &nested_confirmation,
                &[
                    OmenaResolverStylePackageManifestV0 {
                        package_json_path: "package.json".into(),
                        package_json_source: "{\"name\":\"theme\"}".into(),
                    },
                    OmenaResolverStylePackageManifestV0 {
                        package_json_path: "nested/package.json".into(),
                        package_json_source: "{\"name\":\"nested\"}".into(),
                    },
                ],
                Default::default(),
            )?;
            assert_eq!(nested.package_name(), Some("nested"));
            return Ok(());
        }
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let fixture = Fixture(std::env::temp_dir().join(format!(
            "omena-relative-package-{}-{nonce}",
            std::process::id()
        )));
        std::fs::create_dir_all(fixture.0.join("theme/nested"))?;
        std::fs::create_dir_all(fixture.0.join("theme-other"))?;
        for (path, source) in [
            ("theme/package.json", "{\"name\":\"theme\"}"),
            ("theme/theme.scss", "$color: red;"),
            ("theme/nested/package.json", "{\"name\":\"nested\"}"),
            ("theme/nested/theme.scss", "$color: blue;"),
            ("theme-other/package.json", "{\"name\":\"sibling\"}"),
            ("theme-other/theme.scss", "$color: green;"),
        ] {
            std::fs::write(fixture.0.join(path), source)?;
        }
        let output = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "module_id::tests::module_identity_relative_package_parent",
                "--nocapture",
            ])
            .current_dir(fixture.0.join("theme"))
            .env("OMENA_RELATIVE_PACKAGE_IDENTITY_CHILD", "1")
            .output()?;
        assert!(
            output.status.success(),
            "relative package child failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    #[test]
    fn canonical_identity_rejects_unconfirmed_and_poisoned_index_candidates() {
        let candidates = vec!["/identity-fixture/theme.scss".to_string()];
        let options = OmenaResolverStyleModuleConfirmationOptionsV0::default();
        for fallback in [false, true] {
            let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                &candidates,
                &BTreeSet::new(),
                &[],
                OmenaResolverStyleModuleConfirmationOptionsV0 {
                    allow_unconfirmed_indexable_candidate: fallback,
                    ..options
                },
            );
            assert_eq!(
                canonicalize_module_id_v0(&confirmation, &[], ConfigurationHashV0::none()),
                Err(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate)
            );
        }
        let poisoned = OmenaResolverStyleModuleConfirmationIdentityIndexV0 {
            available_by_identity: BTreeMap::from([(
                candidates[0].clone(),
                "/identity-fixture/other.scss".into(),
            )]),
            disk_by_identity: BTreeMap::new(),
        };
        let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
            &candidates,
            &BTreeSet::from(["/identity-fixture/other.scss"]),
            &[],
            OmenaResolverStyleModuleConfirmationOptionsV0 {
                identity_index: Some(&poisoned),
                ..options
            },
        );
        assert_eq!(
            canonicalize_module_id_v0(&confirmation, &[], ConfigurationHashV0::none()),
            Err(ModuleIdentityIssuanceErrorV0::UnconfirmedCandidate)
        );
    }

    #[test]
    fn canonical_identity_binds_configuration_and_preserves_module_projection()
    -> Result<(), Box<dyn std::error::Error>> {
        let paths = [
            "/identity-fixture/theme.scss",
            "/identity-fixture/other.scss",
        ];
        let available = BTreeSet::from(paths);
        let mut modules = Vec::new();
        for path in paths {
            let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                &[path.to_string()],
                &available,
                &[],
                OmenaResolverStyleModuleConfirmationOptionsV0::default(),
            );
            modules.push(canonicalize_module_id_v0(
                &confirmation,
                &[],
                ConfigurationHashV0::none(),
            )?);
        }
        assert_ne!(modules[0], modules[1]);
        let light = ModuleInstanceKeyV0::new(
            modules[0].module_id().clone(),
            ConfigurationHashV0::new("with|5:brand=5:light"),
        );
        let dark = ModuleInstanceKeyV0::new(
            modules[0].module_id().clone(),
            ConfigurationHashV0::new("with|5:brand=4:dark"),
        );
        assert_eq!(light.module(), dark.module());
        assert_ne!(light, dark);
        assert_ne!(light.canonical_id(), dark.canonical_id());
        assert_eq!(
            serde_json::from_value::<ModuleInstanceKeyV0>(serde_json::to_value(&light)?)?,
            light
        );
        let mut changed = serde_json::to_value(&light)?;
        changed["configuration"] = dark.configuration().as_str().into();
        let error = serde_json::from_value::<ModuleInstanceKeyV0>(changed)
            .err()
            .ok_or("unbound configuration accepted")?;
        assert!(
            error
                .to_string()
                .contains("module instance digest mismatch")
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn canonical_identity_collapses_symlinks_without_erasing_source_provenance()
    -> Result<(), Box<dyn std::error::Error>> {
        struct FixtureDirectory(std::path::PathBuf);
        impl Drop for FixtureDirectory {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = FixtureDirectory(std::env::temp_dir().join(format!(
            "omena-module-identity-{}-{nonce}",
            std::process::id()
        )));
        std::fs::create_dir(&directory.0)?;
        let source = directory.0.join("theme.scss");
        let alias = directory.0.join("alias.scss");
        std::fs::write(&source, "$brand: blue;")?;
        std::os::unix::fs::symlink(&source, &alias)?;
        let overlay = alias.to_string_lossy();
        let physical = source.to_string_lossy();
        let overlay_id = SnapshotModuleV0::from_source(&overlay, ".edit{}").resolve(&[])?;
        assert_ne!(
            overlay_id,
            SnapshotModuleV0::from_source(&physical, ".original{}").resolve(&[])?
        );
        let table = BTreeMap::from([(overlay.to_string(), ".edit{}".to_owned())]);
        let resolved = crate::resolve_omena_resolver_style_module_from_snapshot(
            &physical,
            &format!(
                "./{}",
                alias.file_name().ok_or("test path")?.to_string_lossy()
            ),
            &table,
            &[],
            &[],
            &[],
            Vec::new,
            |_| None,
        );
        assert_eq!(
            resolved
                .canonical_module_id(&[], Default::default())?
                .module_id(),
            &overlay_id
        );
        let paths = [
            source.to_string_lossy().to_string(),
            alias.to_string_lossy().to_string(),
        ];
        let available = paths.iter().map(String::as_str).collect::<BTreeSet<_>>();
        let mut identities = Vec::new();
        for path in &paths {
            let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                std::slice::from_ref(path),
                &available,
                &[],
                OmenaResolverStyleModuleConfirmationOptionsV0::default(),
            );
            identities.push(canonicalize_module_id_v0(
                &confirmation,
                &[],
                ConfigurationHashV0::none(),
            )?);
        }
        assert_eq!(identities[0], identities[1]);
        assert_eq!(identities[0].cmp(&identities[1]), std::cmp::Ordering::Equal);
        assert_eq!(identities[0].canonical_id(), identities[1].canonical_id());
        assert_ne!(identities[0].source_uri(), identities[1].source_uri());
        assert_eq!(identities[0].module_id().source_path(), paths[0]);
        assert_eq!(identities[1].module_id().source_path(), paths[1]);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn canonical_identity_preserves_native_percent_paths_and_decodes_uris_before_symlinks()
    -> Result<(), Box<dyn std::error::Error>> {
        struct FixtureDirectory(std::path::PathBuf);
        impl Drop for FixtureDirectory {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = FixtureDirectory(std::env::temp_dir().join(format!(
            "omena-native-uri-identity-{}-{nonce}",
            std::process::id(),
        )));
        std::fs::create_dir_all(directory.0.join("a"))?;
        let literal = directory.0.join("a%2Fb.scss");
        let target = directory.0.join("a/b.scss");
        let alias_dir = directory.0.join("alias space");
        let ordinary_alias = directory.0.join("ordinary.scss");
        std::fs::write(&literal, "$literal: red;")?;
        std::fs::write(&target, "$target: blue;")?;
        std::os::unix::fs::symlink(directory.0.join("a"), &alias_dir)?;
        std::os::unix::fs::symlink(&target, &ordinary_alias)?;
        assert_ne!(
            std::fs::canonicalize(&literal)?,
            std::fs::canonicalize(&target)?
        );
        let paths = [
            literal.to_string_lossy().into_owned(),
            target.to_string_lossy().into_owned(),
            alias_dir.join("b.scss").to_string_lossy().into_owned(),
            format!("file://{}/alias%20space/b.scss", directory.0.display()),
            format!("file://{}/a%252Fb.scss", directory.0.display()),
            ordinary_alias.to_string_lossy().into_owned(),
        ];
        let available = paths.iter().map(String::as_str).collect::<BTreeSet<_>>();
        let identities = paths
            .iter()
            .map(|path| {
                let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
                    std::slice::from_ref(path),
                    &available,
                    &[],
                    OmenaResolverStyleModuleConfirmationOptionsV0::default(),
                );
                canonicalize_module_id_v0(&confirmation, &[], ConfigurationHashV0::none())
            })
            .collect::<Result<Vec<_>, _>>()?;
        assert_ne!(
            identities[0], identities[1],
            "native percent filename must not alias a separator path"
        );
        assert_eq!(
            identities[1], identities[2],
            "native directory symlink must collapse"
        );
        assert_eq!(
            identities[1], identities[3],
            "URI must decode before symlink lookup"
        );
        assert_eq!(
            identities[0], identities[4],
            "URI escapes must decode exactly once"
        );
        assert_eq!(
            identities[1], identities[5],
            "ordinary symlink collapse remains valid"
        );
        Ok(())
    }

    #[test]
    fn portable_module_identity_decodes_in_fresh_process() -> Result<(), Box<dyn std::error::Error>>
    {
        if let Ok(encoded) = std::env::var("OMENA_MODULE_IDENTITY_DECODE_INPUT") {
            let wire: serde_json::Value = serde_json::from_str(&encoded)?;
            // Exercise the module decoder itself: the enclosing configured
            // instance digest must not mask a blind module decoder regression.
            let decoded_module = serde_json::from_value::<ModuleIdV0>(wire["module"].clone());
            if let Ok(expected_error) = std::env::var("OMENA_MODULE_IDENTITY_DECODE_ERROR") {
                let error = decoded_module
                    .err()
                    .ok_or("forged module identity accepted in fresh process")?;
                assert!(error.to_string().contains(&expected_error), "{error}");
            } else {
                let decoded = serde_json::from_str::<ModuleInstanceKeyV0>(&encoded)?;
                assert_eq!(&decoded_module?, decoded.module());
                assert_eq!(
                    decoded.module().canonical_path(),
                    "/identity-fixture/portable.scss"
                );
                assert_eq!(decoded.configuration().as_str(), "with:none");
            }
            return Ok(());
        }
        let path = "/identity-fixture/portable.scss";
        let confirmation = confirm_omena_resolver_style_module_candidate_with_options(
            &[path.into()],
            &BTreeSet::from([path]),
            &[],
            OmenaResolverStyleModuleConfirmationOptionsV0::default(),
        );
        let issued = canonicalize_module_id_v0(&confirmation, &[], ConfigurationHashV0::none())?;
        let valid = serde_json::to_value(issued.module_instance())?;
        let mut cases = vec![(valid.clone(), None)];
        for (field, value, expected) in [
            (
                "canonicalId",
                "sha256:forged",
                "module identity digest mismatch",
            ),
            (
                "issuer",
                "caller",
                "unknown module identity schema or issuer",
            ),
            (
                "schemaVersion",
                "999",
                "unknown module identity schema or issuer",
            ),
            (
                "canonicalPath",
                "/identity-fixture/../portable.scss",
                "non-normalized path",
            ),
        ] {
            let mut forged = valid.clone();
            forged["module"][field] = value.into();
            cases.push((forged, Some(expected)));
        }
        let mut unsealed = valid;
        unsealed["module"] = path.into();
        cases.push((unsealed, Some("invalid type")));
        for (encoded, expected) in cases {
            let mut child = std::process::Command::new(std::env::current_exe()?);
            child
                .args([
                    "--exact",
                    "module_id::tests::portable_module_identity_decodes_in_fresh_process",
                    "--nocapture",
                ])
                .env(
                    "OMENA_MODULE_IDENTITY_DECODE_INPUT",
                    serde_json::to_string(&encoded)?,
                );
            if let Some(expected) = expected {
                child.env("OMENA_MODULE_IDENTITY_DECODE_ERROR", expected);
            } else {
                child.env_remove("OMENA_MODULE_IDENTITY_DECODE_ERROR");
            }
            let result = child.output()?;
            assert!(
                result.status.success(),
                "fresh decode failed: {}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        }
        Ok(())
    }
}
