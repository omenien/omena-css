use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::{
    OmenaQuerySourceDocumentInputV0, OmenaQueryStyleFactEntry, OmenaQueryStylePackageManifestV0,
    SourceSelectorUsageResolutionContext, collect_classname_transform_aliases,
    collect_css_modules_composes_adjacency, collect_omena_query_source_selector_usage_by_style,
    propagate_omena_query_composes_usage, source_usage_file_uri_path, source_usage_normalize_path,
    source_usage_style_paths_equivalent, specifier_targets_style_module,
};
use crate::style::diagnostics::CssModulesComposesNode;
use crate::{
    OmenaResolverBundlerPathAliasMappingV0, OmenaResolverStyleModuleConfirmationIdentityIndexV0,
    OmenaResolverStyleModuleDiskCandidateIdentityV0, OmenaResolverTsconfigPathMappingV0,
};

#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
thread_local! {
    static UNUSED_SELECTOR_SHARED_WALK_COUNT: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
pub fn reset_unused_selector_shared_walk_count_for_test() {
    UNUSED_SELECTOR_SHARED_WALK_COUNT.with(|count| count.set(0));
}

#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
pub fn read_unused_selector_shared_walk_count_for_test() -> u64 {
    UNUSED_SELECTOR_SHARED_WALK_COUNT.with(|count| count.get())
}

#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
fn record_unused_selector_shared_walk_for_test() {
    UNUSED_SELECTOR_SHARED_WALK_COUNT.with(|count| count.set(count.get() + 1));
}

/// Target scope for an unresolved style module import (RFC #50):
/// - `BoundedTargets`: the unresolved specifier's candidate path(s) are bounded to a known
///   relative path or configured alias mapping; unrelated style targets outside this set
///   retain their normal `unusedSelector` / export-usage diagnostics.
/// - `UnboundedWorkspace`: the specifier (e.g. an unconfigured alias or sidecar-only unresolved
///   marker without source text) cannot be bounded, so suppression conservatively covers all targets.
pub(super) enum UnresolvedStyleImportScopeV0 {
    BoundedTargets(BTreeSet<String>),
    UnboundedWorkspace,
}

/// Source-side import resolution, selector attribution, and composes
/// propagation shared by every style target in a workspace revision.
///
/// All fields are owned so fixed-revision readers can borrow one computed
/// result without retaining the diagnostics substrate or cloning its maps.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::style) struct OmenaQueryUnusedSelectorSharedV0 {
    pub(super) used_selectors: BTreeMap<String, BTreeSet<String>>,
    pub(super) unresolved_dynamic_usage: BTreeSet<String>,
    pub(super) unresolved_style_import_targets: BTreeSet<String>,
    pub(super) has_unbounded_unresolved_style_import: bool,
}

impl OmenaQueryUnusedSelectorSharedV0 {
    pub(super) fn target_has_unresolved_style_import(&self, target_style_path: &str) -> bool {
        self.has_unbounded_unresolved_style_import
            || self
                .unresolved_style_import_targets
                .contains(target_style_path)
    }
}

pub(super) fn classify_unresolved_style_import_scope(
    source_path: &str,
    specifier: &str,
    available_style_paths: &BTreeSet<&str>,
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
) -> UnresolvedStyleImportScopeV0 {
    let bare_specifier = specifier.split(['?', '#']).next().unwrap_or(specifier);
    if bare_specifier.starts_with("./") || bare_specifier.starts_with("../") {
        let candidate_paths = relative_candidate_paths_for_specifier(source_path, bare_specifier);
        let matched = matched_available_style_paths(&candidate_paths, available_style_paths);
        return UnresolvedStyleImportScopeV0::BoundedTargets(matched);
    }

    let mapped_candidates = alias_mapped_candidate_paths_for_specifier(
        bare_specifier,
        bundler_path_mappings,
        tsconfig_path_mappings,
    );
    if !mapped_candidates.is_empty() {
        let matched = matched_available_style_paths(&mapped_candidates, available_style_paths);
        return UnresolvedStyleImportScopeV0::BoundedTargets(matched);
    }

    UnresolvedStyleImportScopeV0::UnboundedWorkspace
}

pub(super) fn classify_syntax_index_unresolved_import_scope(
    document: &OmenaQuerySourceDocumentInputV0,
    context: &SourceSelectorUsageResolutionContext<'_>,
) -> UnresolvedStyleImportScopeV0 {
    if document.source_source.is_empty() {
        return UnresolvedStyleImportScopeV0::UnboundedWorkspace;
    }
    let imports = crate::summarize_omena_query_source_import_declarations_for_source_language(
        document.source_path.as_str(),
        document.source_source.as_str(),
        None,
    );
    let mut bounded_targets = BTreeSet::new();
    let mut saw_unresolved_style_specifier = false;
    for import in &imports.imports {
        if import.specifier == "classnames/bind"
            || !specifier_targets_style_module(import.specifier.as_str())
        {
            continue;
        }
        if super::resolve_style_module_source_with_path_mappings_and_identity_index(
            document.source_path.as_str(),
            import.specifier.as_str(),
            context.available_style_paths,
            context.package_manifests,
            context.bundler_path_mappings,
            context.tsconfig_path_mappings,
            context.disk_style_path_identities,
            context.resolver_identity_index,
        )
        .is_some()
        {
            continue;
        }
        saw_unresolved_style_specifier = true;
        match classify_unresolved_style_import_scope(
            document.source_path.as_str(),
            import.specifier.as_str(),
            context.available_style_paths,
            context.bundler_path_mappings,
            context.tsconfig_path_mappings,
        ) {
            UnresolvedStyleImportScopeV0::UnboundedWorkspace => {
                return UnresolvedStyleImportScopeV0::UnboundedWorkspace;
            }
            UnresolvedStyleImportScopeV0::BoundedTargets(targets) => {
                bounded_targets.extend(targets);
            }
        }
    }
    if !saw_unresolved_style_specifier {
        // Sidecar flagged an unresolved style import that could not be recovered from source text.
        return UnresolvedStyleImportScopeV0::UnboundedWorkspace;
    }
    UnresolvedStyleImportScopeV0::BoundedTargets(bounded_targets)
}

fn normalized_slash_path(path: PathBuf) -> String {
    let normalized = source_usage_normalize_path(path);
    let lossy = normalized.to_string_lossy();
    lossy.replace('\\', "/")
}

fn relative_candidate_paths_for_specifier(source_path: &str, specifier: &str) -> Vec<String> {
    let source_fs = source_usage_file_uri_path(source_path)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(source_path));
    let Some(parent) = source_fs.parent() else {
        return Vec::new();
    };
    vec![normalized_slash_path(parent.join(specifier))]
}

fn alias_mapped_candidate_paths_for_specifier(
    specifier: &str,
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
) -> Vec<String> {
    let mut candidates = Vec::new();
    for mapping in bundler_path_mappings {
        if let Some((prefix, suffix)) = mapping.pattern.split_once('*') {
            if let Some(after_prefix) = specifier.strip_prefix(prefix)
                && let Some(matched_mid) = after_prefix.strip_suffix(suffix)
            {
                let target_pattern = mapping.target_path.as_str();
                let expanded = target_pattern.replace('*', matched_mid);
                candidates.push(normalized_slash_path(PathBuf::from(expanded)));
            }
        } else if specifier == mapping.pattern {
            candidates.push(normalized_slash_path(PathBuf::from(&mapping.target_path)));
        } else if let Some(rest) = specifier.strip_prefix(mapping.pattern.as_str()) {
            let trimmed = rest.trim_start_matches('/');
            let base = PathBuf::from(&mapping.target_path);
            let joined = if trimmed.is_empty() {
                base
            } else {
                base.join(trimmed)
            };
            candidates.push(normalized_slash_path(joined));
        }
    }
    for mapping in tsconfig_path_mappings {
        let base_dir = PathBuf::from(&mapping.base_path);
        if let Some((prefix, suffix)) = mapping.pattern.split_once('*') {
            if let Some(after_prefix) = specifier.strip_prefix(prefix)
                && let Some(matched_mid) = after_prefix.strip_suffix(suffix)
            {
                for target in &mapping.target_patterns {
                    let expanded = target.replace('*', matched_mid);
                    candidates.push(normalized_slash_path(base_dir.join(expanded)));
                }
            }
        } else if specifier == mapping.pattern {
            for target in &mapping.target_patterns {
                candidates.push(normalized_slash_path(base_dir.join(target)));
            }
        }
    }
    candidates
}

fn matched_available_style_paths(
    candidates: &[String],
    available_style_paths: &BTreeSet<&str>,
) -> BTreeSet<String> {
    let mut matched = BTreeSet::new();
    for candidate in candidates {
        for &available in available_style_paths {
            if source_usage_style_paths_equivalent(candidate.as_str(), available) {
                matched.insert(available.to_string());
            }
        }
    }
    matched
}

fn propagate_unresolved_style_import_targets_via_composes(
    composes_graph: &BTreeMap<CssModulesComposesNode, BTreeSet<CssModulesComposesNode>>,
    initial_targets: BTreeSet<String>,
) -> BTreeSet<String> {
    if initial_targets.is_empty() {
        return initial_targets;
    }
    let mut propagated = initial_targets;
    let mut changed = true;
    while changed {
        changed = false;
        for (owner, targets) in composes_graph {
            if !propagated.contains(owner.style_path.as_str()) {
                continue;
            }
            for target in targets {
                if propagated.insert(target.style_path.clone()) {
                    changed = true;
                }
            }
        }
    }
    propagated
}

#[allow(clippy::too_many_arguments)]
pub(in crate::style) fn collect_omena_query_unused_selector_shared(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    classname_transform: Option<&str>,
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    disk_style_path_identities: &[OmenaResolverStyleModuleDiskCandidateIdentityV0],
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    source_corpus_complete: bool,
) -> Option<OmenaQueryUnusedSelectorSharedV0> {
    #[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
    record_unused_selector_shared_walk_for_test();

    if source_documents.is_empty() && !source_corpus_complete {
        return None;
    }

    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let facts_by_path = style_fact_entries
        .iter()
        .map(|entry| (entry.style_path.as_str(), entry.facts.clone()))
        .collect::<BTreeMap<_, _>>();
    let aliases_by_path = collect_classname_transform_aliases(&facts_by_path, classname_transform);
    let (
        mut used_selectors,
        unresolved_dynamic_usage,
        unresolved_style_import_targets,
        has_unbounded_unresolved_style_import,
    ) = collect_omena_query_source_selector_usage_by_style(SourceSelectorUsageResolutionContext {
        available_style_paths: &available_style_paths,
        source_documents,
        package_manifests,
        aliases_by_path: &aliases_by_path,
        bundler_path_mappings,
        tsconfig_path_mappings,
        disk_style_path_identities,
        resolver_identity_index,
    });
    let composes_graph = collect_css_modules_composes_adjacency(
        &facts_by_path,
        &available_style_paths,
        package_manifests,
        resolver_identity_index,
    );
    propagate_omena_query_composes_usage(&composes_graph, &mut used_selectors);
    let unresolved_style_import_targets = propagate_unresolved_style_import_targets_via_composes(
        &composes_graph,
        unresolved_style_import_targets,
    );
    Some(OmenaQueryUnusedSelectorSharedV0 {
        used_selectors,
        unresolved_dynamic_usage,
        unresolved_style_import_targets,
        has_unbounded_unresolved_style_import,
    })
}
