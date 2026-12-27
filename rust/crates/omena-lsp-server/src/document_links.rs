//! textDocument/documentLink for style documents: every dependency
//! specifier (`@use` / `@forward` / `@import`, `composes: … from`,
//! `@value … from`, ICSS `:import`) becomes a clickable link to the file
//! the RESOLVER — the same one navigation uses — says it is.
//!
//! Each occurrence is obtained from the same resident parser product as
//! navigation, so comments, content strings and differently resolved uses
//! of an equal specifier cannot acquire another occurrence's link.
use crate::{LspQueryReadView, protocol::parser_position_for_byte_offset_with_line_index};
use omena_syntax::OmenaLineIndexV0;
use serde_json::{Value, json};

pub(crate) fn resolve_lsp_document_links(
    state: &dyn LspQueryReadView,
    params: Option<&Value>,
) -> Value {
    let document_uri = params
        .and_then(|params| params.pointer("/textDocument/uri"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(document) = state.document(document_uri) else {
        return json!([]);
    };
    if document.style_summary.is_none() {
        return json!([]);
    }
    let bindings = crate::sass_binding_ranges(state, document);
    let mut targets = std::collections::BTreeMap::new();
    let index = OmenaLineIndexV0::new(&document.text);
    let position =
        |offset| parser_position_for_byte_offset_with_line_index(&document.text, &index, offset);
    let mut links = Vec::new();
    for site in bindings.dependency_sites() {
        let specifier = site.source.as_str();
        if specifier.is_empty() {
            continue;
        }
        let target = targets
            .entry((specifier, site.directive))
            .or_insert_with(|| {
                crate::observe_host_route(
                    state,
                    &document.uri,
                    document.workspace_folder_uri.as_deref(),
                    specifier,
                    site.directive,
                )
                .target
            });
        if let Some(target) = target.as_deref() {
            links.push(json!({"target":target,"range":{"start":position(site.span.start),"end":position(site.span.end)}}));
        }
    }
    json!(links)
}
