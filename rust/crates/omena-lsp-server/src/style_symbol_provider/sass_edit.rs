//! Simulate edits in a read snapshot. Source order, not offsets shifted by
//! the edits, identifies each declaration while comparing both revisions.
use std::collections::{BTreeMap, BTreeSet};

use omena_query::{OmenaWorkspaceOccurrenceV0, ParserRangeV0, fold_sass_symbol_name as fold};
use omena_syntax::OmenaLineIndexV0;
use serde_json::{Value, json};

use super::{sass_binding_ranges, sass_symbol_definitions_for_candidate, symbol_candidates};
use crate::{
    LspDocumentOrigin, LspQueryReadView, LspShellState, LspStyleHoverCandidate,
    LspTextDocumentState, is_sass_symbol_candidate_kind, resolution_inputs_for_workspace_uri,
    sass_symbol_kind_from_candidate_kind as family,
};

// The semantic occurrence still includes the variable sigil at a use
// site. Editors only replace the identifier, exactly as at a declaration.
// Validate the complete occurrence against the same document first.
fn identifier_range(
    text: &str,
    index: &OmenaLineIndexV0,
    range: ParserRangeV0,
    name: &str,
    variable_reference: bool,
) -> Option<(ParserRangeV0, std::ops::Range<usize>)> {
    let offset = |position| {
        crate::protocol::byte_offset_for_parser_position_with_line_index(text, index, position)
    };
    let start = offset(range.start)?;
    let end = offset(range.end)?;
    let raw = text.get(start..end)?;
    let sigil = if variable_reference { "$" } else { "" };
    if name.is_empty() || raw.strip_prefix(sigil)? != name {
        return None;
    }
    let identifier = start + sigil.len();
    let mut edit = range;
    edit.start.character += sigil.len();
    Some((edit, identifier..end))
}

pub(crate) fn writable_target(
    state: &dyn LspQueryReadView,
    doc: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Option<ParserRangeV0> {
    if doc.origin != LspDocumentOrigin::Local {
        return None;
    }
    let defs = sass_symbol_definitions_for_candidate(state, doc, candidate);
    let [(uri, decl)] = defs.as_slice() else {
        return None;
    };
    let (Some(owner), Some(kind)) = (state.document(uri), family(candidate.kind)) else {
        return None;
    };
    if owner.origin != LspDocumentOrigin::Local || family(decl.kind) != Some(kind) {
        return None;
    }
    let reference = sass_binding_ranges(state, doc);
    let definition = sass_binding_ranges(state, owner);
    definition.origin(decl.range)?;
    let spelling = reference.symbol_spelling(candidate.range, kind)?;
    if fold(spelling) != fold(definition.symbol_spelling(decl.range, kind)?) {
        return None;
    }
    let (range, _) = identifier_range(
        &doc.text,
        &OmenaLineIndexV0::new(&doc.text),
        candidate.range,
        spelling,
        candidate.kind == "sassVariableReference",
    )?;
    Some(range)
}

type Ordinal = (String, usize);

/// Discard a plan if an occurrence starts or stops resolving, or if a
/// read would silently select a different same-spelled definition.
fn binding(
    state: &dyn LspQueryReadView,
    doc: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Option<BTreeSet<Ordinal>> {
    let mut result = BTreeSet::new();
    for (uri, decl) in sass_symbol_definitions_for_candidate(state, doc, candidate) {
        let target = state.document(&uri)?;
        let origin = sass_binding_ranges(state, target).origin(decl.range)?;
        let order = symbol_candidates(state, target)
            .iter()
            .filter(|c| is_sass_symbol_candidate_kind(c.kind))
            .position(|c| c.range == origin && family(c.kind) == family(decl.kind))?;
        result.insert((uri, order));
    }
    Some(result)
}

fn current_disk_or_overlay(state: &LspShellState, doc: &LspTextDocumentState) -> bool {
    state.has_open_document_uri(&doc.uri)
        || crate::file_uri_to_path(&doc.uri)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .is_some_and(|s| s == doc.text)
}

pub(super) fn checked_rename(
    state: &LspShellState,
    doc: &LspTextDocumentState,
    selected: &LspStyleHoverCandidate,
    occurrences: &[&OmenaWorkspaceOccurrenceV0],
    new_name: &str,
) -> Option<Value> {
    let kind = family(selected.kind)?;
    let old = fold(sass_binding_ranges(state, doc).symbol_spelling(selected.range, kind)?);
    let new = fold(new_name);
    let target = binding(state, doc, selected)?;
    if target.len() != 1 {
        return None;
    }
    let mut plan: BTreeMap<&str, BTreeMap<ParserRangeV0, &OmenaWorkspaceOccurrenceV0>> =
        BTreeMap::new();
    for &occurrence in occurrences {
        if !occurrence.rename_target || fold(&occurrence.name) != old {
            return None;
        }
        plan.entry(&occurrence.uri)
            .or_default()
            .insert(occurrence.range, occurrence);
    }
    let (owner_uri, order) = target.first()?;
    let owner = state.document(owner_uri)?;
    if !plan.contains_key(owner.uri.as_str()) {
        return None;
    }
    let declaration = symbol_candidates(state, owner)
        .iter()
        .filter(|c| is_sass_symbol_candidate_kind(c.kind))
        .nth(*order)?
        .range;
    let scope = sass_binding_ranges(state, owner);
    let module = scope.is_module_origin(declaration);
    // Becoming public can capture a reader that never used the old name.
    // Local declarations, including parameters, have no export visibility.
    if module && old.starts_with('-') != new.starts_with('-') {
        return None;
    }
    let exported = module && !old.starts_with('-');
    let parameter = scope.is_parameter_origin(declaration);
    let mut proposed = state.query_snapshot();
    let mut changes = BTreeMap::new();
    let view = crate::document_state::open_style_view(state);
    for (&uri, edits) in &plan {
        let original = state.document(uri)?;
        if !current_disk_or_overlay(state, original) {
            return None;
        }
        let index = OmenaLineIndexV0::new(&original.text);
        let mut text = original.text.clone();
        let mut last = text.len();
        let mut response = Vec::new();
        for (range, occurrence) in edits.iter().rev() {
            let (edit, bytes) = identifier_range(
                &original.text,
                &index,
                *range,
                &occurrence.name,
                occurrence.kind
                    == omena_query::OmenaWorkspaceOccurrenceKindV0::SassVariableReference,
            )?;
            if bytes.end > last {
                return None;
            }
            last = bytes.start;
            text.replace_range(bytes, new_name);
            response.push(json!({"range":edit,"newText":new_name}));
        }
        let inputs =
            resolution_inputs_for_workspace_uri(state, original.workspace_folder_uri.as_deref());
        let edited = proposed.state.document_mut(uri)?;
        edited.text = text;
        crate::query_reuse::refresh_document_reusable_indexes(edited, &inputs, &view);
        response.reverse();
        changes.insert(uri, response);
    }
    for original in state.query_documents().values() {
        let touched = plan.get(original.uri.as_str());
        if touched.is_none()
            && (!(exported || parameter) || !crate::is_style_document_uri(&original.uri))
        {
            continue;
        }
        let scope = sass_binding_ranges(state, original);
        // Keyword arguments are not references editable by the V0 plan.
        if parameter && (scope.has_keyword_label(&old) || scope.has_keyword_label(&new)) {
            return None;
        }
        if touched.is_none() && !exported {
            continue;
        }
        // V0 occurrence edits do not include filter/configuration tokens.
        // Do not publish half a rename across an affected module boundary.
        if exported
            && scope.sensitive_module_sources().any(|source| {
                crate::resolve_lsp_sass_uri(
                    state,
                    original,
                    source,
                    omena_query::SassDirectiveV0::Module,
                )
                .is_some_and(|uri| {
                    uri == *owner_uri
                        || super::sass_symbol_declarations_for_uri(state, &uri, kind, &old)
                            .iter()
                            .any(|(path, _)| path == owner_uri)
                })
            })
        {
            return None;
        }
        let edited = proposed.state.document(&original.uri)?;
        let revised = sass_binding_ranges(&proposed, edited);
        let before = symbol_candidates(state, original);
        let after = symbol_candidates(&proposed, edited);
        let mut after = after
            .iter()
            .filter(|c| is_sass_symbol_candidate_kind(c.kind));
        let mut observed = 0;
        let mut owners = BTreeMap::new();
        for c in before
            .iter()
            .filter(|c| is_sass_symbol_candidate_kind(c.kind))
        {
            let next = after.next()?;
            if c.kind != next.kind || c.namespace != next.namespace {
                return None;
            }
            let changed = touched.is_some_and(|edits| edits.contains_key(&c.range));
            let current_kind = family(c.kind)?;
            let name = scope.symbol_spelling(c.range, current_kind)?;
            let next_name = revised.symbol_spelling(next.range, current_kind)?;
            if next_name != if changed { new_name } else { name } {
                return None;
            }
            if current_kind != kind {
                continue;
            }
            let folded = fold(name);
            if changed {
                observed += 1;
            }
            if !changed && folded != old && folded != new {
                continue;
            }
            if scope.is_deferred(c.range) || revised.is_deferred(next.range) {
                return None;
            }
            let start = binding(state, original, c)?;
            let end = binding(&proposed, edited, next)?;
            if start != end
                || changed != (start == target)
                || (start.len() > 1 && start.intersection(&target).next().is_some())
            {
                return None;
            }
            // Reject capture by a same-scope declaration even without a read.
            if let Some(origin) = end.first()
                && fold(next_name) == new
                && let Some(other) = owners.insert(origin.clone(), folded.clone())
                && other != folded
            {
                return None;
            }
        }
        if after.next().is_some() || observed != touched.map_or(0, BTreeMap::len) {
            return None;
        }
    }
    Some(json!({"changes":changes}))
}
