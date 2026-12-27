use super::*;
use crate::workspace_occurrence_cache::{
    evict_workspace_occurrence_shard, load_workspace_occurrence_shard,
    record_workspace_occurrence_shadow_mismatch, store_workspace_occurrence_shard,
    workspace_occurrence_dependency_digest, workspace_occurrence_shadow_asserts_on_mismatch,
    workspace_occurrence_shard_should_shadow,
};
use serde::Serialize;
#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicU64;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct StyleSymbolOccurrenceDocumentReadV1 {
    uri: String,
    text_hash: Option<String>,
    foreign_package_identity: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct OccurrenceRoute {
    source_uri: String,
    root: Option<String>,
    specifier: String,
    directive: omena_query::SassDirectiveV0,
    observed: omena_query::SourceStyleResolutionV0,
}

#[derive(Debug, Default, Clone, Serialize)]
pub(crate) struct OccurrenceExternalReads {
    routes: Vec<OccurrenceRoute>,
    documents: Vec<StyleSymbolOccurrenceDocumentReadV1>,
    foreign_owner: Option<(String, String)>,
}

fn foreign_identity(state: &dyn LspQueryReadView, uri: &str) -> Option<String> {
    crate::foreign_style_identity::foreign_sass_package_identity_for_uri(state, uri).map(
        |identity| {
            format!(
                "{}@{}/{}",
                identity.package_name, identity.version, identity.subpath
            )
        },
    )
}

impl OccurrenceExternalReads {
    pub(crate) fn for_source(state: &dyn LspQueryReadView, targets: &BTreeSet<String>) -> Self {
        let documents = targets
            .iter()
            .filter(|uri| state.document(uri).is_none())
            .map(|uri| Self::read(state, uri))
            .collect();
        Self {
            documents,
            ..Self::default()
        }
    }

    fn read(state: &dyn LspQueryReadView, uri: &str) -> StyleSymbolOccurrenceDocumentReadV1 {
        let text_hash = if let Some(doc) = state.document(uri) {
            Some(doc.text_hash.clone())
        } else {
            style_text_for_uri(state, uri)
                .map(|s| crate::source_document_cache::source_document_text_hash(&s))
        };
        StyleSymbolOccurrenceDocumentReadV1 {
            uri: uri.to_string(),
            text_hash,
            foreign_package_identity: foreign_identity(state, uri),
        }
    }

    pub(crate) fn current(&self, state: &dyn LspQueryReadView) -> bool {
        self.foreign_owner
            .as_ref()
            .is_none_or(|(uri, version)| foreign_identity(state, uri).as_ref() == Some(version))
            && self.routes.iter().all(|route| {
                crate::observe_lsp_sass_route(
                    state,
                    &route.source_uri,
                    route.root.as_deref(),
                    &route.specifier,
                    route.directive,
                ) == route.observed
            })
            && self
                .documents
                .iter()
                .all(|doc| Self::read(state, &doc.uri) == *doc)
    }

    fn visit(
        &mut self,
        state: &dyn LspQueryReadView,
        source: &LspTextDocumentState,
        specifier: String,
        directive: omena_query::SassDirectiveV0,
        visited: &mut BTreeSet<String>,
    ) {
        let observed = crate::observe_lsp_sass_route(
            state,
            &source.uri,
            source.workspace_folder_uri.as_deref(),
            &specifier,
            directive,
        );
        let target = observed.target.clone();
        self.routes.push(OccurrenceRoute {
            source_uri: source.uri.clone(),
            root: source.workspace_folder_uri.clone(),
            specifier,
            directive,
            observed,
        });
        let Some(uri) = target else { return };
        if !visited.insert(uri.clone()) {
            return;
        }
        let external;
        let doc = if let Some(doc) = state.document(&uri) {
            Some(doc)
        } else {
            external = style_document_from_disk_for_uri(state, &uri);
            external.as_ref()
        };
        self.documents.push(StyleSymbolOccurrenceDocumentReadV1 {
            uri: uri.clone(),
            text_hash: doc.map(|d| d.text_hash.clone()),
            foreign_package_identity: foreign_identity(state, &uri),
        });
        if let Some(doc) = doc {
            for source in &sass_binding_ranges(state, doc)
                .sources()
                .module_forward_sources
            {
                self.visit(
                    state,
                    doc,
                    source.clone(),
                    omena_query::SassDirectiveV0::Module,
                    visited,
                );
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct StyleSymbolOccurrenceReadSetV1 {
    pub(crate) external: OccurrenceExternalReads,
    pub(crate) dependency_digest: Option<String>,
    pub(crate) dependency_document_uris: BTreeSet<String>,
}

pub(crate) fn style_symbol_workspace_occurrences_for_document(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    workspace_folder_uri: Option<&str>,
    dependency_digest: Option<&str>,
    resolution_inputs: &crate::workspace_occurrence_cache::OccurrenceResolutionDigest,
    shadow_mismatch_count: &AtomicU64,
) -> Vec<OmenaWorkspaceOccurrenceV0> {
    if dependency_digest.is_none() || !resolution_inputs.valid() {
        return extract_fresh_style_symbol_workspace_occurrences_for_document(
            state,
            document,
            workspace_folder_uri,
        );
    }
    if let Some(shard) = load_workspace_occurrence_shard(
        &state.query_resolution().cache_storage,
        document.workspace_folder_uri.as_deref(),
        workspace_folder_uri,
        document.uri.as_str(),
        document.language_id.as_str(),
        document.text_hash.as_str(),
        dependency_digest,
        resolution_inputs,
    ) {
        if workspace_occurrence_shard_should_shadow(shard.key.as_str()) {
            #[cfg(test)]
            record_workspace_occurrence_shadow_verification(document.uri.as_str());
            let fresh = extract_fresh_style_symbol_workspace_occurrences_for_document(
                state,
                document,
                workspace_folder_uri,
            );
            let cached_bytes =
                serde_json::to_vec(&shard.occurrences).map_err(|error| error.to_string());
            let fresh_bytes = serde_json::to_vec(&fresh).map_err(|error| error.to_string());
            let matches =
                cached_bytes.is_ok() && fresh_bytes.is_ok() && cached_bytes == fresh_bytes;
            if !matches {
                record_workspace_occurrence_shadow_mismatch(
                    shadow_mismatch_count,
                    document.uri.as_str(),
                );
                if workspace_occurrence_shadow_asserts_on_mismatch() {
                    assert!(
                        matches,
                        "workspace occurrence shadow mismatch: document_uri={} document_workspace_folder_uri={:?} workspace_folder_uri={workspace_folder_uri:?} language_id={} text_hash={} dependency_digest={dependency_digest:?} shard_key={} cached_bytes={:?} fresh_bytes={:?}",
                        document.uri,
                        document.workspace_folder_uri,
                        document.language_id,
                        document.text_hash,
                        shard.key,
                        cached_bytes.as_ref().map(Vec::len),
                        fresh_bytes.as_ref().map(Vec::len),
                    );
                }
                evict_workspace_occurrence_shard(
                    &state.query_resolution().cache_storage,
                    document.workspace_folder_uri.as_deref(),
                    document.uri.as_str(),
                    document.language_id.as_str(),
                );
                store_workspace_occurrence_shard(
                    &state.query_resolution().cache_storage,
                    document.workspace_folder_uri.as_deref(),
                    workspace_folder_uri,
                    document.uri.as_str(),
                    document.language_id.as_str(),
                    document.text_hash.as_str(),
                    dependency_digest,
                    resolution_inputs,
                    fresh.as_slice(),
                );
                return fresh;
            }
        }
        return shard.occurrences;
    }

    #[cfg(test)]
    record_workspace_occurrence_extractor_rebuild(document.uri.as_str());
    let workspace_occurrences = extract_style_symbol_workspace_occurrences_for_document(
        state,
        document,
        workspace_folder_uri,
    );
    store_workspace_occurrence_shard(
        &state.query_resolution().cache_storage,
        document.workspace_folder_uri.as_deref(),
        workspace_folder_uri,
        document.uri.as_str(),
        document.language_id.as_str(),
        document.text_hash.as_str(),
        dependency_digest,
        resolution_inputs,
        workspace_occurrences.as_slice(),
    );
    workspace_occurrences
}

pub(crate) fn style_symbol_occurrence_read_set(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    sifs: Option<&str>,
) -> StyleSymbolOccurrenceReadSetV1 {
    #[cfg(test)]
    record_workspace_occurrence_read_set_recomputation(document.uri.as_str());
    let mut external = OccurrenceExternalReads {
        foreign_owner: foreign_identity(state, &document.uri).map(|v| (document.uri.clone(), v)),
        ..Default::default()
    };
    let mut visited = BTreeSet::new();
    // Derive the read set from the syntax of the current input even when
    // a host evicts its hover projection before rehydrating a disk shard.
    // Include imports not yet consumed by a successfully resolved symbol.
    let bindings = sass_binding_ranges(state, document);
    for (specifier, directive) in bindings.sass_requests().collect::<BTreeSet<_>>() {
        external.visit(
            state,
            document,
            specifier.to_owned(),
            directive,
            &mut visited,
        );
    }
    for route in &external.routes {
        visited.extend(route.observed.candidates.iter().cloned());
    }
    StyleSymbolOccurrenceReadSetV1 {
        dependency_digest: sifs
            .and_then(|sifs| workspace_occurrence_dependency_digest(&(&external, sifs))),
        dependency_document_uris: visited,
        external,
    }
}

pub(crate) fn extract_fresh_style_symbol_workspace_occurrences_for_document(
    state: &dyn LspQueryReadView,
    document: &LspTextDocumentState,
    workspace_folder_uri: Option<&str>,
) -> Vec<OmenaWorkspaceOccurrenceV0> {
    let Some((_, candidates)) =
        crate::collect_style_hover_candidates(document.uri.as_str(), document.text.as_str())
    else {
        return Vec::new();
    };
    let mut fresh_document = document.clone();
    fresh_document.style_candidates = candidates;
    extract_style_symbol_workspace_occurrences_for_document(
        state,
        &fresh_document,
        workspace_folder_uri,
    )
}

#[cfg(test)]
thread_local! {
    static WORKSPACE_OCCURRENCE_EXTRACTOR_REBUILDS: std::cell::RefCell<BTreeMap<String, u64>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static WORKSPACE_OCCURRENCE_SHADOW_VERIFICATIONS: std::cell::RefCell<BTreeMap<String, u64>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static WORKSPACE_OCCURRENCE_READ_SET_RECOMPUTATIONS: std::cell::RefCell<BTreeMap<String, u64>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

#[cfg(test)]
pub(crate) fn record_workspace_occurrence_extractor_rebuild(document_uri: &str) {
    WORKSPACE_OCCURRENCE_EXTRACTOR_REBUILDS.with(|counts| {
        let mut counts = counts.borrow_mut();
        *counts.entry(document_uri.to_string()).or_default() += 1;
    });
}

#[cfg(test)]
pub(crate) fn record_workspace_occurrence_shadow_verification(document_uri: &str) {
    WORKSPACE_OCCURRENCE_SHADOW_VERIFICATIONS.with(|counts| {
        let mut counts = counts.borrow_mut();
        *counts.entry(document_uri.to_string()).or_default() += 1;
    });
}

#[cfg(test)]
fn record_workspace_occurrence_read_set_recomputation(document_uri: &str) {
    WORKSPACE_OCCURRENCE_READ_SET_RECOMPUTATIONS.with(|counts| {
        let mut counts = counts.borrow_mut();
        *counts.entry(document_uri.to_string()).or_default() += 1;
    });
}

#[cfg(test)]
pub(crate) fn reset_workspace_occurrence_extractor_counters_for_test() {
    WORKSPACE_OCCURRENCE_EXTRACTOR_REBUILDS.with(|counts| counts.borrow_mut().clear());
    WORKSPACE_OCCURRENCE_SHADOW_VERIFICATIONS.with(|counts| counts.borrow_mut().clear());
    WORKSPACE_OCCURRENCE_READ_SET_RECOMPUTATIONS.with(|counts| counts.borrow_mut().clear());
}

#[cfg(test)]
pub(crate) fn workspace_occurrence_extractor_rebuild_count_for_test(document_uri: &str) -> u64 {
    WORKSPACE_OCCURRENCE_EXTRACTOR_REBUILDS.with(|counts| {
        counts
            .borrow()
            .get(document_uri)
            .copied()
            .unwrap_or_default()
    })
}

#[cfg(test)]
pub(crate) fn workspace_occurrence_shadow_verification_count_for_test(document_uri: &str) -> u64 {
    WORKSPACE_OCCURRENCE_SHADOW_VERIFICATIONS.with(|counts| {
        counts
            .borrow()
            .get(document_uri)
            .copied()
            .unwrap_or_default()
    })
}

#[cfg(test)]
pub(crate) fn workspace_occurrence_shadow_verification_total_for_test() -> u64 {
    WORKSPACE_OCCURRENCE_SHADOW_VERIFICATIONS.with(|counts| counts.borrow().values().sum())
}

#[cfg(test)]
pub(crate) fn workspace_occurrence_read_set_recomputation_count_for_test(
    document_uri: &str,
) -> u64 {
    WORKSPACE_OCCURRENCE_READ_SET_RECOMPUTATIONS.with(|counts| {
        counts
            .borrow()
            .get(document_uri)
            .copied()
            .unwrap_or_default()
    })
}
