use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{
    ParsedExtendTargetFactKind, ParsedSassModuleEdgeFactKind, ParsedSelectorFactKind,
};

use super::super::parser_facade::collect_omena_query_omena_parser_style_facts_raw;
use super::external_sif::{
    OmenaQueryExternalSifResolutionContext,
    summarize_sass_module_cross_file_resolution_with_external_sifs,
};
use super::render::{canonical_sass_module_cycle, render_sass_module_cycle_from};
use super::sass_builtins::is_omena_query_sass_builtin_symbol_reference_resolved;
use super::sass_symbols::{collect_visible_sass_symbol_keys, sass_symbol_key};
use super::shared::*;
use super::substrate::OmenaQueryWorkspaceDiagnosticsSubstrateV0;
use super::substrate::collect_sass_module_graph_reachable_style_paths;
use super::types::LSP_DIAGNOSTIC_TAG_DEPRECATED;

pub fn summarize_omena_query_missing_sass_symbol_diagnostics(
    style_uri: &str,
    source: &str,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    symbols(&super::single_file::FileFacts::new(style_uri, source))
}
pub(super) fn symbols(
    input: &super::single_file::FileFacts<'_>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let source = input.resident.document.text();

    let facts = input.resident.document.facts();
    let bindings = input.resident.document.sass_bindings();

    let mut emitted = BTreeSet::new();
    let mut diagnostics = Vec::new();

    for (order, symbol) in facts.sass_symbols.iter().enumerate() {
        if !omena_query_sass_symbol_fact_kind_is_reference(symbol.kind)
            || bindings.declaration_for_read(order).is_some()
            || bindings.possible_capture_for_read(order)
        {
            continue;
        }
        if is_omena_query_sass_builtin_symbol_reference_resolved(
            &facts.sass_module_edges,
            symbol.symbol_kind,
            symbol.namespace.as_deref(),
            symbol.name.as_str(),
        ) {
            continue;
        }

        let start: u32 = symbol.range.start().into();
        let end: u32 = symbol.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if !emitted.insert((
            symbol.symbol_kind,
            symbol.namespace.clone(),
            symbol.name.clone(),
            byte_span.start,
            byte_span.end,
        )) {
            continue;
        }
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: "missingSassSymbol",
            severity: "warning",
            provenance: omena_query_evidence_graph_provenance![
                "omena-parser.sass-symbol-facts",
                "omena-query.style-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(
                source,
                input.resident.line_index(),
                byte_span,
            ),
            message: format!(
                "{} not found in this file.",
                format_query_sass_symbol_label(symbol.symbol_kind, symbol.name.as_str())
            ),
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

pub fn summarize_omena_query_missing_extend_target_diagnostics(
    style_uri: &str,
    source: &str,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    extend_targets(&super::single_file::FileFacts::new(style_uri, source))
}
pub(super) fn extend_targets(
    input: &super::single_file::FileFacts<'_>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let source = input.resident.document.text();
    let dialect = input.resident.document.dialect();
    if !matches!(
        dialect,
        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
    ) {
        return Vec::new();
    }

    let facts = input.resident.document.facts();
    if facts.extend_targets.is_empty() {
        return Vec::new();
    }

    let mut declared_placeholders = BTreeSet::new();
    let mut declared_classes = BTreeSet::new();
    for selector in &facts.selectors {
        match selector.kind {
            ParsedSelectorFactKind::Placeholder => {
                declared_placeholders.insert(selector.name.clone());
            }
            ParsedSelectorFactKind::Class => {
                declared_classes.insert(selector.name.clone());
            }
            ParsedSelectorFactKind::Id => {}
        }
    }

    let mut emitted = BTreeSet::new();
    let mut diagnostics = Vec::new();
    for target in &facts.extend_targets {
        if target.optional {
            continue;
        }
        let (resolved, label) = match target.kind {
            ParsedExtendTargetFactKind::Placeholder => (
                declared_placeholders.contains(&target.name),
                format!("%{}", target.name),
            ),
            ParsedExtendTargetFactKind::Class => (
                declared_classes.contains(&target.name),
                format!(".{}", target.name),
            ),
        };
        if resolved {
            continue;
        }
        let start: u32 = target.range.start().into();
        let end: u32 = target.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if !emitted.insert((byte_span.start, byte_span.end)) {
            continue;
        }
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: "missingExtendTarget",
            severity: "error",
            provenance: omena_query_evidence_graph_provenance![
                "omena-parser.extend-target-facts",
                "omena-query.missing-extend-target-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(source, input.resident.line_index(), byte_span),
            message: format!(
                "@extend target '{label}' does not exist in this file. dart-sass rejects this as a hard error."
            ),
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

pub(super) fn summarize_omena_query_missing_extend_target_diagnostics_for_workspace(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    substrate: &OmenaQueryWorkspaceDiagnosticsSubstrateV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return Vec::new();
    };
    let dialect = omena_parser_dialect_for_style_path(target_style_path);
    if !matches!(
        dialect,
        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
    ) {
        return Vec::new();
    }

    let target_facts =
        collect_omena_query_omena_parser_style_facts_raw(target.style_source.as_str(), dialect);
    if target_facts.extend_targets.is_empty() {
        return Vec::new();
    }
    let line_index = omena_query_line_index(target.style_source.as_str());

    let resolution = &substrate.sass_resolution;
    let reachable_paths =
        collect_sass_module_graph_reachable_style_paths(target_style_path, resolution);

    let mut declared_placeholders = BTreeSet::new();
    let mut declared_classes = BTreeSet::new();
    for source in style_sources {
        if !reachable_paths.contains(source.style_path.as_str()) {
            continue;
        }
        let facts = collect_omena_query_omena_parser_style_facts_raw(
            source.style_source.as_str(),
            omena_parser_dialect_for_style_path(source.style_path.as_str()),
        );
        for selector in facts.selectors {
            match selector.kind {
                ParsedSelectorFactKind::Placeholder => {
                    declared_placeholders.insert(selector.name);
                }
                ParsedSelectorFactKind::Class => {
                    declared_classes.insert(selector.name);
                }
                ParsedSelectorFactKind::Id => {}
            }
        }
    }

    let mut emitted = BTreeSet::new();
    let mut diagnostics = Vec::new();
    for extend_target in &target_facts.extend_targets {
        if extend_target.optional {
            continue;
        }
        let (resolved, label) = match extend_target.kind {
            ParsedExtendTargetFactKind::Placeholder => (
                declared_placeholders.contains(&extend_target.name),
                format!("%{}", extend_target.name),
            ),
            ParsedExtendTargetFactKind::Class => (
                declared_classes.contains(&extend_target.name),
                format!(".{}", extend_target.name),
            ),
        };
        if resolved {
            continue;
        }
        let start: u32 = extend_target.range.start().into();
        let end: u32 = extend_target.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if !emitted.insert((byte_span.start, byte_span.end)) {
            continue;
        }
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: "missingExtendTarget",
            severity: "error",
            provenance: omena_query_evidence_graph_provenance![
                "omena-parser.extend-target-facts",
                "omena-query.missing-extend-target-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(
                target.style_source.as_str(),
                &line_index,
                byte_span,
            ),
            message: format!(
                "@extend target '{label}' does not exist in the visible Sass module graph. dart-sass rejects this as a hard error."
            ),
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

pub fn summarize_omena_query_sass_import_deprecation_hints(
    style_uri: &str,
    source: &str,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    import_hints(&super::single_file::FileFacts::new(style_uri, source))
}
pub(super) fn import_hints(
    input: &super::single_file::FileFacts<'_>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let source = input.resident.document.text();
    let dialect = input.resident.document.dialect();
    if !matches!(
        dialect,
        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
    ) {
        return Vec::new();
    }

    let facts = input.resident.document.facts();

    facts
        .sass_module_edges
        .iter()
        .filter(|edge| edge.kind == ParsedSassModuleEdgeFactKind::Import)
        .filter(|edge| !edge.is_plain_css_import(source))
        .map(|edge| {
            let start: u32 = edge.range.start().into();
            let end: u32 = edge.range.end().into();
            OmenaQueryStyleDiagnosticV0 {
                code: "deprecatedSassImport",
                severity: "information",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-parser.sass-module-edges",
                    "omena-query.sass-import-deprecation-hints",
                ],
                range: parser_range_for_byte_span_with_line_index(
                    source,
                    input.resident.line_index(),
                    ParserByteSpanV0 {
                        start: start as usize,
                        end: end as usize,
                    },
                ),
                message: "Sass @import is deprecated; prefer @use or @forward.".to_string(),
                tags: vec![LSP_DIAGNOSTIC_TAG_DEPRECATED],
                create_custom_property: None,
                cascade_narrowing: None,
                cascade_confidence: None,
                polynomial_provenance: None,
                cross_file_scc: None,
            }
        })
        .collect()
}

pub fn summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace_with_sifs(
        target_style_path,
        style_sources,
        package_manifests,
        &[],
        &[],
        &[],
    )
}

fn summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace_with_sifs(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    if !style_sources
        .iter()
        .any(|source| source.style_path == target_style_path)
    {
        return Vec::new();
    }
    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let resolution = summarize_sass_module_cross_file_resolution_with_external_sifs(
        &style_fact_entries,
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        external_sifs,
        None,
    );
    summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace_with_sifs_from_substrate(
        target_style_path,
        style_sources,
        package_manifests,
        external_sifs,
        bundler_path_mappings,
        tsconfig_path_mappings,
        &style_fact_entries,
        &resolution,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace_with_sifs_from_substrate(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
    mut repairs: Option<&mut super::repairs::Sites>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return Vec::new();
    };
    let Some(entry) = style_fact_entries
        .iter()
        .find(|e| e.style_path == target_style_path && e.style_source == target.style_source)
    else {
        return Vec::new();
    };
    let facts = entry.document().facts();
    if !facts
        .sass_symbols
        .iter()
        .any(|symbol| omena_query_sass_symbol_fact_kind_is_reference(symbol.kind))
    {
        return Vec::new();
    }
    let bindings = entry.document().sass_bindings();
    let facts_by_path = style_fact_entries
        .iter()
        .map(|entry| (entry.style_path.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let external_sif_context = OmenaQueryExternalSifResolutionContext {
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        external_sifs,
    };
    let visible_symbols = collect_visible_sass_symbol_keys(
        target_style_path,
        &facts_by_path,
        resolution,
        external_sif_context,
    );
    let line_index = omena_query_line_index(target.style_source.as_str());
    let mut emitted = BTreeSet::new();
    let mut diagnostics = Vec::new();

    for (order, symbol) in facts.sass_symbols.iter().enumerate() {
        if !omena_query_sass_symbol_fact_kind_is_reference(symbol.kind)
            || bindings.declaration_for_read(order).is_some()
            || bindings.possible_capture_for_read(order)
        {
            continue;
        }
        let key = sass_symbol_key(
            symbol.symbol_kind,
            symbol.namespace.clone(),
            symbol.name.clone(),
        );
        if visible_symbols.contains(&key, usize::from(symbol.range.start())) {
            continue;
        }
        if is_omena_query_sass_builtin_symbol_reference_resolved(
            &facts.sass_module_edges,
            symbol.symbol_kind,
            symbol.namespace.as_deref(),
            symbol.name.as_str(),
        ) {
            continue;
        }

        let start: u32 = symbol.range.start().into();
        let end: u32 = symbol.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if !emitted.insert((
            symbol.symbol_kind,
            symbol.namespace.clone(),
            symbol.name.clone(),
            byte_span.start,
            byte_span.end,
        )) {
            continue;
        }
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: "missingSassSymbol",
            severity: "warning",
            provenance: omena_query_evidence_graph_provenance![
                "omena-parser.sass-symbol-facts",
                "omena-query.graph-aware-sass-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(
                target.style_source.as_str(),
                &line_index,
                byte_span,
            ),
            message: format!(
                "{} not found in the visible Sass module graph.",
                format_query_sass_symbol_label(symbol.symbol_kind, symbol.name.as_str())
            ),
            tags: Vec::new(),
            create_custom_property: None,
            cascade_narrowing: None,
            cascade_confidence: None,
            polynomial_provenance: None,
            cross_file_scc: None,
        });
        if symbol.namespace.is_none()
            && let Some(sites) = &mut repairs
        {
            sites.symbol(
                diagnostics.last(),
                target_style_path,
                symbol.symbol_kind,
                &symbol.name,
            );
        }
    }

    diagnostics
}

pub(super) fn summarize_omena_query_sass_use_cycle_diagnostics_for_workspace(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    substrate: &OmenaQueryWorkspaceDiagnosticsSubstrateV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return Vec::new();
    };
    let resolution = &substrate.sass_resolution;
    if resolution.cycles.is_empty() {
        return Vec::new();
    }

    let target_facts = collect_omena_query_omena_parser_style_facts_raw(
        target.style_source.as_str(),
        omena_parser_dialect_for_style_path(target_style_path),
    );
    let line_index = omena_query_line_index(target.style_source.as_str());

    let mut emitted = BTreeSet::new();
    let mut diagnostics = Vec::new();

    for cycle in &resolution.cycles {
        if !cycle.path.iter().any(|node| node == target_style_path) {
            continue;
        }
        let canonical_cycle = canonical_sass_module_cycle(&cycle.path);
        let Some(next_module) = cycle
            .path
            .windows(2)
            .find(|window| window[0] == target_style_path)
            .map(|window| window[1].clone())
        else {
            continue;
        };
        let Some(loop_edge) = resolution.edges.iter().find(|edge| {
            edge.from_style_path == target_style_path
                && edge.resolved_style_path.as_deref() == Some(next_module.as_str())
        }) else {
            continue;
        };
        let Some(fact) = target_facts.sass_module_edges.iter().find(|fact| {
            fact.source == loop_edge.source
                && parsed_sass_module_edge_fact_kind_matches(fact.kind, loop_edge.edge_kind)
        }) else {
            continue;
        };
        let start: u32 = fact.range.start().into();
        let end: u32 = fact.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if !emitted.insert((byte_span.start, byte_span.end, canonical_cycle.clone())) {
            continue;
        }
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: "sassUseCycle",
            severity: "error",
            provenance: omena_query_evidence_graph_provenance![
                "omena-query.sass-module-cross-file-resolution",
                "omena-query.sass-use-cycle-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(
                target.style_source.as_str(),
                &line_index,
                byte_span,
            ),
            message: format!(
                "Sass module loop: {}. dart-sass rejects this as a hard error.",
                render_sass_module_cycle_from(&canonical_cycle, target_style_path)
            ),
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

pub(super) fn summarize_omena_query_unresolved_sass_import_diagnostics_for_workspace(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    substrate: &OmenaQueryWorkspaceDiagnosticsSubstrateV0,
    external_sifs: &[OmenaQueryExternalSifInputV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return Vec::new();
    };
    let Some(entry) = substrate
        .style_fact_entries
        .iter()
        .find(|entry| entry.style_path == target_style_path)
    else {
        return Vec::new();
    };
    unresolved_sass_import_diagnostics_from_edges(
        target_style_path,
        &target.style_source,
        entry.document().facts(),
        substrate.sass_resolution.edges.iter().filter_map(|edge| {
            (edge.from_style_path == target_style_path
                && !(edge.status == "unresolved"
                    && edge.ambiguous_candidates.is_empty()
                    && super::external_sif::has_admitted_sif_for_edge(edge, external_sifs)))
            .then_some(ResolvedSassImportEdgeForDiagnostic {
                source: edge.source.as_str(),
                edge_kind: edge.edge_kind,
                status: edge.status,
                ambiguous: edge.ambiguous_candidates.clone(),
            })
        }),
    )
}

pub fn summarize_omena_query_target_unresolved_sass_import_diagnostics_for_workspace_paths(
    target_style_path: &str,
    target_style_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    crate::OmenaWorkspaceEngineV0::default().target_sass_import_diagnostics(
        target_style_path,
        target_style_source,
        style_sources,
        &OmenaQueryStyleResolutionInputsV0 {
            package_manifests: package_manifests.to_vec(),
            ..Default::default()
        },
        &[],
    )
}

impl crate::OmenaWorkspaceEngineV0 {
    /// Immediate diagnostics resolve just the importing document. Membership
    /// and routing inputs are the same as in the subsequent workspace graph.
    pub fn target_sass_import_diagnostics(
        &self,
        target_style_path: &str,
        target_style_source: &str,
        style_sources: &[OmenaQueryStyleSourceInputV0],
        inputs: &OmenaQueryStyleResolutionInputsV0,
        external_sifs: &[OmenaQueryExternalSifInputV0],
    ) -> Vec<OmenaQueryStyleDiagnosticV0> {
        let dialect = omena_parser_dialect_for_style_path(target_style_path);
        let resident = self.document(
            0,
            target_style_path,
            crate::workspace_engine::fnv64_source_content(target_style_source),
            target_style_source,
            dialect,
        );
        let facts = resident.document.facts();
        if facts.sass_module_edges.is_empty() {
            return Vec::new();
        }
        let paths = style_sources
            .iter()
            .map(|source| resolver_style_path(&source.style_path))
            .collect::<BTreeSet<_>>();
        let available = paths.iter().map(String::as_str).collect::<BTreeSet<_>>();
        let manifests = crate::source::resolver_manifests(&inputs.package_manifests);
        let resolver = omena_resolver::SassResolverV0 {
            manifests: &manifests,
            bundler: &inputs.bundler_path_mappings,
            tsconfig: &inputs.tsconfig_path_mappings,
            load_paths: inputs.sass_load_paths.as_deref(),
        };
        let index = std::cell::LazyCell::new(|| {
            omena_resolver::build_omena_resolver_style_module_confirmation_identity_index(
                &available,
                &inputs.disk_style_path_identities,
            )
        });
        let origin = crate::OmenaQueryExternalSifImportOriginV0::Document {
            style_path: target_style_path.to_owned(),
        };
        let is_sass = matches!(
            dialect,
            OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
        );
        let resolution = facts
            .sass_module_edges
            .iter()
            .filter(|fact| !is_sass || !fact.is_plain_css_import(target_style_source))
            .filter_map(|fact| {
                let kind = parsed_sass_module_edge_fact_kind_label(fact.kind);
                let selected = resolve_sass_edge(
                    target_style_path,
                    &fact.source,
                    kind,
                    &available,
                    resolver,
                    Some(&index),
                );
                if selected.resolution.resolved_style_path.is_some()
                    || selected.resolution.resolution_kind == "externalIgnored"
                {
                    return None;
                }
                if selected.ambiguous.is_empty()
                    && !external_sifs.is_empty()
                    && super::external_sif::find_admitted_sif(
                        &origin,
                        &fact.source,
                        crate::source::sass_directive(kind),
                        external_sifs,
                    )
                    .is_some()
                {
                    return None;
                }
                Some(ResolvedSassImportEdgeForDiagnostic {
                    source: &fact.source,
                    edge_kind: kind,
                    status: "unresolved",
                    ambiguous: selected.ambiguous,
                })
            });
        let mut diagnostics = unresolved_sass_import_diagnostics_from_edges(
            target_style_path,
            target_style_source,
            facts,
            resolution,
        );
        apply_omena_query_checker_product_gate_to_style_diagnostics(&mut diagnostics);
        diagnostics
    }
}

#[derive(Debug, Clone)]
struct ResolvedSassImportEdgeForDiagnostic<'a> {
    source: &'a str,
    edge_kind: &'a str,
    status: &'a str,
    ambiguous: Vec<String>,
}

fn unresolved_sass_import_diagnostics_from_edges<'a>(
    target_style_path: &str,
    target_style_source: &str,
    target_facts: &omena_parser::ParsedStyleFacts,
    edges: impl IntoIterator<Item = ResolvedSassImportEdgeForDiagnostic<'a>>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let dialect = omena_parser_dialect_for_style_path(target_style_path);
    // Plain CSS imports are runtime URLs. An incomplete workspace graph
    // cannot turn them into Dart Sass compilation failures.
    if dialect == OmenaParserStyleDialect::Css {
        return Vec::new();
    }
    let line_index = omena_query_line_index(target_style_source);
    let mut emitted = BTreeSet::new();
    let mut diagnostics = Vec::new();

    let issues = edges
        .into_iter()
        .filter(|edge| {
            edge.status == "unresolved"
                && (!edge.ambiguous.is_empty()
                    || sass_module_source_is_workspace_local(edge.source))
        })
        .map(|edge| ((edge.edge_kind, edge.source), edge))
        .collect::<BTreeMap<_, _>>();
    for fact in &target_facts.sass_module_edges {
        if matches!(
            omena_parser_dialect_for_style_path(target_style_path),
            OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
        ) && fact.is_plain_css_import(target_style_source)
        {
            continue;
        }
        let Some(edge) = issues.get(&(
            parsed_sass_module_edge_fact_kind_label(fact.kind),
            fact.source.as_str(),
        )) else {
            continue;
        };
        let start: u32 = fact.range.start().into();
        let end: u32 = fact.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if !emitted.insert((byte_span.start, byte_span.end)) {
            continue;
        }
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: if edge.ambiguous.is_empty() {
                "missing-module"
            } else {
                "ambiguousSassModule"
            },
            severity: "error",
            provenance: omena_query_evidence_graph_provenance![
                "omena-query.sass-module-cross-file-resolution",
                "omena-query.unresolved-sass-import-diagnostics",
            ],
            range: parser_range_for_byte_span_with_line_index(
                target_style_source,
                &line_index,
                byte_span,
            ),
            message: if !edge.ambiguous.is_empty() {
                format!(
                    "Ambiguous Sass module '{}'. Conflicting candidates: {}",
                    edge.source,
                    edge.ambiguous.join(", ")
                )
            } else if dialect == OmenaParserStyleDialect::Less {
                format!(
                    "Cannot resolve Less import '{}' in this workspace.",
                    edge.source
                )
            } else {
                format!(
                    "Cannot resolve Sass module '{}'. dart-sass rejects this as a hard error.",
                    edge.source
                )
            },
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

pub(in crate::style) fn sass_module_source_is_workspace_local(source: &str) -> bool {
    let trimmed = source.trim();
    trimmed.starts_with("./") || trimmed.starts_with("../") || trimmed.starts_with('/')
}

fn parsed_sass_module_edge_fact_kind_matches(
    fact_kind: ParsedSassModuleEdgeFactKind,
    edge_kind: &str,
) -> bool {
    matches!(
        (fact_kind, edge_kind),
        (ParsedSassModuleEdgeFactKind::Use, "sassUse")
            | (ParsedSassModuleEdgeFactKind::Forward, "sassForward")
            | (ParsedSassModuleEdgeFactKind::Import, "sassImport")
    )
}

fn parsed_sass_module_edge_fact_kind_label(
    fact_kind: ParsedSassModuleEdgeFactKind,
) -> &'static str {
    match fact_kind {
        ParsedSassModuleEdgeFactKind::Use => "sassUse",
        ParsedSassModuleEdgeFactKind::Forward => "sassForward",
        ParsedSassModuleEdgeFactKind::Import => "sassImport",
    }
}
