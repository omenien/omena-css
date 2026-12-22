use crate::{
    LspStyleHoverCandidate, LspTextDocumentState,
    protocol::parser_range_for_byte_span_with_line_index,
};
use omena_query::{
    OmenaQuerySourceSelectorReferenceFactV0 as SourceSelectorReferenceFact,
    OmenaQuerySourceSelectorReferenceMatchKindV0 as SourceSelectorReferenceMatchKind,
    OmenaQuerySourceSyntaxIndexV0 as SourceSyntaxIndex,
};
use omena_syntax::{OmenaLineIndexV0, ident::AuthoredPropertyTextV0};

pub(crate) fn source_selector_candidates_from_index(
    document: &LspTextDocumentState,
    index: &SourceSyntaxIndex,
) -> Vec<LspStyleHoverCandidate> {
    let line_index = OmenaLineIndexV0::new(document.text.as_str());
    let mut candidates: Vec<LspStyleHoverCandidate> = index
        .selector_references
        .iter()
        .map(|reference| source_reference_candidate(document, &line_index, reference))
        .collect();
    candidates.sort();
    candidates.dedup();
    candidates
}

pub(crate) fn source_reference_candidate(
    document: &LspTextDocumentState,
    line_index: &OmenaLineIndexV0,
    reference: &SourceSelectorReferenceFact,
) -> LspStyleHoverCandidate {
    let name = reference.selector_name.clone().unwrap_or_else(|| {
        document.text[reference.byte_span.start..reference.byte_span.end].to_string()
    });
    LspStyleHoverCandidate {
        kind: match reference.match_kind {
            SourceSelectorReferenceMatchKind::Exact => "sourceSelectorReference",
            SourceSelectorReferenceMatchKind::Prefix => "sourceSelectorPrefixReference",
        },
        name: AuthoredPropertyTextV0::new(name),
        selector_key: reference
            .selector_name
            .as_deref()
            .map(|name| omena_syntax::ident::ClassNameV0::new(name).canonical_key()),
        property_key: None,
        range: parser_range_for_byte_span_with_line_index(
            document.text.as_str(),
            line_index,
            reference.byte_span,
        ),
        source: "omenaQuerySourceSyntaxIndex",
        target_style_uri: reference.target_style_uri.clone(),
        namespace: None,
    }
}
