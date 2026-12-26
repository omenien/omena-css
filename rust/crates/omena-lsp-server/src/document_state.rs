use omena_query::{
    OmenaQuerySourceSyntaxIndexV0 as SourceSyntaxIndex,
    OmenaQuerySourceTypeFactLexicalAttemptV0 as SourceTypeFactLexicalAttempt,
    OmenaQueryStyleResolutionInputsV0,
};
use omena_sif::compute_omena_sif_leaf_hash_v1;

use crate::{
    LspDocumentOrigin, LspTextDocumentState, foreign_style_identity::is_foreign_style_document_uri,
    query_reuse::refresh_document_reusable_indexes,
    source_syntax_index::source_selector_candidates_from_index,
};

#[cfg(test)]
pub(crate) fn lsp_text_document_state(
    uri: String,
    workspace_folder_uri: Option<String>,
    language_id: String,
    version: i64,
    text: String,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> LspTextDocumentState {
    document_in_view(
        uri,
        workspace_folder_uri,
        language_id,
        version,
        text,
        resolution_inputs,
        &Default::default(),
    )
}

#[derive(Default)]
pub(crate) struct DocumentReadView {
    pub(crate) sources: omena_query::SourceStyleViewV0,
    pub(crate) engine: omena_query::OmenaWorkspaceEngineV0,
}

pub(crate) fn open_style_view(state: &crate::LspShellState) -> DocumentReadView {
    DocumentReadView {
        engine: state.workspace_engine.clone(),
        sources: omena_query::SourceStyleViewV0::live(
            state
                .open_document_uris
                .iter()
                .filter_map(|id| state.document_for_file_id(*id))
                .filter(|doc| crate::protocol::is_style_document_uri(&doc.uri))
                .map(|doc| doc.uri.as_str()),
        ),
    }
}

pub(crate) fn document_in_view(
    uri: String,
    workspace_folder_uri: Option<String>,
    language_id: String,
    version: i64,
    text: String,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    view: &DocumentReadView,
) -> LspTextDocumentState {
    let origin = lsp_document_origin_for_uri(uri.as_str());
    let mut document = LspTextDocumentState {
        uri,
        origin,
        workspace_folder_uri,
        language_id,
        version,
        text,
        text_hash: String::new(),
        style_summary: None,
        diagnostics_schedule_count: 0,
        optimizing_tier_feedback: None,
        style_candidates: Vec::new(),
        source_syntax_index: SourceSyntaxIndex::default(),
        type_fact_project: None,
        source_type_fact_lexical_attempts: Vec::new(),
        source_type_fact_tier_attempts: Vec::new(),
        has_unresolved_style_import: false,
        source_selector_candidates: Vec::new(),
        source_type_fact_selector_references: Vec::new(),
        source_type_fact_retired_prefix_references: Vec::new(),
    };
    refresh_document_reusable_indexes(&mut document, resolution_inputs, view);
    document
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn lsp_text_document_state_with_source_syntax_index(
    uri: String,
    workspace_folder_uri: Option<String>,
    language_id: String,
    version: i64,
    text: String,
    source_syntax_index: SourceSyntaxIndex,
    source_type_fact_lexical_attempts: Vec<SourceTypeFactLexicalAttempt>,
    has_unresolved_style_import: bool,
) -> LspTextDocumentState {
    let origin = lsp_document_origin_for_uri(uri.as_str());
    let mut document = LspTextDocumentState {
        uri,
        origin,
        workspace_folder_uri,
        language_id,
        version,
        text,
        text_hash: String::new(),
        style_summary: None,
        diagnostics_schedule_count: 0,
        optimizing_tier_feedback: None,
        style_candidates: Vec::new(),
        source_syntax_index: SourceSyntaxIndex::default(),
        type_fact_project: None,
        source_type_fact_lexical_attempts,
        source_type_fact_tier_attempts: Vec::new(),
        has_unresolved_style_import,
        source_selector_candidates: Vec::new(),
        source_type_fact_selector_references: Vec::new(),
        source_type_fact_retired_prefix_references: Vec::new(),
    };
    document.text_hash = compute_omena_sif_leaf_hash_v1(document.text.as_bytes())
        .as_str()
        .to_string();
    document.source_selector_candidates =
        source_selector_candidates_from_index(&document, &source_syntax_index);
    document.source_syntax_index = source_syntax_index;
    document.source_type_fact_tier_attempts =
        crate::source_type_facts::initial_source_type_fact_tier_attempts(
            document.source_type_fact_lexical_attempts.as_slice(),
        );
    document
}

fn lsp_document_origin_for_uri(uri: &str) -> LspDocumentOrigin {
    if is_foreign_style_document_uri(uri) {
        LspDocumentOrigin::Foreign
    } else {
        LspDocumentOrigin::Local
    }
}
