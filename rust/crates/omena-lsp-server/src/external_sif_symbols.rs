pub(crate) use omena_query::OmenaExternalSassMemberV0 as ExternalSifSassSymbolTarget;
use omena_query::{
    ParserRangeV0, is_omena_query_sass_symbol_declaration_kind as is_sass_symbol_declaration_kind,
    omena_query_sass_symbol_kind_from_candidate_kind as sass_symbol_kind_from_candidate_kind,
};
use serde_json::{Value, json};

use crate::{
    LspQueryReadView, sass_binding_ranges,
    state::{LspStyleHoverCandidate, LspTextDocumentState},
};

pub(crate) fn external_sif_sass_symbol_target_for_candidate(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Option<ExternalSifSassSymbolTarget> {
    if is_sass_symbol_declaration_kind(candidate.kind) {
        return None;
    }
    let family = sass_symbol_kind_from_candidate_kind(candidate.kind)?;
    let bindings = sass_binding_ranges(state, document);
    if candidate.namespace.is_none()
        && (bindings.origin(candidate.range).is_some() || bindings.is_deferred(candidate.range))
    {
        return None;
    }
    let inputs = &state.query_resolution().external_sifs;
    if inputs.is_empty() {
        return None;
    }
    let candidate_name = bindings.symbol_spelling(candidate.range, family)?;
    if !omena_query::sass_member_reference_allowed(candidate.namespace.as_deref(), candidate_name) {
        return None;
    }
    let mut selected = None;
    for (source, directive) in
        bindings.member_imports(candidate.namespace.as_deref(), candidate.range.start)
    {
        let legacy_url = if source.starts_with('.')
            && inputs
                .iter()
                .all(|input| input.admitted_resolution_edges.is_empty())
        {
            crate::resolve_lsp_sass_uri(state, document, source, directive)
        } else {
            None
        };
        if let Some(member) = bindings.external_member(
            &document.uri,
            (source, directive),
            legacy_url.as_deref(),
            family,
            candidate_name,
            inputs,
        ) {
            if selected.as_ref().is_some_and(|other| other != &member) {
                return None;
            }
            selected = Some(member);
        }
    }
    selected
}

pub(crate) fn external_sif_sass_symbol_definition_location(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    candidate: &LspStyleHoverCandidate,
) -> Option<Value> {
    let target = external_sif_sass_symbol_target_for_candidate(state, document, candidate)?;
    let range = external_sif_sass_symbol_definition_range(state, &target)?;
    Some(json!({
        "uri": target.canonical_url,
        "range": range,
    }))
}

fn external_sif_sass_symbol_definition_range(
    state: &dyn LspQueryReadView,
    target: &ExternalSifSassSymbolTarget,
) -> Option<ParserRangeV0> {
    let uri = target.canonical_url.as_str();
    if let Some(document) = state.document(uri) {
        return sass_binding_ranges(state, document).exported(target.family, &target.name);
    }
    let document = crate::style_symbol_provider::style_document_from_disk_for_uri(state, uri)?;
    sass_binding_ranges(state, &document).exported(target.family, &target.name)
}
