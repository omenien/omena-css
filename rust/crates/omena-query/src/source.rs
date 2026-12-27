use super::*;
use omena_cascade::{
    DomClassTokenizationV0, OrderedTokenWordV0, TokenSupportV0, tokenize_dom_class_attribute_v0,
};
use omena_query_core::{
    AbstractClassValueV0, ClassBoundaryEffectV0, ExternalStringTypeFactsV0, FirstWitnessErrorV0,
    GuardAtomV0, GuardedTokenInputV0, GuardedTokenLanguageV0, GuardedTokenMapInputV0,
    GuardedTokenMapV0, StringTypeFactsV2, TokenObserverProjectionV0,
    abstract_class_value_from_facts, abstract_class_value_kind, top_class_value,
};
use omena_syntax::ident::CanonicalClassKeyV0;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub type OmenaQueryTsconfigPathMappingV0 = omena_resolver::OmenaResolverTsconfigPathMappingV0;
pub type OmenaQueryBundlerPathAliasMappingV0 =
    omena_resolver::OmenaResolverBundlerPathAliasMappingV0;
pub type OmenaQueryStyleModuleDiskCandidateIdentityV0 =
    omena_resolver::OmenaResolverStyleModuleDiskCandidateIdentityV0;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OmenaQueryStyleResolutionInputsV0 {
    pub package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    /// Ordered, absolute Sass search roots. Absent retains unique legacy suffix resolution.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sass_load_paths: Option<Vec<String>>,
    pub tsconfig_path_mappings: Vec<OmenaQueryTsconfigPathMappingV0>,
    pub bundler_path_mappings: Vec<OmenaQueryBundlerPathAliasMappingV0>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub disk_style_path_identities: Vec<OmenaQueryStyleModuleDiskCandidateIdentityV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_sif_cache_fingerprint: Option<String>,
}

pub fn summarize_omena_query_source_import_declarations(
    source: &str,
) -> OmenaQuerySourceImportDeclarationSummaryV0 {
    omena_bridge::summarize_omena_bridge_source_import_declarations(source)
}

pub fn summarize_omena_query_source_import_declarations_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
) -> OmenaQuerySourceImportDeclarationSummaryV0 {
    omena_bridge::summarize_omena_bridge_source_import_declarations_for_source_language(
        source_path,
        source,
        source_language,
    )
}

/// The LSP and a receiver rebuilding a transferred snapshot use the same
/// binding policy. A recovered prefix can serve reads but cannot establish a
/// complete dependency set.
pub fn analyze_omena_query_source_document(
    source_path: &str,
    source: &str,
    language: Option<&str>,
    _root: Option<&str>,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> (OmenaQuerySourceDocumentAnalysisV0, bool) {
    analyze_source_in_view(
        source_path,
        source,
        language,
        resolution_inputs,
        &Default::default(),
    )
}

pub use omena_bridge::SourceStyleResolutionV0;
pub use omena_resolver::SourceStyleViewV0;

/// Use one classification for initial indexing and all subsequent reuse.
/// Only explicit CSS routes can justify object bindings.
fn observe_source_resource(
    path: &str,
    specifier: &str,
    inputs: &OmenaQueryStyleResolutionInputsV0,
    bridge: &std::cell::OnceCell<omena_bridge::OmenaBridgeStyleResolutionInputsV0>,
    view: &SourceStyleViewV0,
) -> Option<SourceStyleResolutionV0> {
    use omena_resolver::SourceStyleRouteV0 as Route;
    let style = source_specifier_is_style_module(specifier);
    if !style
        && !specifier.starts_with('#')
        && inputs.bundler_path_mappings.is_empty()
        && inputs.tsconfig_path_mappings.is_empty()
        && inputs.package_manifests.is_empty()
    {
        return None;
    }
    let resolved = bridge.get_or_init(|| bridge_route_inputs(inputs));
    let route = if style {
        Route::Style
    } else {
        omena_resolver::source_style_route(
            path,
            specifier,
            &resolved.bundler_path_mappings,
            &resolved.tsconfig_path_mappings,
            &resolved.package_manifests,
        )
    };
    if route == Route::Other {
        return None;
    }
    let mut read = omena_bridge::observe_style_in_view(path, specifier, resolved, view);
    if route == Route::Mixed {
        read.target = None;
        read.confirmed = false;
    }
    Some(read)
}

pub fn analyze_source_in_view(
    source_path: &str,
    source: &str,
    language: Option<&str>,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    view: &SourceStyleViewV0,
) -> (OmenaQuerySourceDocumentAnalysisV0, bool) {
    let mut unresolved = false;
    let mut resources = BTreeMap::new();
    let mut analysis =
        analyze_omena_query_source_with_resolver(source_path, source, language, |requests| {
            let inputs = std::cell::OnceCell::new();
            for specifier in requests
                .occurrences
                .iter()
                .filter(|r| !r.type_only)
                .filter_map(|r| r.resource())
            {
                if !resources.contains_key(specifier)
                    && let Some(read) = observe_source_resource(
                        source_path,
                        specifier,
                        resolution_inputs,
                        &inputs,
                        view,
                    )
                {
                    resources.insert(specifier.to_owned(), read);
                }
            }
            requests
                .style_imports()
                .filter(|r| resources.contains_key(&r.specifier))
                .filter_map(|import| {
                    let uri = resources
                        .get(&import.specifier)
                        .and_then(|r| r.target.as_deref());
                    unresolved |= uri.is_none();
                    uri.map(|uri| import.style_resolution(uri))
                })
                .collect()
        });
    analysis.syntax.source_syntax_index.module_reads =
        Some(std::sync::Arc::new(crate::OmenaQuerySourceReadSetV0 {
            source_path: source_path.to_owned(),
            text_digest: omena_sif::compute_omena_sif_leaf_hash_v1(source.as_bytes())
                .as_str()
                .to_owned(),
            specifiers: analysis.module_specifiers.clone(),
            complete: analysis.requests.complete,
            occurrences: analysis.requests.occurrences.clone(),
            resources,
        }));
    (analysis, unresolved)
}

/// A source shard may outlive both a missing file and its resolver winner.
/// Recheck the ordered choices before lending its symbol targets to a reader.
pub fn source_reads_are_current(
    reads: &crate::OmenaQuerySourceReadSetV0,
    inputs: &OmenaQueryStyleResolutionInputsV0,
    view: &SourceStyleViewV0,
) -> bool {
    let bridge = std::cell::OnceCell::new();
    let mut count = 0;
    let mut visited = BTreeSet::new();
    for resource in reads
        .occurrences
        .iter()
        .filter(|r| !r.type_only)
        .filter_map(|r| r.resource())
    {
        if !visited.insert(resource) {
            continue;
        }
        let current = observe_source_resource(&reads.source_path, resource, inputs, &bridge, view);
        if reads.resources.get(resource) != current.as_ref() {
            return false;
        }
        count += usize::from(current.is_some());
    }
    reads.resources.len() == count
}

pub fn resolve_omena_query_style_uri_for_specifier(
    base_document_uri: &str,
    workspace_folder_uri: Option<&str>,
    specifier: &str,
) -> Option<String> {
    omena_bridge::resolve_omena_bridge_style_uri_for_specifier(
        base_document_uri,
        workspace_folder_uri,
        specifier,
    )
}

pub fn resolve_omena_query_style_uri_for_specifier_with_package_manifests(
    base_document_uri: &str,
    workspace_folder_uri: Option<&str>,
    specifier: &str,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Option<String> {
    let resolver_package_manifests = package_manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect::<Vec<_>>();
    omena_bridge::resolve_omena_bridge_style_uri_for_specifier_with_package_manifests(
        base_document_uri,
        workspace_folder_uri,
        specifier,
        resolver_package_manifests.as_slice(),
    )
}

pub fn resolve_omena_query_style_uri_for_specifier_with_resolution_inputs(
    base_document_uri: &str,
    workspace_folder_uri: Option<&str>,
    specifier: &str,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Option<String> {
    let bridge_inputs = bridge_resolution_inputs(resolution_inputs);
    omena_bridge::resolve_omena_bridge_style_uri_for_specifier_with_resolution_inputs(
        base_document_uri,
        workspace_folder_uri,
        specifier,
        &bridge_inputs,
    )
}

impl OmenaQueryStyleResolutionInputsV0 {
    /// A caller-supplied inventory is a finite universe. Do not let discovery
    /// add ambient candidates to this snapshot or walk the enclosing checkout.
    pub fn for_explicit_files(
        root: &std::path::Path,
        styles: &[std::path::PathBuf],
        package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    ) -> Self {
        let config = omena_bridge::workspace_mapping_inputs(Some(root));
        Self {
            package_manifests,
            sass_load_paths: config.sass_load_paths,
            tsconfig_path_mappings: config.tsconfig_path_mappings,
            bundler_path_mappings: config.bundler_path_mappings,
            disk_style_path_identities: styles
                .iter()
                .filter_map(|s| omena_bridge::style_disk_identity(s))
                .collect(),
            external_sif_cache_fingerprint: None,
        }
    }

    /// The same ordered Sass tiers as the query graph, with membership
    /// controlled by the live editor or an immutable V1 transfer.
    pub fn observe_sass_resolution_in_view(
        &self,
        source_uri: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
    ) -> SourceStyleResolutionV0 {
        self.observe_sass_route(
            source_uri,
            specifier,
            directive,
            view,
            &resolver_manifests(&self.package_manifests),
        )
    }

    fn observe_sass_route(
        &self,
        source_uri: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
        manifests: &[OmenaResolverStylePackageManifestV0],
    ) -> SourceStyleResolutionV0 {
        let resolver = self.sass_resolver(manifests);
        Self::host_observation(
            source_uri,
            resolver.resolve_in_view(source_uri, specifier, directive, view),
        )
    }

    fn sass_resolver<'a>(
        &'a self,
        manifests: &'a [OmenaResolverStylePackageManifestV0],
    ) -> omena_resolver::SassResolverV0<'a> {
        omena_resolver::SassResolverV0 {
            manifests,
            bundler: &self.bundler_path_mappings,
            tsconfig: &self.tsconfig_path_mappings,
            load_paths: self.sass_load_paths.as_deref(),
        }
    }

    pub fn observe_sass_resolution_with_inventory<'a>(
        &self,
        source_uri: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
        inventory: impl Iterator<Item = &'a str>,
    ) -> SourceStyleResolutionV0 {
        let result = self
            .sass_resolver(&resolver_manifests(&self.package_manifests))
            .resolve_with_inventory(source_uri, specifier, directive, view, inventory);
        Self::host_observation(source_uri, result)
    }

    fn host_observation(
        source_uri: &str,
        selection: omena_resolver::SassResolutionV0,
    ) -> SourceStyleResolutionV0 {
        let result = selection.resolution;
        let host_path = |path: String| {
            if source_uri.starts_with("file://") {
                style_source_path_as_file_uri(&path)
            } else {
                path
            }
        };
        let target = result.resolved_style_path.map(host_path);
        SourceStyleResolutionV0 {
            confirmed: target.is_some(),
            target,
            candidates: result.candidates.into_iter().map(host_path).collect(),
        }
    }

    /// A positive choice depends on all earlier probes, a miss on all probes.
    /// Use the exact same resolution as the compatibility target-only query.
    pub fn observe_style_resolution_in_view(
        &self,
        source_uri: &str,
        specifier: &str,
        view: &SourceStyleViewV0,
    ) -> SourceStyleResolutionV0 {
        omena_bridge::observe_style_in_view(source_uri, specifier, &bridge_route_inputs(self), view)
    }
}

fn bridge_resolution_inputs(
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> omena_bridge::OmenaBridgeStyleResolutionInputsV0 {
    omena_bridge::OmenaBridgeStyleResolutionInputsV0 {
        disk_style_path_identities: resolution_inputs.disk_style_path_identities.clone(),
        ..bridge_route_inputs(resolution_inputs)
    }
}

pub(crate) fn resolver_manifests(
    manifests: &[OmenaQueryStylePackageManifestV0],
) -> Vec<OmenaResolverStylePackageManifestV0> {
    manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect()
}

fn bridge_route_inputs(
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> omena_bridge::OmenaBridgeStyleResolutionInputsV0 {
    omena_bridge::OmenaBridgeStyleResolutionInputsV0 {
        package_manifests: resolver_manifests(&resolution_inputs.package_manifests),
        sass_load_paths: resolution_inputs.sass_load_paths.clone(),
        tsconfig_path_mappings: resolution_inputs.tsconfig_path_mappings.clone(),
        bundler_path_mappings: resolution_inputs.bundler_path_mappings.clone(),
        disk_style_path_identities: Vec::new(),
    }
}

pub fn load_omena_query_workspace_style_resolution_inputs(
    workspace_folder_uri: Option<&str>,
    configured_package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryStyleResolutionInputsV0 {
    load_omena_query_resolution_observing_config(
        workspace_folder_uri,
        configured_package_manifests,
        &mut |_| {},
    )
}

pub fn load_omena_query_resolution_observing_config(
    workspace_folder_uri: Option<&str>,
    configured_package_manifests: &[OmenaQueryStylePackageManifestV0],
    observe: &mut dyn FnMut(&std::path::Path),
) -> OmenaQueryStyleResolutionInputsV0 {
    let resolver_package_manifests = configured_package_manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect::<Vec<_>>();
    let bridge_inputs = omena_bridge::load_omena_bridge_resolution_observing_config(
        workspace_folder_uri,
        resolver_package_manifests.as_slice(),
        observe,
    );
    OmenaQueryStyleResolutionInputsV0 {
        package_manifests: bridge_inputs
            .package_manifests
            .into_iter()
            .map(|manifest| OmenaQueryStylePackageManifestV0 {
                package_json_path: manifest.package_json_path,
                package_json_source: manifest.package_json_source,
            })
            .collect(),
        sass_load_paths: bridge_inputs.sass_load_paths,
        tsconfig_path_mappings: bridge_inputs.tsconfig_path_mappings,
        bundler_path_mappings: bridge_inputs.bundler_path_mappings,
        disk_style_path_identities: bridge_inputs.disk_style_path_identities,
        external_sif_cache_fingerprint: None,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryBridgeExternalSifResolutionV0 {
    pub external_sifs: Vec<OmenaQueryExternalSifInputV0>,
    pub bridge_urls: Vec<String>,
    pub generation_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryExternalSifTrustSourceV1 {
    RecordedVerdict,
    UnsignedLegacy,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryExternalSifTrustV1 {
    pub canonical_url: String,
    pub trust_tier: omena_sif::OmenaSifTrustTierV1,
    pub trust_source: OmenaQueryExternalSifTrustSourceV1,
}

/// Provenance of the existing bridge admission, never a transported trust claim.
/// Disk SIFs and editor buffers at the same URI can contain different imports.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OmenaQueryExternalSifImportOriginV0 {
    Document {
        style_path: String,
    },
    Sif {
        initiating_document: Option<String>,
        resolved_style_url: String,
        artifact_hash: String,
    },
}

impl OmenaQueryExternalSifImportOriginV0 {
    pub(crate) fn initiating_document(&self) -> Option<&str> {
        match self {
            Self::Document { style_path } => Some(style_path),
            Self::Sif {
                initiating_document,
                ..
            } => initiating_document.as_deref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryExternalSifResolutionEdgeV0 {
    pub importer: OmenaQueryExternalSifImportOriginV0,
    pub specifier: String,
    /// An import-only file may coexist with the module of the same URL.
    pub directive: SassDirectiveV0,
    pub resolved_style_url: String,
    pub sif_canonical_url: String,
    /// Existing canonical SIF artifact digest; this does not issue identity.
    pub sif_artifact_hash: String,
    /// The verdict actually produced for this artifact in this admission context.
    pub trust: OmenaQueryExternalSifTrustV1,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    #[serde(skip)]
    pub resolution_edges: Vec<OmenaQueryExternalSifResolutionEdgeV0>,
    pub resolution: OmenaQueryBridgeExternalSifResolutionV0,
    pub trust_records: Vec<OmenaQueryExternalSifTrustV1>,
}

pub fn resolve_omena_query_bridge_external_sifs_for_style_sources(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryBridgeExternalSifResolutionV0 {
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_trust(
        style_sources,
        existing_external_sifs,
        resolution_inputs,
    )
    .resolution
}

pub fn resolve_omena_query_bridge_external_sifs_for_style_sources_with_trust(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_optional_cache_storage(
        style_sources,
        existing_external_sifs,
        resolution_inputs,
        None,
    )
}

pub fn resolve_omena_query_bridge_external_sifs_for_style_sources_with_cache_storage(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    cache_storage: &omena_bridge::OmenaBridgeExternalSifStorageV0,
) -> OmenaQueryBridgeExternalSifResolutionV0 {
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_cache_storage_and_trust(
        style_sources,
        existing_external_sifs,
        resolution_inputs,
        cache_storage,
    )
    .resolution
}

pub fn resolve_omena_query_bridge_external_sifs_for_style_sources_with_cache_storage_and_trust(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    cache_storage: &omena_bridge::OmenaBridgeExternalSifStorageV0,
) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_optional_cache_storage(
        style_sources,
        existing_external_sifs,
        resolution_inputs,
        Some(cache_storage),
    )
}

fn resolve_omena_query_bridge_external_sifs_for_style_sources_with_optional_cache_storage(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    cache_storage: Option<&omena_bridge::OmenaBridgeExternalSifStorageV0>,
) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    let mut state = BridgeExternalSifResolutionState::new(
        existing_external_sifs,
        resolution_inputs,
        cache_storage,
    );
    state.visit_sources(style_sources);
    state.into_resolution()
}

/// A configured Sass root is part of the local diagnostics inventory.
/// Project only the files actually selected by the bridge, never enumerate a
/// package. Supplied buffers still own their text and explicit interfaces
/// retain their historical precedence. Unavailable external sources stay SIFs.
pub fn resolve_local_style_diagnostic_inputs(
    styles: &[OmenaQueryStyleSourceInputV0],
    supplied: &[OmenaQueryExternalSifInputV0],
    inputs: &OmenaQueryStyleResolutionInputsV0,
) -> (
    OmenaQueryBridgeExternalSifResolutionV0,
    Vec<OmenaQueryStyleSourceInputV0>,
) {
    let mut state = BridgeExternalSifResolutionState::new(supplied, inputs, None);
    state.local_view = SourceStyleViewV0::live(styles.iter().map(|s| s.style_path.as_str()));
    let disk = &inputs.disk_style_path_identities;
    // Keep the same original live inventory and disk evidence for every
    // importer. Newly discovered CSS files are not new overlays, nor can
    // they change precedence for a sibling in this snapshot.
    let available = styles
        .iter()
        .map(|s| s.style_path.as_str())
        .collect::<BTreeSet<_>>();
    // Capture this exact inventory once. No canonicalization for a Sass-only
    // closure or an empty disk inventory, and never a new index per edge.
    let index = std::cell::LazyCell::new(|| {
        build_omena_resolver_style_module_confirmation_identity_index(&available, disk)
    });
    let mut css = SelectedCssInputs {
        available: &available,
        disk: disk.iter().map(|d| (d.style_path.as_str(), d)).collect(),
        index: &index,
        requested: BTreeSet::new(),
    };
    // An explicit interface takes precedence over Sass document promotion.
    // It has no authority over unrelated CSS Modules edges.
    if supplied.is_empty()
        && inputs
            .sass_load_paths
            .as_ref()
            .is_some_and(|roots| !roots.is_empty())
    {
        state.local_sass = Some(SelectedSassInputs::new(inputs));
    }
    let mut seen = styles
        .iter()
        .map(|s| style_source_path_as_file_uri(&s.style_path))
        .collect::<BTreeSet<_>>();
    let mut extra = Vec::new();
    let mut unread = 0;
    loop {
        let batch = if extra.is_empty() {
            styles
        } else {
            &extra[unread..]
        };
        state.visit_documents(batch, Some(&mut css));
        unread = extra.len();
        // Each selected document becomes an importer in its own right.
        // Reuse admitted Sass bytes and verify CSS stat identities at read.
        // Traversal is bounded by the original disk inventory and admitted
        // artifacts. A cycle, diamond, or failed probe never rereads a path.
        if let Some(local) = state.local_sass.as_mut() {
            for (url, style_source) in std::mem::take(&mut local.pending) {
                if seen.insert(url.clone())
                    && let Some(path) = omena_resolver::file_uri::file_uri_to_path(&url)
                {
                    extra.push(OmenaQueryStyleSourceInputV0 {
                        style_path: path.to_string_lossy().into_owned(),
                        style_source,
                    });
                }
            }
        }
        for path in std::mem::take(&mut css.requested) {
            if let Some(identity) = css.disk.remove(path.as_str())
                && seen.insert(style_source_path_as_file_uri(&path))
                && let Some(source) = omena_bridge::read_selected_style_source(identity)
            {
                extra.push(OmenaQueryStyleSourceInputV0 {
                    style_path: path,
                    style_source: source,
                });
            }
        }
        if extra.len() == unread {
            break;
        }
    }
    extra.sort_by(|a, b| a.style_path.cmp(&b.style_path));
    (state.into_resolution().resolution, extra)
}

pub fn resolve_omena_query_bridge_external_sifs_for_seed_pairs(
    seeds: impl Iterator<Item = (String, String)>,
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryBridgeExternalSifResolutionV0 {
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_trust(
        seeds,
        existing_external_sifs,
        resolution_inputs,
    )
    .resolution
}

pub fn resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_trust(
    seeds: impl Iterator<Item = (String, String)>,
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_optional_cache_storage(
        seeds,
        existing_external_sifs,
        resolution_inputs,
        None,
    )
}

pub fn resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage(
    seeds: impl Iterator<Item = (String, String)>,
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    cache_storage: &omena_bridge::OmenaBridgeExternalSifStorageV0,
) -> OmenaQueryBridgeExternalSifResolutionV0 {
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage_and_trust(
        seeds,
        existing_external_sifs,
        resolution_inputs,
        cache_storage,
    )
    .resolution
}

pub fn resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage_and_trust(
    seeds: impl Iterator<Item = (String, String)>,
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    cache_storage: &omena_bridge::OmenaBridgeExternalSifStorageV0,
) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_optional_cache_storage(
        seeds,
        existing_external_sifs,
        resolution_inputs,
        Some(cache_storage),
    )
}

fn resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_optional_cache_storage(
    seeds: impl Iterator<Item = (String, String)>,
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    cache_storage: Option<&omena_bridge::OmenaBridgeExternalSifStorageV0>,
) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
    let mut state = BridgeExternalSifResolutionState::new(
        existing_external_sifs,
        resolution_inputs,
        cache_storage,
    );

    for (verbatim_source, resolved_url) in seeds {
        state.enqueue_alias(verbatim_source, resolved_url, None);
    }
    state.resolve_transitive();

    state.into_resolution()
}

#[derive(Clone)]
enum BridgeReusableSif {
    Supplied(Box<omena_sif::OmenaSifV1>),
    Admitted(Box<omena_bridge::OmenaBridgeExternalSifWithTrustV1>),
}

fn query_trust_from_bridge(
    result: &omena_bridge::OmenaBridgeExternalSifWithTrustV1,
) -> OmenaQueryExternalSifTrustV1 {
    OmenaQueryExternalSifTrustV1 {
        canonical_url: result.sif.canonical_url.clone(),
        trust_tier: result.trust_envelope.trust_tier,
        trust_source: match result.trust_source {
            omena_bridge::OmenaBridgeExternalSifTrustSourceV1::RecordedVerdict => {
                OmenaQueryExternalSifTrustSourceV1::RecordedVerdict
            }
            omena_bridge::OmenaBridgeExternalSifTrustSourceV1::UnsignedLegacy => {
                OmenaQueryExternalSifTrustSourceV1::UnsignedLegacy
            }
        },
    }
}

struct SelectedCssInputs<'a> {
    available: &'a BTreeSet<&'a str>,
    disk: BTreeMap<&'a str, &'a OmenaQueryStyleModuleDiskCandidateIdentityV0>,
    index: &'a dyn std::ops::Deref<Target = OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    requested: BTreeSet<String>,
}

impl SelectedCssInputs<'_> {
    fn request(
        &mut self,
        importer: &str,
        specifier: &str,
        inputs: &OmenaQueryStyleResolutionInputsV0,
    ) {
        if self.disk.is_empty() {
            return;
        }
        if let Some(path) =
            crate::style::resolve_style_module_source_with_resolution_inputs_and_identity_index(
                importer,
                specifier,
                self.available,
                &inputs.package_manifests,
                inputs,
                Some(self.index.deref()),
            )
            && self.disk.contains_key(path.as_str())
            && !self.available.contains(path.as_str())
        {
            self.requested.insert(path);
        }
    }
}

struct SelectedSassInputs {
    roots: Vec<std::path::PathBuf>,
    physical_roots: Vec<std::path::PathBuf>,
    selected: BTreeSet<String>,
    pending: BTreeMap<String, String>,
}

impl SelectedSassInputs {
    fn new(inputs: &OmenaQueryStyleResolutionInputsV0) -> Self {
        let roots = inputs
            .sass_load_paths
            .iter()
            .flatten()
            .filter_map(|r| {
                let path = omena_resolver::file_uri::file_uri_to_path(r)
                    .unwrap_or_else(|| std::path::PathBuf::from(r));
                path.is_absolute()
                    .then(|| omena_resolver::file_uri::normalize_path_lexical(path))
            })
            .collect::<Vec<_>>();
        let physical_roots = roots
            .iter()
            .cloned()
            .map(omena_resolver::file_uri::normalize_path)
            .collect();
        Self {
            roots,
            physical_roots,
            selected: Default::default(),
            pending: Default::default(),
        }
    }

    fn select(&mut self, lexical: Option<&str>, selection: &omena_resolver::SassResolutionV0) {
        let route = &selection.resolution;
        let (Some(probe), Some(target)) = (lexical, route.resolved_style_path.as_deref()) else {
            return;
        };
        // A linked package may physically live outside the configured root.
        // Use only the resolver's unique winner, never an attempted candidate
        // or a package alias as authority for sibling reads.
        let linked = matches!(
            route.resolution_kind,
            "loadPathStyleModule"
                | "relativeStyleModule"
                | "bundlerPathStyleModule"
                | "tsconfigPathStyleModule"
        ) && self
            .roots
            .iter()
            .any(|r| std::path::Path::new(probe).starts_with(r));
        if linked
            || self
                .physical_roots
                .iter()
                .any(|r| std::path::Path::new(target).starts_with(r))
        {
            self.selected.insert(style_source_path_as_file_uri(target));
        }
    }
}

struct BridgeExternalSifResolutionState<'a> {
    resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
    cache_storage: Option<&'a omena_bridge::OmenaBridgeExternalSifStorageV0>,
    local_sass: Option<SelectedSassInputs>,
    local_view: SourceStyleViewV0,
    emitted_keys: BTreeSet<String>,
    generated_by_resolved_url: BTreeMap<(String, Option<String>), BridgeReusableSif>,
    bridge_urls: BTreeSet<String>,
    route_manifests: std::cell::OnceCell<Vec<OmenaResolverStylePackageManifestV0>>,
    external_sifs: Vec<OmenaQueryExternalSifInputV0>,
    // This compatibility report lists each generated physical artifact.
    // The admission edges carry the full importer and directive authority.
    trust_records: BTreeMap<(String, String), OmenaQueryExternalSifTrustV1>,
    worklist: VecDeque<(Option<String>, String, omena_sif::OmenaSifV1)>,
    traversed: BTreeSet<(Option<String>, String, String)>,
    resolution_edges: BTreeSet<OmenaQueryExternalSifResolutionEdgeV0>,
    generation_count: usize,
}

impl<'a> BridgeExternalSifResolutionState<'a> {
    fn new(
        existing_external_sifs: &[OmenaQueryExternalSifInputV0],
        resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
        cache_storage: Option<&'a omena_bridge::OmenaBridgeExternalSifStorageV0>,
    ) -> Self {
        Self {
            resolution_inputs,
            cache_storage,
            local_sass: None,
            local_view: SourceStyleViewV0::default(),
            emitted_keys: existing_external_sifs
                .iter()
                .flat_map(|input| [input.canonical_url.clone(), input.sif.canonical_url.clone()])
                .collect(),
            generated_by_resolved_url: existing_external_sifs
                .iter()
                .filter(|input| input.sif.canonical_url.starts_with("file://"))
                .map(|input| {
                    (
                        (input.sif.canonical_url.clone(), None),
                        BridgeReusableSif::Supplied(Box::new(input.sif.clone())),
                    )
                })
                .collect(),
            bridge_urls: BTreeSet::new(),
            route_manifests: Default::default(),
            external_sifs: Vec::new(),
            trust_records: BTreeMap::new(),
            worklist: VecDeque::new(),
            traversed: BTreeSet::new(),
            resolution_edges: BTreeSet::new(),
            generation_count: 0,
        }
    }

    fn visit_sources(&mut self, style_sources: &[OmenaQueryStyleSourceInputV0]) {
        self.visit_documents(style_sources, None);
    }
    fn visit_documents(
        &mut self,
        style_sources: &[OmenaQueryStyleSourceInputV0],
        mut css: Option<&mut SelectedCssInputs<'_>>,
    ) {
        let inputs = self.resolution_inputs;
        for source in style_sources {
            let dialect = crate::style::omena_parser_dialect_for_style_path(&source.style_path);
            let facts = crate::style::collect_omena_query_omena_parser_style_facts_raw(
                &source.style_source,
                dialect,
            );
            if let Some(selected) = css.as_deref_mut() {
                for specifier in facts
                    .css_module_composes_edges
                    .into_iter()
                    .filter_map(|e| e.import_source)
                    .chain(
                        facts
                            .css_module_value_import_edges
                            .into_iter()
                            .map(|e| e.import_source),
                    )
                    .chain(facts.icss_import_edges.into_iter().map(|e| e.import_source))
                {
                    selected.request(&source.style_path, &specifier, inputs);
                }
            }
            let base = style_source_path_as_file_uri(&source.style_path);
            for (specifier, directive) in
                readable_sass_edges(&source.style_source, facts.sass_module_edges)
            {
                let Some(resolved_url) = self.observe_url(&base, &specifier, directive) else {
                    continue;
                };
                self.enqueue_alias(
                    specifier.clone(),
                    resolved_url,
                    Some((
                        OmenaQueryExternalSifImportOriginV0::Document {
                            style_path: source.style_path.clone(),
                        },
                        specifier,
                        directive,
                    )),
                );
            }
        }
        self.resolve_transitive();
    }

    fn into_resolution(self) -> OmenaQueryBridgeExternalSifTrustedResolutionV1 {
        let resolution_edges = self.resolution_edges.into_iter().collect::<Vec<_>>();
        let mut external_sifs = self.external_sifs;
        for input in &mut external_sifs {
            if let Ok(hash) = omena_sif::compute_omena_sif_artifact_hash_v1(&input.sif) {
                input.admitted_resolution_edges = resolution_edges
                    .iter()
                    .filter(|edge| {
                        edge.sif_canonical_url == input.sif.canonical_url
                            && edge.sif_artifact_hash == hash.as_str()
                    })
                    .cloned()
                    .collect();
            }
        }
        OmenaQueryBridgeExternalSifTrustedResolutionV1 {
            resolution_edges,
            resolution: OmenaQueryBridgeExternalSifResolutionV0 {
                external_sifs,
                bridge_urls: self.bridge_urls.into_iter().collect(),
                generation_count: self.generation_count,
            },
            trust_records: self.trust_records.into_values().collect(),
        }
    }

    fn resolve_transitive(&mut self) {
        while let Some((initiating_document, backing_url, sif)) = self.worklist.pop_front() {
            let Ok(artifact_hash) = omena_sif::compute_omena_sif_artifact_hash_v1(&sif) else {
                continue;
            };
            let artifact_hash = artifact_hash.as_str().to_string();
            if !self.traversed.insert((
                initiating_document.clone(),
                backing_url.clone(),
                artifact_hash.clone(),
            )) {
                continue;
            }
            let origin = OmenaQueryExternalSifImportOriginV0::Sif {
                initiating_document,
                resolved_style_url: backing_url.clone(),
                artifact_hash,
            };
            for (specifier, kind) in sif.dependency_specifiers() {
                if !bridge_external_sif_specifier_is_readable(specifier) {
                    continue;
                }
                let directive = sif_directive(kind);
                let Some(child_url) = self.observe_url(&backing_url, specifier, directive) else {
                    continue;
                };
                let alias_key = if specifier.starts_with('.') || specifier.starts_with("file://") {
                    child_url.clone()
                } else {
                    specifier.clone()
                };
                self.enqueue_alias(
                    alias_key,
                    child_url,
                    Some((origin.clone(), specifier.clone(), directive)),
                );
            }
        }
    }

    /// Both a direct import and a forwarded SIF can change when an
    /// earlier candidate appears. Attempted paths only drive invalidation.
    /// They cannot admit a SIF, alias, trust record or diagnostic.
    fn observe_url(
        &mut self,
        base: &str,
        specifier: &str,
        directive: SassDirectiveV0,
    ) -> Option<String> {
        if specifier.starts_with("file://") {
            return Some(specifier.to_owned());
        }
        let inputs = self.resolution_inputs;
        let manifests = self
            .route_manifests
            .get_or_init(|| resolver_manifests(&inputs.package_manifests));
        let (route, probe) = inputs.sass_resolver(manifests).resolve_selected_candidate(
            base,
            specifier,
            directive,
            &self.local_view,
        );
        if let Some(local) = self.local_sass.as_mut() {
            local.select(probe.as_deref(), &route);
        }
        let observed = OmenaQueryStyleResolutionInputsV0::host_observation(base, route);
        self.bridge_urls.extend(observed.candidates);
        observed.target.filter(|uri| uri.starts_with("file://"))
    }

    fn record_target(
        &mut self,
        resolved_url: &str,
        sif: &omena_sif::OmenaSifV1,
        trust: Option<OmenaQueryExternalSifTrustV1>,
        origin: Option<(OmenaQueryExternalSifImportOriginV0, String, SassDirectiveV0)>,
    ) {
        // For native SIFs this URL is returned by the actual bridge read after
        // URI decoding/path normalization. Package canonical overrides retain
        // the resolver-confirmed physical entry separately.
        let resolved_url = if sif.canonical_url.starts_with("file://") {
            sif.canonical_url.as_str()
        } else {
            resolved_url
        };
        let initiating_document = origin
            .as_ref()
            .and_then(|(origin, _, _)| origin.initiating_document())
            .map(ToOwned::to_owned);
        if let (Some((importer, specifier, directive)), Some(trust)) = (origin, trust)
            && let Ok(hash) = omena_sif::compute_omena_sif_artifact_hash_v1(sif)
        {
            self.resolution_edges
                .insert(OmenaQueryExternalSifResolutionEdgeV0 {
                    importer,
                    specifier,
                    directive,
                    resolved_style_url: resolved_url.to_string(),
                    sif_canonical_url: sif.canonical_url.clone(),
                    sif_artifact_hash: hash.as_str().to_string(),
                    trust,
                });
        }
        self.worklist
            .push_back((initiating_document, resolved_url.to_string(), sif.clone()));
    }

    fn enqueue_alias(
        &mut self,
        alias_key: String,
        resolved_url: String,
        origin: Option<(OmenaQueryExternalSifImportOriginV0, String, SassDirectiveV0)>,
    ) {
        self.bridge_urls.insert(alias_key.clone());
        self.bridge_urls.insert(resolved_url.clone());
        // A buffer is itself a seed. Traversing its disk copy as well could
        // introduce obsolete transitive edges even if its own text is deduped.
        if omena_resolver::file_uri::file_uri_to_path(&resolved_url)
            .is_some_and(|path| self.local_view.owns_candidate(&path.to_string_lossy()))
        {
            return;
        }
        // The package override changes actual SIF bytes, so it is part of this
        // invocation's reuse key. The underlying bridge cache remains the owner.
        let target_key = (
            resolved_url.clone(),
            alias_key.starts_with("pkg:").then(|| alias_key.clone()),
        );
        if let Some(cached) = self.generated_by_resolved_url.get(&target_key).cloned() {
            let reusable = match cached {
                BridgeReusableSif::Admitted(result) => {
                    let trust = query_trust_from_bridge(&result);
                    Some((result.sif, Some(trust)))
                }
                BridgeReusableSif::Supplied(sif) if origin.is_none() => Some((*sif, None)),
                // A supplied legacy artifact has no current-context verdict.
                // Contextual admission must obtain the actual bridge result.
                BridgeReusableSif::Supplied(_) => None,
            };
            if let Some((sif, trust)) = reusable {
                self.record_target(&resolved_url, &sif, trust, origin);
                if self.emitted_keys.insert(alias_key.clone()) {
                    self.external_sifs.push(OmenaQueryExternalSifInputV0 {
                        admitted_resolution_edges: Vec::new(),
                        canonical_url: alias_key,
                        sif,
                    });
                }
                return;
            }
        }
        let cache_context = omena_bridge::OmenaBridgeExternalSifCacheContextV0 {
            freshness_fingerprint: self
                .resolution_inputs
                .external_sif_cache_fingerprint
                .clone(),
        };
        let Ok((result, source)) = omena_bridge::read_omena_bridge_sif_with_admitted_source(
            &resolved_url,
            alias_key.starts_with("pkg:").then_some(alias_key.as_str()),
            &cache_context,
            self.cache_storage,
        ) else {
            return;
        };
        if let Some(local) = self.local_sass.as_mut()
            && local.selected.contains(&resolved_url)
            && result.sif.canonical_url == resolved_url
        {
            local.pending.entry(resolved_url.clone()).or_insert(source);
        }
        let trust = query_trust_from_bridge(&result);
        let sif = result.sif.clone();
        self.trust_records.insert(
            (sif.canonical_url.clone(), resolved_url.clone()),
            trust.clone(),
        );
        self.generation_count = self.generation_count.saturating_add(1);
        // The bridge canonicalizes physical paths (including symlinks). Reuse
        // that identity when a transitive edge returns to the same native SIF.
        // Package overrides remain separate because they change artifact bytes.
        let Self {
            generated_by_resolved_url,
            emitted_keys,
            ..
        } = self;
        if sif.canonical_url.starts_with("file://") && target_key.1.is_none() {
            generated_by_resolved_url.insert(
                (sif.canonical_url.clone(), None),
                BridgeReusableSif::Admitted(Box::new(result.clone())),
            );
        }
        generated_by_resolved_url.insert(target_key, BridgeReusableSif::Admitted(Box::new(result)));
        emitted_keys.insert(alias_key.clone());
        self.emitted_keys.insert(sif.canonical_url.clone());
        self.bridge_urls.insert(sif.canonical_url.clone());
        self.record_target(&resolved_url, &sif, Some(trust), origin);
        self.external_sifs.push(OmenaQueryExternalSifInputV0 {
            admitted_resolution_edges: Vec::new(),
            canonical_url: alias_key,
            sif,
        });
    }
}

pub(crate) fn sif_directive(kind: omena_sif::OmenaSifSourceRequirementKindV1) -> SassDirectiveV0 {
    if kind == omena_sif::OmenaSifSourceRequirementKindV1::Import {
        SassDirectiveV0::LegacyImport
    } else {
        SassDirectiveV0::Module
    }
}

pub(crate) fn sass_directive(edge_kind: &str) -> SassDirectiveV0 {
    if edge_kind == "sassImport" {
        SassDirectiveV0::LegacyImport
    } else {
        SassDirectiveV0::Module
    }
}

pub(crate) fn sif_requests(
    source: &OmenaQueryStyleSourceInputV0,
) -> impl Iterator<Item = (String, SassDirectiveV0)> + '_ {
    let dialect = crate::style::omena_parser_dialect_for_style_path(&source.style_path);
    let facts = crate::style::collect_omena_query_omena_parser_style_facts_raw(
        &source.style_source,
        dialect,
    );
    readable_sass_edges(&source.style_source, facts.sass_module_edges)
}

fn readable_sass_edges(
    text: &str,
    edges: Vec<omena_parser::ParsedSassModuleEdgeFact>,
) -> impl Iterator<Item = (String, SassDirectiveV0)> + '_ {
    crate::style::sass_source_edges(edges)
        .into_iter()
        .filter(move |edge| {
            bridge_external_sif_specifier_is_readable(&edge.source)
                && !edge.is_plain_css_import(text)
        })
        .map(|edge| (edge.source, sass_directive(edge.kind)))
}

pub(crate) fn bridge_external_sif_specifier_is_readable(specifier: &str) -> bool {
    !specifier.starts_with("sass:")
        && !specifier.starts_with("http://")
        && !specifier.starts_with("https://")
}

fn style_source_path_as_file_uri(path: &str) -> String {
    if path.starts_with("file://") {
        return path.to_string();
    }
    omena_resolver::file_uri::path_to_file_uri_from_normalized_path(std::path::Path::new(path))
}

pub fn summarize_omena_query_source_syntax_index(
    source: &str,
    style_import_resolutions: Vec<OmenaQuerySourceStyleImportResolutionV0>,
) -> OmenaQuerySourceSyntaxIndexV0 {
    omena_bridge::summarize_omena_bridge_source_syntax_index(source, style_import_resolutions)
}

pub fn summarize_omena_query_source_syntax_index_with_type_fact_attempts(
    source: &str,
    style_import_resolutions: Vec<OmenaQuerySourceStyleImportResolutionV0>,
) -> OmenaQuerySourceSyntaxIndexWithTypeFactAttemptsV0 {
    omena_bridge::summarize_omena_bridge_source_syntax_index_with_type_fact_attempts(
        source,
        style_import_resolutions,
    )
}

pub fn summarize_omena_query_source_syntax_index_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    style_import_resolutions: Vec<OmenaQuerySourceStyleImportResolutionV0>,
) -> OmenaQuerySourceSyntaxIndexV0 {
    omena_bridge::summarize_omena_bridge_source_syntax_index_for_source_language(
        source_path,
        source,
        source_language,
        style_import_resolutions,
    )
}

pub fn summarize_omena_query_source_syntax_index_for_source_language_with_type_fact_attempts(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    style_import_resolutions: Vec<OmenaQuerySourceStyleImportResolutionV0>,
) -> OmenaQuerySourceSyntaxIndexWithTypeFactAttemptsV0 {
    omena_bridge::summarize_omena_bridge_source_syntax_index_for_source_language_with_type_fact_attempts(
        source_path,
        source,
        source_language,
        style_import_resolutions,
    )
}

pub fn summarize_omena_query_source_binding_index(
    source: &str,
    style_import_resolutions: Vec<OmenaQuerySourceStyleImportResolutionV0>,
) -> OmenaQuerySourceBindingIndexV0 {
    omena_bridge::summarize_omena_bridge_source_binding_index(source, style_import_resolutions)
}

pub fn summarize_omena_query_source_binding_index_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    style_import_resolutions: Vec<OmenaQuerySourceStyleImportResolutionV0>,
) -> OmenaQuerySourceBindingIndexV0 {
    omena_bridge::summarize_omena_bridge_source_binding_index_for_source_language(
        source_path,
        source,
        source_language,
        style_import_resolutions,
    )
}

pub fn summarize_omena_query_source_control_flow_graph_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<crate::OmenaQuerySourceControlFlowGraphCaptureV0> {
    omena_bridge::summarize_omena_bridge_source_control_flow_graph_for_source_language(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQuerySourcePrecisionReferenceV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub source_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_language: Option<String>,
    pub variable_name: String,
    pub reference_byte_offset: usize,
    pub resolved_tier: &'static str,
    pub resolved_value: AbstractClassValueV0,
    pub precision: OmenaQueryAnalysisPrecisionV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_cause: Option<&'static str>,
}

pub fn resolve_omena_query_source_precision_for_source(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
) -> OmenaQuerySourcePrecisionReferenceV0 {
    let (facts, top_cause) = omena_bridge::resolve_source_value_v0(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
    )
    .unwrap_or((None, Some("noFlowCapture")));
    let is_complete = top_cause.is_none();
    let precision = source_diagnostic_precision(
        ValueDomainPrecisionV1::ClassValueResolution,
        FlowPrecisionV1::SourceControlFlow,
        ContextPrecisionV1::SameFile,
        usize::from(!is_complete),
        is_complete,
    );
    let resolved_value = facts
        .map(|facts| {
            abstract_class_value_from_facts(&ExternalStringTypeFactsV0 {
                kind: facts.kind,
                constraint_kind: facts.constraint_kind,
                values: facts.values,
                prefix: facts.prefix,
                suffix: facts.suffix,
                min_len: facts.min_len,
                max_len: facts.max_len,
                char_must: facts.char_must,
                char_may: facts.char_may,
                may_include_other_chars: facts.may_include_other_chars,
            })
        })
        .unwrap_or_else(top_class_value);
    source_precision_reference(
        source_path,
        source_language,
        variable_name,
        reference_byte_offset,
        resolved_value,
        precision,
        top_cause,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryClassSitePlaneV0 {
    Cfg,
    TypeFact,
    Joined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryClassSiteUnknownCauseV0 {
    SiteNotEnumerated,
    SourceValueUnavailable,
    NonFiniteRawLanguage,
    TypeFactNotProvided,
    TypeFactRefused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryClassSiteTypeFactInputV0 {
    pub site_byte_span: ParserByteSpanV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<StringTypeFactsV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal_cause: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryClassSiteTokenProvenanceV0 {
    pub token: OmenaQueryCanonicalClassTokenV0,
    pub must: bool,
    pub may: bool,
    pub planes: Vec<OmenaQueryClassSitePlaneV0>,
    pub boundary_provenance: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guard_conditions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OmenaQueryCanonicalClassTokenV0(CanonicalClassKeyV0);

impl OmenaQueryCanonicalClassTokenV0 {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl Serialize for OmenaQueryCanonicalClassTokenV0 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryClassSiteValueV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub source_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_language: Option<String>,
    pub attribute_name: String,
    pub site_byte_span: ParserByteSpanV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_byte_span: Option<ParserByteSpanV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_value: Option<String>,
    pub target_style_uris: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordered_word: Option<OrderedTokenWordV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support: Option<TokenSupportV0>,
    pub token_provenance: Vec<OmenaQueryClassSiteTokenProvenanceV0>,
    pub contributing_planes: Vec<OmenaQueryClassSitePlaneV0>,
    pub precision_tier: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown_cause: Option<OmenaQueryClassSiteUnknownCauseV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_fact_cause: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClassSitePlaneProjectionV0 {
    ordered_word: Option<OrderedTokenWordV0>,
    support: TokenSupportV0,
    precision_tier: &'static str,
}

pub fn resolve_omena_query_class_site_values_for_source(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
) -> Vec<OmenaQueryClassSiteValueV0> {
    resolve_omena_query_class_site_values_for_source_with_type_facts(
        source_path,
        source,
        source_language,
        &[],
    )
}

pub fn resolve_omena_query_class_site_values_for_source_with_type_facts(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    type_facts: &[OmenaQueryClassSiteTypeFactInputV0],
) -> Vec<OmenaQueryClassSiteValueV0> {
    let imports = summarize_omena_query_source_import_declarations_for_source_language(
        source_path,
        source,
        source_language,
    );
    let base_document_uri = style_source_path_as_file_uri(source_path);
    let style_import_resolutions = imports
        .imports
        .iter()
        .filter(|import| source_specifier_is_style_module(&import.specifier))
        .filter_map(|import| {
            resolve_omena_query_style_uri_for_specifier(&base_document_uri, None, &import.specifier)
                .map(|style_uri| import.style_resolution(style_uri.as_str()))
        })
        .collect::<Vec<_>>();
    let binding_index = summarize_omena_query_source_binding_index_for_source_language(
        source_path,
        source,
        source_language,
        style_import_resolutions,
    );
    binding_index
        .class_attribute_sites
        .iter()
        .map(|site| {
            let mut matches = type_facts
                .iter()
                .filter(|fact| fact.site_byte_span == site.site_byte_span);
            let first = matches.next();
            let conflict = OmenaQueryClassSiteTypeFactInputV0 {
                site_byte_span: site.site_byte_span,
                facts: None,
                refusal_cause: Some("duplicateSiteFacts".to_owned()),
            };
            let type_fact = if matches.next().is_some() {
                Some(&conflict)
            } else {
                first
            };
            class_site_value_from_binding_fact(
                source_path,
                source,
                source_language,
                site,
                type_fact,
            )
        })
        .collect()
}

pub fn resolve_omena_query_class_site_value_for_source(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    site_byte_span: ParserByteSpanV0,
) -> Option<OmenaQueryClassSiteValueV0> {
    resolve_omena_query_class_site_values_for_source(source_path, source, source_language)
        .into_iter()
        .find(|site| site.site_byte_span == site_byte_span)
}

pub fn build_omena_query_guarded_token_map_for_site(
    site: &OmenaQueryClassSiteValueV0,
) -> Result<GuardedTokenMapV0, FirstWitnessErrorV0> {
    let mut tokens = Vec::new();
    for provenance in &site.token_provenance {
        let token = GuardedTokenLanguageV0::concrete(provenance.token.as_str());
        let observers = TokenObserverProjectionV0::exact(&token);
        if provenance.must || provenance.guard_conditions.is_empty() {
            // Lack of a source-level predicate does not mean an unconditional
            // occurrence. Give an uncorrelated alternative a fresh atom.
            let guards = if provenance.must {
                vec![]
            } else {
                vec![GuardAtomV0 {
                    atom: format!("\0possible:{}:{}", site.site_byte_span.start, token.label()),
                    polarity: true,
                }]
            };
            tokens.push(GuardedTokenInputV0 {
                token,
                guards,
                observers,
            });
            continue;
        }
        tokens.extend(
            provenance
                .guard_conditions
                .iter()
                .map(|condition| GuardedTokenInputV0 {
                    token: token.clone(),
                    guards: vec![guard_atom_from_source_condition(condition)],
                    observers: observers.clone(),
                }),
        );
    }
    if tokens.is_empty()
        && let Some(raw_language) = site
            .raw_value
            .as_ref()
            .filter(|raw| raw.starts_with('`') && raw.contains("${"))
    {
        let token = GuardedTokenLanguageV0::symbolic(raw_language.clone());
        tokens.push(GuardedTokenInputV0 {
            observers: TokenObserverProjectionV0::exact(&token),
            token,
            guards: Vec::new(),
        });
    }
    GuardedTokenMapV0::build(GuardedTokenMapInputV0 {
        tokens,
        site_usage_guards: Vec::new(),
    })
}

fn guard_atom_from_source_condition(condition: &str) -> GuardAtomV0 {
    let condition = condition.trim();
    let negated = condition
        .strip_prefix("!(")
        .and_then(|condition| condition.strip_suffix(')'));
    GuardAtomV0 {
        atom: negated.unwrap_or(condition).trim().to_string(),
        polarity: negated.is_none(),
    }
}

fn class_site_value_from_binding_fact(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    site: &crate::OmenaQuerySourceClassAttributeSiteFactV0,
    type_fact: Option<&OmenaQueryClassSiteTypeFactInputV0>,
) -> OmenaQueryClassSiteValueV0 {
    let cfg_projection = site
        .source_facts
        .as_ref()
        .and_then(|facts| class_site_projection_from_values(facts.values.as_deref()));
    let type_projection = type_fact
        .filter(|input| input.refusal_cause.is_none())
        .and_then(|input| input.facts.as_ref())
        .filter(|facts| match facts.kind.as_str() {
            "exact" => facts.values.as_ref().is_some_and(|v| v.len() == 1),
            "finiteSet" => true,
            _ => false,
        })
        .and_then(|facts| class_site_projection_from_values(facts.values.as_deref()));

    let mut must = BTreeSet::new();
    let mut may = BTreeSet::new();
    let mut contributing_planes = Vec::new();
    for (plane, projection) in [
        (OmenaQueryClassSitePlaneV0::Cfg, cfg_projection.as_ref()),
        (
            OmenaQueryClassSitePlaneV0::TypeFact,
            type_projection.as_ref(),
        ),
    ] {
        if let Some(projection) = projection {
            if contributing_planes.is_empty() {
                must.extend(projection.support.must().iter().cloned());
            } else {
                must.retain(|token| projection.support.must().contains(token));
            }
            contributing_planes.push(plane);
            may.extend(projection.support.may().iter().cloned());
        }
    }
    let mut guard_conditions_by_token = BTreeMap::<CanonicalClassKeyV0, Vec<String>>::new();
    for guarded in &site.guarded_tokens {
        if let DomClassTokenizationV0::Known { word, .. } =
            tokenize_dom_class_attribute_v0(Some(&guarded.token))
        {
            for token in word.tokens() {
                may.insert(token.clone());
                guard_conditions_by_token
                    .entry(token.clone())
                    .or_default()
                    .push(guarded.condition.clone());
            }
        }
    }
    if !site.guarded_tokens.is_empty()
        && !contributing_planes.contains(&OmenaQueryClassSitePlaneV0::Cfg)
    {
        contributing_planes.push(OmenaQueryClassSitePlaneV0::Cfg);
    }
    if contributing_planes.contains(&OmenaQueryClassSitePlaneV0::Cfg)
        && contributing_planes.contains(&OmenaQueryClassSitePlaneV0::TypeFact)
    {
        contributing_planes.push(OmenaQueryClassSitePlaneV0::Joined);
    }
    let support = (!may.is_empty())
        .then(|| TokenSupportV0::new(must.iter().cloned(), may.iter().cloned()))
        .flatten();
    let ordered_word = match (cfg_projection.as_ref(), type_projection.as_ref()) {
        (Some(cfg), Some(type_fact)) if cfg.ordered_word == type_fact.ordered_word => {
            cfg.ordered_word.clone()
        }
        (Some(cfg), None) => cfg.ordered_word.clone(),
        (None, Some(type_fact)) => type_fact.ordered_word.clone(),
        (Some(_), Some(_)) => None,
        (None, None) => site.ordered_word.clone(),
    };
    let mut token_provenance = may
        .iter()
        .map(|token| {
            let mut planes = [
                (OmenaQueryClassSitePlaneV0::Cfg, cfg_projection.as_ref()),
                (
                    OmenaQueryClassSitePlaneV0::TypeFact,
                    type_projection.as_ref(),
                ),
            ]
            .into_iter()
            .filter_map(|(plane, projection)| {
                projection
                    .is_some_and(|projection| projection.support.may().contains(token))
                    .then_some(plane)
            })
            .collect::<Vec<_>>();
            if guard_conditions_by_token.contains_key(token)
                && !planes.contains(&OmenaQueryClassSitePlaneV0::Cfg)
            {
                planes.push(OmenaQueryClassSitePlaneV0::Cfg);
            }
            if planes.contains(&OmenaQueryClassSitePlaneV0::Cfg)
                && planes.contains(&OmenaQueryClassSitePlaneV0::TypeFact)
            {
                planes.push(OmenaQueryClassSitePlaneV0::Joined);
            }
            let mut boundary_provenance = Vec::new();
            if planes.contains(&OmenaQueryClassSitePlaneV0::Cfg) {
                boundary_provenance.push(class_boundary_effect_label(site.boundary_effect));
            }
            if guard_conditions_by_token.contains_key(token) {
                boundary_provenance.push("guardedClassToken".to_string());
            }
            OmenaQueryClassSiteTokenProvenanceV0 {
                token: OmenaQueryCanonicalClassTokenV0(token.clone()),
                must: must.contains(token),
                may: true,
                planes,
                boundary_provenance,
                guard_conditions: guard_conditions_by_token
                    .get(token)
                    .cloned()
                    .unwrap_or_default(),
            }
        })
        .collect::<Vec<_>>();
    token_provenance.sort_by(|left, right| left.token.cmp(&right.token));

    let precision_tier = if cfg_projection
        .as_ref()
        .zip(type_projection.as_ref())
        .is_some_and(|(cfg, provider)| cfg != provider)
    {
        "finiteSet"
    } else {
        cfg_projection
            .as_ref()
            .map(|projection| projection.precision_tier)
            .or_else(|| {
                type_projection
                    .as_ref()
                    .map(|projection| projection.precision_tier)
            })
            .or_else(|| (!site.guarded_tokens.is_empty()).then_some("finiteSet"))
            .unwrap_or("top")
    };
    let unknown_cause = if support.is_some() && !may.is_empty() {
        None
    } else if site.source_facts.is_some()
        || type_fact.and_then(|input| input.facts.as_ref()).is_some()
    {
        Some(OmenaQueryClassSiteUnknownCauseV0::NonFiniteRawLanguage)
    } else {
        Some(OmenaQueryClassSiteUnknownCauseV0::SourceValueUnavailable)
    };
    let type_fact_cause = match type_fact {
        None => Some("typeFactNotProvided".to_string()),
        Some(input) if type_projection.is_none() => Some(
            input
                .refusal_cause
                .clone()
                .unwrap_or_else(|| "typeFactRefused".to_string()),
        ),
        Some(_) => None,
    };

    OmenaQueryClassSiteValueV0 {
        schema_version: "0",
        product: "omena-query.class-site-value",
        source_path: source_path.to_string(),
        source_language: source_language.map(str::to_string),
        attribute_name: site.attribute_name.clone(),
        site_byte_span: site.site_byte_span,
        value_byte_span: site.value_byte_span,
        raw_value: site
            .value_byte_span
            .and_then(|span| source.get(span.start..span.end))
            .map(str::to_string),
        target_style_uris: site.target_style_uris.clone(),
        ordered_word,
        support,
        token_provenance,
        contributing_planes,
        precision_tier,
        unknown_cause,
        type_fact_cause,
    }
}

fn class_site_projection_from_values(
    values: Option<&[String]>,
) -> Option<ClassSitePlaneProjectionV0> {
    let values = values?;
    if values.is_empty() {
        return None;
    }
    let mut words = Vec::with_capacity(values.len());
    for value in values {
        let DomClassTokenizationV0::Known { word, .. } =
            tokenize_dom_class_attribute_v0(Some(value))
        else {
            return None;
        };
        words.push(word);
    }
    let may = words
        .iter()
        .flat_map(|word| word.tokens().iter().cloned())
        .collect::<BTreeSet<_>>();
    let mut must = words
        .first()
        .map(|word| word.tokens().iter().cloned().collect::<BTreeSet<_>>())?;
    for word in words.iter().skip(1) {
        let word = word.tokens().iter().cloned().collect::<BTreeSet<_>>();
        must = must.intersection(&word).cloned().collect();
    }
    let ordered_word = words
        .iter()
        .all(|word| word == &words[0])
        .then(|| words[0].clone());
    Some(ClassSitePlaneProjectionV0 {
        ordered_word,
        support: TokenSupportV0::new(must, may)?,
        precision_tier: if values.len() == 1 {
            "exact"
        } else {
            "finiteSet"
        },
    })
}

fn class_boundary_effect_label(effect: ClassBoundaryEffectV0) -> String {
    match effect {
        ClassBoundaryEffectV0::ConcatInsideToken => "concatInsideToken",
        ClassBoundaryEffectV0::ConcatAtTokenBoundary => "concatAtTokenBoundary",
        ClassBoundaryEffectV0::UnknownBoundary => "unknownBoundary",
    }
    .to_string()
}

pub(crate) fn source_specifier_is_style_module(specifier: &str) -> bool {
    [".css", ".scss", ".sass", ".less"]
        .iter()
        .any(|extension| specifier.ends_with(extension))
}

fn source_precision_reference(
    source_path: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
    resolved_value: AbstractClassValueV0,
    precision: OmenaQueryAnalysisPrecisionV0,
    top_cause: Option<&'static str>,
) -> OmenaQuerySourcePrecisionReferenceV0 {
    let resolved_tier = abstract_class_value_kind(&resolved_value);
    OmenaQuerySourcePrecisionReferenceV0 {
        schema_version: "0",
        product: "omena-query.source-precision-reference",
        source_path: source_path.to_string(),
        source_language: source_language.map(str::to_string),
        variable_name: variable_name.to_string(),
        reference_byte_offset,
        resolved_tier,
        resolved_value,
        precision,
        top_cause,
    }
}

pub fn summarize_omena_query_source_type_fact_control_flow_graph_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<crate::OmenaQuerySourceTypeFactControlFlowGraphV0> {
    omena_bridge::summarize_omena_bridge_source_type_fact_control_flow_graph_for_source_language(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
    )
}

pub fn collect_omena_query_vue_style_module_bindings(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
) -> Vec<String> {
    omena_bridge::collect_omena_bridge_vue_style_module_bindings(
        source_path,
        source,
        source_language,
    )
}

pub fn canonicalize_omena_query_source_selector_references(
    references: &mut Vec<OmenaQuerySourceSelectorReferenceFactV0>,
) {
    omena_bridge::canonicalize_source_selector_references(references);
}

#[cfg(test)]
#[allow(clippy::panic, clippy::expect_used)]
mod g157_source_effects_tests {
    use super::*;

    fn resolve_last(source: &str, var: &str) -> OmenaQuerySourcePrecisionReferenceV0 {
        let offset = source
            .rfind(var)
            .unwrap_or_else(|| panic!("fixture must contain `{var}`"));
        resolve_omena_query_source_precision_for_source(
            "/fake/ws/src/Component.tsx",
            source,
            Some("typescriptreact"),
            var,
            offset,
        )
    }

    #[test]
    fn dynamic_effects_cannot_leave_an_obsolete_exact_binding() {
        for prefix in [
            "let k='a';const p={get x(){k='b';return 1}};const {x}={__proto__:p};",
            "let k='a';+({valueOf(){k='b';return 1}});",
            "let k='a';const v={toString(){k='b';return 'x'}};const {[v]:_}={x:1};",
            "let k='a';export default class A {static{k='b'}}",
            "let k='a';const iter={[Symbol.iterator](){return {next(){return {value:1,done:false}},return(){k='b';return {done:true}}}}};function first(){for(const v of iter){k='a';return}throw 1} first();",
            "const classNames=(...parts)=>parts.join('-'); const k=classNames('a','b');",
        ] {
            let value = resolve_last(&format!("{prefix}use(k);"), "k");
            assert_eq!(value.resolved_tier, "top", "{prefix}: {value:?}");
        }
        let call = resolve_last(
            "import clsx from 'clsx';const k=clsx(false,'a',null,'b',false);use(k);",
            "k",
        );
        assert_eq!(
            call.resolved_value,
            AbstractClassValueV0::Exact {
                value: "a b".into()
            }
        );
    }

    #[test]
    fn compound_append_models_finite_concat_and_widens_loop_growth() {
        let finite_src = r#"
export function Card() {
  let cls = "a";
  cls += " b";
  return cls;
}
"#;
        let finite = resolve_last(finite_src, "cls");
        assert_eq!(finite.resolved_tier, "exact");
        assert_eq!(
            finite.resolved_value,
            AbstractClassValueV0::Exact {
                value: "a b".to_string()
            }
        );
        assert_eq!(finite.top_cause, None);
        assert_eq!(
            finite.precision.axes.provider_completeness(),
            ProviderCompletenessV1::Complete
        );

        let loop_src = r#"
export function Card(n: number) {
  let cls = "a";
  for (let i = 0; i < n; i++) {
    cls += " a";
  }
  return cls;
}
"#;
        let looped = resolve_last(loop_src, "cls");
        assert_eq!(looped.resolved_tier, "top");
        assert_eq!(looped.top_cause, Some("unboundedCompoundConcat"));
        assert_eq!(
            looped.precision.axes.provider_completeness(),
            ProviderCompletenessV1::Unresolved
        );
        assert_eq!(
            looped.precision.axes.world_assumption(),
            WorldAssumptionV1::Open
        );
    }

    #[test]
    fn for_statement_init_update_and_for_of_preserve_sound_effects() {
        let for_src = r#"
export function Card(cond: boolean) {
  for (let cls = "a"; cond; cls = "b") {
    useClass(cls);
  }
}
"#;
        let in_for = resolve_last(for_src, "cls");
        assert_eq!(in_for.resolved_tier, "finiteSet");
        assert_eq!(
            in_for.resolved_value,
            AbstractClassValueV0::FiniteSet {
                values: vec!["a".to_string(), "b".to_string()]
            }
        );

        let for_of_src = r#"
export function Card(items: string[]) {
  const safe = "ok";
  for (const cls of items) {
    useClass(cls);
  }
  return safe;
}
"#;
        let safe = resolve_last(for_of_src, "safe");
        assert_eq!(
            safe.resolved_value,
            AbstractClassValueV0::Exact {
                value: "ok".to_string()
            }
        );

        let for_of_cls_src = r#"
export function Card(items: string[]) {
  for (const cls of items) {
    useClass(cls);
  }
}
"#;
        let for_of_cls = resolve_last(for_of_cls_src, "cls");
        assert_eq!(for_of_cls.resolved_tier, "top");
        assert_eq!(for_of_cls.top_cause, Some("forInOfIteration"));
    }

    #[test]
    fn destructuring_models_literal_bindings_and_marks_dynamic_patterns_opaque() {
        let literal_tuple = r#"
export function Card() {
  const [cls] = ["card"];
  return cls;
}
"#;
        assert_eq!(
            resolve_last(literal_tuple, "cls").resolved_value,
            AbstractClassValueV0::Exact {
                value: "card".to_string()
            }
        );

        let literal_obj = r#"
export function Card() {
  const { cls } = { cls: "pill" };
  return cls;
}
"#;
        assert_eq!(
            resolve_last(literal_obj, "cls").resolved_value,
            AbstractClassValueV0::Exact {
                value: "pill".to_string()
            }
        );

        let dynamic_destructure = r#"
export function Card(arr: string[]) {
  let cls = "a";
  [cls] = arr;
  return cls;
}
"#;
        let dynamic = resolve_last(dynamic_destructure, "cls");
        assert_eq!(dynamic.resolved_tier, "top");
        assert_eq!(dynamic.top_cause, Some("destructuringAssignment"));
    }

    #[test]
    fn demanded_local_callees_model_parameter_returns_capture_writes_and_scoped_closures() {
        let pure_callee = r#"
export function Card() {
  const tag = (v: string) => "btn-" + v;
  const cls = tag("lg");
  return cls;
}
"#;
        assert_eq!(
            resolve_last(pure_callee, "cls").resolved_value,
            AbstractClassValueV0::Exact {
                value: "btn-lg".to_string()
            }
        );

        let mutating_callee = r#"
export function Card() {
  let cls = "a";
  function mutate() {
    cls = "b";
  }
  mutate();
  return cls;
}
"#;
        assert_eq!(
            resolve_last(mutating_callee, "cls").resolved_value,
            AbstractClassValueV0::Exact {
                value: "b".to_string()
            }
        );

        let escaped_closure_mutated = r#"
export function Card(runCallback: (fn: () => void) => void) {
  let cls = "a";
  const safe = "ok";
  const cb = () => {
    cls = "b";
  };
  runCallback(cb);
  return cls;
}
"#;
        let escaped = resolve_last(escaped_closure_mutated, "cls");
        assert_eq!(escaped.resolved_tier, "top");
        assert_eq!(escaped.top_cause, Some("escapedClosureMutation"));

        let escaped_closure_unrelated = r#"
export function Card(runCallback: (fn: () => void) => void) {
  let cls = "a";
  const safe = "ok";
  const cb = () => {
    cls = "b";
  };
  runCallback(cb);
  return safe;
}
"#;
        assert_eq!(
            resolve_last(escaped_closure_unrelated, "safe").resolved_value,
            AbstractClassValueV0::Exact {
                value: "ok".to_string()
            }
        );
    }

    #[test]
    fn try_catch_finally_short_circuit_and_direct_eval_preserve_evaluation_order() {
        let try_finally = r#"
export function Card() {
  let cls = "a";
  try {
    cls = "b";
    mayThrow();
  } catch {
    cls = "c";
  } finally {
    cls = "d";
  }
  return cls;
}
"#;
        assert_eq!(
            resolve_last(try_finally, "cls").resolved_value,
            AbstractClassValueV0::Exact {
                value: "d".to_string()
            }
        );

        let short_circuit = r#"
export function Card(cond: boolean) {
  let cls = "a";
  cond && (cls = "b");
  return cls;
}
"#;
        assert_eq!(
            resolve_last(short_circuit, "cls").resolved_value,
            AbstractClassValueV0::FiniteSet {
                values: vec!["a".to_string(), "b".to_string()]
            }
        );

        let direct_eval = r#"
export function Card(code: string) {
  let cls = "a";
  eval(code);
  return cls;
}
"#;
        let eval_ref = resolve_last(direct_eval, "cls");
        assert_eq!(eval_ref.resolved_tier, "top");
        assert_eq!(eval_ref.top_cause, Some("directEval"));
        assert_eq!(
            eval_ref.precision.axes.provider_completeness(),
            ProviderCompletenessV1::Unresolved
        );
    }

    #[test]
    fn unconverged_budget_exhaustion_fails_closed_to_top() {
        let src = r#"
export function Card(cond: boolean) {
  let cls = "a";
  if (cond) {
    cls = "b";
  }
  return cls;
}
"#;
        let offset = src.rfind("cls").expect("cls ref");
        let unconverged = omena_bridge::resolve_source_flow_with_budget_v0(
            "/fake/ws/src/Card.tsx",
            src,
            Some("typescriptreact"),
            "cls",
            offset,
            1,
            8,
        )
        .expect("unconverged fallback");
        assert!(unconverged.facts.is_none());
        assert_eq!(unconverged.top_cause, Some("flowDidNotConverge"));
    }

    #[test]
    fn try_catch_preserves_mid_block_exception_states_into_catch() {
        let mid_throw_after_try = r#"
export function Card(callback: () => void) {
  let cls = "base";
  try {
    cls = "middle";
    callback();
    cls = "base";
  } catch {
    // keep intermediate state
  }
  return cls;
}
"#;
        let resolved = resolve_last(mid_throw_after_try, "cls");
        assert_eq!(resolved.resolved_tier, "finiteSet");
        assert_eq!(
            resolved.resolved_value,
            AbstractClassValueV0::FiniteSet {
                values: vec!["base".to_string(), "middle".to_string()]
            }
        );

        let mid_throw_in_catch = r#"
export function Card(callback: () => void) {
  let cls = "base";
  try {
    cls = "middle";
    callback();
    cls = "base";
  } catch {
    return cls;
  }
  return "unused";
}
"#;
        let in_catch = resolve_last(mid_throw_in_catch, "cls");
        assert_eq!(in_catch.resolved_tier, "finiteSet");
        assert_eq!(
            in_catch.resolved_value,
            AbstractClassValueV0::FiniteSet {
                values: vec!["base".to_string(), "middle".to_string()]
            }
        );

        let explicit_throw = r#"
export function Card() {
  let cls = "base";
  try {
    cls = "middle";
    throw new Error("boom");
    cls = "dead";
  } catch {
    return cls;
  }
  return "unused";
}
"#;
        let thrown = resolve_last(explicit_throw, "cls");
        assert_eq!(thrown.resolved_tier, "finiteSet");
        assert_eq!(
            thrown.resolved_value,
            AbstractClassValueV0::FiniteSet {
                values: vec!["base".to_string(), "middle".to_string()]
            }
        );

        let nested_try_finally = r#"
export function Card(callback: () => void) {
  let cls = "base";
  try {
    try {
      cls = "middle";
      callback();
      cls = "base";
    } finally {
      // propagate exception without reassigning cls
    }
  } catch {
    // keep intermediate state from inner try
  }
  return cls;
}
"#;
        let nested = resolve_last(nested_try_finally, "cls");
        assert_eq!(nested.resolved_tier, "finiteSet");
        assert_eq!(
            nested.resolved_value,
            AbstractClassValueV0::FiniteSet {
                values: vec!["base".to_string(), "middle".to_string()]
            }
        );
    }
}
