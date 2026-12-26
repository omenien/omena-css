use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::{
    OmenaQuerySourceDocumentInputV0, OmenaQueryStyleFactEntry, OmenaQueryStylePackageManifestV0,
    SourceSelectorUsageResolutionContext, collect_classname_transform_aliases,
    collect_omena_query_source_selector_usage_by_style, source_usage_file_uri_path,
    source_usage_normalize_path, source_usage_style_paths_equivalent,
};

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
    let bare_specifier = specifier;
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
    collect_observed_usage(
        style_fact_entries,
        source_documents,
        package_manifests,
        classname_transform,
        bundler_path_mappings,
        tsconfig_path_mappings,
        disk_style_path_identities,
        resolver_identity_index,
        source_corpus_complete,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(in crate::style) fn collect_observed_usage(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    classname_transform: Option<&str>,
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    disk_style_path_identities: &[OmenaResolverStyleModuleDiskCandidateIdentityV0],
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    source_corpus_complete: bool,
    mut capture: Option<&mut crate::style::usage_proof::Capture>,
) -> Option<OmenaQueryUnusedSelectorSharedV0> {
    #[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
    record_unused_selector_shared_walk_for_test();

    if source_documents.is_empty() && !source_corpus_complete && capture.is_none() {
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
    ) = collect_omena_query_source_selector_usage_by_style(
        SourceSelectorUsageResolutionContext {
            entries: style_fact_entries,
            available_style_paths: &available_style_paths,
            source_documents,
            package_manifests,
            aliases_by_path: &aliases_by_path,
            bundler_path_mappings,
            tsconfig_path_mappings,
            disk_style_path_identities,
            resolver_identity_index,
        },
        capture.as_deref_mut(),
    );
    let mut lookups = Vec::new();
    let observing = capture.is_some();
    let composition = crate::style::module_interface::CompositionOrder::new_observing(
        &style_fact_entries.iter().collect::<Vec<_>>(),
        package_manifests,
        |from, source| {
            let decision = crate::style::style_module_resolution(
                from,
                source,
                &available_style_paths,
                package_manifests,
                bundler_path_mappings,
                tsconfig_path_mappings,
                disk_style_path_identities,
                resolver_identity_index,
            );
            if observing {
                lookups.push((
                    from.to_owned(),
                    source.to_owned(),
                    decision.candidates,
                    decision.resolved_style_path.clone(),
                ));
            }
            decision.resolved_style_path
        },
        capture.as_deref_mut(),
    )
    .into_usage(
        capture.as_deref().map_or(1, |c| c.revision()),
        style_fact_entries,
    );
    if let Some(trace) = capture.as_deref_mut() {
        for (from, specifier, candidates, resolved) in lookups {
            trace.resolution(from, specifier, candidates, resolved);
        }
        trace.bind_modules(&composition, style_fact_entries);
    }
    composition.propagate_observing(&mut used_selectors, capture);

    let mut unresolved_style_import_targets = unresolved_style_import_targets;
    unresolved_style_import_targets.extend(composition.incomplete.iter().cloned());
    let unresolved_dynamic_usage = composition.composed_paths(unresolved_dynamic_usage);
    let unresolved_style_import_targets =
        composition.composed_paths(unresolved_style_import_targets);
    Some(OmenaQueryUnusedSelectorSharedV0 {
        used_selectors,
        unresolved_dynamic_usage,
        unresolved_style_import_targets,
        has_unbounded_unresolved_style_import,
    })
}
