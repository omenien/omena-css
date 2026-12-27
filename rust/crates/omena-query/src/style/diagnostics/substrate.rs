use super::super::module_values::DiagnosticValues;
use super::external_sif::{
    OmenaQueryExternalSifResolutionContext, promote_sif_backed_external_edges,
};
use super::shared::*;

/// RFC 0009 Pillar B stage-2 (#65): the per-call workspace diagnostics substrate.
///
/// Each workspace sub-pass used to rebuild the style fact entries (one full parse per
/// in-graph style source) and its own Sass cross-file resolution from the same corpus on
/// every monolith call. The substrate hoists those rebuilds to ONE collection per call.
///
/// Reachability, missing imports, cycles and symbols use the same selected
/// graph. A SIF can refine an unresolved boundary without changing the
/// underlying source selection. The explicit no-manifest/no-mapping APIs
/// are comparison views only and cannot decide workspace diagnostics.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::style) struct OmenaQueryWorkspaceDiagnosticsSubstrateV0 {
    pub(in crate::style) values: DiagnosticValues,
    /// ENTRIES: `collect_omena_query_style_fact_entries` over ALL
    /// `(style_path, style_source)` pairs in input order. Order-sensitive: the
    /// resolution derives per-kind `rule_ordinal`s from iteration order, so the corpus
    /// is never sorted/deduped/keyed here.
    pub(in crate::style) style_fact_entries: Vec<OmenaQueryStyleFactEntry>,
    /// RES-A: plain resolution with `(package_manifests, bundler, tsconfig)`.
    /// Consumers: sass-use-cycle, resolution-identity, replica-ensemble, module-graph
    /// property-value narrowing.
    pub(in crate::style) sass_resolution: OmenaQuerySassModuleCrossFileResolutionV0,
    /// RES-D: SIF-promoted resolution (== RES-A + `promote_sif_backed_external_edges`;
    /// byte-identical to RES-A when `external_sifs` is empty since the promotion
    /// early-returns). Consumers: missing-sass-symbol (unconditional, even in `Ignored`
    /// mode), external top-any ranges + SIF boundary (Sif mode).
    pub(in crate::style) sass_resolution_with_external_sifs:
        OmenaQuerySassModuleCrossFileResolutionV0,
    /// RES-E (`hypergraph-monotone-fact-propagation` only): css-modules resolution with
    /// `(package_manifests)`, consumed by the unified-SCC pass via the workspace
    /// cross-file summary. Default builds run the empty SCC stub and never compute it.
    #[cfg(feature = "hypergraph-monotone-fact-propagation")]
    pub(in crate::style) css_modules_resolution: OmenaQueryCssModulesCrossFileResolutionV0,
}

pub(in crate::style) fn collect_omena_query_workspace_diagnostics_substrate(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    inputs: &OmenaQueryStyleResolutionInputsV0,
    available: &BTreeSet<&str>,
    index: &OmenaResolverStyleModuleConfirmationIdentityIndexV0,
) -> OmenaQueryWorkspaceDiagnosticsSubstrateV0 {
    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let values = DiagnosticValues::resolve(&style_fact_entries, |from, source| {
        resolve_style_module_source_with_resolution_inputs_and_identity_index(
            from,
            source,
            available,
            package_manifests,
            inputs,
            Some(index),
        )
    });
    collect_omena_query_workspace_diagnostics_substrate_from_entries(
        style_fact_entries,
        package_manifests,
        external_sifs,
        &inputs.bundler_path_mappings,
        &inputs.tsconfig_path_mappings,
        inputs.sass_load_paths.as_deref(),
        values,
    )
}

pub(in crate::style) fn collect_omena_query_workspace_diagnostics_substrate_from_entries(
    style_fact_entries: Vec<OmenaQueryStyleFactEntry>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    sass_load_paths: Option<&[String]>,
    values: DiagnosticValues,
) -> OmenaQueryWorkspaceDiagnosticsSubstrateV0 {
    let sass_resolution = summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        sass_load_paths,
    );
    // RES-D is what `summarize_sass_module_cross_file_resolution_with_external_sifs`
    // returns for the same arguments — and that function is exactly "plain resolution
    // (RES-A's arguments) + in-place `promote_sif_backed_external_edges`" — so it is
    // derived from a clone of RES-A instead of re-running the plain resolution again.
    let mut sass_resolution_with_external_sifs = sass_resolution.clone();
    promote_sif_backed_external_edges(
        &mut sass_resolution_with_external_sifs,
        OmenaQueryExternalSifResolutionContext {
            package_manifests,
            bundler_path_mappings,
            tsconfig_path_mappings,
            external_sifs,
        },
    );
    #[cfg(feature = "hypergraph-monotone-fact-propagation")]
    let css_modules_resolution =
        summarize_css_modules_cross_file_resolution(&style_fact_entries, package_manifests);
    OmenaQueryWorkspaceDiagnosticsSubstrateV0 {
        values,
        style_fact_entries,
        sass_resolution,
        sass_resolution_with_external_sifs,
        #[cfg(feature = "hypergraph-monotone-fact-propagation")]
        css_modules_resolution,
    }
}

#[cfg(feature = "salsa-memo")]
pub(in crate::style) fn collect_omena_query_workspace_diagnostics_substrate_from_committed_graph(
    style_fact_entries: Vec<OmenaQueryStyleFactEntry>,
    css_modules_resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    sass_resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
    sass_resolution_with_external_sifs: &OmenaQuerySassModuleCrossFileResolutionV0,
) -> OmenaQueryWorkspaceDiagnosticsSubstrateV0 {
    let values = DiagnosticValues::from_edges(&style_fact_entries, &css_modules_resolution.edges);
    OmenaQueryWorkspaceDiagnosticsSubstrateV0 {
        values,
        style_fact_entries,
        sass_resolution: sass_resolution.clone(),
        sass_resolution_with_external_sifs: sass_resolution_with_external_sifs.clone(),
        #[cfg(feature = "hypergraph-monotone-fact-propagation")]
        css_modules_resolution: css_modules_resolution.clone(),
    }
}

pub(in crate::style) fn collect_sass_module_graph_reachable_style_paths<'a>(
    target_style_path: &'a str,
    resolution: &'a OmenaQuerySassModuleCrossFileResolutionV0,
) -> BTreeSet<&'a str> {
    let mut reachable = BTreeSet::new();
    let mut stack = vec![target_style_path];
    while let Some(current) = stack.pop() {
        if !reachable.insert(current) {
            continue;
        }
        for edge in resolution
            .edges
            .iter()
            .filter(|edge| edge.from_style_path == current && edge.status == "resolved")
        {
            if let Some(next) = edge.resolved_style_path.as_deref() {
                stack.push(next);
            }
        }
    }
    reachable
}

/// Per-wave shared products of the target-independent pass cores (rfcs#111
/// C1 slice 2), built once by the committed wave-substrate prepare and
/// consumed by every target's dispatch. `None` members mean the shared form
/// is unavailable (e.g. no source documents) and carry the SAME semantics as
/// the per-target early returns they replace.
pub(in crate::style) struct OmenaQueryWorkspaceSharedPassProductsV0 {
    pub(in crate::style) unused_selector:
        Option<super::source_usage::OmenaQueryUnusedSelectorSharedV0>,
    pub(in crate::style) inline_style_overrides_by_style: Option<
        std::collections::BTreeMap<String, Vec<crate::OmenaQueryInlineStyleRuntimeOverrideV0>>,
    >,
    #[cfg(feature = "hypergraph-monotone-fact-propagation")]
    pub(in crate::style) cross_file_scc_report:
        Option<crate::OmenaQueryUnifiedCrossFileSccReportV0>,
}
