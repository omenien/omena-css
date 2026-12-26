use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use omena_syntax::ident::ClassNameV0;

use super::shared::*;

mod shared_walk;

pub(in crate::style) use shared_walk::{
    OmenaQueryUnusedSelectorSharedV0, collect_observed_usage,
    collect_omena_query_unused_selector_shared,
};
#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
pub use shared_walk::{
    read_unused_selector_shared_walk_count_for_test,
    reset_unused_selector_shared_walk_count_for_test,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryCssModuleExportUsageStatusV0 {
    Used,
    Unused,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryCssModulesUnusedExportSkipReasonV0 {
    NoSourceDocuments,
    UnresolvedImportEdge,
    UnresolvedStyleImport,
    UnresolvedDynamicUsage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleExportUsageV0 {
    #[serde(serialize_with = "OmenaQueryModuleIdV0::serialize_path")]
    pub module_id: OmenaQueryModuleIdV0,
    pub style_path: String,
    pub export_name: String,
    pub status: OmenaQueryCssModuleExportUsageStatusV0,
    pub precision: FactPrecision,
    pub skip_reasons: Vec<OmenaQueryCssModulesUnusedExportSkipReasonV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesUnusedExportDiagnosticV0 {
    pub code: &'static str,
    pub severity: &'static str,
    #[serde(serialize_with = "OmenaQueryModuleIdV0::serialize_path")]
    pub module_id: OmenaQueryModuleIdV0,
    pub style_path: String,
    pub export_name: String,
    pub message: String,
    pub precision: FactPrecision,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesUnusedExportSkipReasonCountV0 {
    pub reason: OmenaQueryCssModulesUnusedExportSkipReasonV0,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesExportUsageReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub export_count: usize,
    pub used_export_count: usize,
    pub unused_export_count: usize,
    pub skipped_export_count: usize,
    pub unresolved_import_edge_count: usize,
    pub exports: Vec<OmenaQueryCssModuleExportUsageV0>,
    pub diagnostics: Vec<OmenaQueryCssModulesUnusedExportDiagnosticV0>,
    pub skip_reason_counts: Vec<OmenaQueryCssModulesUnusedExportSkipReasonCountV0>,
}

pub fn summarize_omena_query_css_modules_export_usage(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    classname_transform: Option<&str>,
) -> OmenaQueryCssModulesExportUsageReportV0 {
    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let resolution =
        summarize_css_modules_cross_file_resolution(&style_fact_entries, package_manifests);
    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index =
        build_omena_resolver_style_module_confirmation_identity_index(&available_style_paths, &[]);
    let shared = collect_omena_query_unused_selector_shared(
        &style_fact_entries,
        source_documents,
        package_manifests,
        classname_transform,
        &[],
        &[],
        &[],
        Some(&resolver_identity_index),
        false,
    );
    let unresolved_import_style_paths = resolution
        .edges
        .iter()
        .filter(|edge| edge.resolved_style_path.is_none())
        .map(|edge| edge.from_style_path.as_str())
        .collect::<BTreeSet<_>>();
    let mut exports = Vec::new();
    let mut skip_reason_counts = BTreeMap::new();
    for entry in &style_fact_entries {
        let skip_reasons = export_usage_skip_reasons(
            entry.style_path.as_str(),
            source_documents,
            unresolved_import_style_paths.contains(entry.style_path.as_str()),
            shared.as_ref(),
        );
        let unresolved_provider_count = skip_reasons.len();
        let effective_precision = omena_query_core::fact_precision_from_analysis_precision(
            &OmenaQueryAnalysisPrecisionV0::new(
                "omena-query.analysis-precision",
                AnalysisPrecisionV1::from_axes(
                    ValueDomainPrecisionV1::StyleModuleResolution,
                    FlowPrecisionV1::SourceSelectorUsage,
                    ContextPrecisionV1::PerModuleExport,
                    ProviderCompletenessV1::from_unresolved_count(unresolved_provider_count),
                    WorldAssumptionV1::from_closed_world(unresolved_provider_count == 0),
                    RevisionIdentityV1::WorkspaceSnapshot,
                ),
            ),
        );
        let used_in_module = shared
            .as_ref()
            .and_then(|shared| shared.used_selectors.get(entry.style_path.as_str()));
        for export_name in entry
            .facts
            .class_selector_names
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>()
        {
            let status = if !skip_reasons.is_empty() {
                OmenaQueryCssModuleExportUsageStatusV0::Skipped
            } else if used_in_module
                .is_some_and(|used| class_name_set_contains(used, export_name.as_str()))
            {
                OmenaQueryCssModuleExportUsageStatusV0::Used
            } else {
                OmenaQueryCssModuleExportUsageStatusV0::Unused
            };
            for reason in &skip_reasons {
                *skip_reason_counts.entry(*reason).or_insert(0usize) += 1;
            }
            let Some(module_id) = entry.module_id.clone() else {
                continue;
            };
            exports.push(OmenaQueryCssModuleExportUsageV0 {
                module_id,
                style_path: entry.style_path.clone(),
                export_name,
                status,
                precision: effective_precision,
                skip_reasons: skip_reasons.clone(),
            });
        }
    }
    exports.sort_by(|left, right| {
        left.style_path
            .cmp(&right.style_path)
            .then_with(|| left.export_name.cmp(&right.export_name))
    });

    let diagnostics = exports
        .iter()
        .filter(|export| export.status == OmenaQueryCssModuleExportUsageStatusV0::Unused)
        .map(|export| OmenaQueryCssModulesUnusedExportDiagnosticV0 {
            code: "unusedModuleExport",
            severity: "hint",
            module_id: export.module_id.clone(),
            style_path: export.style_path.clone(),
            export_name: export.export_name.clone(),
            message: format!(
                "CSS Module export '.{}' is declared but never used.",
                export.export_name
            ),
            precision: export.precision,
        })
        .collect::<Vec<_>>();
    let used_export_count = exports
        .iter()
        .filter(|export| export.status == OmenaQueryCssModuleExportUsageStatusV0::Used)
        .count();
    let skipped_export_count = exports
        .iter()
        .filter(|export| export.status == OmenaQueryCssModuleExportUsageStatusV0::Skipped)
        .count();

    OmenaQueryCssModulesExportUsageReportV0 {
        schema_version: "0",
        product: "omena-query.css-modules-export-usage",
        export_count: exports.len(),
        used_export_count,
        unused_export_count: diagnostics.len(),
        skipped_export_count,
        unresolved_import_edge_count: resolution.unresolved_import_edge_count,
        exports,
        diagnostics,
        skip_reason_counts: skip_reason_counts
            .into_iter()
            .map(
                |(reason, count)| OmenaQueryCssModulesUnusedExportSkipReasonCountV0 {
                    reason,
                    count,
                },
            )
            .collect(),
    }
}

fn export_usage_skip_reasons(
    style_path: &str,
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    has_unresolved_import_edge: bool,
    shared: Option<&OmenaQueryUnusedSelectorSharedV0>,
) -> Vec<OmenaQueryCssModulesUnusedExportSkipReasonV0> {
    let mut reasons = BTreeSet::new();
    if source_documents.is_empty() {
        reasons.insert(OmenaQueryCssModulesUnusedExportSkipReasonV0::NoSourceDocuments);
    }
    if has_unresolved_import_edge {
        reasons.insert(OmenaQueryCssModulesUnusedExportSkipReasonV0::UnresolvedImportEdge);
    }
    if shared.is_some_and(|shared| shared.target_has_unresolved_style_import(style_path)) {
        reasons.insert(OmenaQueryCssModulesUnusedExportSkipReasonV0::UnresolvedStyleImport);
    }
    if shared.is_some_and(|shared| shared.unresolved_dynamic_usage.contains(style_path)) {
        reasons.insert(OmenaQueryCssModulesUnusedExportSkipReasonV0::UnresolvedDynamicUsage);
    }
    reasons.into_iter().collect()
}

pub fn summarize_omena_query_unused_selector_style_diagnostics(
    target_style_path: &str,
    target_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    classname_transform: Option<&str>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings(
        target_style_path,
        target_source,
        style_sources,
        source_documents,
        package_manifests,
        classname_transform,
        &[],
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings(
    target_style_path: &str,
    target_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    classname_transform: Option<&str>,
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    if source_documents.is_empty() {
        return Vec::new();
    }

    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index =
        build_omena_resolver_style_module_confirmation_identity_index(&available_style_paths, &[]);
    summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings_from_entries(
        target_style_path,
        target_source,
        &style_fact_entries,
        source_documents,
        package_manifests,
        classname_transform,
        bundler_path_mappings,
        tsconfig_path_mappings,
        &[],
        Some(&resolver_identity_index),
        false,
    )
}

/// The per-target remainder: two set lookups plus a parse of the target.
pub(in crate::style) fn summarize_omena_query_unused_selector_style_diagnostics_with_shared(
    target_style_path: &str,
    target_source: &str,
    shared: &OmenaQueryUnusedSelectorSharedV0,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    if shared.unresolved_dynamic_usage.contains(target_style_path) {
        return Vec::new();
    }
    // RFC-0007-J (#50): when a source document imports a style module via a specifier we cannot
    // resolve (e.g. a workspace alias `@/styles/a.module.scss` with no tsconfig/bundler path
    // mapping wired in), we do not know which module its `cx('foo')`/`styles.foo` references point
    // at — so we cannot prove any selector is unused. References/goto stay lenient with that
    // ambiguity; the negative assertion (`unusedSelector`) must be conservative to match, instead
    // of dimming every selector in the file. Treat such documents as "possibly using" and skip the
    // lint for this target rather than emitting a wall of false positives.
    if shared.target_has_unresolved_style_import(target_style_path) {
        return Vec::new();
    }

    let dialect = omena_parser_dialect_for_style_path(target_style_path);
    let target_facts = collect_omena_query_omena_parser_style_facts_raw(target_source, dialect);
    let line_index = omena_query_line_index(target_source);
    let used_in_target = shared
        .used_selectors
        .get(target_style_path)
        .cloned()
        .unwrap_or_default();
    let mut emitted = BTreeSet::new();

    target_facts
        .selectors
        .into_iter()
        .filter(|selector| selector.kind == ParsedSelectorFactKind::Class)
        .filter(|selector| !class_name_set_contains(&used_in_target, selector.name.as_str()))
        .filter_map(|selector| {
            let start: u32 = selector.range.start().into();
            let end: u32 = selector.range.end().into();
            if !emitted.insert(selector.name.clone()) {
                return None;
            }
            Some(OmenaQueryStyleDiagnosticV0 {
                code: "unusedSelector",
                severity: "hint",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-parser.selector-facts",
                    "omena-query.source-selector-usage",
                ],
                range: parser_range_for_byte_span_with_line_index(
                    target_source,
                    &line_index,
                    ParserByteSpanV0 {
                        start: start as usize,
                        end: end as usize,
                    },
                ),
                message: format!("Selector '.{}' is declared but never used.", selector.name),
                tags: vec![LSP_DIAGNOSTIC_TAG_UNNECESSARY],
                create_custom_property: None,
                cascade_narrowing: None,
                cascade_confidence: None,
                polynomial_provenance: None,
                cross_file_scc: None,
            })
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings_from_entries(
    target_style_path: &str,
    target_source: &str,
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    classname_transform: Option<&str>,
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    disk_style_path_identities: &[OmenaResolverStyleModuleDiskCandidateIdentityV0],
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    source_corpus_complete: bool,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let Some(shared) = collect_omena_query_unused_selector_shared(
        style_fact_entries,
        source_documents,
        package_manifests,
        classname_transform,
        bundler_path_mappings,
        tsconfig_path_mappings,
        disk_style_path_identities,
        resolver_identity_index,
        source_corpus_complete,
    ) else {
        return Vec::new();
    };
    summarize_omena_query_unused_selector_style_diagnostics_with_shared(
        target_style_path,
        target_source,
        &shared,
    )
}

struct SourceSelectorUsageResolutionContext<'a> {
    entries: &'a [OmenaQueryStyleFactEntry],
    available_style_paths: &'a BTreeSet<&'a str>,
    source_documents: &'a [OmenaQuerySourceDocumentInputV0],
    package_manifests: &'a [OmenaQueryStylePackageManifestV0],
    aliases_by_path: &'a BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    bundler_path_mappings: &'a [OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &'a [OmenaResolverTsconfigPathMappingV0],
    disk_style_path_identities: &'a [OmenaResolverStyleModuleDiskCandidateIdentityV0],
    resolver_identity_index: Option<&'a OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
}

fn collect_omena_query_source_selector_usage_by_style(
    context: SourceSelectorUsageResolutionContext<'_>,
    mut capture: Option<&mut crate::style::usage_proof::Capture>,
) -> (
    BTreeMap<String, BTreeSet<String>>,
    BTreeSet<String>,
    BTreeSet<String>,
    bool,
) {
    let mut used_selectors = BTreeMap::<String, BTreeSet<String>>::new();
    let mut unresolved_dynamic_usage = BTreeSet::<String>::new();
    let mut unresolved_style_import_targets = BTreeSet::<String>::new();
    let mut has_unbounded_unresolved_style_import = false;

    let mut tables = BTreeMap::new();
    let manifests = std::cell::OnceCell::new();
    for document in context.source_documents {
        let indexed = document.source_syntax_index.as_ref().filter(|index| {
            index.module_reads.as_ref().map_or_else(
                || source_syntax_index_has_style_usage_facts(index),
                |r| r.matches(&document.source_path, &document.source_source),
            )
        });
        let reads = indexed.and_then(|index| index.module_reads.as_deref());
        // Cache only the resource lookup in this input context. Its uses stay
        // separate, including multiple host requests at the same path.
        let mut paths = BTreeMap::new();
        let mut resolve = |specifier: &str| -> Option<String> {
            if let Some(path) = paths.get(specifier) {
                return Option::<String>::clone(path);
            }
            let path = resolve_style_module_source_with_path_mappings_and_identity_index(
                &document.source_path,
                specifier,
                context.available_style_paths,
                context.package_manifests,
                context.bundler_path_mappings,
                context.tsconfig_path_mappings,
                context.disk_style_path_identities,
                context.resolver_identity_index,
            );
            paths.insert(specifier.to_owned(), path.clone());
            path
        };
        // A current index already records qualified and unbound requests.
        // External indexes without such evidence keep the legacy recovery.
        let observed = if reads.is_none()
            && (indexed.is_none()
                || document.source_source.contains("import")
                || document.source_source.contains("export"))
        {
            Some(crate::analyze_omena_query_source_with_resolver(
                &document.source_path,
                &document.source_source,
                None,
                |requests| {
                    requests
                        .style_imports()
                        .filter(|i| i.specifier != "classnames/bind")
                        .filter_map(|i| {
                            resolve(&i.specifier).map(|target| i.style_resolution(&target))
                        })
                        .collect()
                },
            ))
        } else {
            None
        };
        let requests = reads
            .map(|r| &r.occurrences)
            .or_else(|| observed.as_ref().map(|a| &a.requests.occurrences));
        let rebuilt = observed.as_ref().map(|a| &a.syntax.source_syntax_index);
        let Some(index) = indexed.or(rebuilt) else {
            continue;
        };
        // Retain external, type-refined and index-only facts. Older providers
        // may only resolve default imports, so recover missing symbol reads
        // from the same AST used for resource discovery.
        // Recover only declarations missing from an older index. The same
        // symbol may have many reads. Preserve its original resolution as a unit.
        let mut accesses = index.module_accesses.iter().collect::<Vec<_>>();
        if let Some(rebuilt) = rebuilt
            && indexed.is_some()
        {
            let observed = index
                .module_accesses
                .iter()
                .map(|a| &a.declaration_id)
                .collect::<BTreeSet<_>>();
            accesses.extend(
                rebuilt
                    .module_accesses
                    .iter()
                    .filter(|a| !observed.contains(&a.declaration_id)),
            );
        }
        // A recovered document may have lost the expression after a valid
        // import. Do not turn the surviving prefix into an absence proof.
        let partial = reads.is_some_and(|r| !r.complete)
            || observed.as_ref().is_some_and(|a| !a.requests.complete);
        if partial
            && requests.is_none_or(Vec::is_empty)
            && ["import", "export", "require"]
                .iter()
                .any(|token| document.source_source.contains(token))
        {
            has_unbounded_unresolved_style_import = true;
        }
        let mut unresolved = false;
        if let Some(requests) = requests {
            for request in requests {
                if request.type_only {
                    continue;
                }
                let additional = request.needs_usage_observation();
                if !partial
                    && !additional
                    && indexed.is_some()
                    && !document.has_unresolved_style_import
                {
                    continue;
                }
                let Some(resource) = request.resource() else {
                    // Computed imports have no finite workspace target here.
                    has_unbounded_unresolved_style_import = true;
                    continue;
                };
                if !specifier_targets_style_module(resource)
                    && !reads.is_some_and(|r| r.resources.contains_key(resource))
                    && omena_resolver::source_style_route(
                        &document.source_path,
                        resource,
                        context.bundler_path_mappings,
                        context.tsconfig_path_mappings,
                        manifests.get_or_init(|| {
                            crate::source::resolver_manifests(context.package_manifests)
                        }),
                    ) == omena_resolver::SourceStyleRouteV0::Other
                {
                    continue;
                }
                let Some(target) = resolve(resource) else {
                    unresolved = true;
                    match shared_walk::classify_unresolved_style_import_scope(
                        &document.source_path,
                        resource,
                        context.available_style_paths,
                        context.bundler_path_mappings,
                        context.tsconfig_path_mappings,
                    ) {
                        shared_walk::UnresolvedStyleImportScopeV0::BoundedTargets(targets) => {
                            unresolved_style_import_targets.extend(targets)
                        }
                        shared_walk::UnresolvedStyleImportScopeV0::UnboundedWorkspace => {
                            has_unbounded_unresolved_style_import = true
                        }
                    }
                    continue;
                };
                if reads
                    .and_then(|r| r.resources.get(resource))
                    .is_some_and(|r| !r.confirmed)
                {
                    unresolved = true;
                    unresolved_style_import_targets.insert(target);
                    continue;
                }
                if partial {
                    unresolved_style_import_targets.insert(target);
                    continue;
                }
                if !additional {
                    continue;
                }
                if request.kind == crate::OmenaQuerySourceModuleRequestKindV0::Ordinary
                    && request.form == crate::OmenaQuerySourceModuleRequestFormV0::Static
                {
                    // The symbol index below owns actual reads. Older sidecars
                    // without those facts must not prove absence.
                    if indexed.is_some()
                        && request.bindings.iter().any(|b| {
                            b.remote.as_deref().is_some_and(|name| {
                                !matches!(name, "default" | "classExports" | "valueExports")
                            }) && !accesses
                                .iter()
                                .any(|a| a.declaration_id == b.local.declaration_id)
                        })
                    {
                        unresolved_dynamic_usage.insert(target);
                    }
                } else {
                    // A stylesheet, URL, string, side effect or dynamic module
                    // may observe the entire resource. Do not invent a class
                    // access, and do not certify a deletion for this module.
                    unresolved_dynamic_usage.insert(target);
                }
            }
        }
        if indexed.is_some() && document.has_unresolved_style_import && !unresolved {
            // An unresolved sidecar edge which cannot be recovered from the
            // text has no defensible narrower scope.
            has_unbounded_unresolved_style_import = true;
        }
        for access in accesses {
            use crate::style::source_bindings::{Table, Target};
            if access.reads.is_empty() {
                continue;
            }
            let path = source_usage_available_style_path(
                access.target_style_uri.clone(),
                context.available_style_paths,
            );
            let table = tables.entry(path.clone()).or_insert_with(|| {
                context
                    .entries
                    .iter()
                    .find(|e| e.style_path == path)
                    .map(Table::from_entry)
            });
            match table.as_ref().map(|t| t.resolve(access)) {
                Some(Target::Class(key)) => {
                    if let Some(trace) = capture.as_deref_mut() {
                        trace.access(document, access, &path, key);
                    }
                    record_omena_query_used_source_selector(
                        path,
                        key.into(),
                        context.aliases_by_path,
                        &mut used_selectors,
                    )
                }
                // Configured spellings are exact public aliases. CSS escape
                // equivalence alone cannot create a JavaScript property.
                Some(Target::Missing)
                    if access.namespace == crate::OmenaQuerySourceModuleNamespaceV0::Class =>
                {
                    if let Some(aliases) = context.aliases_by_path.get(&path)
                        && let Some(name) = access.name.as_ref()
                        && let Some(names) = aliases.get(name)
                    {
                        used_selectors
                            .entry(path)
                            .or_default()
                            .extend(names.iter().cloned());
                    }
                }
                Some(Target::Dynamic) | None
                    if access.namespace != crate::OmenaQuerySourceModuleNamespaceV0::Value =>
                {
                    unresolved_dynamic_usage.insert(path);
                }
                _ => {}
            }
        }
        collect_omena_query_source_selector_usage_from_syntax_index(
            document,
            index,
            &context,
            &mut tables,
            &mut used_selectors,
            &mut unresolved_dynamic_usage,
            capture.as_deref_mut(),
        );
    }

    (
        used_selectors,
        unresolved_dynamic_usage,
        unresolved_style_import_targets,
        has_unbounded_unresolved_style_import,
    )
}

fn collect_omena_query_source_selector_usage_from_syntax_index(
    document: &OmenaQuerySourceDocumentInputV0,
    index: &OmenaQuerySourceSyntaxIndexV0,
    context: &SourceSelectorUsageResolutionContext<'_>,
    tables: &mut BTreeMap<String, Option<crate::style::source_bindings::Table>>,
    used_selectors: &mut BTreeMap<String, BTreeSet<String>>,
    unresolved_dynamic_usage: &mut BTreeSet<String>,
    mut capture: Option<&mut crate::style::usage_proof::Capture>,
) {
    let available_style_paths = context.available_style_paths;
    let aliases_by_path = context.aliases_by_path;
    let mut record = |path: String, key: String, span| {
        let table = tables.entry(path.clone()).or_insert_with(|| {
            context
                .entries
                .iter()
                .find(|entry| entry.style_path == path)
                .map(crate::style::source_bindings::Table::from_entry)
        });
        if let Some(table) = table
            && !table.contains_class(&key)
            && !aliases_by_path
                .get(&path)
                .and_then(|a| a.get(&key))
                .is_some_and(|names| names.iter().any(|n| table.contains_class(n)))
        {
            return;
        }
        if let Some(trace) = capture.as_deref_mut() {
            trace.source_site(document, &path, &key, span);
        }
        record_omena_query_used_source_selector(path, key, aliases_by_path, used_selectors);
    };
    let single_imported_style_target_uri = (index.imported_style_bindings.len() == 1)
        .then(|| index.imported_style_bindings[0].style_uri.clone());
    for access in &index.style_property_accesses {
        if index
            .module_key(access.byte_span, access.target_style_uri.as_deref())
            .is_some()
        {
            continue;
        }
        if index.selector_references.iter().any(|reference| {
            reference.byte_span == access.byte_span
                && reference.target_style_uri == access.target_style_uri
                && reference.selector_name.is_some()
        }) {
            continue;
        }
        let Some(target_style_path) = access
            .target_style_uri
            .clone()
            .or_else(|| single_imported_style_target_uri.clone())
        else {
            continue;
        };
        let target_style_path =
            source_usage_available_style_path(target_style_path, available_style_paths);
        let Some(selector_name) =
            source_reference_text_selector_name(&document.source_source, access.byte_span)
        else {
            unresolved_dynamic_usage.insert(target_style_path);
            continue;
        };
        record(target_style_path, selector_name, access.byte_span);
    }
    for reference in &index.selector_references {
        if index
            .module_key(reference.byte_span, reference.target_style_uri.as_deref())
            .is_some()
        {
            continue;
        }
        let Some(target_style_path) = reference.target_style_uri.clone() else {
            continue;
        };
        let target_style_path =
            source_usage_available_style_path(target_style_path, available_style_paths);
        if reference.match_kind == crate::OmenaQuerySourceSelectorReferenceMatchKindV0::Prefix {
            unresolved_dynamic_usage.insert(target_style_path);
            continue;
        }
        let Some(selector_name) = reference.selector_name.clone().or_else(|| {
            source_reference_text_selector_name(&document.source_source, reference.byte_span)
        }) else {
            unresolved_dynamic_usage.insert(target_style_path);
            continue;
        };
        record(target_style_path, selector_name, reference.byte_span);
    }
}

fn source_syntax_index_has_style_usage_facts(index: &OmenaQuerySourceSyntaxIndexV0) -> bool {
    !index.module_accesses.is_empty()
        || index
            .style_property_accesses
            .iter()
            .any(|access| access.target_style_uri.is_some())
        || (index.imported_style_bindings.len() == 1 && !index.style_property_accesses.is_empty())
        || index
            .selector_references
            .iter()
            .any(|reference| reference.target_style_uri.is_some())
}

fn source_usage_available_style_path(
    target_style_path: String,
    available_style_paths: &BTreeSet<&str>,
) -> String {
    if available_style_paths.contains(target_style_path.as_str()) {
        return target_style_path;
    }
    available_style_paths
        .iter()
        .find(|available_style_path| {
            source_usage_style_paths_equivalent(target_style_path.as_str(), available_style_path)
        })
        .map(|available_style_path| (*available_style_path).to_string())
        .unwrap_or(target_style_path)
}

fn source_usage_style_paths_equivalent(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    source_usage_style_identity(left) == source_usage_style_identity(right)
}

fn source_usage_style_identity(path_or_uri: &str) -> String {
    let path = if let Some(path) = source_usage_file_uri_path(path_or_uri) {
        PathBuf::from(path)
    } else {
        PathBuf::from(path_or_uri)
    };
    source_usage_normalize_path(
        source_usage_canonicalize_existing_path_or_parent(path.as_path()).unwrap_or(path),
    )
    .to_string_lossy()
    .replace('\\', "/")
}

fn source_usage_file_uri_path(uri: &str) -> Option<String> {
    omena_resolver::file_uri::file_uri_to_path(uri).map(|path| path.to_string_lossy().into_owned())
}

fn source_usage_canonicalize_existing_path_or_parent(path: &Path) -> Option<PathBuf> {
    omena_resolver::file_uri::canonicalize_existing_path_or_parent(path)
}

fn source_usage_normalize_path(path: PathBuf) -> PathBuf {
    omena_resolver::file_uri::normalize_path_lexical(path)
}

fn record_omena_query_used_source_selector(
    target_style_path: String,
    selector_name: String,
    aliases_by_path: &BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    used_selectors: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let used_for_style = used_selectors.entry(target_style_path.clone()).or_default();
    if let Some(canonical_names) = aliases_by_path
        .get(target_style_path.as_str())
        .and_then(|aliases| class_name_aliases(aliases, selector_name.as_str()))
    {
        used_for_style.extend(canonical_names.iter().cloned());
    } else {
        used_for_style.insert(selector_name);
    }
}

fn class_name_set_contains(names: &BTreeSet<String>, candidate: &str) -> bool {
    let candidate = ClassNameV0::new(candidate);
    names
        .iter()
        .any(|name| ClassNameV0::new(name).same_as(&candidate))
}

fn class_name_aliases<'a>(
    aliases: &'a BTreeMap<String, BTreeSet<String>>,
    selector_name: &str,
) -> Option<&'a BTreeSet<String>> {
    aliases.get(selector_name).or_else(|| {
        let selector_name = ClassNameV0::new(selector_name);
        aliases
            .iter()
            .find(|(alias, _)| ClassNameV0::new(alias.as_str()).same_as(&selector_name))
            .map(|(_, canonical_names)| canonical_names)
    })
}

/// Whether an import specifier names a CSS-family style module (so failing to resolve it is a
/// style-resolution gap worth treating conservatively, RFC-0007-J #50) rather than an ordinary
/// JS/TS dependency. The request owner has already separated the resource and suffix.
fn specifier_targets_style_module(specifier: &str) -> bool {
    crate::source::source_specifier_is_style_module(&specifier.to_ascii_lowercase())
}

fn collect_classname_transform_aliases(
    facts_by_path: &BTreeMap<&str, OmenaQueryOmenaParserStyleFactsV0>,
    classname_transform: Option<&str>,
) -> BTreeMap<String, BTreeMap<String, BTreeSet<String>>> {
    let mut aliases_by_path = BTreeMap::<String, BTreeMap<String, BTreeSet<String>>>::new();
    for (style_path, facts) in facts_by_path {
        let aliases = aliases_by_path
            .entry((*style_path).to_string())
            .or_default();
        for selector_name in &facts.class_selector_names {
            for alias in classname_transform_aliases(selector_name.as_str(), classname_transform) {
                aliases
                    .entry(alias)
                    .or_default()
                    .insert(selector_name.clone());
            }
        }
    }
    aliases_by_path
}

fn classname_transform_aliases(name: &str, classname_transform: Option<&str>) -> Vec<String> {
    match classname_transform.unwrap_or("asIs") {
        "camelCase" => keep_original_plus_transformed(name, to_ascii_camel_case(name)),
        "camelCaseOnly" => vec![to_ascii_camel_case(name)],
        "dashes" => keep_original_plus_transformed(name, dashes_to_ascii_camel(name)),
        "dashesOnly" => vec![dashes_to_ascii_camel(name)],
        _ => vec![name.to_string()],
    }
}

fn keep_original_plus_transformed(name: &str, transformed: String) -> Vec<String> {
    if transformed == name {
        vec![name.to_string()]
    } else {
        vec![name.to_string(), transformed]
    }
}

fn dashes_to_ascii_camel(name: &str) -> String {
    transform_ascii_separated_name(name, |byte| byte == b'-')
}

fn to_ascii_camel_case(name: &str) -> String {
    transform_ascii_separated_name(name, |byte| byte == b'-' || byte == b'_' || byte == b' ')
}

fn transform_ascii_separated_name(name: &str, is_separator: impl Fn(u8) -> bool) -> String {
    let mut output = String::with_capacity(name.len());
    let mut capitalize_next = false;
    for byte in name.bytes() {
        if is_separator(byte) {
            capitalize_next = true;
            continue;
        }
        if capitalize_next {
            output.push((byte as char).to_ascii_uppercase());
            capitalize_next = false;
            continue;
        }
        output.push(byte as char);
    }
    output
}

impl OmenaQueryUnusedSelectorSharedV0 {
    pub(in crate::style) fn observation(&self, path: &str, key: &str) -> (bool, bool, bool) {
        (
            self.used_selectors
                .get(path)
                .is_some_and(|s| class_name_set_contains(s, key)),
            self.unresolved_dynamic_usage.contains(path),
            self.target_has_unresolved_style_import(path),
        )
    }
}
