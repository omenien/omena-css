use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::Path,
};

#[cfg(test)]
use std::cell::Cell;

use omena_query::{StyleLanguage, summarize_omena_query_style_document};

use crate::{
    LspDocumentOrigin, LspShellState, LspStyleDocumentSummary, LspTextDocumentState,
    foreign_style_identity::{is_foreign_style_document_uri, node_modules_package_for_path},
    protocol::{
        file_uri_to_path, is_style_document_uri, style_language_label, workspace_folder_compatible,
    },
    query_reuse::refresh_document_reusable_indexes,
    refresh_external_sifs_for_bridge_source_delta, refresh_external_sifs_for_state,
    refresh_source_type_fact_candidates_for_document, refresh_workspace_resolution_inputs,
    refresh_workspace_resolution_inputs_for_uri, resolution_inputs_for_workspace_uri,
    resolve_lsp_style_uri_for_specifier, resolve_workspace_folder_uri,
};

pub(crate) fn refresh_source_indexes_for_resolution_config_change(
    state: &mut LspShellState,
    config_uri: &str,
) {
    let readers = crate::workspace_resolution::config_readers(state, config_uri);
    if let Some(kind) = resolution_config_input_kind(config_uri).or_else(|| {
        (!readers.is_empty()).then_some(crate::tide::TideInputKindV0::ResolutionSettings)
    }) {
        state.tide_input_changed(kind);
        state.tide_reopen_republish_window(crate::tide::TideDisownCauseV0::all(kind));
    }
    refresh_workspace_resolution_inputs_for_uri(state, config_uri);
    admit_foreign_style_dependencies_for_indexed_style_documents(state);
    refresh_external_sifs_for_state(state);
    let workspace_folder_uri = resolve_workspace_folder_uri(state, config_uri);
    let source_uris = state
        .documents
        .values()
        .filter(|document| !is_style_document_uri(document.uri.as_str()))
        .filter(|document| {
            workspace_folder_uri.as_deref().is_none_or(|workspace_uri| {
                workspace_folder_compatible(Some(workspace_uri), document)
                    || readers
                        .iter()
                        .any(|root| workspace_folder_compatible(Some(root), document))
            })
        })
        .map(|document| document.uri.clone())
        .collect::<BTreeSet<_>>();
    crate::source_type_facts::refresh_type_readers(state, config_uri, &source_uris);
    let view = crate::document_state::open_style_view(state);
    let mut by_root = std::collections::BTreeMap::new();
    for source_uri in source_uris {
        let Some(doc) = state.document(&source_uri) else {
            continue;
        };
        let root = doc.workspace_folder_uri.clone();
        let resolution_inputs = by_root
            .entry(root)
            .or_insert_with_key(|root| resolution_inputs_for_workspace_uri(state, root.as_deref()));
        if let Some(document) = state.document_mut(source_uri.as_str()) {
            refresh_document_reusable_indexes(document, resolution_inputs, &view);
        }
        refresh_source_type_fact_candidates_for_document(state, source_uri.as_str());
    }
}

pub(crate) fn refresh_source_indexes_for_resolution_settings_change(state: &mut LspShellState) {
    let kind = crate::tide::TideInputKindV0::ResolutionSettings;
    state.tide_input_changed(kind);
    state.tide_reopen_republish_window(crate::tide::TideDisownCauseV0::all(kind));
    refresh_workspace_resolution_inputs(state);
    admit_foreign_style_dependencies_for_indexed_style_documents(state);
    refresh_external_sifs_for_state(state);
    let source_uris = state
        .documents
        .values()
        .filter(|document| !is_style_document_uri(document.uri.as_str()))
        .map(|document| document.uri.clone())
        .collect::<Vec<_>>();
    let view = crate::document_state::open_style_view(state);
    let mut by_root = std::collections::BTreeMap::new();
    for source_uri in source_uris {
        let Some(doc) = state.document(&source_uri) else {
            continue;
        };
        let root = doc.workspace_folder_uri.clone();
        let resolution_inputs = by_root
            .entry(root)
            .or_insert_with_key(|root| resolution_inputs_for_workspace_uri(state, root.as_deref()));
        if let Some(document) = state.document_mut(source_uri.as_str()) {
            refresh_document_reusable_indexes(document, resolution_inputs, &view);
        }
        refresh_source_type_fact_candidates_for_document(state, source_uri.as_str());
    }
}

pub(crate) fn is_resolution_config_document_uri(state: &LspShellState, uri: &str) -> bool {
    resolution_config_input_kind(uri).is_some()
        || !crate::workspace_resolution::config_readers(state, uri).is_empty()
}

fn resolution_config_input_kind(uri: &str) -> Option<crate::tide::TideInputKindV0> {
    use crate::tide::TideInputKindV0 as Kind;
    let path = file_uri_to_path(uri)?;
    if is_package_manager_install_state_path(&path) {
        return Some(Kind::PackageManifest);
    }
    let file_name = path.file_name()?.to_str()?;
    match file_name {
        "package.json" => Some(Kind::PackageManifest),
        "omena.lock" | "pnpm-lock.yaml" | "package-lock.json" | "yarn.lock" | "bun.lock"
        | "bun.lockb" | ".modules.yaml" => Some(Kind::LockfileFingerprint),
        name if name.ends_with(".sif.json") => Some(Kind::ExternalSifSource),
        "omena.toml" | "omena.config.toml" | "omena.config.json" | "jsconfig.json" => {
            Some(Kind::ResolutionSettings)
        }
        name if (name.starts_with("tsconfig") && name.ends_with(".json"))
            || matches!(
                file_name,
                "vite.config.ts"
                    | "vite.config.mts"
                    | "vite.config.cts"
                    | "vite.config.js"
                    | "vite.config.mjs"
                    | "vite.config.cjs"
                    | "webpack.config.ts"
                    | "webpack.config.mts"
                    | "webpack.config.cts"
                    | "webpack.config.js"
                    | "webpack.config.mjs"
                    | "webpack.config.cjs"
            ) =>
        {
            Some(Kind::ResolutionSettings)
        }
        _ => None,
    }
}

fn is_package_manager_install_state_path(path: &Path) -> bool {
    // The package-ROOT path (the `node_modules/<scope>/<pkg>` symlink itself) is what a
    // pnpm install / symlink-retarget touches. `node_modules_package_for_path` normalizes
    // that root case to subpath = "." (never ""), so matching `is_empty()` alone was dead
    // code; match the normalized "." sentinel and "" defensively.
    node_modules_package_for_path(path)
        .is_some_and(|(_, _, subpath)| subpath.is_empty() || subpath == ".")
}

pub(crate) fn ensure_style_document_loaded_from_disk(state: &mut LspShellState, uri: &str) -> bool {
    if state.contains_document_uri(uri) {
        return true;
    }
    reload_indexed_style_document_from_disk(state, uri)
}

pub(crate) fn reload_indexed_style_document_from_disk(
    state: &mut LspShellState,
    uri: &str,
) -> bool {
    let Some(path) = file_uri_to_path(uri) else {
        return false;
    };
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let workspace_folder_uri = resolve_workspace_folder_uri(state, uri);
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, workspace_folder_uri.as_deref());
    state.insert_document(
        uri,
        crate::document_state::document_in_view(
            uri.to_string(),
            workspace_folder_uri,
            StyleLanguage::from_module_path(uri)
                .map(style_language_label)
                .unwrap_or("unknown")
                .to_string(),
            0,
            text,
            &resolution_inputs,
            &crate::document_state::open_style_view(state),
        ),
    );
    true
}

pub(crate) fn reload_indexed_source_document_from_disk(
    state: &mut LspShellState,
    uri: &str,
) -> bool {
    let Some(path) = file_uri_to_path(uri) else {
        return false;
    };
    let Some(language_id) = crate::workspace_index_language_id_for_uri(uri) else {
        return false;
    };
    if is_style_document_uri(uri) {
        return false;
    }
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let workspace_folder_uri = resolve_workspace_folder_uri(state, uri);
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, workspace_folder_uri.as_deref());
    state.insert_document(
        uri,
        crate::document_state::document_in_view(
            uri.to_string(),
            workspace_folder_uri,
            language_id,
            0,
            text,
            &resolution_inputs,
            &crate::document_state::open_style_view(state),
        ),
    );
    true
}

const FOREIGN_STYLE_DEPENDENCY_ADMISSION_LIMIT: usize = 512;

#[cfg(test)]
thread_local! {
    static FOREIGN_STYLE_DEPENDENCY_SCAN_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_foreign_style_dependency_scan_count_for_test() {
    FOREIGN_STYLE_DEPENDENCY_SCAN_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn foreign_style_dependency_scan_count_for_test() -> usize {
    FOREIGN_STYLE_DEPENDENCY_SCAN_COUNT.with(Cell::get)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StyleExternalDependencySnapshot {
    bridge_sources: Vec<(omena_query::SassDirectiveV0, String)>,
    foreign_dependency_uris: Vec<String>,
}

pub(crate) fn style_external_dependency_snapshot(
    state: &LspShellState,
    uri: &str,
) -> StyleExternalDependencySnapshot {
    let Some(document) = state.document(uri) else {
        return StyleExternalDependencySnapshot::default();
    };
    if document.style_summary.is_none() {
        return StyleExternalDependencySnapshot::default();
    }
    let mut bridge_sources = BTreeSet::new();
    let mut foreign_dependency_uris = BTreeSet::new();
    let bindings = crate::sass_binding_ranges(state, document);
    for (source, directive) in bindings.sass_requests() {
        // Refresh when the directive changes even if the spelling does not.
        bridge_sources.insert((directive, source.to_string()));
        if let Some(uri) = crate::resolve_lsp_sass_uri(state, document, source, directive)
            && is_foreign_style_document_uri(uri.as_str())
        {
            foreign_dependency_uris.insert(uri);
        }
    }

    StyleExternalDependencySnapshot {
        bridge_sources: bridge_sources.into_iter().collect(),
        foreign_dependency_uris: foreign_dependency_uris.into_iter().collect(),
    }
}

pub(crate) fn refresh_style_external_inputs_for_document_event(
    state: &mut LspShellState,
    uri: &str,
    previous: Option<StyleExternalDependencySnapshot>,
) {
    let previous = previous.unwrap_or_default();
    let next = style_external_dependency_snapshot(state, uri);
    if previous == next {
        return;
    }

    if !previous.foreign_dependency_uris.is_empty() || !next.foreign_dependency_uris.is_empty() {
        admit_foreign_style_dependencies_for_style_uri(state, uri);
    }

    crate::loop_trace!(
        "doc-ext-refresh uri={} bridge_eq={} foreign_prev={} foreign_next={}",
        uri.rsplit('/').next().unwrap_or(uri),
        previous.bridge_sources == next.bridge_sources,
        previous.foreign_dependency_uris.len(),
        next.foreign_dependency_uris.len()
    );
    if previous.bridge_sources != next.bridge_sources {
        refresh_external_sifs_for_bridge_source_delta(
            state,
            &[uri.to_string()],
            previous.bridge_sources.as_slice(),
            next.bridge_sources.as_slice(),
        );
    }
}

pub(crate) fn refresh_style_external_inputs_after_document_removal(
    state: &mut LspShellState,
    uri: &str,
    previous: StyleExternalDependencySnapshot,
) {
    if !previous.bridge_sources.is_empty() {
        refresh_external_sifs_for_bridge_source_delta(
            state,
            &[uri.to_string()],
            previous.bridge_sources.as_slice(),
            &[],
        );
    }
}

pub(crate) fn admit_foreign_style_dependencies_for_indexed_style_documents(
    state: &mut LspShellState,
) {
    let style_uris = state
        .documents
        .values()
        .filter(|document| is_style_document_uri(document.uri.as_str()))
        .map(|document| document.uri.clone())
        .collect::<Vec<_>>();
    let _ = admit_foreign_style_dependencies_for_style_uris(state, style_uris);
}

pub(crate) fn admit_direct_style_module_imports_from_disk(state: &mut LspShellState, uri: &str) {
    let target_uris = state
        .document(uri)
        .map(|document| {
            let dialect = crate::query_style_dialect_for_uri(document.uri.as_str());
            let facts = omena_query::summarize_omena_query_omena_parser_style_facts(
                document.text.as_str(),
                dialect,
            );
            let mut uris = Vec::new();
            for source in facts
                .css_module_composes_import_sources
                .iter()
                .chain(facts.css_module_value_import_sources.iter())
                .chain(facts.icss_import_sources.iter())
            {
                if let Some(resolved) =
                    resolve_lsp_style_uri_for_specifier(state, document, source.as_str())
                {
                    uris.push(resolved);
                }
            }
            uris.sort();
            uris.dedup();
            uris
        })
        .unwrap_or_default();
    for target_uri in target_uris {
        if !state.contains_document_uri(target_uri.as_str()) {
            ensure_style_document_loaded_from_disk(state, target_uri.as_str());
        }
    }
}

pub(crate) fn admit_foreign_style_dependencies_for_style_uri(state: &mut LspShellState, uri: &str) {
    let _ = admit_foreign_style_dependencies_for_style_uris(state, vec![uri.to_string()]);
}

pub(crate) fn admit_foreign_style_dependencies_for_style_uris(
    state: &mut LspShellState,
    style_uris: Vec<String>,
) -> Vec<String> {
    admit_foreign_with_budget(state, style_uris, FOREIGN_STYLE_DEPENDENCY_ADMISSION_LIMIT)
}

pub(crate) fn admit_foreign_with_budget(
    state: &mut LspShellState,
    style_uris: Vec<String>,
    limit: usize,
) -> Vec<String> {
    let mut queue = style_uris.into_iter().collect::<VecDeque<_>>();
    let mut visited = BTreeSet::new();
    let mut admitted_uris = Vec::new();
    while let Some(current_uri) = queue.pop_front() {
        if !visited.insert(current_uri.clone()) {
            continue;
        }
        let dependency_uris = state
            .document(&current_uri)
            .map(|document| style_module_dependency_target_uris(state, document))
            .unwrap_or_default();
        let mut gaps = BTreeSet::new();
        for dependency_uri in dependency_uris {
            if !is_foreign_style_document_uri(&dependency_uri) {
                continue;
            }
            if !state.contains_document_uri(&dependency_uri) {
                if admitted_uris.len() >= limit
                    || !reload_indexed_style_document_from_disk(state, &dependency_uri)
                {
                    gaps.insert(dependency_uri);
                    continue;
                }
                admitted_uris.push(dependency_uri.clone());
            }
            if state
                .document(&dependency_uri)
                .is_some_and(|document| document.origin == LspDocumentOrigin::Foreign)
            {
                queue.push_back(dependency_uri);
            }
        }
        let was_complete = state.foreign_read_gaps.is_empty();
        if gaps.is_empty() {
            state.foreign_read_gaps.remove(&current_uri);
        } else {
            state.foreign_read_gaps.insert(current_uri, gaps);
        }
        crate::workspace_index::foreign_coverage_changed(state, was_complete);
    }
    admitted_uris
}

fn style_module_dependency_target_uris(
    state: &LspShellState,
    document: &LspTextDocumentState,
) -> Vec<String> {
    #[cfg(test)]
    FOREIGN_STYLE_DEPENDENCY_SCAN_COUNT.with(|count| count.set(count.get().saturating_add(1)));
    let bindings = crate::sass_binding_ranges(state, document);
    let mut uris = Vec::new();
    for (source, directive) in bindings.sass_requests().collect::<BTreeSet<_>>() {
        let route = crate::observe_lsp_sass_route(
            state,
            &document.uri,
            document.workspace_folder_uri.as_deref(),
            source,
            directive,
        );
        if route.confirmed
            && let Some(uri) = route.target
        {
            uris.push(uri);
        }
    }
    uris.sort();
    uris.dedup();
    uris
}

pub(crate) fn refresh_source_indexes_for_style_document_change(
    state: &mut LspShellState,
    style_uri: &str,
) {
    if state.custom_type_fact_oracle.is_some() {
        state.bump_source_type_fact_oracle_generation();
    }
    let workspace_folder_uri = state
        .document(style_uri)
        .and_then(|document| document.workspace_folder_uri.clone())
        .or_else(|| resolve_workspace_folder_uri(state, style_uri));
    let source_uris = state
        .documents
        .values()
        .filter(|document| !is_style_document_uri(document.uri.as_str()))
        // An earlier candidate can replace a valid winner. The changed
        // path need not be the currently resolved file or share its root.
        .filter(|document| {
            document.reads_style_path(style_uri)
                || (document.has_unresolved_style_import
                    && workspace_folder_uri.as_deref().is_none_or(|workspace_uri| {
                        workspace_folder_compatible(Some(workspace_uri), document)
                    }))
        })
        .map(|document| document.uri.clone())
        .collect::<BTreeSet<_>>();
    crate::source_type_facts::refresh_type_readers(state, style_uri, &source_uris);
    let view = crate::document_state::open_style_view(state);
    let mut by_root = std::collections::BTreeMap::new();
    for source_uri in source_uris {
        let Some(doc) = state.document(&source_uri) else {
            continue;
        };
        let root = doc.workspace_folder_uri.clone();
        let resolution_inputs = by_root
            .entry(root)
            .or_insert_with_key(|root| resolution_inputs_for_workspace_uri(state, root.as_deref()));
        // Changing a declaration value or an origin need not reparse any
        // unchanged JS. External facts are still refreshed at the new revision.
        let current = state.document(&source_uri).is_some_and(|document| {
            crate::document_state::source_route_is_current(document, resolution_inputs, &view)
        });
        if !current && let Some(document) = state.document_mut(&source_uri) {
            refresh_document_reusable_indexes(document, resolution_inputs, &view);
        }
        refresh_source_type_fact_candidates_for_document(state, source_uri.as_str());
    }
}

pub(crate) fn summarize_style_document(
    uri: &str,
    text: Option<&str>,
) -> Option<LspStyleDocumentSummary> {
    let text = text?;
    let summary = summarize_omena_query_style_document(uri, text)?;
    Some(summary.into())
}

impl From<omena_query::OmenaQueryStyleDocumentSummaryV0> for LspStyleDocumentSummary {
    fn from(summary: omena_query::OmenaQueryStyleDocumentSummaryV0) -> Self {
        Self {
            language: summary.language,
            selector_names: summary.selector_names,
            custom_property_decl_names: summary.custom_property_decl_names,
            custom_property_ref_names: summary.custom_property_ref_names,
            sass_module_use_sources: summary.sass_module_use_sources,
            sass_module_forward_sources: summary.sass_module_forward_sources,
            diagnostic_count: summary.diagnostic_count,
        }
    }
}
