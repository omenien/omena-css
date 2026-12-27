use super::*;
pub(crate) mod sass_edit;
mod workspace_occurrence_read_set;

use crate::occurrence_mapping::{
    style_symbol_occurrence_for_candidate, workspace_occurrence_from_style_symbol_occurrence,
    workspace_occurrence_matches_target_style,
};
use crate::style_hover_markdown::render_style_hover_candidate_markdown_from_parts;
use crate::style_symbol_monikers::{
    style_custom_property_moniker, style_external_sif_sass_symbol_moniker,
    style_sass_symbol_moniker_for_document, style_sass_symbol_moniker_for_uri,
    style_symbol_monikers_for_candidate, style_symbol_role_for_candidate,
    style_unresolved_sass_symbol_moniker,
};
use crate::workspace_occurrences::{
    source_selector_occurrence_index_from_open_documents,
    workspace_occurrence_indexes_from_documents,
};
use omena_query::StyleLanguage;
use std::collections::BTreeMap;
pub(crate) use workspace_occurrence_read_set::{
    OccurrenceExternalReads, extract_fresh_style_symbol_workspace_occurrences_for_document,
    style_symbol_occurrence_read_set, style_symbol_workspace_occurrences_for_document,
};
#[cfg(test)]
pub(crate) use workspace_occurrence_read_set::{
    record_workspace_occurrence_extractor_rebuild, record_workspace_occurrence_shadow_verification,
    reset_workspace_occurrence_extractor_counters_for_test,
    workspace_occurrence_extractor_rebuild_count_for_test,
    workspace_occurrence_read_set_recomputation_count_for_test,
    workspace_occurrence_shadow_verification_count_for_test,
    workspace_occurrence_shadow_verification_total_for_test,
};

pub(crate) fn selector_reference_locations_from_open_documents(
    state: &dyn LspQueryReadView,
    selector_name: &str,
    workspace_folder_uri: Option<&str>,
    target_style_uri: Option<&str>,
) -> Vec<Value> {
    let occurrence_index =
        source_selector_occurrence_index_from_open_documents(state, workspace_folder_uri);
    let query_target_style_uri = query_target_style_uri_for_matching(target_style_uri);
    summarize_omena_query_refs_for_class_from_occurrence_index(
        selector_name,
        query_target_style_uri.as_deref(),
        false,
        occurrence_index.definitions.as_slice(),
        &occurrence_index.source_selector_index,
    )
    .locations
    .into_iter()
    .map(|location| json!({ "uri": location.uri, "range": location.range }))
    .collect()
}

pub(crate) fn selector_reference_locations_by_name_from_open_documents(
    state: &dyn LspQueryReadView,
    workspace_folder_uri: Option<&str>,
    target_style_uri: Option<&str>,
) -> BTreeMap<String, Vec<Value>> {
    let mut locations_by_name: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let occurrence_index =
        source_selector_occurrence_index_from_open_documents(state, workspace_folder_uri);
    let query_target_style_uri = query_target_style_uri_for_matching(target_style_uri);
    for occurrence in occurrence_index
        .workspace_index
        .by_moniker
        .values()
        .flat_map(|occurrences| occurrences.iter())
    {
        if occurrence.family != Some(OmenaWorkspaceOccurrenceFamilyV0::CssModuleSelector)
            || !workspace_occurrence_matches_target_style(
                occurrence,
                query_target_style_uri.as_deref(),
            )
        {
            continue;
        }
        locations_by_name
            .entry(occurrence.name.clone())
            .or_default()
            .push(json!({
                "uri": occurrence.uri,
                "range": occurrence.range,
            }));
    }
    for locations in locations_by_name.values_mut() {
        locations.sort_by_key(location_sort_key);
        locations
            .dedup_by(|left, right| location_identity_key(left) == location_identity_key(right));
    }
    locations_by_name
}

pub(crate) fn style_symbol_definition_locations_from_documents(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Vec<Value> {
    let monikers = style_symbol_monikers_for_candidate(state, document, candidate);
    let occurrence_index = style_symbol_occurrence_index_from_documents(
        state,
        document.workspace_folder_uri.as_deref(),
    );
    let mut locations = occurrences_for_monikers(&occurrence_index, &monikers)
        .into_iter()
        .filter(|occurrence| occurrence.role == OmenaWorkspaceOccurrenceRoleV0::Definition)
        .map(|occurrence| {
            json!({
                "uri": occurrence.uri,
                "range": occurrence.range,
            })
        })
        .collect::<Vec<_>>();
    locations.sort_by_key(location_sort_key);
    locations.dedup_by(|left, right| location_identity_key(left) == location_identity_key(right));
    locations
}

pub(crate) fn style_symbol_reference_locations_from_documents(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
    include_declaration: bool,
) -> Vec<Value> {
    let monikers = style_symbol_monikers_for_candidate(state, document, candidate);
    let occurrence_index = style_symbol_occurrence_index_from_documents(
        state,
        document.workspace_folder_uri.as_deref(),
    );
    let mut locations = occurrences_for_monikers(&occurrence_index, &monikers)
        .into_iter()
        .filter(|occurrence| {
            occurrence.role == OmenaWorkspaceOccurrenceRoleV0::Reference
                || (include_declaration
                    && occurrence.role == OmenaWorkspaceOccurrenceRoleV0::Definition)
        })
        .map(|occurrence| {
            json!({
                "uri": occurrence.uri,
                "range": occurrence.range,
            })
        })
        .collect::<Vec<_>>();
    if include_declaration && is_sass_symbol_candidate_kind(candidate.kind) {
        locations.extend(
            sass_symbol_definitions_for_candidate(state, document, candidate)
                .into_iter()
                .map(|(uri, definition)| {
                    json!({
                        "uri": uri,
                        "range": definition.range,
                    })
                }),
        );
    }
    locations.sort_by_key(location_sort_key);
    locations.dedup_by(|left, right| location_identity_key(left) == location_identity_key(right));
    locations
}

pub(crate) fn resolve_style_symbol_rename(
    state: &LspShellState,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
    new_name: &str,
) -> Value {
    if is_sass_symbol_candidate_kind(candidate.kind)
        && !sass_edit::writable_target(state, document, candidate)
    {
        return Value::Null;
    }
    let monikers = style_symbol_monikers_for_candidate(state, document, candidate);
    let indexes = workspace_occurrence_indexes_from_documents(
        state,
        document.workspace_folder_uri.as_deref(),
    );
    if !indexes.complete_for_edit {
        return Value::Null;
    }
    let occurrence_index = indexes.workspace_index;
    let mut seen = BTreeSet::new();
    let mut changes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let variable = sass_symbol_kind_from_candidate_kind(candidate.kind) == Some("variable");
    let new_name = if variable {
        new_name.strip_prefix('$').unwrap_or(new_name)
    } else {
        new_name
    };
    if is_sass_symbol_candidate_kind(candidate.kind)
        && !omena_query::is_sass_member_identifier(new_name, variable)
    {
        return Value::Null;
    }
    let occurrences = occurrences_for_monikers(&occurrence_index, &monikers);
    if is_sass_symbol_candidate_kind(candidate.kind) {
        return sass_edit::checked_rename(state, document, candidate, &occurrences, new_name)
            .unwrap_or(Value::Null);
    }
    for occurrence in occurrences {
        if !occurrence.rename_target {
            continue;
        }
        let key = (
            occurrence.uri.clone(),
            occurrence.range.start.line,
            occurrence.range.start.character,
            occurrence.range.end.line,
            occurrence.range.end.character,
        );
        if !seen.insert(key) {
            continue;
        }
        let edit_uri = external_document_uri_for_query_uri(state, occurrence.uri.as_str());
        let replacement = new_name.to_owned();
        changes.entry(edit_uri).or_default().push(json!({
            "range": occurrence.range,
            "newText": replacement,
        }));
    }

    if changes.is_empty() {
        return Value::Null;
    }
    for edits in changes.values_mut() {
        edits.sort_by_key(lsp_range_start_sort_key);
    }
    json!({
        "changes": Value::Object(changes.into_iter().map(|(uri, edits)| (uri, json!(edits))).collect()),
    })
}

fn style_symbol_occurrence_index_from_documents(
    state: &dyn LspQueryReadView,
    workspace_folder_uri: Option<&str>,
) -> Arc<OmenaWorkspaceOccurrenceIndexV0> {
    workspace_occurrence_indexes_from_documents(state, workspace_folder_uri).workspace_index
}

// Skipping eager hover indexing for large documents is not an assertion
// that they have no symbols. Recover this projection only for a real read.
pub(crate) fn symbol_candidates<'a>(
    state: &dyn LspQueryReadView,
    document: &'a LspTextDocumentState,
) -> std::borrow::Cow<'a, [LspStyleHoverCandidate]> {
    if !document.style_candidates.is_empty() || !is_style_document_uri(&document.uri) {
        return std::borrow::Cow::Borrowed(&document.style_candidates);
    }
    std::borrow::Cow::Owned(state.query_workspace_engine().with_style_views(
        &document.uri,
        &document.text,
        true,
        |_, hover| {
            hover
                .into_iter()
                .flat_map(|h| h.candidates.iter().cloned())
                .map(lsp_style_hover_candidate_from_query)
                .collect()
        },
    ))
}

fn extract_style_symbol_workspace_occurrences_for_document(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    workspace_folder_uri: Option<&str>,
) -> Vec<OmenaWorkspaceOccurrenceV0> {
    let mut style_occurrences = Vec::new();
    let candidates = symbol_candidates(state, document);
    for candidate in candidates.iter().cloned() {
        if candidate.kind.starts_with("customProperty") {
            style_occurrences.push(style_symbol_occurrence_for_candidate(
                style_custom_property_moniker(
                    workspace_folder_uri,
                    candidate.identity_name().as_str(),
                ),
                document.uri.as_str(),
                &candidate,
                "customProperty",
                style_symbol_role_for_candidate(&candidate),
            ));
            continue;
        }
        if !is_sass_symbol_candidate_kind(candidate.kind) {
            continue;
        }
        if is_sass_symbol_declaration_kind(candidate.kind) {
            style_occurrences.push(style_symbol_occurrence_for_candidate(
                style_sass_symbol_moniker_for_document(state, document, &candidate),
                document.uri.as_str(),
                &candidate,
                sass_symbol_kind_from_candidate_kind(candidate.kind).unwrap_or("symbol"),
                "definition",
            ));
            continue;
        }
        let definitions = sass_symbol_definitions_for_candidate(state, document, &candidate);
        if definitions.is_empty() {
            let moniker = if let Some(target) =
                external_sif_sass_symbol_target_for_candidate(state, document, &candidate)
            {
                style_external_sif_sass_symbol_moniker(&target)
            } else {
                style_unresolved_sass_symbol_moniker(workspace_folder_uri, &candidate)
            };
            style_occurrences.push(style_symbol_occurrence_for_candidate(
                moniker,
                document.uri.as_str(),
                &candidate,
                sass_symbol_kind_from_candidate_kind(candidate.kind).unwrap_or("symbol"),
                "reference",
            ));
            continue;
        }
        for (definition_uri, definition) in definitions {
            style_occurrences.push(style_symbol_occurrence_for_candidate(
                style_sass_symbol_moniker_for_uri(state, definition_uri.as_str(), &definition),
                document.uri.as_str(),
                &candidate,
                sass_symbol_kind_from_candidate_kind(candidate.kind).unwrap_or("symbol"),
                "reference",
            ));
        }
    }
    style_occurrences.sort();
    style_occurrences.dedup();
    style_occurrences
        .iter()
        .map(|occurrence| workspace_occurrence_from_style_symbol_occurrence(document, occurrence))
        .collect::<Vec<_>>()
}

pub(crate) fn source_candidate_selector_names(
    candidate: &LspStyleHoverCandidate,
    definitions: &[(String, LspStyleHoverCandidate)],
    target_style_uri: Option<&str>,
) -> Vec<String> {
    let query_definitions = definitions
        .iter()
        .map(|(uri, definition)| query_style_selector_definition_for_matching(uri, definition))
        .collect::<Vec<_>>();
    let query_target_style_uri = query_target_style_uri_for_matching(target_style_uri);
    resolve_omena_query_source_candidate_selector_names(
        &query_source_selector_candidate_for_matching(candidate),
        query_definitions.as_slice(),
        query_target_style_uri.as_deref(),
    )
}

pub(crate) fn sass_symbol_definitions_for_candidate(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Vec<(String, LspStyleHoverCandidate)> {
    let Some(symbol_kind) = sass_symbol_kind_from_candidate_kind(candidate.kind) else {
        return Vec::new();
    };
    if is_sass_symbol_declaration_kind(candidate.kind) {
        return vec![(document.uri.clone(), candidate.clone())];
    }

    if !omena_query::sass_member_reference_allowed(
        candidate.namespace.as_deref(),
        &candidate.identity_name(),
    ) {
        return Vec::new();
    }
    let mut definitions = if candidate.namespace.is_none() {
        let bindings = sass_binding_ranges(state, document);
        if bindings.is_deferred(candidate.range) {
            return Vec::new();
        }
        sass_symbol_declarations_in_document(
            state,
            document,
            symbol_kind,
            bindings.origin(candidate.range),
        )
    } else {
        Vec::new()
    };
    if candidate.namespace.is_none() && !definitions.is_empty() {
        return definitions;
    }

    for target_uri in sass_module_target_uris_for_candidate(state, document, candidate) {
        definitions.extend(sass_symbol_declarations_for_uri(
            state,
            target_uri.as_str(),
            symbol_kind,
            candidate,
        ));
    }
    definitions.sort_by_key(|(uri, target)| {
        (
            uri.clone(),
            target.range.start.line,
            target.range.start.character,
        )
    });
    definitions.dedup_by(|left, right| {
        left.0 == right.0
            && left.1.kind == right.1.kind
            && left.1.identity() == right.1.identity()
            && left.1.range == right.1.range
    });
    definitions
}

fn sass_symbol_declarations_for_uri(
    state: &dyn LspQueryReadView,
    target_uri: &str,
    symbol_kind: &'static str,
    candidate: &LspStyleHoverCandidate,
) -> Vec<(String, LspStyleHoverCandidate)> {
    sass_symbol_declarations_for_uri_with_visited(
        state,
        target_uri,
        symbol_kind,
        candidate,
        &mut BTreeSet::new(),
    )
}

fn sass_symbol_declarations_for_uri_with_visited(
    state: &dyn LspQueryReadView,
    target_uri: &str,
    symbol_kind: &'static str,
    candidate: &LspStyleHoverCandidate,
    visited: &mut BTreeSet<String>,
) -> Vec<(String, LspStyleHoverCandidate)> {
    if let Some(target_document) = state.document(target_uri) {
        return sass_symbol_declarations_with_forwards(
            state,
            target_document,
            symbol_kind,
            candidate,
            visited,
        );
    }
    let Some(target_document) = style_document_from_disk_for_uri(state, target_uri) else {
        return Vec::new();
    };
    sass_symbol_declarations_with_forwards(state, &target_document, symbol_kind, candidate, visited)
}

pub(crate) fn style_document_from_disk_for_uri(
    state: &dyn LspQueryReadView,
    uri: &str,
) -> Option<LspTextDocumentState> {
    let text = style_text_for_uri(state, uri)?;
    let workspace_folder_uri = resolve_workspace_folder_uri(state, uri);
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, workspace_folder_uri.as_deref());
    Some(crate::document_state::document_in_view(
        uri.to_string(),
        workspace_folder_uri,
        StyleLanguage::from_module_path(uri)
            .map(style_language_label)
            .unwrap_or("unknown")
            .to_string(),
        0,
        text,
        &resolution_inputs,
        &crate::document_state::DocumentReadView {
            utilities: Default::default(),
            engine: state.query_workspace_engine().clone(),
            sources: Default::default(),
        },
    ))
}

pub(crate) fn sass_binding_ranges(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
) -> std::sync::Arc<omena_query::OmenaSassBindingRangesV0> {
    document.sass_bindings.clone().unwrap_or_else(|| {
        state
            .query_workspace_engine()
            .sass_binding_ranges(&document.uri, &document.text)
    })
}

fn sass_symbol_declarations_in_document(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    symbol_kind: &'static str,
    definition: Option<omena_query::ParserRangeV0>,
) -> Vec<(String, LspStyleHoverCandidate)> {
    let Some(range) = definition else {
        return Vec::new();
    };
    symbol_candidates(state, document)
        .iter()
        .filter(|c| {
            c.range == range
                && is_sass_symbol_declaration_kind(c.kind)
                && sass_symbol_kind_from_candidate_kind(c.kind) == Some(symbol_kind)
        })
        .map(|c| (document.uri.clone(), c.clone()))
        .collect()
}

fn sass_module_target_uris_for_candidate(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Vec<String> {
    // @forward alone does not bring the forwarded module into local scope.
    let bindings = sass_binding_ranges(state, document);
    bindings
        .member_imports(candidate.namespace.as_deref())
        .into_iter()
        .filter_map(|(source, directive)| {
            crate::resolve_lsp_sass_uri(state, document, source, directive)
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn sass_symbol_declarations_with_forwards(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    symbol_kind: &'static str,
    candidate: &LspStyleHoverCandidate,
    visited: &mut BTreeSet<String>,
) -> Vec<(String, LspStyleHoverCandidate)> {
    if !visited.insert(document.uri.clone()) {
        return Vec::new();
    }
    let bindings = sass_binding_ranges(state, document);
    let name = candidate.identity_name();
    let binding = bindings.exported(symbol_kind, &name);
    let mut definitions =
        sass_symbol_declarations_in_document(state, document, symbol_kind, binding);
    for (source, original) in bindings.forwarded_member_sources(symbol_kind, &name) {
        let Some(uri) = crate::resolve_lsp_sass_uri(
            state,
            document,
            source,
            omena_query::SassDirectiveV0::Module,
        ) else {
            continue;
        };
        let mut target_candidate = candidate.clone();
        target_candidate.name = omena_syntax::ident::AuthoredPropertyTextV0::new(original);
        target_candidate.property_key = None;
        target_candidate.namespace = None;
        definitions.extend(sass_symbol_declarations_for_uri_with_visited(
            state,
            uri.as_str(),
            symbol_kind,
            &target_candidate,
            visited,
        ));
    }
    // Path-local cycle guard. A sibling forward may expose a different
    // upstream member of this same module under another prefix.
    visited.remove(&document.uri);
    definitions
}

pub(crate) fn reference_lens_title(count: usize) -> String {
    if count == 1 {
        "1 reference".to_string()
    } else {
        format!("{count} references")
    }
}

pub(crate) fn resolve_selector_rename(
    state: &dyn LspQueryReadView,
    workspace_folder_uri: Option<&str>,
    target_style_uri: Option<&str>,
    selector_name: &str,
    new_name: &str,
) -> Value {
    let occurrence_index =
        source_selector_occurrence_index_from_open_documents(state, workspace_folder_uri);
    let query_target_style_uri = query_target_style_uri_for_matching(target_style_uri);
    if !occurrence_index.complete_for_edit {
        return Value::Null;
    }
    let rename_plan = summarize_omena_query_rename_plan_from_occurrence_index(
        selector_name,
        new_name,
        query_target_style_uri.as_deref(),
        occurrence_index.definitions.as_slice(),
        &occurrence_index.source_selector_index,
    );
    if rename_plan.edits.is_empty() {
        return Value::Null;
    }

    let mut changes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for edit in rename_plan.edits {
        let edit_uri = external_document_uri_for_query_uri(state, edit.uri.as_str());
        changes.entry(edit_uri).or_default().push(json!({
            "range": edit.range,
            "newText": edit.new_text,
        }));
    }
    for edits in changes.values_mut() {
        edits.sort_by_key(|edit| {
            let line = edit
                .pointer("/range/start/line")
                .and_then(Value::as_u64)
                .unwrap_or_default();
            let character = edit
                .pointer("/range/start/character")
                .and_then(Value::as_u64)
                .unwrap_or_default();
            (line, character)
        });
    }

    let mut response_changes = serde_json::Map::new();
    for (uri, edits) in changes {
        response_changes.insert(uri, json!(edits));
    }
    json!({
        "changes": Value::Object(response_changes),
    })
}

pub(crate) fn external_document_uri_for_query_uri(
    state: &dyn LspQueryReadView,
    uri: &str,
) -> String {
    state
        .document(uri)
        .map(|document| document.uri.clone())
        .unwrap_or_else(|| uri.to_string())
}

pub(crate) fn render_style_hover_candidate_markdown_for_workspace(
    state: &dyn LspQueryReadView,
    document_uri: &str,
    source: &str,
    candidate: &LspStyleHoverCandidate,
) -> String {
    let workspace_folder_uri = state
        .document(document_uri)
        .and_then(|document| document.workspace_folder_uri.clone())
        .or_else(|| resolve_workspace_folder_uri(state, document_uri));
    let style_sources = style_sources_for_hover_render(
        state,
        workspace_folder_uri.as_deref(),
        document_uri,
        source,
    );
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, workspace_folder_uri.as_deref());
    let narrowing_substrate = cascade_narrowing_substrate_for_style_sources(
        state,
        style_sources.as_slice(),
        &resolution_inputs,
    );
    let render_parts =
        summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position_with_substrate(
            document_uri,
            style_sources.as_slice(),
            &narrowing_substrate,
            candidate.kind,
            candidate.identity_name().as_str(),
            candidate.range.start,
        )
        .unwrap_or_else(|| {
            unreachable!("the hover-render corpus must contain its requested document")
        });
    render_style_hover_candidate_markdown_from_parts(document_uri, candidate, &render_parts)
}
