//! The final projection for rename providers and diagnostic insertions. A navigation hit alone
//! never authorizes a write. Check all documents before returning any edits.
use std::collections::{BTreeMap, btree_map::Entry};

use omena_query::{OmenaQueryWorkspaceTextEditV0, ParserRangeV0};
use omena_syntax::OmenaLineIndexV0;
use serde_json::{Value, json};

use crate::{
    LspDocumentOrigin, LspQueryReadView, LspShellState, LspTextDocumentState,
    protocol::{
        byte_offset_for_parser_position_with_line_index,
        parser_position_for_byte_offset_with_line_index,
    },
};

pub(super) fn matches_request_version(
    state: &dyn LspQueryReadView,
    params: Option<&Value>,
) -> bool {
    // Standard RenameParams has no version. Honor an explicit precondition
    // from a client that supplies one, including on prepareRename.
    let Some(version) = params.and_then(|p| p.pointer("/textDocument/version")) else {
        return true;
    };
    state
        .document(&crate::document_uri_from_params(params))
        .is_some_and(|doc| version.as_i64() == Some(doc.version))
}

pub(super) fn current_disk_or_overlay(state: &LspShellState, doc: &LspTextDocumentState) -> bool {
    state.has_open_document_uri(&doc.uri)
        || crate::file_uri_to_path(&doc.uri)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .is_some_and(|s| s == doc.text)
}

pub(super) fn project(state: &LspShellState, edits: Vec<OmenaQueryWorkspaceTextEditV0>) -> Value {
    checked(state, edits, false).unwrap_or(Value::Null)
}

/// A code action may insert at exactly one checked position. Rename must
/// still replace a nonempty span, including when it has only one edit.
pub(super) fn project_insertion(
    state: &LspShellState,
    edit: OmenaQueryWorkspaceTextEditV0,
) -> Option<Value> {
    if edit.new_text.is_empty() {
        return None;
    }
    checked(state, vec![edit], true)
}

fn checked(
    state: &LspShellState,
    edits: Vec<OmenaQueryWorkspaceTextEditV0>,
    insertion: bool,
) -> Option<Value> {
    if edits.is_empty() {
        return None;
    }
    let mut grouped = BTreeMap::<&str, BTreeMap<ParserRangeV0, String>>::new();
    for edit in edits {
        let doc = state.document(&edit.uri)?;
        if doc.origin != LspDocumentOrigin::Local {
            return None;
        }
        match grouped.entry(&doc.uri).or_default().entry(edit.range) {
            Entry::Vacant(entry) => {
                entry.insert(edit.new_text);
            }
            Entry::Occupied(entry) if *entry.get() != edit.new_text => return None,
            Entry::Occupied(_) => {}
        }
    }
    let mut changes = serde_json::Map::new();
    let mut versioned = Vec::new();
    for (uri, group) in grouped {
        let doc = state.document(uri)?;
        if !current_disk_or_overlay(state, doc) {
            return None;
        }
        let index = OmenaLineIndexV0::new(&doc.text);
        let offset = |pos| {
            let byte = byte_offset_for_parser_position_with_line_index(&doc.text, &index, pos)?;
            (parser_position_for_byte_offset_with_line_index(&doc.text, &index, byte) == pos)
                .then_some(byte)
        };
        let mut last = 0;
        let mut items = Vec::with_capacity(group.len());
        for (range, new_text) in group {
            let start = offset(range.start)?;
            let end = offset(range.end)?;
            if start < last || (start == end) != insertion || doc.text.get(start..end).is_none() {
                return None;
            }
            last = end;
            items.push(json!({"range":range,"newText":new_text}));
        }
        if state.client_supports_document_changes {
            // For a closed document the only valid version is null. The
            // content check above covers it up to this response, not beyond.
            let version = if state.has_open_document_uri(uri) {
                Some(i32::try_from(doc.version).ok()?)
            } else {
                None
            };
            versioned.push(json!({"textDocument":{"uri":uri,"version":version},"edits":items}));
        } else {
            changes.insert(uri.to_owned(), Value::Array(items));
        }
    }
    Some(if state.client_supports_document_changes {
        json!({"documentChanges":versioned})
    } else {
        json!({"changes": changes})
    })
}
