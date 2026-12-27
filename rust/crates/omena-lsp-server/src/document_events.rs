use serde_json::Value;

use omena_query::invalidate_omena_resolver_style_identity_cache;
use omena_syntax::OmenaLineIndexV0;

use crate::{
    LspShellState, LspWatchedFileChangeState, StyleExternalDependencySnapshot,
    admit_foreign_style_dependencies_for_style_uri,
    byte_offset_for_parser_position_with_line_index, index_workspace_style_files,
    insert_workspace_folder, invalidate_file_uri_identity_cache, is_resolution_config_document_uri,
    is_style_document_uri, lsp_range_from_value, refresh_document_reusable_indexes,
    refresh_external_sifs_for_state, refresh_source_indexes_for_resolution_config_change,
    refresh_source_indexes_for_style_document_change,
    refresh_source_type_fact_candidates_for_document,
    refresh_style_external_inputs_after_document_removal,
    refresh_style_external_inputs_for_document_event, refresh_workspace_resolution_inputs,
    reload_indexed_source_document_from_disk, reload_indexed_style_document_from_disk,
    resolution_inputs_for_workspace_uri, resolve_workspace_folder_uri,
    style_external_dependency_snapshot,
};

pub(crate) fn did_open_text_document(state: &mut LspShellState, params: Option<&Value>) {
    let Some(document) = params.and_then(|value| value.get("textDocument")) else {
        return;
    };
    let Some(uri) = document.get("uri").and_then(Value::as_str) else {
        return;
    };

    state.insert_open_document_uri(uri);
    crate::workspace_index::observe_index_edit(state, uri, true);
    let workspace_folder_uri = resolve_workspace_folder_uri(state, uri);
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, workspace_folder_uri.as_deref());
    state.insert_document(
        uri,
        crate::document_state::document_in_view(
            uri.to_string(),
            workspace_folder_uri,
            document
                .get("languageId")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            document.get("version").and_then(Value::as_i64).unwrap_or(0),
            document
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            &resolution_inputs,
            &crate::document_state::open_style_view(state),
        ),
    );
    if is_style_document_uri(uri) {
        crate::document_refresh::admit_direct_style_module_imports_from_disk(state, uri);
        let started = std::time::Instant::now();
        refresh_style_external_inputs_for_document_event(state, uri, None);
        let external_ms = started.elapsed().as_millis();
        let started = std::time::Instant::now();
        refresh_source_indexes_for_style_document_change(state, uri);
        crate::loop_trace!(
            "did-open style uri={} external_ms={} source_index_ms={}",
            uri,
            external_ms,
            started.elapsed().as_millis()
        );
    } else {
        state.bump_source_type_fact_oracle_generation();
        let started = std::time::Instant::now();
        refresh_source_type_fact_candidates_for_document(state, uri);
        crate::source_type_facts::refresh_type_readers(state, uri, &Default::default());
        crate::loop_trace!(
            "did-open source uri={} type_fact_ms={}",
            uri,
            started.elapsed().as_millis()
        );
    }
}

pub(crate) fn did_change_text_document(state: &mut LspShellState, params: Option<&Value>) {
    let Some(text_document) = params.and_then(|value| value.get("textDocument")) else {
        return;
    };
    let Some(uri) = text_document.get("uri").and_then(Value::as_str) else {
        return;
    };
    let version = text_document.get("version").and_then(Value::as_i64);
    let Some(changes) = params
        .and_then(|value| value.get("contentChanges"))
        .and_then(Value::as_array)
    else {
        return;
    };
    if changes.is_empty()
        || state
            .document(uri)
            .is_none_or(|doc| version.is_some_and(|v| v <= doc.version))
    {
        return;
    }
    let resolution_inputs = state
        .document(uri)
        .map(|document| {
            resolution_inputs_for_workspace_uri(state, document.workspace_folder_uri.as_deref())
        })
        .unwrap_or_else(|| resolution_inputs_for_workspace_uri(state, None));
    let previous_external_inputs = if is_style_document_uri(uri) {
        style_external_dependency_snapshot(state, uri)
    } else {
        StyleExternalDependencySnapshot::default()
    };
    let view = crate::document_state::open_style_view(state);
    let Some(existing) = state.document_mut(uri) else {
        return;
    };

    // Each range is relative to the preceding edit. Publish the text
    // and its version together, or keep both at the last valid revision.
    let changed = if let [change] = changes.as_slice() {
        let Some(changed) = apply_text_document_content_change(&mut existing.text, change) else {
            return;
        };
        changed
    } else {
        let mut next = existing.text.clone();
        if !changes
            .iter()
            .all(|change| apply_text_document_content_change(&mut next, change).is_some())
        {
            return;
        }
        let changed = next != existing.text;
        existing.text = next;
        changed
    };
    if let Some(version) = version {
        existing.version = version;
    }
    refresh_document_reusable_indexes(existing, &resolution_inputs, &view);
    if changed {
        state.mark_style_workspace_snapshot_changed();
    }
    // Topology changes disown the wave with the more specific DocumentSet
    // cause. A plain edit only revokes publication, not SIF resolution.
    if is_style_document_uri(uri) {
        refresh_style_external_inputs_for_document_event(
            state,
            uri,
            Some(previous_external_inputs),
        );
    }
    if changed && let Some(file_id) = state.document_file_id(uri) {
        state.tide_document_changed(file_id);
    }
    if is_style_document_uri(uri) {
        refresh_source_indexes_for_style_document_change(state, uri);
    } else {
        state.bump_source_type_fact_oracle_generation();
        refresh_source_type_fact_candidates_for_document(state, uri);
        crate::source_type_facts::refresh_type_readers(state, uri, &Default::default());
    }
}

fn apply_text_document_content_change(text: &mut String, change: &Value) -> Option<bool> {
    let next_text = change.get("text").and_then(Value::as_str)?;
    let Some(range) = change.get("range").filter(|v| !v.is_null()) else {
        if text == next_text {
            return Some(false);
        }
        *text = next_text.to_string();
        return Some(true);
    };
    let range = lsp_range_from_value(range)?;
    let line_index = OmenaLineIndexV0::new(text.as_str());
    let start_offset =
        byte_offset_for_parser_position_with_line_index(text.as_str(), &line_index, range.start)?;
    let end_offset =
        byte_offset_for_parser_position_with_line_index(text.as_str(), &line_index, range.end)?;
    if start_offset > end_offset {
        return None;
    }
    if &text[start_offset..end_offset] == next_text {
        return Some(false);
    }
    text.replace_range(start_offset..end_offset, next_text);
    Some(true)
}

pub(crate) fn did_close_text_document(state: &mut LspShellState, params: Option<&Value>) {
    let Some(uri) = params
        .and_then(|value| value.get("textDocument"))
        .and_then(|value| value.get("uri"))
        .and_then(Value::as_str)
    else {
        return;
    };
    invalidate_file_uri_identity_cache();
    invalidate_omena_resolver_style_identity_cache();
    #[cfg(feature = "parallel-style-diagnostics")]
    {
        *state.resolver_identity_index_memo_lock() = None;
    }
    state.remove_open_document_uri(uri);
    let indexed = resolve_workspace_folder_uri(state, uri).is_some()
        && crate::workspace_index_language_id_for_uri(uri).is_some();
    let previous_external_inputs = if is_style_document_uri(uri) {
        style_external_dependency_snapshot(state, uri)
    } else {
        StyleExternalDependencySnapshot::default()
    };
    if is_style_document_uri(uri) && reload_indexed_style_document_from_disk(state, uri) {
        crate::workspace_index::observe_index_edit(state, uri, true);
        refresh_style_external_inputs_for_document_event(
            state,
            uri,
            Some(previous_external_inputs),
        );
        refresh_source_indexes_for_style_document_change(state, uri);
        return;
    }
    // Dropping an overlay restores the actual file, including source readers.
    let restored = indexed
        && !is_style_document_uri(uri)
        && reload_indexed_source_document_from_disk(state, uri);
    if indexed {
        let absent = crate::protocol::file_uri_to_path(uri)
            .is_some_and(|p| matches!(p.try_exists(), Ok(false)));
        crate::workspace_index::observe_index_edit(state, uri, restored || absent);
    }
    if !restored {
        state.remove_document_uri(uri);
    }
    if is_style_document_uri(uri) {
        refresh_style_external_inputs_after_document_removal(state, uri, previous_external_inputs);
        refresh_source_indexes_for_style_document_change(state, uri);
    } else {
        state.bump_source_type_fact_oracle_generation();
        crate::source_type_facts::refresh_type_readers(state, uri, &Default::default());
    }
}

pub(crate) fn did_change_workspace_folders(
    state: &mut LspShellState,
    params: Option<&Value>,
    index_added_workspace_folders: bool,
) -> bool {
    let event = params.and_then(|value| value.get("event"));
    let mut removed_workspace_uris = Vec::new();
    if let Some(removed) = event
        .and_then(|value| value.get("removed"))
        .and_then(Value::as_array)
    {
        for folder in removed {
            if let Some(uri) = folder.get("uri").and_then(Value::as_str) {
                if let (Some(oracle), Some(path)) = (
                    &state.custom_type_fact_oracle,
                    crate::protocol::file_uri_to_path(uri),
                ) {
                    oracle.release_workspace(&path.to_string_lossy());
                }
                state.workspace_runtime_registry.remove(uri);
                removed_workspace_uris.push(uri.to_string());
            }
        }
    }
    let mut added_workspace_folder = false;
    if let Some(added) = event
        .and_then(|value| value.get("added"))
        .and_then(Value::as_array)
    {
        for folder in added {
            insert_workspace_folder(state, folder);
            added_workspace_folder = true;
        }
    }
    if added_workspace_folder || !removed_workspace_uris.is_empty() {
        let kind = crate::tide::TideInputKindV0::WorkspaceFolders;
        state.tide_input_changed(kind);
        state.tide_reopen_republish_window(crate::tide::TideDisownCauseV0::all(kind));
    }
    reconcile_documents_after_workspace_folder_changes(state, removed_workspace_uris.as_slice());
    refresh_workspace_resolution_inputs(state);
    refresh_external_sifs_for_state(state);
    let changed = added_workspace_folder || !removed_workspace_uris.is_empty();
    if changed && index_added_workspace_folders {
        index_workspace_style_files(state);
    }
    changed
}

fn reconcile_documents_after_workspace_folder_changes(
    state: &mut LspShellState,
    removed_workspace_uris: &[String],
) {
    remove_unowned_indexed_documents_for_removed_workspaces(state, removed_workspace_uris);
    crate::refresh_document_workspace_owners(state);
}

fn remove_unowned_indexed_documents_for_removed_workspaces(
    state: &mut LspShellState,
    removed_workspace_uris: &[String],
) {
    if removed_workspace_uris.is_empty() {
        return;
    }
    let open_document_uris = state.open_document_uris.clone();
    let workspace_runtime_registry = state.workspace_runtime_registry.clone();
    let file_identity = state.file_identity.clone();
    let mut removed = Vec::new();
    for (file_id, document) in &state.documents {
        if open_document_uris.contains(file_id) {
            continue;
        }
        let uri = file_identity
            .storage_uri_for_file_id(*file_id)
            .unwrap_or(document.uri.as_str());
        let owned_by_removed_workspace =
            document
                .workspace_folder_uri
                .as_deref()
                .is_some_and(|workspace_uri| {
                    removed_workspace_uris
                        .iter()
                        .any(|removed_uri| removed_uri == workspace_uri)
                });
        if owned_by_removed_workspace && workspace_runtime_registry.resolve_owner_uri(uri).is_none()
        {
            removed.push(uri.to_owned());
        }
    }
    for uri in removed {
        state.remove_document_uri(&uri);
    }
}

pub(crate) fn did_change_watched_files(state: &mut LspShellState, params: Option<&Value>) {
    state.source_type_fact_watched_files_observed = true;
    let Some(changes) = params
        .and_then(|value| value.get("changes"))
        .and_then(Value::as_array)
    else {
        return;
    };
    // Disk SIF inputs remain independent of an open editor buffer. A watched
    // mutation must stale work that read that admitted target, even when the
    // document-index arm below deliberately preserves the editor's text.
    let admitted_sif_source_changed = changes.iter().any(|change| {
        change
            .get("uri")
            .and_then(Value::as_str)
            .is_some_and(|uri| {
                crate::external_sif_loader::external_sif_source_uri_is_dependency(state, uri)
            })
    });
    if admitted_sif_source_changed {
        state.tide_input_changed(crate::tide::TideInputKindV0::ExternalSifSource);
    }
    let mut refresh_sifs = admitted_sif_source_changed;
    invalidate_file_uri_identity_cache();
    invalidate_omena_resolver_style_identity_cache();
    #[cfg(feature = "parallel-style-diagnostics")]
    {
        *state.resolver_identity_index_memo_lock() = None;
    }
    for change in changes {
        let Some(uri) = change.get("uri").and_then(Value::as_str) else {
            continue;
        };
        let change_type = change.get("type").and_then(Value::as_u64).unwrap_or(0);
        state.watched_file_changes.push(LspWatchedFileChangeState {
            uri: uri.to_string(),
            change_type,
        });
        refresh_sifs |= apply_watched_file_change_to_index(state, uri, change_type);
    }
    if refresh_sifs {
        refresh_external_sifs_for_state(state);
    }
}

fn apply_watched_file_change_to_index(
    state: &mut LspShellState,
    uri: &str,
    change_type: u64,
) -> bool {
    if !is_style_document_uri(uri) {
        if is_resolution_config_document_uri(state, uri) {
            state.bump_source_type_fact_oracle_generation();
            state.source_type_fact_cache.clear();
            refresh_source_indexes_for_resolution_config_change(state, uri);
            return false;
        }
        // Arbitrary extends filenames are allowed. Ignore unrelated
        // configuration files before touching the source index or epoch.
        if uri.ends_with(".toml") || uri.ends_with(".json") {
            return false;
        }
        if state.has_open_document_uri(uri) {
            return false;
        }
        let loaded = change_type != 3 && reload_indexed_source_document_from_disk(state, uri);
        if !loaded {
            state.remove_document_uri(uri);
        }
        if crate::workspace_index_language_id_for_uri(uri).is_some()
            && resolve_workspace_folder_uri(state, uri).is_some()
        {
            crate::workspace_index::observe_index_edit(state, uri, loaded || change_type == 3);
        }
        state.bump_source_type_fact_oracle_generation();
        state.source_type_fact_cache.clear();
        refresh_open_dynamic_source_type_facts_for_watched_source(state, uri);
        return false;
    }
    crate::workspace_resolution::update_watched_style_identity(state, uri, change_type == 3);
    if state.has_open_document_uri(uri) {
        return false;
    }
    if change_type == 3 {
        crate::workspace_index::observe_index_edit(state, uri, true);
        let removed = state.remove_document_uri(uri).is_some();
        if removed {
            state.tide_input_changed(crate::tide::TideInputKindV0::DocumentSet);
        }
        refresh_source_indexes_for_style_document_change(state, uri);
        return removed;
    }

    let before = style_external_dependency_snapshot(state, uri);
    if reload_indexed_style_document_from_disk(state, uri) {
        crate::workspace_index::observe_index_edit(state, uri, true);
        if before != style_external_dependency_snapshot(state, uri) {
            state.tide_input_changed(crate::tide::TideInputKindV0::DocumentSet);
        }
        admit_foreign_style_dependencies_for_style_uri(state, uri);
        refresh_source_indexes_for_style_document_change(state, uri);
        return true;
    }
    if resolve_workspace_folder_uri(state, uri).is_some() {
        if state.remove_document_uri(uri).is_some() {
            state.tide_input_changed(crate::tide::TideInputKindV0::DocumentSet);
        }
        crate::workspace_index::observe_index_edit(state, uri, false);
        refresh_source_indexes_for_style_document_change(state, uri);
    }
    // An external type reader may observe an unindexed or newly created file.
    if state.custom_type_fact_oracle.is_some() {
        state.bump_source_type_fact_oracle_generation();
        crate::source_type_facts::refresh_type_readers(state, uri, &Default::default());
    }
    false
}

fn refresh_open_dynamic_source_type_facts_for_watched_source(
    state: &mut LspShellState,
    changed_uri: &str,
) {
    if state.custom_type_fact_oracle.is_some() {
        crate::source_type_facts::refresh_type_readers(state, changed_uri, &Default::default());
        return;
    }
    let workspace_folder_uri = resolve_workspace_folder_uri(state, changed_uri);
    let open_dynamic_source_uris = state
        .documents
        .values()
        .filter(|document| {
            !is_style_document_uri(document.uri.as_str())
                && state.has_open_document_uri(document.uri.as_str())
                && (!document.source_syntax_index.type_fact_targets.is_empty()
                    || !document.source_type_fact_lexical_attempts.is_empty())
                && workspace_folder_uri.as_deref().is_none_or(|workspace_uri| {
                    crate::workspace_folder_compatible(Some(workspace_uri), document)
                })
        })
        .map(|document| document.uri.clone())
        .collect::<Vec<_>>();
    for source_uri in open_dynamic_source_uris {
        refresh_source_type_fact_candidates_for_document(state, source_uri.as_str());
    }
}
