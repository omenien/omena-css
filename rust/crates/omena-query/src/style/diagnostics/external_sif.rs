use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use omena_parser::{ParsedSassModuleEdgeFact, ParsedSassModuleEdgeFactKind};
use omena_resolver::{
    canonicalize_omena_resolver_style_identity_path,
    collect_omena_resolver_style_module_source_candidates_with_load_path_roots,
};

use super::super::diagnostic_suppressions::OmenaStrictnessLevelV0;
mod closure;
use super::sass_symbols::{
    apply_sass_forward_prefix, fold_sass_symbol_name, sass_forward_filter_name_matches_symbol,
};
use super::shared::*;
use super::substrate::OmenaQueryWorkspaceDiagnosticsSubstrateV0;

#[derive(Clone, Copy)]
pub(in crate::style) struct OmenaQueryExternalSifResolutionContext<'a> {
    pub(in crate::style) package_manifests: &'a [OmenaQueryStylePackageManifestV0],
    pub(in crate::style) bundler_path_mappings: &'a [OmenaResolverBundlerPathAliasMappingV0],
    pub(in crate::style) tsconfig_path_mappings: &'a [OmenaResolverTsconfigPathMappingV0],
    pub(in crate::style) external_sifs: &'a [OmenaQueryExternalSifInputV0],
}

/// The selected admitted edge is retained through forward/dependency traversal;
/// a canonical SIF URL alone cannot identify a package's physical parent context.
#[derive(Clone, Copy)]
pub(super) struct ResolvedExternalSif<'a> {
    input: &'a OmenaQueryExternalSifInputV0,
    admission: Option<&'a crate::OmenaQueryExternalSifResolutionEdgeV0>,
}
impl std::ops::Deref for ResolvedExternalSif<'_> {
    type Target = OmenaQueryExternalSifInputV0;
    fn deref(&self) -> &Self::Target {
        self.input
    }
}

pub(super) fn find_admitted_sif<'a>(
    origin: &crate::OmenaQueryExternalSifImportOriginV0,
    specifier: &str,
    directive: crate::SassDirectiveV0,
    inputs: &'a [OmenaQueryExternalSifInputV0],
) -> Option<ResolvedExternalSif<'a>> {
    let mut found: Option<ResolvedExternalSif<'a>> = None;
    for input in inputs {
        for edge in &input.admitted_resolution_edges {
            if &edge.importer != origin
                || edge.specifier != specifier
                || edge.directive != directive
            {
                continue;
            }
            if edge.sif_canonical_url != input.sif.canonical_url
                || !omena_sif::compute_omena_sif_artifact_hash_v1(&input.sif)
                    .is_ok_and(|hash| hash.as_str() == edge.sif_artifact_hash)
            {
                return None;
            }
            if found.is_some_and(|previous| previous.admission != Some(edge)) {
                return None;
            }
            found = Some(ResolvedExternalSif {
                input,
                admission: Some(edge),
            });
        }
    }
    found
}

pub(super) fn has_admitted_sif_for_edge(
    edge: &OmenaQuerySassModuleEdgeResolutionV0,
    inputs: &[OmenaQueryExternalSifInputV0],
) -> bool {
    find_admitted_sif(
        &crate::OmenaQueryExternalSifImportOriginV0::Document {
            style_path: edge.from_style_path.clone(),
        },
        &edge.source,
        crate::source::sass_directive(edge.edge_kind),
        inputs,
    )
    .is_some()
}

#[derive(Clone, Copy)]
enum OmenaQueryExternalEdgeClass<'a> {
    Builtin,
    SourceAvailable,
    ExternalWithSif(ResolvedExternalSif<'a>),
    ExternalNoSif,
    LocalUnresolved,
}

pub(super) fn target_has_auto_external_boundary_edges(
    target_style_path: &str,
    external_sif_context: OmenaQueryExternalSifResolutionContext<'_>,
    substrate: &OmenaQueryWorkspaceDiagnosticsSubstrateV0,
) -> bool {
    substrate
        .sass_resolution_with_external_sifs
        .edges
        .iter()
        .filter(|edge| edge.from_style_path == target_style_path)
        .any(|edge| {
            matches!(
                classify_omena_query_external_edge(edge, external_sif_context),
                OmenaQueryExternalEdgeClass::ExternalWithSif(_)
                    | OmenaQueryExternalEdgeClass::Builtin
                    | OmenaQueryExternalEdgeClass::ExternalNoSif
            )
        })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_omena_query_external_top_any_sass_symbol_ranges(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    substrate: &OmenaQueryWorkspaceDiagnosticsSubstrateV0,
) -> BTreeSet<ParserRangeV0> {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return BTreeSet::new();
    };
    // Substrate RES-D slot: SIF-promoted resolution over the same
    // (package_manifests, bundler, tsconfig, external_sifs) arguments.
    let resolution = &substrate.sass_resolution_with_external_sifs;
    let external_sif_context = OmenaQueryExternalSifResolutionContext {
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        external_sifs,
    };
    let Some(entry) = substrate.style_fact_entries.iter().find(|entry| {
        entry.style_path == target_style_path && entry.style_source == target.style_source
    }) else {
        return Default::default();
    };
    let facts = entry.document().facts();
    let line_index = omena_query_line_index(target.style_source.as_str());
    // The protocol lattice is the single source of truth: a visible edge is TopAny iff its
    // external edge classifies to a `top == TopAny` state (Missing/Partial/Stale). A
    // Resolved (TopOpaque) edge, backed by a complete SIF, stays subject to ordinary
    // missing-symbol checking.
    let top_any_edges = evaluated_edges(facts, &target.style_source)
        .filter(|(ordinal, edge)| {
            resolution_edge_for_parser_fact(resolution, target_style_path, edge, *ordinal)
                .and_then(|resolution_edge| {
                    classify_external_boundary_state_for_edge(
                        edge,
                        resolution_edge,
                        external_sif_context,
                        entry.document(),
                        external_sifs,
                    )
                })
                .is_some_and(|state| state.top == OmenaResolverBoundaryTopV0::TopAny)
        })
        .map(|(_, edge)| edge)
        .collect::<Vec<_>>();
    if top_any_edges.is_empty() {
        return BTreeSet::new();
    }

    facts
        .sass_symbols
        .iter()
        .enumerate()
        .filter(|(_, symbol)| omena_query_sass_symbol_fact_kind_is_reference(symbol.kind))
        .filter(|(order, symbol)| {
            top_any_edges.iter().any(|edge| {
                sass_symbol_reference_belongs_to_edge(entry.document(), edge, *order, symbol)
            })
        })
        .map(|(_, symbol)| symbol)
        .map(|symbol| {
            let start: u32 = symbol.range.start().into();
            let end: u32 = symbol.range.end().into();
            parser_range_for_byte_span_with_line_index(
                target.style_source.as_str(),
                &line_index,
                ParserByteSpanV0 {
                    start: start as usize,
                    end: end as usize,
                },
            )
        })
        .collect()
}

/// Classify a single external (`status == "external"`) Sass module edge onto the
/// resolver's five-state boundary lattice.
///
/// Four states are derivable from the local SIF set: missing, stale, partial, and
/// resolved. The unresolved state is classified by the caller because unresolved
/// edges have no SIF lattice to inspect.
fn classify_external_boundary_state(
    edge: &ParsedSassModuleEdgeFact,
    sif: Option<ResolvedExternalSif<'_>>,
    document: &omena_parser::ParsedStyleDocumentV0,
    external_sifs: &[OmenaQueryExternalSifInputV0],
) -> OmenaResolverBoundaryStateV0 {
    let Some(sif) = sif else {
        return OmenaResolverBoundaryStateV0::missing(
            None,
            "SIF mode requires a local SIF artifact for this external Sass module",
        );
    };

    let canonical_url = OmenaResolverCanonicalUrlV0 {
        url: edge.source.clone(),
    };

    let surface = closure::selected(sif, external_sifs);
    if let Some(problem) = surface.limitation {
        if problem == closure::Limitation::Stale {
            return OmenaResolverBoundaryStateV0::stale(canonical_url, problem.reason());
        }
        return OmenaResolverBoundaryStateV0::partial(problem.reason());
    }
    if edge.configured {
        return OmenaResolverBoundaryStateV0::partial(closure::Limitation::Configuration.reason());
    }
    let exported = &surface.members;
    let mut referenced = 0usize;
    let mut covered = 0usize;
    for (order, symbol) in document.facts().sass_symbols.iter().enumerate() {
        if !omena_query_sass_symbol_fact_kind_is_reference(symbol.kind) {
            continue;
        }
        if !sass_symbol_reference_belongs_to_edge(document, edge, order, symbol) {
            continue;
        }
        referenced += 1;
        if omena_semantic::sass_member_reference_allowed(symbol.namespace.as_deref(), &symbol.name)
            && exported.contains_key(&(symbol.symbol_kind, fold_sass_symbol_name(&symbol.name)))
        {
            covered += 1;
        }
    }

    if referenced > 0 && covered < referenced {
        return OmenaResolverBoundaryStateV0::partial(format!(
            "external SIF for '{}' exports only {}/{} referenced symbol(s)",
            edge.source, covered, referenced
        ));
    }

    OmenaResolverBoundaryStateV0::resolved(canonical_url)
}

fn sass_symbol_reference_belongs_to_edge(
    document: &omena_parser::ParsedStyleDocumentV0,
    edge: &ParsedSassModuleEdgeFact,
    order: usize,
    symbol: &omena_parser::ParsedSassSymbolFact,
) -> bool {
    let bindings = document.sass_bindings();
    if bindings.declaration_for_read(order).is_some()
        || bindings.possible_capture_for_read(order)
        || (edge.kind == ParsedSassModuleEdgeFactKind::Use && !edge.is_top_level)
    {
        return false;
    }
    let reference_namespace = symbol.namespace.as_deref();
    match edge.kind {
        ParsedSassModuleEdgeFactKind::Use
            if edge.namespace_kind == Some("default") || edge.namespace_kind == Some("alias") =>
        {
            edge.namespace.as_deref() == reference_namespace
        }
        ParsedSassModuleEdgeFactKind::Use if edge.namespace_kind == Some("wildcard") => {
            reference_namespace.is_none()
        }
        // Forwarded members are exposed to callers, never introduced as
        // unqualified bindings of the forwarding module.
        ParsedSassModuleEdgeFactKind::Import => {
            reference_namespace.is_none()
                && bindings.import_visibility(edge).is_some_and(|span| {
                    let position = usize::from(symbol.range.start());
                    (span.start..span.end).contains(&position)
                })
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn summarize_omena_query_external_sif_boundary_diagnostics(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    strictness: OmenaStrictnessLevelV0,
    substrate: &OmenaQueryWorkspaceDiagnosticsSubstrateV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return Vec::new();
    };
    // Substrate RES-D slot: SIF-promoted resolution over the same
    // (package_manifests, bundler, tsconfig, external_sifs) arguments.
    let resolution = &substrate.sass_resolution_with_external_sifs;
    let external_sif_context = OmenaQueryExternalSifResolutionContext {
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        external_sifs,
    };
    let Some(entry) = substrate.style_fact_entries.iter().find(|entry| {
        entry.style_path == target_style_path && entry.style_source == target.style_source
    }) else {
        return Default::default();
    };
    let facts = entry.document().facts();
    let line_index = omena_query_line_index(target.style_source.as_str());
    let mut diagnostics = Vec::new();
    for (ordinal, edge) in evaluated_edges(facts, &target.style_source) {
        let (code, severity, message) = if edge.source.starts_with("sass:") {
            let problem = if edge.kind == ParsedSassModuleEdgeFactKind::Import {
                "cannot be loaded with @import"
            } else if super::sass_builtins::sass_builtin_module_name(&edge.source).is_none() {
                "is not a known built-in module"
            } else if edge.configured {
                "cannot be configured"
            } else {
                continue;
            };
            (
                "invalidSassBuiltinModule",
                "error",
                format!("Sass module '{}' {problem}.", edge.source),
            )
        } else {
            let Some(state) =
                resolution_edge_for_parser_fact(resolution, target_style_path, edge, ordinal)
                    .and_then(|resolution_edge| {
                        classify_external_boundary_state_for_edge(
                            edge,
                            resolution_edge,
                            external_sif_context,
                            entry.document(),
                            external_sifs,
                        )
                    })
            else {
                continue;
            };
            let (code, default_severity) = match state.state {
                OmenaResolverBoundaryStateKindV0::Resolved => continue,
                OmenaResolverBoundaryStateKindV0::Stale => ("staleExternalSif", "warning"),
                OmenaResolverBoundaryStateKindV0::Partial => ("partialExternalSif", "information"),
                OmenaResolverBoundaryStateKindV0::Missing => ("missingExternalSif", "warning"),
                OmenaResolverBoundaryStateKindV0::Unresolved => {
                    ("unresolvedExternalReference", "warning")
                }
            };
            let severity = strictness.boundary_severity(default_severity);
            (
                code,
                severity,
                format!(
                    "External Sass module '{}' is {} ({}); {}{}",
                    edge.source,
                    state.state_name,
                    state.top_name,
                    if state.state == OmenaResolverBoundaryStateKindV0::Partial {
                        format!("{}. ", state.reason)
                    } else {
                        String::new()
                    },
                    external_boundary_remediation_hint(state.state)
                ),
            )
        };
        let start: u32 = edge.range.start().into();
        let end: u32 = edge.range.end().into();
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code,
            severity,
            provenance: omena_query_evidence_graph_provenance![
                "omena-resolver.boundary-state",
                "omena-query.external-sif-boundary-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(
                target.style_source.as_str(),
                &line_index,
                ParserByteSpanV0 {
                    start: start as usize,
                    end: end as usize,
                },
            ),
            message,
            tags: Vec::new(),
            create_custom_property: None,
            cascade_narrowing: None,
            cascade_confidence: None,
            polynomial_provenance: None,
            cross_file_scc: None,
        });
    }
    diagnostics
}

fn external_boundary_remediation_hint(state: OmenaResolverBoundaryStateKindV0) -> &'static str {
    match state {
        OmenaResolverBoundaryStateKindV0::Missing => {
            "generate or provide a SIF artifact, or use --external ignored."
        }
        OmenaResolverBoundaryStateKindV0::Stale => {
            "regenerate the SIF/lockfile so its dependency interface hashes match."
        }
        OmenaResolverBoundaryStateKindV0::Partial => {
            "supply the selected dependencies and check the interface, configuration and references."
        }
        OmenaResolverBoundaryStateKindV0::Unresolved => {
            "the resolver cannot canonicalize this reference; fix the specifier or add it to the workspace."
        }
        OmenaResolverBoundaryStateKindV0::Resolved => "",
    }
}

pub(super) fn summarize_sass_module_cross_file_resolution_with_external_sifs(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    sass_load_paths: Option<&[String]>,
) -> OmenaQuerySassModuleCrossFileResolutionV0 {
    let mut resolution = summarize_sass_module_cross_file_resolution(
        style_fact_entries,
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        sass_load_paths,
    );
    promote_sif_backed_external_edges(
        &mut resolution,
        OmenaQueryExternalSifResolutionContext {
            package_manifests,
            bundler_path_mappings,
            tsconfig_path_mappings,
            external_sifs,
        },
    );
    resolution
}

pub(in crate::style) fn promote_sif_backed_external_edges(
    resolution: &mut OmenaQuerySassModuleCrossFileResolutionV0,
    external_sif_context: OmenaQueryExternalSifResolutionContext<'_>,
) {
    for edge in &mut resolution.edges {
        if edge.status == "unresolved"
            && (!sass_module_source_is_workspace_local(edge.source.as_str())
                || has_admitted_sif_for_edge(edge, external_sif_context.external_sifs))
            && find_omena_query_external_sif_for_edge(edge, external_sif_context).is_some()
        {
            edge.status = "external";
            edge.resolution_kind = "externalSifCanonicalUrl";
        }
    }
    resolution.resolved_module_edge_count = resolution
        .edges
        .iter()
        .filter(|edge| edge.status == "resolved")
        .count();
    resolution.external_module_edge_count = resolution
        .edges
        .iter()
        .filter(|edge| edge.status == "external")
        .count();
    resolution.unresolved_module_edge_count = resolution.module_edge_count.saturating_sub(
        resolution.resolved_module_edge_count + resolution.external_module_edge_count,
    );
}

fn classify_omena_query_external_edge<'a>(
    edge: &OmenaQuerySassModuleEdgeResolutionV0,
    external_sif_context: OmenaQueryExternalSifResolutionContext<'a>,
) -> OmenaQueryExternalEdgeClass<'a> {
    if edge.source.starts_with("sass:") {
        return OmenaQueryExternalEdgeClass::Builtin;
    }
    if edge.status == "resolved" && edge.resolved_style_path.is_some() {
        return OmenaQueryExternalEdgeClass::SourceAvailable;
    }
    if !edge.ambiguous_candidates.is_empty() {
        return OmenaQueryExternalEdgeClass::LocalUnresolved;
    }
    if let Some(sif) = find_omena_query_external_sif_for_edge(edge, external_sif_context) {
        return OmenaQueryExternalEdgeClass::ExternalWithSif(sif);
    }
    if edge.status == "external"
        || (edge.status == "unresolved"
            && !sass_module_source_is_workspace_local(edge.source.as_str()))
    {
        return OmenaQueryExternalEdgeClass::ExternalNoSif;
    }
    OmenaQueryExternalEdgeClass::LocalUnresolved
}

fn classify_external_boundary_state_for_edge(
    parser_edge: &ParsedSassModuleEdgeFact,
    resolution_edge: &OmenaQuerySassModuleEdgeResolutionV0,
    external_sif_context: OmenaQueryExternalSifResolutionContext<'_>,
    document: &omena_parser::ParsedStyleDocumentV0,
    external_sifs: &[OmenaQueryExternalSifInputV0],
) -> Option<OmenaResolverBoundaryStateV0> {
    match classify_omena_query_external_edge(resolution_edge, external_sif_context) {
        OmenaQueryExternalEdgeClass::Builtin
        | OmenaQueryExternalEdgeClass::SourceAvailable
        | OmenaQueryExternalEdgeClass::LocalUnresolved => None,
        OmenaQueryExternalEdgeClass::ExternalWithSif(sif) => Some(
            classify_external_boundary_state(parser_edge, Some(sif), document, external_sifs),
        ),
        OmenaQueryExternalEdgeClass::ExternalNoSif if resolution_edge.status == "unresolved" => {
            Some(omena_resolver_boundary_state_for_unresolved_reference_v0(
                parser_edge.source.as_str(),
            ))
        }
        OmenaQueryExternalEdgeClass::ExternalNoSif => Some(classify_external_boundary_state(
            parser_edge,
            None,
            document,
            external_sifs,
        )),
    }
}

// Ordinals are per rule kind, as in the resolver and configuration table.
fn evaluated_edges<'a>(
    facts: &'a omena_parser::ParsedStyleFacts,
    source: &'a str,
) -> impl Iterator<Item = (usize, &'a ParsedSassModuleEdgeFact)> {
    let (mut uses, mut forwards) = (0, 0);
    facts
        .sass_module_edges
        .iter()
        .filter(move |edge| !edge.is_plain_css_import(source))
        .map(move |edge| {
            let count = match edge.kind {
                ParsedSassModuleEdgeFactKind::Use => &mut uses,
                ParsedSassModuleEdgeFactKind::Forward => &mut forwards,
                ParsedSassModuleEdgeFactKind::Import => return (0, edge),
            };
            let ordinal = *count;
            *count += 1;
            (ordinal, edge)
        })
}

fn resolution_edge_for_parser_fact<'a>(
    resolution: &'a OmenaQuerySassModuleCrossFileResolutionV0,
    target_style_path: &str,
    parser_edge: &ParsedSassModuleEdgeFact,
    ordinal: usize,
) -> Option<&'a OmenaQuerySassModuleEdgeResolutionV0> {
    resolution.edges.iter().find(|resolution_edge| {
        resolution_edge.from_style_path == target_style_path
            && resolution_edge.source == parser_edge.source
            && resolution_edge.rule_ordinal == ordinal
            && resolution_edge.namespace == parser_edge.namespace
            && parser_sass_module_edge_kind_label(parser_edge.kind) == resolution_edge.edge_kind
    })
}

fn parser_sass_module_edge_kind_label(kind: ParsedSassModuleEdgeFactKind) -> &'static str {
    match kind {
        ParsedSassModuleEdgeFactKind::Use => "sassUse",
        ParsedSassModuleEdgeFactKind::Forward => "sassForward",
        ParsedSassModuleEdgeFactKind::Import => "sassImport",
    }
}

pub(super) fn find_omena_query_external_sif_for_edge<'a>(
    edge: &OmenaQuerySassModuleEdgeResolutionV0,
    external_sif_context: OmenaQueryExternalSifResolutionContext<'a>,
) -> Option<ResolvedExternalSif<'a>> {
    if edge.source.starts_with("sass:")
        || !edge.ambiguous_candidates.is_empty()
        || edge.resolution_kind == "invalidSassLoadPath"
    {
        return None;
    }
    let external_sifs = external_sif_context.external_sifs;
    if external_sifs
        .iter()
        .any(|input| !input.admitted_resolution_edges.is_empty())
    {
        // An admitted corpus is resolved only through its context map. A missing
        // or malformed edge must not borrow a context-free legacy alias.
        return find_admitted_sif(
            &crate::OmenaQueryExternalSifImportOriginV0::Document {
                style_path: edge.from_style_path.clone(),
            },
            &edge.source,
            crate::source::sass_directive(edge.edge_kind),
            external_sifs,
        );
    }
    if let Some(sif) = find_omena_query_external_sif(edge.source.as_str(), external_sifs) {
        return Some(ResolvedExternalSif {
            input: sif,
            admission: None,
        });
    }

    let resolver_package_manifests = external_sif_context
        .package_manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect::<Vec<_>>();
    collect_omena_resolver_style_module_source_candidates_with_load_path_roots(
        edge.from_style_path.as_str(),
        edge.source.as_str(),
        resolver_package_manifests.as_slice(),
        external_sif_context.bundler_path_mappings,
        external_sif_context.tsconfig_path_mappings,
        &[],
    )
    .into_iter()
    .find_map(|candidate| find_omena_query_external_sif(candidate.as_str(), external_sifs))
    .map(|input| ResolvedExternalSif {
        input,
        admission: None,
    })
}

pub(super) fn collect_sif_exported_sass_symbol_keys(
    resolved: ResolvedExternalSif<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
) -> BTreeSet<(&'static str, String)> {
    closure::selected(resolved, external_sifs)
        .members
        .keys()
        .cloned()
        .collect()
}

impl crate::OmenaSassBindingRangesV0 {
    /// Resolve in the importing document's admission context. Only legacy
    /// inputs without any admission edges may use a host-resolved URL.
    pub fn external_member(
        &self,
        style_path: &str,
        request: (&str, crate::SassDirectiveV0),
        resolved_url: Option<&str>,
        family: &'static str,
        name: &str,
        inputs: &[OmenaQueryExternalSifInputV0],
    ) -> Option<crate::OmenaExternalSassMemberV0> {
        let (source, directive) = request;
        if self.configured_request(source, directive)
            || !self.sass_requests().any(|observed| observed == request)
        {
            return None;
        }
        let resolved = if inputs
            .iter()
            .any(|input| !input.admitted_resolution_edges.is_empty())
        {
            find_admitted_sif(
                &crate::OmenaQueryExternalSifImportOriginV0::Document {
                    style_path: style_path.to_owned(),
                },
                source,
                directive,
                inputs,
            )?
        } else {
            let input = find_omena_query_external_sif(source, inputs)
                .or_else(|| find_omena_query_external_sif(resolved_url?, inputs))?;
            ResolvedExternalSif {
                input,
                admission: None,
            }
        };
        let surface = closure::selected(resolved, inputs);
        if surface.limitation.is_some() {
            return None;
        }
        surface
            .members
            .get(&(family, fold_sass_symbol_name(name)))?
            .as_deref()
            .cloned()
    }

    /// Only a module directive admits configuration. An import-only
    /// file with the same specifier is a separate evaluation.
    pub fn configured_request(&self, source: &str, directive: crate::SassDirectiveV0) -> bool {
        directive == crate::SassDirectiveV0::Module && self.configured_source(source)
    }

    pub fn configured_source(&self, source: &str) -> bool {
        self.configured_sources.contains(source)
    }
}

fn find_sif_dependency<'a>(
    resolved: ResolvedExternalSif<'_>,
    specifier: &str,
    directive: crate::SassDirectiveV0,
    external_sifs: &'a [OmenaQueryExternalSifInputV0],
) -> Option<ResolvedExternalSif<'a>> {
    if let Some(edge) = resolved.admission {
        return find_admitted_sif(
            &crate::OmenaQueryExternalSifImportOriginV0::Sif {
                initiating_document: edge.importer.initiating_document().map(ToOwned::to_owned),
                resolved_style_url: edge.resolved_style_url.clone(),
                artifact_hash: edge.sif_artifact_hash.clone(),
            },
            specifier,
            directive,
            external_sifs,
        );
    }
    let candidates =
        collect_sif_forward_canonical_url_candidates(&resolved.sif.canonical_url, specifier);
    let mut matching = candidates
        .iter()
        .filter_map(|candidate| find_omena_query_external_sif(candidate, external_sifs));
    let input = matching.next()?;
    matching
        .all(|other| other.sif == input.sif)
        .then_some(ResolvedExternalSif {
            input,
            admission: None,
        })
}

fn collect_sif_forward_canonical_url_candidates(
    base_canonical_url: &str,
    source: &str,
) -> Vec<String> {
    let mut candidates = BTreeSet::new();
    candidates.insert(source.to_string());
    if let Some(base_file_path) = base_canonical_url.strip_prefix("file://") {
        push_file_uri_forward_candidates(&mut candidates, base_file_path, source);
    }
    candidates.into_iter().collect()
}

fn push_file_uri_forward_candidates(
    candidates: &mut BTreeSet<String>,
    base_file_path: &str,
    source: &str,
) {
    if source.starts_with("sass:")
        || source.starts_with("http://")
        || source.starts_with("https://")
        || source.starts_with("file://")
        || source.starts_with("pkg:")
    {
        return;
    }
    let base_path = Path::new(base_file_path);
    let joined = if source.starts_with('/') {
        PathBuf::from(source)
    } else {
        base_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(source)
    };
    push_file_uri_style_path_candidates(candidates, joined.as_path());
}

fn push_file_uri_style_path_candidates(candidates: &mut BTreeSet<String>, path: &Path) {
    let has_extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some();
    if has_extension {
        push_file_uri_candidate(candidates, path);
        return;
    }
    for extension in ["scss", "sass", "css"] {
        let with_extension = path.with_extension(extension);
        push_file_uri_candidate(candidates, with_extension.as_path());
        if let Some(file_name) = path.file_name().and_then(|file_name| file_name.to_str()) {
            let partial = path
                .with_file_name(format!("_{file_name}"))
                .with_extension(extension);
            push_file_uri_candidate(candidates, partial.as_path());
        }
    }
}

fn push_file_uri_candidate(candidates: &mut BTreeSet<String>, path: &Path) {
    candidates.insert(omena_resolver::file_uri::path_to_file_uri_from_normalized_path(path));
}

fn find_omena_query_external_sif<'a>(
    canonical_url: &str,
    external_sifs: &'a [OmenaQueryExternalSifInputV0],
) -> Option<&'a OmenaQueryExternalSifInputV0> {
    let mut matches = external_sifs.iter().filter(|input| {
        omena_query_external_sif_canonical_urls_match(input.canonical_url.as_str(), canonical_url)
            || omena_query_external_sif_canonical_urls_match(
                input.sif.canonical_url.as_str(),
                canonical_url,
            )
    });
    let first = matches.next()?;
    matches.all(|other| other.sif == first.sif).then_some(first)
}

#[cfg(test)]
pub(super) fn omena_query_external_sif_canonical_urls_match(left: &str, right: &str) -> bool {
    omena_query_external_sif_canonical_urls_match_inner(left, right)
}

#[cfg(not(test))]
fn omena_query_external_sif_canonical_urls_match(left: &str, right: &str) -> bool {
    omena_query_external_sif_canonical_urls_match_inner(left, right)
}

fn omena_query_external_sif_canonical_urls_match_inner(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    let Some(left_path) = omena_query_external_sif_canonical_url_path(left) else {
        return false;
    };
    let Some(right_path) = omena_query_external_sif_canonical_url_path(right) else {
        return false;
    };
    canonicalize_omena_resolver_style_identity_path(left_path.as_str())
        == canonicalize_omena_resolver_style_identity_path(right_path.as_str())
}

fn omena_query_external_sif_canonical_url_path(canonical_url: &str) -> Option<String> {
    if let Some(path) = canonical_url.strip_prefix("file://") {
        return Some(path.to_string());
    }
    Path::new(canonical_url)
        .is_absolute()
        .then(|| canonical_url.to_string())
}

fn sif_forward_visibility_allows(
    forward: &omena_sif::OmenaSifForwardExportV1,
    symbol_kind: &'static str,
    name: &str,
) -> bool {
    let matches_filter = |filter_name: &String| {
        sass_forward_filter_name_matches_symbol(
            filter_name,
            forward.prefix.as_deref(),
            symbol_kind,
            name,
        )
    };
    if !forward.show.is_empty() {
        return forward.show.iter().any(matches_filter);
    }
    !forward.hide.iter().any(matches_filter)
}
