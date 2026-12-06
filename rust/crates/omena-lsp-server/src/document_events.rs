use serde_json::Value;

use omena_query::invalidate_omena_resolver_style_identity_cache;
use omena_syntax::OmenaLineIndexV0;

use crate::{
    LspShellState, LspTextDocumentState, LspWatchedFileChangeState,
    StyleExternalDependencySnapshot, admit_foreign_style_dependencies_for_style_uri,
    byte_offset_for_parser_position_with_line_index, index_workspace_style_files,
    insert_workspace_folder, invalidate_file_uri_identity_cache, is_resolution_config_document_uri,
    is_style_document_uri, lsp_range_from_value, lsp_text_document_state,
    refresh_document_reusable_indexes, refresh_external_sifs_for_state,
    refresh_source_indexes_for_resolution_config_change,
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
    let workspace_folder_uri = resolve_workspace_folder_uri(state, uri);
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, workspace_folder_uri.as_deref());
    state.insert_document(
        uri,
        lsp_text_document_state(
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
        ),
    );
    if is_style_document_uri(uri) {
        #[cfg(feature = "salsa-style-diagnostics")]
        state.mark_style_workspace_snapshot_changed();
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
    let Some(existing) = state.document_mut(uri) else {
        return;
    };

    if let Some(version) = text_document.get("version").and_then(Value::as_i64) {
        existing.version = version;
    }
    let Some(changes) = params
        .and_then(|value| value.get("contentChanges"))
        .and_then(Value::as_array)
    else {
        return;
    };

    let mut text_changed = false;
    for change in changes {
        if apply_text_document_content_change(existing, change) {
            text_changed = true;
        }
    }
    if text_changed {
        refresh_document_reusable_indexes(existing, &resolution_inputs);
    }
    if text_changed {
        if is_style_document_uri(uri) {
            #[cfg(feature = "salsa-style-diagnostics")]
            state.mark_style_workspace_snapshot_changed();
            refresh_style_external_inputs_for_document_event(
                state,
                uri,
                Some(previous_external_inputs),
            );
            refresh_source_indexes_for_style_document_change(state, uri);
        } else {
            state.bump_source_type_fact_oracle_generation();
            refresh_source_type_fact_candidates_for_document(state, uri);
        }
    }
}

fn apply_text_document_content_change(document: &mut LspTextDocumentState, change: &Value) -> bool {
    let Some(next_text) = change.get("text").and_then(Value::as_str) else {
        return false;
    };
    let Some(range) = change.get("range").and_then(lsp_range_from_value) else {
        document.text = next_text.to_string();
        return true;
    };
    let line_index = OmenaLineIndexV0::new(document.text.as_str());
    let Some(start_offset) = byte_offset_for_parser_position_with_line_index(
        document.text.as_str(),
        &line_index,
        range.start,
    ) else {
        return false;
    };
    let Some(end_offset) = byte_offset_for_parser_position_with_line_index(
        document.text.as_str(),
        &line_index,
        range.end,
    ) else {
        return false;
    };
    if start_offset > end_offset {
        return false;
    }
    document
        .text
        .replace_range(start_offset..end_offset, next_text);
    true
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
    let previous_external_inputs = if is_style_document_uri(uri) {
        style_external_dependency_snapshot(state, uri)
    } else {
        StyleExternalDependencySnapshot::default()
    };
    if is_style_document_uri(uri) && reload_indexed_style_document_from_disk(state, uri) {
        refresh_style_external_inputs_for_document_event(
            state,
            uri,
            Some(previous_external_inputs),
        );
        refresh_source_indexes_for_style_document_change(state, uri);
        return;
    }
    state.remove_document_uri(uri);
    if is_style_document_uri(uri) {
        refresh_style_external_inputs_after_document_removal(state, uri, previous_external_inputs);
        refresh_source_indexes_for_style_document_change(state, uri);
    } else {
        state.bump_source_type_fact_oracle_generation();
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
    reconcile_documents_after_workspace_folder_changes(state, removed_workspace_uris.as_slice());
    refresh_workspace_resolution_inputs(state);
    refresh_external_sifs_for_state(state);
    if added_workspace_folder && index_added_workspace_folders {
        index_workspace_style_files(state);
    }
    added_workspace_folder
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
    state.documents.retain(|file_id, document| {
        if open_document_uris.contains(file_id) {
            return true;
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
        !owned_by_removed_workspace || workspace_runtime_registry.resolve_owner_uri(uri).is_some()
    });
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
        state
            .tide_ledger
            .advance(&[crate::tide::TideInputKindV0::ExternalSifSource]);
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
        if is_resolution_config_document_uri(uri) {
            state.bump_source_type_fact_oracle_generation();
            state.source_type_fact_cache.clear();
            refresh_source_indexes_for_resolution_config_change(state, uri);
            return false;
        }
        if state.has_open_document_uri(uri) {
            return false;
        }
        if change_type == 3 {
            state.remove_document_uri(uri);
        } else {
            let _ = reload_indexed_source_document_from_disk(state, uri);
        }
        state.bump_source_type_fact_oracle_generation();
        state.source_type_fact_cache.clear();
        refresh_open_dynamic_source_type_facts_for_watched_source(state, uri);
        return false;
    }
    if state.has_open_document_uri(uri) {
        return false;
    }
    if change_type == 3 {
        state.remove_document_uri(uri);
        refresh_source_indexes_for_style_document_change(state, uri);
        return false;
    }

    if reload_indexed_style_document_from_disk(state, uri) {
        admit_foreign_style_dependencies_for_style_uri(state, uri);
        refresh_source_indexes_for_style_document_change(state, uri);
        return true;
    }
    false
}

fn refresh_open_dynamic_source_type_facts_for_watched_source(
    state: &mut LspShellState,
    changed_uri: &str,
) {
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
