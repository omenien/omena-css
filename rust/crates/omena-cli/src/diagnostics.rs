use crate::{
    external_sif_authority::{
        CliExternalSifLockFailureModeV0, CliExternalSifSelectionV0, CliSifInputV0,
        resolve_cli_external_sif_authority,
    },
    io::{
        read_package_manifests, read_source, read_source_diagnostic_candidates_json,
        read_source_documents, read_style_sources, read_workspace_sources,
    },
    output::{CliOutputMetadataV0, print_json},
    paths::{path_string, style_resolution_workspace_uri_for_path},
};
#[cfg(test)]
use omena_query::resolve_omena_query_bridge_external_sifs_for_style_sources;
use omena_query::{
    OmenaQueryDynamicClassnameMTierInputV0, OmenaQueryExternalModuleModeV0,
    OmenaQuerySourceDiagnosticsForFileV0, OmenaQueryStyleDiagnosticV0,
    OmenaQueryStyleDiagnosticsForFileV0, OmenaQueryStyleMemoHostV0, ParserRangeV0,
    build_omena_resolver_style_module_confirmation_identity_index,
    load_omena_query_workspace_style_resolution_inputs,
    summarize_omena_query_dynamic_classname_m_tier_diagnostics_with_context_depth,
    summarize_omena_query_source_diagnostics_for_file,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_identity_index,
    summarize_omena_query_style_diagnostics_for_file_with_local_composes_and_deep_analysis,
    summarize_omena_query_style_hover_candidates,
    summarize_omena_query_unified_cross_file_hypergraph,
};
#[cfg(test)]
use omena_query::{
    OmenaQueryExternalSifInputV0, OmenaQuerySourceDocumentInputV0,
    OmenaQueryStylePackageManifestV0, OmenaQueryStyleResolutionInputsV0,
    OmenaQueryStyleSourceInputV0,
    summarize_omena_query_workspace_cross_file_summary_with_resolution_inputs,
};
use omena_streaming_ifds::{
    DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0,
    DemandSlicedMonotoneFactPropagationReachabilityCondensationV0,
    demand_sliced_monotone_fact_propagation_reachability_condensation_v0,
    summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0,
    summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_with_condensation_v0,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[allow(clippy::too_many_arguments)]
pub(crate) fn style_diagnostics(
    path: PathBuf,
    workspace_root: Option<PathBuf>,
    source_paths: Vec<PathBuf>,
    source_document_paths: Vec<PathBuf>,
    package_manifest_paths: Vec<PathBuf>,
    external_sif_selection: CliExternalSifSelectionV0,
    external: Option<String>,
    deep_analysis: bool,
    stdin: bool,
    json: bool,
) -> Result<(), String> {
    let source_override = if stdin {
        let mut buf = String::new();
        let mut stdin_handle = std::io::stdin();
        std::io::Read::read_to_string(&mut stdin_handle, &mut buf)
            .map_err(|error| format!("failed to read style source from stdin: {error}"))?;
        Some(buf)
    } else {
        None
    };
    let summary = style_diagnostics_summary(
        path,
        workspace_root,
        source_override,
        source_paths,
        source_document_paths,
        package_manifest_paths,
        external_sif_selection,
        external,
        deep_analysis,
    )?;

    if json {
        print_json(
            CliOutputMetadataV0::new("omena-cli.style-diagnostics"),
            &summary,
        )?;
        return Ok(());
    }

    println!("file: {}", summary.file_uri);
    println!("diagnostics: {}", summary.diagnostic_count);
    for diagnostic in &summary.diagnostics {
        println!("{}\t{}", diagnostic.code, diagnostic.message);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn style_diagnostics_summary(
    path: PathBuf,
    workspace_root: Option<PathBuf>,
    source_override: Option<String>,
    source_paths: Vec<PathBuf>,
    source_document_paths: Vec<PathBuf>,
    package_manifest_paths: Vec<PathBuf>,
    external_sif_selection: CliExternalSifSelectionV0,
    external: Option<String>,
    deep_analysis: bool,
) -> Result<OmenaQueryStyleDiagnosticsForFileV0, String> {
    let source = match source_override {
        Some(live_source) => live_source,
        None => read_source(&path)?,
    };
    let style_path = path_string(&path);
    let package_manifests = read_package_manifests(&package_manifest_paths)?;
    let external_mode = resolve_external_module_mode_for_style_diagnostics(external.as_deref())?;
    let uses_external_sif_path = external_mode == OmenaQueryExternalModuleModeV0::Sif;
    if workspace_root.is_none()
        && source_paths.is_empty()
        && source_document_paths.is_empty()
        && package_manifests.is_empty()
        && !external_sif_selection.has_explicit_sif_paths()
        && !uses_external_sif_path
    {
        let Some(candidates) = summarize_omena_query_style_hover_candidates(&style_path, &source)
        else {
            return Err(format!(
                "failed to read style candidates for {}",
                path_string(&path)
            ));
        };
        Ok(
            summarize_omena_query_style_diagnostics_for_file_with_local_composes_and_deep_analysis(
                &style_path,
                &source,
                candidates.candidates.as_slice(),
                deep_analysis,
            ),
        )
    } else {
        let mut workspace_sources = read_workspace_sources(&path, &source, &source_paths)?;
        let source_documents = read_source_documents(&source_document_paths)?;
        let external_sif_selection = if uses_external_sif_path {
            external_sif_selection
        } else {
            external_sif_selection.without_lock_fallback()
        };
        // #33: an `@use "file:///…"` edge now routes through the external-SIF branch
        // (resolver `is_external_style_module_source`). Generate the bridge SIF for each such
        // on-disk external edge in-process so an external `missingSassSymbol` is suppressed
        // without a manual `--sif`. Explicit `--sif` inputs retain their user-selected
        // precedence. Lock inputs are different: even an explicitly selected lock is only a
        // fallback for URLs that neither an explicit SIF nor local-source regeneration covers.
        // An ancestor `omena.lock` is never auto-discovered as a diagnostics trust input.
        let workspace_folder_uri = if let Some(root) = workspace_root {
            if !root.is_dir() {
                return Err(format!(
                    "invalid diagnostics workspace root {}",
                    root.display()
                ));
            }
            let root = std::path::absolute(&root)
                .map_err(|error| format!("failed to locate diagnostics workspace: {error}"))?;
            Some(crate::paths::cli_path_to_file_uri(&root))
        } else {
            style_resolution_workspace_uri_for_path(&path)
        };
        let resolution_inputs = load_omena_query_workspace_style_resolution_inputs(
            workspace_folder_uri.as_deref(),
            package_manifests.as_slice(),
        );
        let mut authority = resolve_cli_external_sif_authority(
            &external_sif_selection,
            workspace_sources.as_slice(),
            &resolution_inputs,
            CliSifInputV0::CurrentDocuments,
            CliExternalSifLockFailureModeV0::SurfaceDiagnostic,
        )?;
        workspace_sources.extend(std::mem::take(&mut authority.selected_sources));
        let mut host = OmenaQueryStyleMemoHostV0::new();
        let mut summary = if let Some(selector) = host.workspace_revision_selector(
            workspace_sources.as_slice(),
            source_documents.as_slice(),
            package_manifests.as_slice(),
            authority.external_sifs(),
            &resolution_inputs,
        ) {
            let mut summary = selector
                .workspace_style_diagnostics_with_external_mode(&style_path, external_mode)
                .ok_or_else(|| {
                    format!("failed to read committed workspace style diagnostics for {style_path}")
                })?;
            summary.diagnostics.extend(
                summarize_cross_file_streaming_reachability_diagnostics_from_summary(
                    &style_path,
                    selector.workspace_cross_file_summary(),
                ),
            );
            summary
        } else {
            return Err(format!(
                "failed to commit workspace style diagnostics for {style_path}"
            ));
        };
        if uses_external_sif_path && let Some(error) = authority.lock_error() {
            summary.diagnostics.push(lockfile_invalid_style_diagnostic(
                error.lockfile(),
                error.message(),
            ));
        }
        summary.diagnostic_count = summary.diagnostics.len();
        Ok(summary)
    }
}

pub(crate) fn workspace_style_diagnostics_summaries(
    style_paths: &[PathBuf],
    source_document_paths: &[PathBuf],
    package_manifest_paths: &[PathBuf],
) -> Result<Vec<OmenaQueryStyleDiagnosticsForFileV0>, String> {
    workspace_style_diagnostics_summaries_with_identity_index_mode(
        style_paths,
        source_document_paths,
        package_manifest_paths,
        true,
    )
}

#[cfg(test)]
pub(crate) fn workspace_style_diagnostics_summaries_unthreaded_for_test(
    style_paths: &[PathBuf],
    source_document_paths: &[PathBuf],
    package_manifest_paths: &[PathBuf],
) -> Result<Vec<OmenaQueryStyleDiagnosticsForFileV0>, String> {
    workspace_style_diagnostics_summaries_with_identity_index_mode(
        style_paths,
        source_document_paths,
        package_manifest_paths,
        false,
    )
}

fn workspace_style_diagnostics_summaries_with_identity_index_mode(
    style_paths: &[PathBuf],
    source_document_paths: &[PathBuf],
    package_manifest_paths: &[PathBuf],
    thread_identity_index: bool,
) -> Result<Vec<OmenaQueryStyleDiagnosticsForFileV0>, String> {
    let Some(first_style_path) = style_paths.first() else {
        return Ok(Vec::new());
    };
    let mut workspace_sources = read_style_sources(style_paths)?;
    let source_documents = read_source_documents(source_document_paths)?;
    let package_manifests = read_package_manifests(package_manifest_paths)?;
    let workspace_folder_uri = style_resolution_workspace_uri_for_path(first_style_path);
    let resolution_inputs = load_omena_query_workspace_style_resolution_inputs(
        workspace_folder_uri.as_deref(),
        package_manifests.as_slice(),
    );
    let mut external_sif_authority = resolve_cli_external_sif_authority(
        &CliExternalSifSelectionV0::none(),
        workspace_sources.as_slice(),
        &resolution_inputs,
        CliSifInputV0::CurrentDocuments,
        CliExternalSifLockFailureModeV0::Refuse,
    )?;

    workspace_sources.extend(std::mem::take(&mut external_sif_authority.selected_sources));
    let resolver_identity_index = thread_identity_index.then(|| {
        let available_style_paths = workspace_sources
            .iter()
            .map(|source| source.style_path.as_str())
            .collect::<BTreeSet<_>>();
        build_omena_resolver_style_module_confirmation_identity_index(
            &available_style_paths,
            resolution_inputs.disk_style_path_identities.as_slice(),
        )
    });

    let mut host = OmenaQueryStyleMemoHostV0::new();
    let selector = if let Some(resolver_identity_index) = resolver_identity_index.as_ref() {
        host.workspace_revision_selector_with_identity_index(
            workspace_sources.as_slice(),
            source_documents.as_slice(),
            package_manifests.as_slice(),
            external_sif_authority.external_sifs(),
            &resolution_inputs,
            resolver_identity_index,
        )
    } else {
        host.workspace_revision_selector(
            workspace_sources.as_slice(),
            source_documents.as_slice(),
            package_manifests.as_slice(),
            external_sif_authority.external_sifs(),
            &resolution_inputs,
        )
    }
    .ok_or_else(|| "failed to commit workspace lint diagnostics".to_string())?;
    let reachability = workspace_reachability(selector.workspace_cross_file_summary());
    let mut summaries = Vec::with_capacity(style_paths.len());
    for style_path in style_paths {
        let style_path = path_string(style_path);
        let mut summary = selector
            .workspace_style_diagnostics_with_external_mode(
                style_path.as_str(),
                OmenaQueryExternalModuleModeV0::Sif,
            )
            .ok_or_else(|| format!("failed to read committed lint diagnostics for {style_path}"))?;
        summary
            .diagnostics
            .extend(workspace_reachability_diagnostics(
                style_path.as_str(),
                &reachability,
            ));
        summary.diagnostic_count = summary.diagnostics.len();
        summaries.push(summary);
    }
    Ok(summaries)
}

pub(crate) fn workspace_style_diagnostics_summaries_from_resident_sources(
    workspace: &omena_query::OmenaSdkWorkspaceV0,
    style_sources: &[omena_query::OmenaQueryStyleSourceInputV0],
    is_cancelled: &dyn Fn() -> bool,
) -> Result<Vec<OmenaQueryStyleDiagnosticsForFileV0>, String> {
    if style_sources.is_empty() {
        return Ok(Vec::new());
    }
    if is_cancelled() {
        return Err("lint cancelled".to_string());
    }
    let resolution_inputs = workspace.resolution_inputs();
    let mut host = OmenaQueryStyleMemoHostV0::with_engine(workspace.engine());
    let selector = host
        .workspace_revision_selector(
            style_sources,
            &[],
            &resolution_inputs.package_manifests,
            &[],
            resolution_inputs,
        )
        .ok_or_else(|| "failed to commit resident workspace lint diagnostics".to_string())?;
    let reachability = workspace_reachability(selector.workspace_cross_file_summary());
    let mut summaries = Vec::with_capacity(style_sources.len());
    for source in style_sources {
        if is_cancelled() {
            return Err("lint cancelled".to_string());
        }
        let style_path = source.style_path.as_str();
        let summary = selector
            .workspace_style_diagnostics_with_external_mode(
                style_path,
                OmenaQueryExternalModuleModeV0::Sif,
            )
            .ok_or_else(|| {
                format!("failed to read committed resident lint diagnostics for {style_path}")
            })?;
        let OmenaQueryStyleDiagnosticsForFileV0 {
            schema_version,
            product,
            file_uri,
            file_kind,
            diagnostic_count: _,
            mut diagnostics,
            suppression_summary,
            ready_surfaces,
        } = summary;
        diagnostics.extend(workspace_reachability_diagnostics(
            style_path,
            &reachability,
        ));
        let diagnostic_count = diagnostics.len();
        summaries.push(OmenaQueryStyleDiagnosticsForFileV0 {
            schema_version,
            product,
            file_uri,
            file_kind,
            diagnostic_count,
            diagnostics,
            suppression_summary,
            ready_surfaces,
        });
    }
    Ok(summaries)
}
///
/// The demand-sliced-monotone-fact-propagation crate projects the resolved workspace cross-file summary
/// to the unified hypergraph — the SAME real `composes`/`@use`/`@forward`/
/// `@import`/value/icss/foreign-reference edges the analyzer already resolves.
/// It then owns the exact propagation report: every node owned by the target
/// file is seeded and foreign module paths are reached by facts over those
/// edges. A self-contained file has no foreign reachable path and no diagnostic
/// is emitted. No synthetic hyperedges are fed in.
#[cfg(test)]
pub(crate) fn summarize_cross_file_streaming_reachability_diagnostics(
    target_style_path: &str,
    workspace_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let workspace_folder_uri =
        style_resolution_workspace_uri_for_path(Path::new(target_style_path));
    let resolution_inputs = load_omena_query_workspace_style_resolution_inputs(
        workspace_folder_uri.as_deref(),
        package_manifests,
    );
    let summary = summarize_omena_query_workspace_cross_file_summary_with_resolution_inputs(
        workspace_sources,
        source_documents,
        package_manifests,
        &resolution_inputs,
    );
    summarize_cross_file_streaming_reachability_diagnostics_from_summary(
        target_style_path,
        &summary,
    )
}

pub(crate) fn summarize_cross_file_streaming_reachability_diagnostics_from_summary(
    target_style_path: &str,
    summary: &omena_query::OmenaQueryCrossFileSummaryV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let hypergraph = summarize_omena_query_unified_cross_file_hypergraph(summary);
    let report = summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
        target_style_path,
        hypergraph.hyperedges.as_slice(),
    );
    reachability_diagnostics(report)
}

fn workspace_reachability(
    summary: &omena_query::OmenaQueryCrossFileSummaryV0,
) -> DemandSlicedMonotoneFactPropagationReachabilityCondensationV0 {
    let hypergraph = summarize_omena_query_unified_cross_file_hypergraph(summary);
    demand_sliced_monotone_fact_propagation_reachability_condensation_v0(&hypergraph.hyperedges)
}

fn workspace_reachability_diagnostics(
    target_style_path: &str,
    condensation: &DemandSlicedMonotoneFactPropagationReachabilityCondensationV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    reachability_diagnostics(
        summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_with_condensation_v0(
            target_style_path, condensation,
        )
    )
}

fn reachability_diagnostics(
    report: DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    if report.reachable_foreign_paths.is_empty() {
        return Vec::new();
    }

    let reachable_modules = report.reachable_foreign_paths.join(", ");
    vec![OmenaQueryStyleDiagnosticV0 {
        code: "crossFileStreamingReachability",
        severity: "hint",
        provenance: vec![
            "omena-streaming-ifds.cross-file-reachability-report",
            "omena-streaming-ifds.analysis-report",
            "omena-query.unified-cross-file-hypergraph",
            "omena-query.cross-file-summary",
        ],
        range: ParserRangeV0::default(),
        message: format!(
            "cross-file dataflow reaches {} module(s) via resolved edges: {reachable_modules}",
            report.reachable_foreign_path_count
        ),
        tags: Vec::new(),
        create_custom_property: None,
        cascade_narrowing: None,
        cascade_confidence: None,
        polynomial_provenance: None,
        cross_file_scc: None,
    }]
}

fn lockfile_invalid_style_diagnostic(
    lockfile: &Path,
    message: &str,
) -> OmenaQueryStyleDiagnosticV0 {
    OmenaQueryStyleDiagnosticV0 {
        code: "lockfileInvalid",
        severity: "error",
        provenance: vec![
            "omena-cli.lockfile-loader",
            "omena-query.external-sif-boundary-diagnostics",
        ],
        range: ParserRangeV0::default(),
        message: format!(
            "Failed to load {} for external SIF diagnostics: {message}",
            path_string(lockfile)
        ),
        tags: Vec::new(),
        create_custom_property: None,
        cascade_narrowing: None,
        cascade_confidence: None,
        polynomial_provenance: None,
        cross_file_scc: None,
    }
}

/// Generate, in-process, the external SIFs for readable external Sass module
/// edges in the workspace — both literal `file://` edges and package
/// specifiers that resolve to disk — plus every reachable `@forward` hop.
///
/// The bridge reads the resolved on-disk module and produces an
/// [`omena_sif::OmenaSifV1`]. The resulting
/// `OmenaQueryExternalSifInputV0.canonical_url` keeps the verbatim edge source
/// for package aliases, while the inner SIF carries the normalized file URL.
///
/// After generating a SIF the walk recurses into that SIF's `exports.forwards[].canonical_url`
/// (each a *raw* relative/bare specifier as written, e.g. `"./tokens"`), re-resolving every
/// forwarded specifier against the forwarding SIF's resolved inner `canonical_url` (a `file://`
/// URI) via the `omena_query` resolver facade and generating those modules' SIFs too. So a
/// transitively-forwarded module (A `@forward` B where B defines/re-exports the symbols) gets a
/// SIF generated even though no workspace source imports B directly. The walk is a breadth-first
/// worklist with cycle/diamond detection keyed on the *resolved* `file://` identity, so an
/// A↔B forward cycle terminates without hanging or duplicating SIFs.
///
/// Skipped, never fabricated:
/// - an edge already covered by an explicit `--sif` (matching canonical URL) — the user artifact
///   wins, so a stale/partial `--sif` is never silently overwritten by a fresh bridge SIF;
/// - a `file://` edge the bridge cannot read (a genuinely-missing module) — left out so it keeps
///   surfacing its `missingExternalSif`/`missingSassSymbol` boundary state (no over-correction);
/// - a forwarded specifier that does not resolve to an on-disk module (resolver returns `None`)
///   or that the bridge cannot read — left out so a genuinely-missing transitive forward still
///   flags;
/// - `http(s)://`/`sass:` schemes — not on-disk, so the bridge cannot read them in-process.
///
/// The query layer consumes the generated chain by flattening forwarded external-SIF exports when
/// it computes the visible Sass symbol set for the root external module.
#[cfg(test)]
pub(crate) fn resolve_in_process_external_sifs(
    workspace_sources: &[OmenaQueryStyleSourceInputV0],
    existing_external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Vec<OmenaQueryExternalSifInputV0> {
    resolve_omena_query_bridge_external_sifs_for_style_sources(
        workspace_sources,
        existing_external_sifs,
        resolution_inputs,
    )
    .external_sifs
}

pub(crate) fn parse_external_module_mode(
    external: &str,
) -> Result<OmenaQueryExternalModuleModeV0, String> {
    match external {
        "ignored" => Ok(OmenaQueryExternalModuleModeV0::Ignored),
        "sif" => Ok(OmenaQueryExternalModuleModeV0::Sif),
        _ => Err(format!(
            "unsupported external mode '{external}'; expected ignored or sif"
        )),
    }
}

fn resolve_external_module_mode_for_style_diagnostics(
    external: Option<&str>,
) -> Result<OmenaQueryExternalModuleModeV0, String> {
    match external {
        Some(external) => parse_external_module_mode(external),
        None => Ok(OmenaQueryExternalModuleModeV0::Sif),
    }
}

pub(crate) fn source_diagnostics(
    source_uri: String,
    candidates_json: Option<PathBuf>,
    source_path: Option<PathBuf>,
    source_paths: Vec<PathBuf>,
    package_manifest_paths: Vec<PathBuf>,
    json: bool,
) -> Result<(), String> {
    let summary = source_diagnostics_summary(
        source_uri,
        candidates_json,
        source_path,
        source_paths,
        package_manifest_paths,
    )?;

    if json {
        print_json(
            CliOutputMetadataV0::new("omena-cli.source-diagnostics"),
            &summary,
        )?;
        return Ok(());
    }

    println!("file: {}", summary.file_uri);
    println!("diagnostics: {}", summary.diagnostic_count);
    for diagnostic in &summary.diagnostics {
        println!("{}\t{}", diagnostic.code, diagnostic.message);
    }
    Ok(())
}

pub(crate) fn dynamic_classname_diagnostics(input_json: PathBuf, json: bool) -> Result<(), String> {
    let summary = dynamic_classname_diagnostics_summary(&input_json)?;

    if json {
        print_json(
            CliOutputMetadataV0::new("omena-cli.dynamic-classname-diagnostics"),
            &summary,
        )?;
        return Ok(());
    }

    println!("file: {}", summary.file_uri);
    println!("diagnostics: {}", summary.diagnostic_count);
    for diagnostic in &summary.diagnostics {
        println!("{}\t{}", diagnostic.code, diagnostic.message);
    }
    Ok(())
}

pub(crate) fn source_diagnostics_summary(
    source_uri: String,
    candidates_json: Option<PathBuf>,
    source_path: Option<PathBuf>,
    source_paths: Vec<PathBuf>,
    package_manifest_paths: Vec<PathBuf>,
) -> Result<OmenaQuerySourceDiagnosticsForFileV0, String> {
    if let Some(candidates_json) = candidates_json {
        let candidates = read_source_diagnostic_candidates_json(&candidates_json)?;
        Ok(summarize_omena_query_source_diagnostics_for_file(
            source_uri.as_str(),
            candidates.as_slice(),
        ))
    } else {
        let source_path = source_path.ok_or_else(|| {
            "source-diagnostics requires either --candidates-json or --source-path".to_string()
        })?;
        let source_source = read_source(&source_path)?;
        let style_sources = read_style_sources(&source_paths)?;
        let package_manifests = read_package_manifests(&package_manifest_paths)?;
        let workspace_folder_uri = style_resolution_workspace_uri_for_path(&source_path);
        let resolution_inputs = load_omena_query_workspace_style_resolution_inputs(
            workspace_folder_uri.as_deref(),
            package_manifests.as_slice(),
        );
        Ok(
            summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
                source_uri.as_str(),
                source_source.as_str(),
                style_sources.as_slice(),
                package_manifests.as_slice(),
                &resolution_inputs,
            ),
        )
    }
}

pub(crate) fn workspace_source_diagnostics_summaries(
    source_paths: &[PathBuf],
    style_paths: &[PathBuf],
    package_manifest_paths: &[PathBuf],
) -> Result<Vec<OmenaQuerySourceDiagnosticsForFileV0>, String> {
    workspace_source_diagnostics_summaries_with_identity_index_mode(
        source_paths,
        style_paths,
        package_manifest_paths,
        true,
    )
}

#[cfg(test)]
pub(crate) fn workspace_source_diagnostics_summaries_unthreaded_for_test(
    source_paths: &[PathBuf],
    style_paths: &[PathBuf],
    package_manifest_paths: &[PathBuf],
) -> Result<Vec<OmenaQuerySourceDiagnosticsForFileV0>, String> {
    workspace_source_diagnostics_summaries_with_identity_index_mode(
        source_paths,
        style_paths,
        package_manifest_paths,
        false,
    )
}

fn workspace_source_diagnostics_summaries_with_identity_index_mode(
    source_paths: &[PathBuf],
    style_paths: &[PathBuf],
    package_manifest_paths: &[PathBuf],
    thread_identity_index: bool,
) -> Result<Vec<OmenaQuerySourceDiagnosticsForFileV0>, String> {
    let Some(first_source_path) = source_paths.first() else {
        return Ok(Vec::new());
    };
    let style_sources = read_style_sources(style_paths)?;
    let package_manifests = read_package_manifests(package_manifest_paths)?;
    // Loaded once per workspace: the disk-identity scan behind these inputs is a
    // full workspace walk (rfcs#121 — per-file loading made lint O(sources × walk)).
    let workspace_folder_uri = style_resolution_workspace_uri_for_path(first_source_path);
    let resolution_inputs = load_omena_query_workspace_style_resolution_inputs(
        workspace_folder_uri.as_deref(),
        package_manifests.as_slice(),
    );
    let resolver_identity_index = thread_identity_index.then(|| {
        let available_style_paths = style_sources
            .iter()
            .map(|source| source.style_path.as_str())
            .collect::<BTreeSet<_>>();
        build_omena_resolver_style_module_confirmation_identity_index(
            &available_style_paths,
            resolution_inputs.disk_style_path_identities.as_slice(),
        )
    });
    let mut summaries = Vec::with_capacity(source_paths.len());
    for source_path in source_paths {
        let source_source = read_source(source_path)?;
        summaries.push(if let Some(resolver_identity_index) = resolver_identity_index.as_ref() {
            summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_identity_index(
                path_string(source_path).as_str(),
                source_source.as_str(),
                style_sources.as_slice(),
                package_manifests.as_slice(),
                &resolution_inputs,
                resolver_identity_index,
            )
        } else {
            summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
                path_string(source_path).as_str(),
                source_source.as_str(),
                style_sources.as_slice(),
                package_manifests.as_slice(),
                &resolution_inputs,
            )
        });
    }
    Ok(summaries)
}

pub(crate) fn dynamic_classname_diagnostics_summary(
    input_json: &Path,
) -> Result<OmenaQuerySourceDiagnosticsForFileV0, String> {
    let json = fs::read_to_string(input_json).map_err(|error| {
        format!(
            "failed to read dynamic className diagnostics input JSON {}: {error}",
            path_string(input_json)
        )
    })?;
    let input: OmenaQueryDynamicClassnameMTierInputV0 =
        serde_json::from_str(&json).map_err(|error| {
            format!(
                "failed to parse dynamic className diagnostics input JSON {}: {error}",
                path_string(input_json)
            )
        })?;
    Ok(summarize_omena_query_dynamic_classname_m_tier_diagnostics_with_context_depth(&input))
}

#[cfg(test)]
mod tests {
    use super::*;
    use omena_query::{
        read_unused_selector_shared_walk_count_for_test,
        reset_unused_selector_shared_walk_count_for_test,
    };
    use std::collections::BTreeSet;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn workspace_style_diagnostics_share_source_usage_across_targets() -> Result<(), String> {
        const STYLE_COUNT: usize = 50;
        const SOURCE_COUNT: usize = 100;

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("system clock must follow the Unix epoch: {error}"))?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "omena-cli-unused-selector-workspace-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root)
            .map_err(|error| format!("failed to create {}: {error}", root.display()))?;

        let mut style_paths = Vec::new();
        for index in 0..STYLE_COUNT {
            let file_name = format!("Style{index:03}.module.css");
            let used = format!("used{index:03}");
            let unused = format!("ghost{index:03}");
            let path = root.join(file_name);
            fs::write(
                &path,
                format!(".{used} {{ color: red; }}\n.{unused} {{ color: blue; }}\n"),
            )
            .map_err(|error| format!("failed to write {}: {error}", path.display()))?;
            style_paths.push(path);
        }
        let mut source_paths = Vec::new();
        for source_index in 0..SOURCE_COUNT {
            let style_index = source_index % STYLE_COUNT;
            let source_path = root.join(format!("Component{source_index:03}.tsx"));
            fs::write(
                &source_path,
                format!(
                    "import styles from \"./Style{style_index:03}.module.css\";\n\
                     export const className{source_index:03} = styles.used{style_index:03};\n"
                ),
            )
            .map_err(|error| format!("failed to write {}: {error}", source_path.display()))?;
            source_paths.push(source_path);
        }

        reset_unused_selector_shared_walk_count_for_test();
        let summaries = workspace_style_diagnostics_summaries(&style_paths, &source_paths, &[])?;
        let walk_count = read_unused_selector_shared_walk_count_for_test();
        let unused_messages = summaries
            .iter()
            .flat_map(|summary| summary.diagnostics.iter())
            .filter(|diagnostic| diagnostic.code == "unusedSelector")
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<BTreeSet<_>>();
        let expected_unused_messages = (0..STYLE_COUNT)
            .map(|index| format!("Selector '.ghost{index:03}' is declared but never used."))
            .collect::<BTreeSet<_>>();
        fs::remove_dir_all(&root)
            .map_err(|error| format!("failed to remove {}: {error}", root.display()))?;

        assert_eq!(summaries.len(), STYLE_COUNT);
        assert_eq!(unused_messages, expected_unused_messages);
        assert_eq!(
            walk_count, 1,
            "one committed workspace revision must share one source-usage walk across style targets"
        );
        Ok(())
    }
}
