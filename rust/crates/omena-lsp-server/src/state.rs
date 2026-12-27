use crate::disk_cache::DiskDiagnosticsCacheSessionV0;
use crate::lsp_output::DiagnosticsPublishDigestRegistryV0;
use crate::workspace_runtime_registry::WorkspaceRuntimeRegistry;
use omena_incremental::IncrementalCancellationRegistryV0;
#[cfg(feature = "salsa-style-diagnostics")]
use omena_query::ReverseDependencyIndexV0;
use omena_query::{
    AnalyzedGraphV0, OmenaQueryExternalSifInputV0, OmenaQuerySourceSelectorOccurrenceIndexV0,
    OmenaQuerySourceSelectorReferenceFactV0 as SourceSelectorReferenceFact,
    OmenaQuerySourceSyntaxIndexV0 as SourceSyntaxIndex,
    OmenaQuerySourceTypeFactLexicalAttemptV0 as SourceTypeFactLexicalAttempt,
    OmenaQueryStyleCascadeNarrowingSubstrateV0, OmenaQueryStylePackageManifestV0,
    OmenaQueryStyleResolutionInputsV0, OmenaQueryStyleSelectorDefinitionV0,
    OmenaQueryStyleSourceInputV0, OmenaWorkspaceOccurrenceFamilyV0,
    OmenaWorkspaceOccurrenceIndexV0, OmenaWorkspaceOccurrenceKindV0,
    OmenaWorkspaceOccurrenceRoleV0, OmenaWorkspaceOccurrenceV0, ParserPositionV0, ParserRangeV0,
};
#[cfg(feature = "parallel-style-diagnostics")]
use omena_query::{
    OmenaResolverStyleModuleConfirmationIdentityIndexV0,
    OmenaResolverStyleModuleDiskCandidateIdentityV0,
};
use omena_syntax::ident::{
    AuthoredPropertyTextV0, CanonicalClassKeyV0, CanonicalCustomPropertyNameV0, PropertyNameV0,
};
use omena_tsgo_client::{
    TsgoSpanTypeFactResultEntryV0, TsgoTypeFactResultEntryV0, TsgoWorkspaceProcessPoolV0,
};
use serde::Serialize;
use std::cell::RefCell;
use std::cmp::Ordering as CmpOrdering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicU8, AtomicU64, Ordering},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LspDocumentOrigin {
    Local,
    Foreign,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspTextDocumentState {
    pub uri: String,
    #[serde(skip)]
    pub origin: LspDocumentOrigin,
    pub workspace_folder_uri: Option<String>,
    pub language_id: String,
    pub version: i64,
    pub text: String,
    #[serde(skip)]
    pub(crate) text_hash: String,
    pub style_summary: Option<LspStyleDocumentSummary>,
    pub diagnostics_schedule_count: usize,
    pub optimizing_tier_feedback: Option<LspOptimizingTierFeedback>,
    #[serde(skip)]
    pub style_candidates: Vec<LspStyleHoverCandidate>,
    #[serde(skip)]
    pub(crate) sass_bindings: Option<std::sync::Arc<omena_query::OmenaSassBindingRangesV0>>,
    #[serde(skip)]
    pub(crate) source_syntax_index: SourceSyntaxIndex,
    #[serde(skip)]
    pub(crate) type_fact_project: Option<crate::source_type_facts::TypeFactProject>,
    #[serde(skip)]
    pub(crate) source_type_fact_lexical_attempts: Vec<SourceTypeFactLexicalAttempt>,
    #[serde(skip)]
    pub(crate) source_type_fact_tier_attempts: Vec<LspSourceTypeFactTierAttemptV0>,
    #[serde(skip)]
    pub(crate) has_unresolved_style_import: bool,
    #[serde(skip)]
    pub source_selector_candidates: Vec<LspStyleHoverCandidate>,
    #[serde(skip)]
    pub(crate) source_type_fact_selector_references: Vec<SourceSelectorReferenceFact>,
    #[serde(skip)]
    pub(crate) source_type_fact_retired_prefix_references: Vec<SourceSelectorReferenceFact>,
}

impl LspTextDocumentState {
    pub(crate) fn source_module_specifier_index_complete(&self) -> bool {
        self.source_syntax_index
            .module_reads
            .as_ref()
            .is_some_and(|reads| {
                reads.complete
                    && reads.occurrences.iter().all(|request| {
                        request.specifier.is_some()
                            && request.kind
                                == omena_query::OmenaQuerySourceModuleRequestKindV0::Ordinary
                    })
            })
    }
    pub(crate) fn source_resources(
        &self,
    ) -> impl Iterator<Item = (&omena_query::OmenaQuerySourceModuleRequestV0, Option<&str>)> {
        self.source_syntax_index
            .module_reads
            .iter()
            .flat_map(|reads| reads.resources_for_usage())
    }
    pub(crate) fn source_style_dependencies(&self) -> impl Iterator<Item = &str> {
        self.source_syntax_index
            .imported_style_bindings
            .iter()
            .map(|b| b.style_uri.as_str())
            .chain(
                self.source_syntax_index
                    .module_accesses
                    .iter()
                    .map(|a| a.target_style_uri.as_str()),
            )
            .chain(
                self.source_syntax_index
                    .module_reads
                    .iter()
                    .flat_map(|reads| reads.resources.values())
                    .filter_map(|r| r.target.as_deref()),
            )
    }
    pub(crate) fn reads_style_path(&self, uri: &str) -> bool {
        self.source_style_dependencies()
            .any(|target| crate::protocol::file_uri_equivalent(target, uri))
            || self.source_syntax_index.module_reads.iter().any(|reads| {
                reads
                    .resources
                    .values()
                    .any(|resolution| resolution.candidates.iter().any(|path| path == uri))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
#[serde(rename_all = "camelCase")]
pub struct LspSourceTypeFactTierAttemptV0 {
    pub expression_id: String,
    pub tier: &'static str,
    pub outcome: &'static str,
    pub reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspOptimizingTierFeedback {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub document_version: i64,
    pub policy: &'static str,
    pub consumer: &'static str,
    pub analyzed_graph: AnalyzedGraphV0,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStyleDocumentSummary {
    pub language: &'static str,
    pub selector_names: Vec<String>,
    pub custom_property_decl_names: Vec<AuthoredPropertyTextV0>,
    pub custom_property_ref_names: Vec<AuthoredPropertyTextV0>,
    pub sass_module_use_sources: Vec<String>,
    pub sass_module_forward_sources: Vec<String>,
    pub diagnostic_count: usize,
}

impl PartialEq for LspStyleDocumentSummary {
    fn eq(&self, other: &Self) -> bool {
        self.language == other.language
            && self.selector_names == other.selector_names
            && authored_custom_property_sequences_same(
                &self.custom_property_decl_names,
                &other.custom_property_decl_names,
            )
            && authored_custom_property_sequences_same(
                &self.custom_property_ref_names,
                &other.custom_property_ref_names,
            )
            && self.sass_module_use_sources == other.sass_module_use_sources
            && self.sass_module_forward_sources == other.sass_module_forward_sources
            && self.diagnostic_count == other.diagnostic_count
    }
}

impl Eq for LspStyleDocumentSummary {}

fn authored_custom_property_sequences_same(
    left: &[AuthoredPropertyTextV0],
    right: &[AuthoredPropertyTextV0],
) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.to_custom_key() == right.to_custom_key())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStyleHoverCandidatesResult {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub document_uri: String,
    pub workspace_folder_uri: Option<String>,
    pub language: Option<&'static str>,
    pub query_position: Option<ParserPositionV0>,
    pub candidate_count: usize,
    pub candidates: Vec<LspStyleHoverCandidate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStyleHoverCandidate {
    pub kind: &'static str,
    pub name: AuthoredPropertyTextV0,
    #[serde(skip)]
    pub selector_key: Option<CanonicalClassKeyV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property_key: Option<CanonicalCustomPropertyNameV0>,
    pub range: ParserRangeV0,
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_style_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LspStyleHoverCandidateIdentityRefV0<'candidate> {
    Selector(Option<&'candidate CanonicalClassKeyV0>),
    CustomProperty(Option<&'candidate CanonicalCustomPropertyNameV0>),
    Other,
}

impl LspStyleHoverCandidate {
    pub(crate) fn identity_name(&self) -> String {
        if matches!(
            self.kind,
            "customPropertyDeclaration" | "customPropertyReference"
        ) {
            self.property_key
                .as_ref()
                .map(CanonicalCustomPropertyNameV0::as_str)
                .unwrap_or_default()
                .to_string()
        } else {
            // Only these non-property languages use the authored spelling.
            // Future property kinds must opt into a typed identity above.
            if !matches!(
                self.identity(),
                LspStyleHoverCandidateIdentityRefV0::Selector(_)
            ) && !omena_query::is_omena_query_sass_symbol_candidate_kind(self.kind)
            {
                return String::new();
            }
            let mut name = String::new();
            let _ = omena_syntax::ident::render_authored(&self.name, &mut name);
            name
        }
    }

    pub(crate) fn identity(&self) -> LspStyleHoverCandidateIdentityRefV0<'_> {
        if matches!(
            self.kind,
            "selector"
                | "sourceSelectorReference"
                | "sourceSelectorPrefixReference"
                | "sourceModuleImportShorthand"
                | "sourceModuleShorthand"
                | "sourceModuleComputedKey"
                | "sourceModuleNamedComputedKey"
                | "sourceModuleFlowKey"
                | "sourceSelectorStringContent"
                | "sourceSelectorObservation"
                | "sourceModuleAliasReference"
        ) {
            LspStyleHoverCandidateIdentityRefV0::Selector(self.selector_key.as_ref())
        } else if matches!(
            self.kind,
            "customPropertyDeclaration" | "customPropertyReference"
        ) {
            LspStyleHoverCandidateIdentityRefV0::CustomProperty(self.property_key.as_ref())
        } else {
            LspStyleHoverCandidateIdentityRefV0::Other
        }
    }
}

impl PartialEq for LspStyleHoverCandidate {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.identity() == other.identity()
            && self.range == other.range
            && self.source == other.source
            && self.target_style_uri == other.target_style_uri
            && self.namespace == other.namespace
    }
}

impl Eq for LspStyleHoverCandidate {}

impl Ord for LspStyleHoverCandidate {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        (
            self.kind,
            self.identity(),
            self.range,
            self.source,
            &self.target_style_uri,
            &self.namespace,
        )
            .cmp(&(
                other.kind,
                other.identity(),
                other.range,
                other.source,
                &other.target_style_uri,
                &other.namespace,
            ))
    }
}

impl PartialOrd for LspStyleHoverCandidate {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspWorkspaceFolderState {
    pub uri: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspWatchedFileChangeState {
    pub uri: String,
    pub change_type: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct LspSourceTypeFactCacheEntryV0 {
    pub(crate) entries: Vec<TsgoTypeFactResultEntryV0>,
    pub(crate) span_entries: Option<(String, Vec<TsgoSpanTypeFactResultEntryV0>)>,
    pub(crate) last_used: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspSourceTypeFactCacheTelemetryV0 {
    pub hit_count: u64,
    pub miss_count: u64,
    pub sidecar_hit_count: u64,
    pub sidecar_refused_by_reason: BTreeMap<String, u64>,
    pub closure_incomplete_by_reason: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LspFileId(u32);

impl LspFileId {
    #[cfg(test)]
    pub(crate) fn incremental_key(self) -> u32 {
        self.0
    }

    #[cfg(test)]
    pub(crate) const fn fixture(value: u32) -> Self {
        Self(value)
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LspFileIdentityInterner {
    next_id: u32,
    ids_by_uri_alias: BTreeMap<String, LspFileId>,
    ids_by_storage_uri: BTreeMap<String, LspFileId>,
    storage_uris_by_id: BTreeMap<LspFileId, String>,
}

impl LspFileIdentityInterner {
    fn intern_uri(&mut self, uri: &str) -> (LspFileId, String) {
        if let Some(file_id) = self.ids_by_uri_alias.get(uri) {
            let storage_uri = self
                .storage_uris_by_id
                .get(file_id)
                .cloned()
                .unwrap_or_else(|| uri.to_string());
            return (*file_id, storage_uri);
        }
        let storage_uri = Self::storage_uri(uri);
        if let Some(file_id) = self.ids_by_storage_uri.get(storage_uri.as_str()) {
            self.ids_by_uri_alias.insert(uri.to_string(), *file_id);
            return (*file_id, storage_uri);
        }
        let file_id = LspFileId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.ids_by_uri_alias.insert(uri.to_string(), file_id);
        self.ids_by_uri_alias.insert(storage_uri.clone(), file_id);
        self.ids_by_storage_uri.insert(storage_uri.clone(), file_id);
        self.storage_uris_by_id.insert(file_id, storage_uri.clone());
        (file_id, storage_uri)
    }

    fn file_id_for_uri(&self, uri: &str) -> Option<LspFileId> {
        if let Some(file_id) = self.ids_by_uri_alias.get(uri) {
            return Some(*file_id);
        }
        let storage_uri = Self::storage_uri(uri);
        self.ids_by_storage_uri.get(storage_uri.as_str()).copied()
    }

    pub(crate) fn storage_uri_for_file_id(&self, file_id: LspFileId) -> Option<&str> {
        self.storage_uris_by_id.get(&file_id).map(String::as_str)
    }

    fn storage_uri(uri: &str) -> String {
        crate::protocol::canonical_file_uri(uri).unwrap_or_else(|| uri.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspShellStateSnapshot {
    pub shutdown_requested: bool,
    pub should_exit: bool,
    pub features: LspFeatureSettings,
    pub diagnostics: LspDiagnosticSettings,
    pub resolution: LspResolutionSettings,
    pub cancelled_request_count: usize,
    pub suppressed_dispatched_result_count: u64,
    pub workspace_style_index_exhausted_count: usize,
    pub workspace_index_pending_file_count: usize,
    /// Wire-compatibility sentinel for the retired automatic workspace-lock
    /// reader. It is always zero.
    pub external_sif_lock_read_count: usize,
    pub external_sif_bridge_generation_count: usize,
    pub document_count: usize,
    pub workspace_folder_count: usize,
    pub configuration_change_count: usize,
    pub watched_file_event_count: usize,
    pub cached_workspace_resolution_input_count: usize,
    pub source_type_fact_cache_telemetry: LspSourceTypeFactCacheTelemetryV0,
    /// Tide observability (rfcs#111 §11.4): the ledger epoch and the state
    /// of both settle-gated lanes, so #110-style loop debugging is a debug
    /// request instead of ad-hoc instrumentation.
    pub tide_epoch: u64,
    pub tide_sif_lane_generation: u64,
    pub tide_sif_lane_in_flight: bool,
    pub tide_sif_lane_has_demand: bool,
    pub tide_republish_lane_generation: u64,
    pub tide_republish_lane_in_flight: bool,
    pub tide_republish_lane_has_demand: bool,
    pub tide_starvation_alarm_count: u64,
    /// Republish tides actually disowned, partitioned by the semantic input
    /// kind that reopened the settle window.
    pub tide_disowns_total: BTreeMap<String, u64>,
    /// The subset of `tide_disowns_total` whose triggering document set did
    /// not intersect the frozen tide's concrete target cone.
    pub tide_disowns_out_of_cone: BTreeMap<String, u64>,
    /// Current backlog ages (ticks since the oldest un-flushed deposit),
    /// `None` while the lane is at bottom — the alarm count says starvation
    /// HAPPENED, these say how far behind each lane is NOW.
    pub tide_sif_lane_oldest_deposit_age_ticks: Option<u64>,
    pub tide_republish_lane_oldest_deposit_age_ticks: Option<u64>,
    pub documents: Vec<LspTextDocumentState>,
    pub workspace_folders: Vec<LspWorkspaceFolderState>,
    pub watched_file_changes: Vec<LspWatchedFileChangeState>,
}

fn tide_disown_counts_by_driver(
    counts: &[u64; crate::tide::ledger::TIDE_INPUT_KIND_COUNT],
) -> BTreeMap<String, u64> {
    crate::tide::TideInputKindV0::ALL
        .into_iter()
        .map(|kind| (kind.wire_name().to_string(), counts[kind as usize]))
        .collect()
}

const DISPATCHED_REQUEST_PENDING: u8 = 0;
const DISPATCHED_REQUEST_CANCELLED: u8 = 1;
const DISPATCHED_REQUEST_COMPLETED: u8 = 2;

#[derive(Debug, Default)]
struct LspInFlightRequestRegistryInner {
    next_generation: u64,
    requests: BTreeMap<String, LspInFlightRequestEntry>,
}

#[derive(Debug, Clone)]
struct LspInFlightRequestEntry {
    generation: u64,
    status: Arc<AtomicU8>,
}

/// Shared request-lifecycle registry for dispatched JSON-RPC queries.
///
/// The loop marks the current generation cancelled; the worker atomically
/// chooses either the computed result or a cancellation response at completion.
#[derive(Debug, Clone, Default)]
pub(crate) struct LspInFlightRequestRegistry {
    inner: Arc<Mutex<LspInFlightRequestRegistryInner>>,
    suppressed_result_count: Arc<AtomicU64>,
}

#[derive(Debug, Clone)]
pub(crate) struct LspDispatchedRequestToken {
    request_key: String,
    generation: u64,
    status: Arc<AtomicU8>,
    registry: LspInFlightRequestRegistry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LspDispatchedRequestCompletion {
    Result,
    Cancelled,
    AlreadyCompleted,
}

impl LspInFlightRequestRegistry {
    pub(crate) fn register(&self, request_key: String) -> LspDispatchedRequestToken {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.next_generation = inner.next_generation.saturating_add(1).max(1);
        let generation = inner.next_generation;
        let status = Arc::new(AtomicU8::new(DISPATCHED_REQUEST_PENDING));
        inner.requests.insert(
            request_key.clone(),
            LspInFlightRequestEntry {
                generation,
                status: Arc::clone(&status),
            },
        );
        LspDispatchedRequestToken {
            request_key,
            generation,
            status,
            registry: self.clone(),
        }
    }

    pub(crate) fn cancel(&self, request_key: &str) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        let Some(entry) = inner.requests.get(request_key) else {
            return false;
        };
        let _ = entry.status.compare_exchange(
            DISPATCHED_REQUEST_PENDING,
            DISPATCHED_REQUEST_CANCELLED,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        true
    }

    pub(crate) fn suppressed_result_count(&self) -> u64 {
        self.suppressed_result_count.load(Ordering::Acquire)
    }

    fn remove_if_current(&self, request_key: &str, generation: u64, status: &Arc<AtomicU8>) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        let is_current = inner.requests.get(request_key).is_some_and(|entry| {
            entry.generation == generation && Arc::ptr_eq(&entry.status, status)
        });
        if is_current {
            inner.requests.remove(request_key);
        }
    }
}

impl LspDispatchedRequestToken {
    pub(crate) fn complete(&self) -> LspDispatchedRequestCompletion {
        let completion = match self.status.compare_exchange(
            DISPATCHED_REQUEST_PENDING,
            DISPATCHED_REQUEST_COMPLETED,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => LspDispatchedRequestCompletion::Result,
            Err(DISPATCHED_REQUEST_CANCELLED) => {
                if self
                    .status
                    .compare_exchange(
                        DISPATCHED_REQUEST_CANCELLED,
                        DISPATCHED_REQUEST_COMPLETED,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    self.registry
                        .suppressed_result_count
                        .fetch_add(1, Ordering::AcqRel);
                    LspDispatchedRequestCompletion::Cancelled
                } else {
                    LspDispatchedRequestCompletion::AlreadyCompleted
                }
            }
            Err(_) => LspDispatchedRequestCompletion::AlreadyCompleted,
        };
        self.registry
            .remove_if_current(self.request_key.as_str(), self.generation, &self.status);
        completion
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspFeatureSettings {
    pub definition: bool,
    pub hover: bool,
    pub completion: bool,
    pub references: bool,
    pub rename: bool,
}

impl Default for LspFeatureSettings {
    fn default() -> Self {
        Self {
            definition: true,
            hover: true,
            completion: true,
            references: true,
            rename: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDiagnosticSettings {
    pub severity: u8,
    pub deep_analysis: bool,
}

impl Default for LspDiagnosticSettings {
    fn default() -> Self {
        Self {
            severity: 2,
            deep_analysis: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspResolutionSettings {
    pub package_manifest_paths: Vec<String>,
    #[serde(skip)]
    pub package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    #[serde(skip)]
    pub workspace_style_resolution_inputs: BTreeMap<String, OmenaQueryStyleResolutionInputsV0>,
    /// Includes absent extends targets so creating a missing base recovers.
    #[serde(skip)]
    pub(crate) config_inputs: BTreeMap<String, BTreeSet<String>>,
    /// External Sass-module SIF artifacts sourced from workspace locks and bridge generation.
    /// The diagnostics path runs in Auto mode, so source-available edges stay local while
    /// SIF-backed and unresolved foreign edges are classified per import edge.
    #[serde(skip)]
    pub external_sifs: Vec<OmenaQueryExternalSifInputV0>,
    #[serde(skip)]
    pub(crate) external_sif_trust_records:
        BTreeMap<String, omena_query::OmenaQueryExternalSifTrustV1>,
    #[serde(skip)]
    pub(crate) bridge_external_sif_urls: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) external_sif_resolution_edges:
        Vec<omena_query::OmenaQueryExternalSifResolutionEdgeV0>,
    #[serde(skip)]
    pub(crate) cache_storage: crate::cache_root::LspCacheStorageConfigV0,
}

/// Workspace-revision memo for the cascade-narrowing substrate (rfcs#63 E-ii).
/// Self-validating: the key is the exact narrowing input set (ordered style sources +
/// package manifests + external SIFs + resolution mappings), so any document
/// open/close/edit, disk reload, or resolution-config change misses by comparison and
/// rebuilds — there is no eviction site to keep in sync.
#[derive(Debug)]
pub(crate) struct LspCascadeNarrowingSubstrateMemo {
    pub(crate) style_sources: Vec<OmenaQueryStyleSourceInputV0>,
    pub(crate) package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    pub(crate) external_sifs: Vec<OmenaQueryExternalSifInputV0>,
    pub(crate) resolution_inputs: OmenaQueryStyleResolutionInputsV0,
    pub(crate) substrate: Arc<OmenaQueryStyleCascadeNarrowingSubstrateV0>,
}

#[cfg(feature = "parallel-style-diagnostics")]
#[derive(Debug, Clone)]
pub(crate) struct LspResolverIdentityIndexMemo {
    pub(crate) available_style_paths: Vec<String>,
    pub(crate) disk_style_path_identities: Vec<OmenaResolverStyleModuleDiskCandidateIdentityV0>,
    pub(crate) index: Arc<OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LspSourceSelectorOccurrenceDocumentKey {
    pub(crate) uri: String,
    pub(crate) workspace_folder_uri: Option<String>,
    pub(crate) language_id: String,
    pub(crate) version: i64,
    pub(crate) text_hash: String,
    pub(crate) source_type_fact_digest: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct LspWorkspaceOccurrenceIndexMemo {
    pub(crate) workspace_folder_uri: Option<String>,
    /// Digest over the NON-document inputs the build reads (external SIFs +
    /// workspace resolution inputs). Document keys alone cannot see an SIF
    /// or resolver-config move — the eviction on SIF refresh raced a
    /// worker's in-flight store, reviving a stale index (review finding);
    /// putting the environment IN the key makes the memo self-validating
    /// for real instead of eviction-dependent.
    pub(crate) environment_digest: Option<String>,
    pub(crate) source_document_keys: Vec<LspSourceSelectorOccurrenceDocumentKey>,
    pub(crate) style_document_keys: Vec<LspSourceSelectorOccurrenceDocumentKey>,
    pub(crate) document_entries: BTreeMap<LspFileId, LspWorkspaceOccurrenceDocumentMemoEntry>,
    /// The aggregate input revision whose reusable entries were already
    /// byte-checked by the RAM value oracle. Sampling one revision in sixteen
    /// keeps the exact-hit fast path intact instead of walking every entry on
    /// every serve.
    pub(crate) shadow_verified_revision_digest: Option<String>,
    pub(crate) definitions: Vec<OmenaQueryStyleSelectorDefinitionV0>,
    pub(crate) source_selector_index: Arc<OmenaQuerySourceSelectorOccurrenceIndexV0>,
    pub(crate) workspace_index: Arc<OmenaWorkspaceOccurrenceIndexV0>,
    /// Session-owned production shadow telemetry. Keeping the counter on the
    /// shared memo prevents process-global test leakage and preserves one count
    /// across query-snapshot rebuilds. No current product wire reads this value.
    pub(crate) shadow_mismatch_count: Arc<AtomicU64>,
}

#[derive(Debug, Clone)]
pub(crate) struct LspWorkspaceOccurrenceDocumentMemoEntry {
    pub(crate) external: crate::style_symbol_provider::OccurrenceExternalReads,
    pub(crate) reads_style_membership: bool,
    pub(crate) document_key: LspSourceSelectorOccurrenceDocumentKey,
    pub(crate) dependency_document_uris: BTreeSet<String>,
    pub(crate) dependency_digest: Option<String>,
    pub(crate) occurrences: Vec<OmenaWorkspaceOccurrenceV0>,
}

/// documentColor cache rows: uri -> (freshness key, rendered informations).
pub(crate) type LspDocumentColorCacheV0 = BTreeMap<
    String,
    (
        (i64, [u64; crate::tide::ledger::TIDE_INPUT_KIND_COUNT]),
        serde_json::Value,
    ),
>;

#[cfg(feature = "salsa-style-diagnostics")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LspReverseDependencyIndexMemo {
    pub(crate) revision: u64,
    pub(crate) summary_hash: String,
    /// Tide-ledger epoch at the last refresh: consumers that would GUESS
    /// from a stale graph (cone seeding) compare this against the corpus
    /// input marks and widen instead.
    pub(crate) ledger_epoch: u64,
    pub(crate) index: ReverseDependencyIndexV0,
    /// Session-id mirror of local document edges. It is rebuilt when the
    /// committed string graph changes, so republish closure walks compact
    /// identities without deriving URI aliases at every hop.
    pub(crate) file_id_rev: BTreeMap<LspFileId, BTreeSet<LspFileId>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LspStyleSymbolOccurrenceV0 {
    pub(crate) moniker: String,
    pub(crate) uri: String,
    pub(crate) kind: OmenaWorkspaceOccurrenceKindV0,
    pub(crate) family: OmenaWorkspaceOccurrenceFamilyV0,
    pub(crate) name: String,
    pub(crate) range: ParserRangeV0,
    pub(crate) role: OmenaWorkspaceOccurrenceRoleV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) namespace: Option<String>,
}

impl PartialEq for LspStyleSymbolOccurrenceV0 {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == CmpOrdering::Equal
    }
}

impl Eq for LspStyleSymbolOccurrenceV0 {}

impl Ord for LspStyleSymbolOccurrenceV0 {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        self.moniker
            .cmp(&other.moniker)
            .then_with(|| self.uri.cmp(&other.uri))
            .then_with(|| self.kind.cmp(&other.kind))
            .then_with(|| self.family.cmp(&other.family))
            .then_with(|| style_symbol_occurrence_name_cmp(self, other))
            .then_with(|| self.range.cmp(&other.range))
            .then_with(|| self.role.cmp(&other.role))
            .then_with(|| self.namespace.cmp(&other.namespace))
    }
}

impl PartialOrd for LspStyleSymbolOccurrenceV0 {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}

fn style_symbol_occurrence_name_cmp(
    left: &LspStyleSymbolOccurrenceV0,
    right: &LspStyleSymbolOccurrenceV0,
) -> CmpOrdering {
    if left.kind.family() == OmenaWorkspaceOccurrenceFamilyV0::CustomProperty
        && right.kind.family() == OmenaWorkspaceOccurrenceFamilyV0::CustomProperty
    {
        return PropertyNameV0::canonical_custom_key(left.name.clone())
            .cmp(&PropertyNameV0::canonical_custom_key(right.name.clone()));
    }
    left.name.cmp(&right.name)
}

/// Read-only state surface available to off-loop query work.
///
/// The required methods mirror the fields copied by [`LspShellState::query_snapshot`].
/// Loop-owned state is intentionally absent, so a resolver cannot accidentally
/// observe a default-filled cache, process pool, scheduler, or cancellation registry.
///
/// ```compile_fail
/// # fn forbidden<T: omena_lsp_server::LspQueryReadView>(view: &T) {
/// let _ = view.shutdown_requested();
/// # }
/// ```
#[allow(private_interfaces)]
pub trait LspQueryReadView {
    #[doc(hidden)]
    fn query_workspace_engine(&self) -> &omena_query::OmenaWorkspaceEngineV0;

    #[doc(hidden)]
    fn query_features(&self) -> &LspFeatureSettings;

    #[doc(hidden)]
    fn query_diagnostics(&self) -> &LspDiagnosticSettings;

    #[doc(hidden)]
    fn query_resolution(&self) -> &LspResolutionSettings;

    #[doc(hidden)]
    fn query_file_identity(&self) -> &LspFileIdentityInterner;

    #[doc(hidden)]
    fn query_documents(&self) -> &BTreeMap<LspFileId, Arc<LspTextDocumentState>>;

    #[doc(hidden)]
    fn query_open_document_uris(&self) -> &BTreeSet<LspFileId>;

    /// Share only overlay membership. Disk results and winner selection
    /// remain observations of the request doing the lookup.
    fn query_open_style_paths(&self) -> Arc<omena_query::SourceStyleViewV0> {
        crate::document_state::overlay_membership(self)
    }

    #[doc(hidden)]
    fn query_workspace_runtime_registry(&self) -> &WorkspaceRuntimeRegistry;

    #[doc(hidden)]
    fn query_tide_ledger(&self) -> &crate::tide::TideEpochLedgerV0;

    #[doc(hidden)]
    fn query_style_index_incomplete(&self) -> bool {
        false
    }

    #[doc(hidden)]
    fn query_source_type_fact_workspace_index_incomplete(&self) -> bool {
        false
    }

    #[doc(hidden)]
    fn query_style_workspace_snapshot_revision_hint(&self) -> u64;

    #[doc(hidden)]
    fn query_document_color_cache(&self) -> &Arc<Mutex<LspDocumentColorCacheV0>>;

    #[doc(hidden)]
    fn query_cascade_narrowing_substrate_memo(
        &self,
    ) -> &Arc<Mutex<Option<LspCascadeNarrowingSubstrateMemo>>>;

    #[doc(hidden)]
    fn query_workspace_occurrence_index_memo(
        &self,
    ) -> &Arc<Mutex<Option<Arc<LspWorkspaceOccurrenceIndexMemo>>>>;

    #[cfg(feature = "parallel-style-diagnostics")]
    #[doc(hidden)]
    fn query_resolver_identity_index_memo(
        &self,
    ) -> &Arc<Mutex<Option<LspResolverIdentityIndexMemo>>>;

    fn document(&self, uri: &str) -> Option<&LspTextDocumentState> {
        let file_id = self.query_file_identity().file_id_for_uri(uri)?;
        self.query_documents().get(&file_id).map(Arc::as_ref)
    }

    fn document_for_file_id(&self, file_id: LspFileId) -> Option<&LspTextDocumentState> {
        self.query_documents().get(&file_id).map(Arc::as_ref)
    }

    fn workspace_folder(&self, uri: &str) -> Option<&LspWorkspaceFolderState> {
        self.query_workspace_runtime_registry().get(uri)
    }

    fn cascade_narrowing_substrate_memo_lock(
        &self,
    ) -> MutexGuard<'_, Option<LspCascadeNarrowingSubstrateMemo>> {
        self.query_cascade_narrowing_substrate_memo()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn workspace_occurrence_index_memo_lock(
        &self,
    ) -> MutexGuard<'_, Option<Arc<LspWorkspaceOccurrenceIndexMemo>>> {
        self.query_workspace_occurrence_index_memo()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    #[cfg(feature = "parallel-style-diagnostics")]
    fn resolver_identity_index_memo_lock(
        &self,
    ) -> MutexGuard<'_, Option<LspResolverIdentityIndexMemo>> {
        self.query_resolver_identity_index_memo()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn style_workspace_snapshot_revision_hint(&self) -> omena_query::IncrementalRevisionV0 {
        omena_query::IncrementalRevisionV0 {
            value: self.query_style_workspace_snapshot_revision_hint().max(1),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct LspCustomTypeFactOracleHandle {
    oracle: Arc<Mutex<dyn omena_tsgo_client::SourceTypeFactOracleV0>>,
}

impl LspCustomTypeFactOracleHandle {
    pub(crate) fn may_have_read(&self, root: &str, config: &str, path: &str) -> bool {
        self.oracle
            .lock()
            .map_or(true, |oracle| oracle.may_have_read(root, config, path))
    }

    pub(crate) fn release_workspace(&self, root: &str) {
        if let Ok(mut oracle) = self.oracle.lock() {
            oracle.release_workspace(root);
        }
    }

    pub(crate) fn collect_batch(
        &self,
        snapshot_id: u64,
        overlays: &[omena_tsgo_client::TypeFactDocumentOverlayV0],
        request: &omena_tsgo_client::TsgoTypeFactRequestV0,
        span_request: &omena_tsgo_client::TsgoSpanTypeFactRequestV0,
    ) -> Result<
        omena_tsgo_client::TsgoTypeFactCollectionResultV0,
        omena_tsgo_client::TsgoJsonRpcProviderErrorV0,
    > {
        let mut guard = self.oracle.lock().map_err(|_| {
            omena_tsgo_client::TsgoJsonRpcProviderErrorV0::Io(
                omena_tsgo_client::TsgoJsonRpcIoErrorV0::Io(std::io::Error::other(
                    "custom type-fact oracle lock poisoned",
                )),
            )
        })?;
        guard.sync_overlay_documents(snapshot_id, overlays);
        guard.collect_type_facts_batch(
            request,
            span_request,
            &omena_tsgo_client::TsgoNeverCancelledTokenV0,
        )
    }
}

/// Copy-on-write shared handle for [`LspResolutionSettings`] so `query_snapshot()`
/// shares `external_sifs` and `package_manifests` in O(1) without deep cloning.
#[derive(Debug, Clone, Default)]
pub(crate) struct SharedLspResolutionSettings(Arc<LspResolutionSettings>);

impl std::ops::Deref for SharedLspResolutionSettings {
    type Target = LspResolutionSettings;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl std::ops::DerefMut for SharedLspResolutionSettings {
    #[allow(clippy::needless_lifetimes)]
    fn deref_mut<'a>(&'a mut self) -> &'a mut LspResolutionSettings {
        let Self(inner) = self;
        Arc::make_mut(inner)
    }
}

#[derive(Debug, Default)]
pub struct LspShellState {
    pub(crate) workspace_engine: omena_query::OmenaWorkspaceEngineV0,
    pub(crate) snapshot_source_provider_inputs:
        BTreeMap<String, omena_query::OmenaWorkspaceSourceProviderInputsV0>,
    pub(crate) sdk_snapshot_publishers:
        RefCell<BTreeMap<String, omena_query::OmenaWorkspaceSnapshotPublisherV0>>,
    pub shutdown_requested: bool,
    pub should_exit: bool,
    pub(crate) features: LspFeatureSettings,
    pub(crate) diagnostics: LspDiagnosticSettings,
    pub(crate) resolution: SharedLspResolutionSettings,
    pub(crate) cancelled_request_ids: IncrementalCancellationRegistryV0,
    pub(crate) in_flight_requests: LspInFlightRequestRegistry,
    pub(crate) workspace_style_index_exhausted_count: usize,
    pub(crate) source_type_fact_workspace_index_incomplete: bool,
    pub(crate) source_type_fact_watched_files_observed: bool,
    pub(crate) workspace_index_pending_file_count: usize,
    pub(crate) index_coverage: crate::workspace_index::IndexFailures,
    pub(crate) index_pending: bool,
    pub(crate) index_edits: BTreeSet<String>,
    /// Positive foreign reads which were never admitted. The owner clears
    /// its gaps on a successful retry or when its imports disappear.
    pub(crate) foreign_read_gaps: BTreeMap<String, BTreeSet<String>>,
    pub(crate) style_index_incomplete: bool,
    pub(crate) external_sif_bridge_generation_count: usize,
    pub(crate) external_sif_refresh_deferred: bool,
    /// Tide kernel (rfcs#111): the epoch ledger with per-input high-water
    /// marks, and the two settle-gated demand lanes. Trigger sites deposit
    /// demands; the gates decide when a flush happens. These replace the
    /// dirty/owed flags and the per-subsystem refresh revision.
    pub(crate) tide_ledger: crate::tide::TideEpochLedgerV0,
    pub(crate) tide_sif_lane: crate::tide::TideLaneV0<crate::tide::TideSifDemandV0>,
    pub(crate) tide_republish_lane: crate::tide::TideLaneV0<crate::tide::TideRepublishDemandV0>,
    pub(crate) tide_disowns_total: [u64; crate::tide::ledger::TIDE_INPUT_KIND_COUNT],
    pub(crate) tide_disowns_out_of_cone: [u64; crate::tide::ledger::TIDE_INPUT_KIND_COUNT],
    /// Executor-visible generation watch for the republish lane: flushes
    /// store their generation, window reopens bump it, and the off-loop wave
    /// compares it at item boundaries to abort disowned tides (rfcs#111).
    pub(crate) tide_republish_gen_watch: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Loop tick counter consumed by lane aging; advanced once per runtime
    /// loop iteration, stays 0 under test drivers.
    pub(crate) tide_tick: u64,
    pub(crate) workspace_index_revision: u64,
    pub(crate) style_workspace_snapshot_revision_hint: u64,
    pub(crate) diagnostics_publication_epoch: u64,
    pub(crate) configuration_change_count: usize,
    /// RFC 0009 Pillar A (rfcs#67, slice A-min): documents are `Arc` entries so a
    /// query snapshot clones pointers instead of the corpus; mutation paths go
    /// through `document_mut`/`insert_document`, which copy-on-write via
    /// `Arc::make_mut`/`Arc::new` (a worker holding a snapshot of a document
    /// forces at most a one-document deep clone on that document's next edit).
    pub(crate) file_identity: Arc<LspFileIdentityInterner>,
    pub(crate) documents: BTreeMap<LspFileId, Arc<LspTextDocumentState>>,
    pub(crate) open_document_uris: BTreeSet<LspFileId>,
    open_style_paths: std::sync::OnceLock<Arc<omena_query::SourceStyleViewV0>>,
    pub(crate) workspace_runtime_registry: WorkspaceRuntimeRegistry,
    pub(crate) tsgo_workspace_process_pool: TsgoWorkspaceProcessPoolV0,
    pub(crate) custom_type_fact_oracle: Option<LspCustomTypeFactOracleHandle>,
    pub(crate) source_type_fact_oracle_generation: std::sync::atomic::AtomicU64,
    pub(crate) watched_file_changes: Vec<LspWatchedFileChangeState>,
    pub(crate) swept_legacy_cache_roots: BTreeSet<PathBuf>,
    pub(crate) client_supports_work_done_progress: bool,
    pub(crate) client_supports_document_changes: bool,
    pub(crate) client_supports_create_file: bool,
    pub(crate) next_server_progress_request_id: u64,
    pub(crate) pending_server_progress_request_tokens: BTreeMap<String, String>,
    /// Shared (not per-state) since RFC 0009 Pillar A: the loop and dispatched
    /// query snapshots reuse ONE memo slot so a substrate built on either side is
    /// visible to both. The memo is self-validating by exact input compare, so
    /// last-writer-wins is safe; lock only to compare and to store — never across
    /// the substrate collection (see `cascade_narrowing_substrate_for_style_sources`).
    pub(crate) cascade_narrowing_substrate_memo:
        Arc<Mutex<Option<LspCascadeNarrowingSubstrateMemo>>>,
    #[cfg(feature = "parallel-style-diagnostics")]
    pub(crate) resolver_identity_index_memo: Arc<Mutex<Option<LspResolverIdentityIndexMemo>>>,
    /// Shared into query snapshots (`Arc`) like the cascade memo: codeLens
    /// resolves on the dispatched query lane, so the occurrence index a
    /// worker builds must be visible to the loop and the next worker —
    /// otherwise every dispatched codeLens rebuilds the workspace index.
    /// Self-validating by document-key compare; last-writer-wins is safe.
    pub(crate) workspace_occurrence_index_memo:
        Arc<Mutex<Option<Arc<LspWorkspaceOccurrenceIndexMemo>>>>,
    /// documentColor cross-request cache, keyed by (document version, corpus
    /// text mark, corpus set mark) — shared into query snapshots (`Arc`) so
    /// dispatched requests hit it too.
    pub(crate) document_color_cache: Arc<Mutex<LspDocumentColorCacheV0>>,
    #[cfg(feature = "salsa-style-diagnostics")]
    pub(crate) reverse_dependency_index_memo: RefCell<Option<LspReverseDependencyIndexMemo>>,
    /// Module-interface projection of the LAST text the source and style-peer
    /// fan-outs saw. A didChange whose projection compares equal is an
    /// interface-preserving edit, while a disk-backed close compares the
    /// restored on-disk projection against the retained open-buffer projection.
    /// Entries are retained across disk-backed close, removed with documents
    /// that leave the state, and capped by the diagnostics scheduler.
    pub(crate) style_module_interface_memo:
        RefCell<BTreeMap<String, omena_query::OmenaQueryModuleInterfaceChangeProjectionV0>>,
    /// Shared with delayed diagnostics workers and updated only after a payload
    /// reaches the client writer, so stale or failed work cannot suppress a retry.
    pub(crate) diagnostics_publish_digest_registry: DiagnosticsPublishDigestRegistryV0,
    pub(crate) source_type_fact_cache: BTreeMap<String, LspSourceTypeFactCacheEntryV0>,
    pub(crate) source_type_fact_cache_next_use: u64,
    pub(crate) source_type_fact_cache_telemetry: LspSourceTypeFactCacheTelemetryV0,
    /// RFC 0009 Pillar C (rfcs#66): fail-soft write breaker for the disk
    /// diagnostics shard cache. Interior mutability because the write-behind
    /// runs on the immutable resolve path; owned by the single loop thread.
    pub(crate) disk_diagnostics_cache_session: RefCell<DiskDiagnosticsCacheSessionV0>,
    /// RFC 0009 Pillar B (rfcs#65): the long-lived salsa-memoized
    /// style-diagnostics host. Owned by the loop thread; the host diff-syncs
    /// its inputs on every resolve, so it never serves a stale revision.
    #[cfg(feature = "salsa-style-diagnostics")]
    pub(crate) style_memo_host: RefCell<Option<omena_query::OmenaQueryStyleMemoHostV0>>,
}

impl LspShellState {
    pub(crate) fn invalidate_sdk_snapshots_before_owner_mutation(&self) {
        for publisher in self.sdk_snapshot_publishers.borrow_mut().values_mut() {
            publisher.invalidate_before_owner_mutation();
        }
    }

    pub fn configure_standalone_cache_storage(&mut self, cache_dir: Option<PathBuf>) {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        self.resolution.cache_storage =
            crate::cache_root::LspCacheStorageConfigV0::standalone(cache_dir);
    }

    /// Injects a custom in-process `SourceTypeFactOracleV0` (such as
    /// `TsrsInProcessTypeFactOracleV0` from the distribution host), bypassing
    /// child-process IPC for source type-fact resolution.
    pub fn set_custom_type_fact_oracle(
        &mut self,
        oracle: Arc<Mutex<dyn omena_tsgo_client::SourceTypeFactOracleV0>>,
    ) {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        self.custom_type_fact_oracle = Some(LspCustomTypeFactOracleHandle { oracle });
    }

    pub fn clear_custom_type_fact_oracle(&mut self) {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        self.custom_type_fact_oracle = None;
    }

    pub(crate) fn bump_source_type_fact_oracle_generation(&self) -> u64 {
        self.source_type_fact_oracle_generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .saturating_add(1)
    }

    pub(crate) fn current_source_type_fact_oracle_generation(&self) -> u64 {
        self.source_type_fact_oracle_generation
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn document_count(&self) -> usize {
        self.documents.len()
    }

    pub fn workspace_folder_count(&self) -> usize {
        self.workspace_runtime_registry.len()
    }

    pub(crate) fn allocate_work_done_progress_request(&mut self) -> (String, String) {
        self.next_server_progress_request_id += 1;
        let id = format!(
            "omena-work-done-progress-create-{}",
            self.next_server_progress_request_id
        );
        let token = format!(
            "omena-workspace-index-{}",
            self.next_server_progress_request_id
        );
        self.pending_server_progress_request_tokens
            .insert(id.clone(), token.clone());
        (id, token)
    }

    pub(crate) fn take_server_progress_response(&mut self, id: &str) -> bool {
        self.pending_server_progress_request_tokens
            .remove(id)
            .is_some()
    }

    pub fn document(&self, uri: &str) -> Option<&LspTextDocumentState> {
        let file_id = self.file_identity.file_id_for_uri(uri)?;
        self.documents.get(&file_id).map(Arc::as_ref)
    }

    #[cfg(feature = "test-support")]
    pub fn evict_document_for_test(&mut self, uri: &str) -> Option<LspTextDocumentState> {
        self.remove_document_uri(uri)
    }

    #[cfg(feature = "test-support")]
    pub fn clear_workspace_occurrence_index_memo_for_test(&self) {
        *self.workspace_occurrence_index_memo_lock() = None;
    }

    pub(crate) fn workspace_occurrence_index_memo_lock(
        &self,
    ) -> MutexGuard<'_, Option<Arc<LspWorkspaceOccurrenceIndexMemo>>> {
        self.workspace_occurrence_index_memo
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub(crate) fn document_mut(&mut self, uri: &str) -> Option<&mut LspTextDocumentState> {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        self.document_feedback_mut(uri)
    }

    // Scheduling metadata never changes a published snapshot input.
    pub(crate) fn document_feedback_mut(&mut self, uri: &str) -> Option<&mut LspTextDocumentState> {
        let file_id = self.file_identity.file_id_for_uri(uri)?;
        let document = self.documents.get_mut(&file_id)?;
        if document.origin == LspDocumentOrigin::Foreign {
            return None;
        }
        Some(Arc::make_mut(document))
    }

    #[cfg(test)]
    pub(crate) fn document_storage_uri(uri: &str) -> String {
        LspFileIdentityInterner::storage_uri(uri)
    }

    pub(crate) fn document_file_id(&self, uri: &str) -> Option<LspFileId> {
        self.file_identity.file_id_for_uri(uri)
    }

    /// Lookup only aliases already admitted by this owner. In particular, a
    /// watched deletion or retarget must not canonicalize its new disk state
    /// before identifying which previous input became stale.
    pub(crate) fn known_document_file_id(&self, uri: &str) -> Option<LspFileId> {
        self.file_identity.ids_by_uri_alias.get(uri).copied()
    }

    fn intern_file_identity_uri(&mut self, uri: &str) -> (LspFileId, String) {
        let Self { file_identity, .. } = self;
        Arc::make_mut(file_identity).intern_uri(uri)
    }

    #[cfg(test)]
    pub(crate) fn intern_file_uri(&mut self, uri: &str) -> LspFileId {
        self.intern_file_identity_uri(uri).0
    }

    pub(crate) fn document_storage_uri_for_file_id(&self, file_id: LspFileId) -> Option<&str> {
        self.file_identity.storage_uri_for_file_id(file_id)
    }

    pub(crate) fn document_for_file_id(&self, file_id: LspFileId) -> Option<&LspTextDocumentState> {
        self.documents.get(&file_id).map(Arc::as_ref)
    }

    pub(crate) fn insert_open_document_uri(&mut self, uri: &str) -> String {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        let (file_id, storage_uri) = self.intern_file_identity_uri(uri);
        if self.open_document_uris.insert(file_id) {
            self.open_style_paths.take();
        }
        storage_uri
    }

    pub(crate) fn remove_open_document_uri(&mut self, uri: &str) {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        if let Some(file_id) = self.file_identity.file_id_for_uri(uri)
            && self.open_document_uris.remove(&file_id)
        {
            self.open_style_paths.take();
        }
    }

    pub(crate) fn has_open_document_uri(&self, uri: &str) -> bool {
        self.file_identity
            .file_id_for_uri(uri)
            .is_some_and(|file_id| self.open_document_uris.contains(&file_id))
    }

    pub(crate) fn insert_document(&mut self, uri: &str, document: LspTextDocumentState) {
        if let Some(file_id) = self.insert_index_batch_document(uri, document) {
            self.tide_document_changed(file_id);
        }
    }

    /// The index owner advances the document-set mark once at the batch
    /// boundary. A standalone mutation must go through insert_document.
    pub(crate) fn insert_index_batch_document(
        &mut self,
        uri: &str,
        document: LspTextDocumentState,
    ) -> Option<LspFileId> {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        let (file_id, _) = self.intern_file_identity_uri(uri);
        if self.open_document_uris.contains(&file_id)
            && self
                .documents
                .get(&file_id)
                .is_none_or(|previous| previous.uri != document.uri)
        {
            self.open_style_paths.take();
        }
        let changed = self.documents.get(&file_id).is_none_or(|previous| {
            previous.text != document.text
                || previous.language_id != document.language_id
                || previous.workspace_folder_uri != document.workspace_folder_uri
        });
        if !self.foreign_read_gaps.is_empty() {
            self.foreign_read_gaps.retain(|_, gaps| {
                gaps.remove(uri);
                gaps.remove(&document.uri);
                !gaps.is_empty()
            });
            crate::workspace_index::foreign_coverage_changed(self, false);
        }
        self.documents.insert(file_id, Arc::new(document));
        if changed {
            self.mark_style_workspace_snapshot_changed();
        }
        changed.then_some(file_id)
    }

    pub(crate) fn remove_document_uri(&mut self, uri: &str) -> Option<LspTextDocumentState> {
        self.invalidate_sdk_snapshots_before_owner_mutation();
        let file_id = self.file_identity.file_id_for_uri(uri)?;
        let document = self.documents.remove(&file_id).map(Arc::unwrap_or_clone)?;
        if self.open_document_uris.contains(&file_id) {
            self.open_style_paths.take();
        }
        let was_complete = self.foreign_read_gaps.is_empty();
        self.foreign_read_gaps.remove(uri);
        self.foreign_read_gaps.remove(&document.uri);
        crate::workspace_index::foreign_coverage_changed(self, was_complete);
        self.tide_document_changed(file_id);
        self.mark_style_workspace_snapshot_changed();
        let memo = self.style_module_interface_memo.get_mut();
        memo.remove(uri);
        memo.remove(document.uri.as_str());
        self.diagnostics_publish_digest_registry
            .forget_reactive_shadow_module_interface(uri);
        self.diagnostics_publish_digest_registry
            .forget_reactive_shadow_module_interface(document.uri.as_str());
        Some(document)
    }

    pub(crate) fn contains_document_uri(&self, uri: &str) -> bool {
        self.document(uri).is_some()
    }

    pub fn workspace_folder(&self, uri: &str) -> Option<&LspWorkspaceFolderState> {
        self.workspace_runtime_registry.get(uri)
    }

    pub fn snapshot(&self) -> LspShellStateSnapshot {
        LspShellStateSnapshot {
            shutdown_requested: self.shutdown_requested,
            should_exit: self.should_exit,
            features: self.features.clone(),
            diagnostics: self.diagnostics.clone(),
            resolution: (*self.resolution).clone(),
            cancelled_request_count: self.cancelled_request_ids.len(),
            suppressed_dispatched_result_count: self.in_flight_requests.suppressed_result_count(),
            workspace_style_index_exhausted_count: self.workspace_style_index_exhausted_count,
            workspace_index_pending_file_count: self.workspace_index_pending_file_count,
            external_sif_lock_read_count: 0,
            external_sif_bridge_generation_count: self.external_sif_bridge_generation_count,
            document_count: self.document_count(),
            workspace_folder_count: self.workspace_folder_count(),
            configuration_change_count: self.configuration_change_count,
            watched_file_event_count: self.watched_file_changes.len(),
            cached_workspace_resolution_input_count: self
                .resolution
                .workspace_style_resolution_inputs
                .len(),
            source_type_fact_cache_telemetry: self.source_type_fact_cache_telemetry.clone(),
            tide_epoch: self.tide_ledger.epoch(),
            tide_sif_lane_generation: self.tide_sif_lane.generation(),
            tide_sif_lane_in_flight: self.tide_sif_lane.in_flight(),
            tide_sif_lane_has_demand: self.tide_sif_lane.has_demand(),
            tide_republish_lane_generation: self.tide_republish_lane.generation(),
            tide_republish_lane_in_flight: self.tide_republish_lane.in_flight(),
            tide_republish_lane_has_demand: self.tide_republish_lane.has_demand(),
            tide_starvation_alarm_count: self.tide_sif_lane.starvation_alarm_count()
                + self.tide_republish_lane.starvation_alarm_count(),
            tide_disowns_total: tide_disown_counts_by_driver(&self.tide_disowns_total),
            tide_disowns_out_of_cone: tide_disown_counts_by_driver(&self.tide_disowns_out_of_cone),
            tide_sif_lane_oldest_deposit_age_ticks: self
                .tide_sif_lane
                .oldest_deposit_age_ticks(self.tide_tick),
            tide_republish_lane_oldest_deposit_age_ticks: self
                .tide_republish_lane
                .oldest_deposit_age_ticks(self.tide_tick),
            documents: {
                let mut documents = self
                    .documents
                    .values()
                    .map(|document| (**document).clone())
                    .collect::<Vec<_>>();
                documents.sort_by(|left, right| left.uri.cmp(&right.uri));
                documents
            },
            workspace_folders: self.workspace_runtime_registry.folder_snapshots(),
            watched_file_changes: self.watched_file_changes.clone(),
        }
    }

    #[cfg(feature = "parallel-style-diagnostics")]
    pub(crate) fn resolver_identity_index_memo_lock(
        &self,
    ) -> MutexGuard<'_, Option<LspResolverIdentityIndexMemo>> {
        self.resolver_identity_index_memo
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// Current republish-lane generation — the runtime loop compares queued
    /// apply batches against it to drop disowned tides (rfcs#111 §9.4).
    pub fn tide_republish_lane_generation(&self) -> u64 {
        self.tide_republish_lane.generation()
    }

    /// Whether a republish tide is in flight — the runtime loop's pump must
    /// keep this held until the stream's FINAL chunk drains (completing on a
    /// momentarily-empty queue would disable disown/abort/carry-over).
    pub fn tide_republish_lane_in_flight(&self) -> bool {
        self.tide_republish_lane.in_flight()
    }

    /// Advance the Tide tick — called once per runtime loop iteration; the
    /// tick feeds lane aging (courtesy-layer override, never correctness).
    pub fn advance_tide_tick(&mut self) {
        self.tide_tick = self.tide_tick.saturating_add(1);
    }

    /// Advance only the kind actually changed. A flight that read this
    /// kind has no authority to publish, including on a buffered completion.
    /// Reopening carries the oldest deposit across the new observation.
    pub(crate) fn tide_input_changed(&mut self, kind: crate::tide::TideInputKindV0) {
        self.tide_ledger.advance(&[kind]);
        if crate::external_sif_loader::EXTERNAL_SIF_FOOTPRINT.contains(kind) {
            self.tide_sif_lane.reopen_window();
        }
    }

    pub(crate) fn tide_document_changed(&mut self, file_id: LspFileId) {
        let kind = crate::tide::TideInputKindV0::DocumentText;
        self.tide_input_changed(kind);
        if self.tide_republish_lane.in_flight() {
            self.tide_reopen_republish_window(crate::tide::TideDisownCauseV0::for_file_ids(
                kind,
                [file_id],
            ));
        }
    }

    /// Reopen the republish settle window: bump the lane generation (a
    /// running tide is disowned) and publish it to the executor watch.
    pub(crate) fn tide_reopen_republish_window(&mut self, cause: crate::tide::TideDisownCauseV0) {
        let in_flight_demand = self.tide_republish_lane.in_flight_demand().cloned();
        let out_of_cone = in_flight_demand
            .as_ref()
            .is_some_and(|demand| self.tide_disown_cause_is_out_of_cone(demand, &cause));
        let reopened = self.tide_republish_lane.reopen_window_for_cause(cause);
        if let Some(disowned_cause) = reopened.disowned_cause {
            let index = disowned_cause.kind as usize;
            self.tide_disowns_total[index] = self.tide_disowns_total[index].saturating_add(1);
            if out_of_cone {
                self.tide_disowns_out_of_cone[index] =
                    self.tide_disowns_out_of_cone[index].saturating_add(1);
            }
            crate::loop_trace!(
                "republish-tide disowned kind={} disposition={}",
                disowned_cause.kind.wire_name(),
                if out_of_cone {
                    "out-of-cone"
                } else {
                    "in-cone"
                }
            );
        }
        self.tide_republish_gen_watch
            .store(reopened.generation, std::sync::atomic::Ordering::Relaxed);
    }

    fn tide_disown_cause_is_out_of_cone(
        &self,
        in_flight: &crate::tide::TideRepublishDemandV0,
        cause: &crate::tide::TideDisownCauseV0,
    ) -> bool {
        use crate::tide::TideRepublishDemandV0;

        match (&cause.affected, in_flight) {
            (TideRepublishDemandV0::All, _)
            | (_, TideRepublishDemandV0::All)
            | (_, TideRepublishDemandV0::None) => false,
            (TideRepublishDemandV0::None, TideRepublishDemandV0::Cone(_)) => true,
            (TideRepublishDemandV0::Cone(affected), TideRepublishDemandV0::Cone(_)) => {
                let targets =
                    crate::diagnostics_follow_up::tide_republish_target_file_ids(self, in_flight);
                !targets
                    .iter()
                    .any(|target| affected.members.contains(target))
            }
        }
    }

    pub(crate) fn mark_style_workspace_snapshot_changed(
        &mut self,
    ) -> omena_query::IncrementalRevisionV0 {
        // Host mutations own this revision, including source-only edits.
        // Memo materialization is lazy and may advance at a different rate.
        let next = self
            .style_workspace_snapshot_revision_hint
            .max(1)
            .saturating_add(1);
        self.style_workspace_snapshot_revision_hint = next;
        self.diagnostics_publish_digest_registry.advance_input(next);
        omena_query::IncrementalRevisionV0 { value: next }
    }

    /// A writer may discard an out-of-date view after another document
    /// changed. Re-demand the affected reader, even when its own text did
    /// not change. Closed files and already delivered replacements vanish.
    pub(crate) fn take_stale_diagnostic_uris(&self) -> Vec<String> {
        self.diagnostics_publish_digest_registry
            .take_stale_reads()
            .into_iter()
            .filter(|uri| self.contains_document_uri(uri))
            .collect()
    }

    /// Build the copy-on-write read model used by off-loop query work.
    ///
    /// The copied fields are the complete storage surface exposed through
    /// [`LspQueryReadView`]. All remaining shell fields stay loop-owned and are
    /// unreachable through that interface. Document values are shared through
    /// `Arc`, while settings and workspace registries are copied at dispatch.
    pub fn query_snapshot(&self) -> LspQuerySnapshotV0 {
        LspQuerySnapshotV0 {
            state: LspShellState {
                workspace_engine: self.workspace_engine.clone(),
                features: self.features.clone(),
                diagnostics: self.diagnostics.clone(),
                resolution: self.resolution.clone(),
                file_identity: Arc::clone(&self.file_identity),
                documents: self.documents.clone(),
                open_document_uris: self.open_document_uris.clone(),
                open_style_paths: self.open_style_paths.clone(),
                workspace_runtime_registry: self.workspace_runtime_registry.clone(),
                tide_ledger: self.tide_ledger.clone(),
                style_workspace_snapshot_revision_hint: self.style_workspace_snapshot_revision_hint,
                document_color_cache: Arc::clone(&self.document_color_cache),
                cascade_narrowing_substrate_memo: Arc::clone(
                    &self.cascade_narrowing_substrate_memo,
                ),
                workspace_occurrence_index_memo: Arc::clone(&self.workspace_occurrence_index_memo),
                #[cfg(feature = "parallel-style-diagnostics")]
                resolver_identity_index_memo: Arc::clone(&self.resolver_identity_index_memo),
                style_index_incomplete: self.query_style_index_incomplete(),
                source_type_fact_workspace_index_incomplete: self
                    .source_type_fact_workspace_index_incomplete,
                ..LspShellState::default()
            },
        }
    }
}

#[allow(private_interfaces)]
impl LspQueryReadView for LspShellState {
    fn query_workspace_engine(&self) -> &omena_query::OmenaWorkspaceEngineV0 {
        &self.workspace_engine
    }

    fn query_features(&self) -> &LspFeatureSettings {
        &self.features
    }

    fn query_diagnostics(&self) -> &LspDiagnosticSettings {
        &self.diagnostics
    }

    fn query_resolution(&self) -> &LspResolutionSettings {
        &self.resolution
    }

    fn query_file_identity(&self) -> &LspFileIdentityInterner {
        self.file_identity.as_ref()
    }

    fn query_documents(&self) -> &BTreeMap<LspFileId, Arc<LspTextDocumentState>> {
        &self.documents
    }

    fn query_open_document_uris(&self) -> &BTreeSet<LspFileId> {
        &self.open_document_uris
    }

    fn query_open_style_paths(&self) -> Arc<omena_query::SourceStyleViewV0> {
        Arc::clone(
            self.open_style_paths
                .get_or_init(|| crate::document_state::overlay_membership(self)),
        )
    }

    fn query_workspace_runtime_registry(&self) -> &WorkspaceRuntimeRegistry {
        &self.workspace_runtime_registry
    }

    fn query_tide_ledger(&self) -> &crate::tide::TideEpochLedgerV0 {
        &self.tide_ledger
    }

    fn query_style_workspace_snapshot_revision_hint(&self) -> u64 {
        self.style_workspace_snapshot_revision_hint
    }

    fn query_document_color_cache(&self) -> &Arc<Mutex<LspDocumentColorCacheV0>> {
        &self.document_color_cache
    }

    fn query_cascade_narrowing_substrate_memo(
        &self,
    ) -> &Arc<Mutex<Option<LspCascadeNarrowingSubstrateMemo>>> {
        &self.cascade_narrowing_substrate_memo
    }

    fn query_workspace_occurrence_index_memo(
        &self,
    ) -> &Arc<Mutex<Option<Arc<LspWorkspaceOccurrenceIndexMemo>>>> {
        &self.workspace_occurrence_index_memo
    }

    #[cfg(feature = "parallel-style-diagnostics")]
    fn query_resolver_identity_index_memo(
        &self,
    ) -> &Arc<Mutex<Option<LspResolverIdentityIndexMemo>>> {
        &self.resolver_identity_index_memo
    }

    fn query_style_index_incomplete(&self) -> bool {
        self.style_index_incomplete || !self.foreign_read_gaps.is_empty()
    }

    fn query_source_type_fact_workspace_index_incomplete(&self) -> bool {
        self.source_type_fact_workspace_index_incomplete
    }
}

/// Copy-on-write read model for dispatched queries and deferred read workers.
///
/// The partial shell remains a private storage detail. Consumers compile only
/// against [`LspQueryReadView`], which prevents access to default-filled
/// loop-owned machinery such as process pools, schedulers, cache breakers, and
/// mutation-side memo hosts.
#[derive(Debug)]
pub struct LspQuerySnapshotV0 {
    pub(crate) state: LspShellState,
}

impl LspQuerySnapshotV0 {
    #[cfg(test)]
    pub(crate) fn shell_state_for_test(&self) -> &LspShellState {
        &self.state
    }
}

#[allow(private_interfaces)]
impl LspQueryReadView for LspQuerySnapshotV0 {
    fn query_workspace_engine(&self) -> &omena_query::OmenaWorkspaceEngineV0 {
        &self.state.workspace_engine
    }

    fn query_features(&self) -> &LspFeatureSettings {
        &self.state.features
    }

    fn query_diagnostics(&self) -> &LspDiagnosticSettings {
        &self.state.diagnostics
    }

    fn query_resolution(&self) -> &LspResolutionSettings {
        &self.state.resolution
    }

    fn query_file_identity(&self) -> &LspFileIdentityInterner {
        self.state.file_identity.as_ref()
    }

    fn query_documents(&self) -> &BTreeMap<LspFileId, Arc<LspTextDocumentState>> {
        &self.state.documents
    }

    fn query_open_document_uris(&self) -> &BTreeSet<LspFileId> {
        &self.state.open_document_uris
    }

    fn query_open_style_paths(&self) -> Arc<omena_query::SourceStyleViewV0> {
        self.state.query_open_style_paths()
    }

    fn query_workspace_runtime_registry(&self) -> &WorkspaceRuntimeRegistry {
        &self.state.workspace_runtime_registry
    }

    fn query_tide_ledger(&self) -> &crate::tide::TideEpochLedgerV0 {
        &self.state.tide_ledger
    }

    fn query_style_workspace_snapshot_revision_hint(&self) -> u64 {
        self.state.style_workspace_snapshot_revision_hint
    }

    fn query_document_color_cache(&self) -> &Arc<Mutex<LspDocumentColorCacheV0>> {
        &self.state.document_color_cache
    }

    fn query_cascade_narrowing_substrate_memo(
        &self,
    ) -> &Arc<Mutex<Option<LspCascadeNarrowingSubstrateMemo>>> {
        &self.state.cascade_narrowing_substrate_memo
    }

    fn query_workspace_occurrence_index_memo(
        &self,
    ) -> &Arc<Mutex<Option<Arc<LspWorkspaceOccurrenceIndexMemo>>>> {
        &self.state.workspace_occurrence_index_memo
    }

    #[cfg(feature = "parallel-style-diagnostics")]
    fn query_resolver_identity_index_memo(
        &self,
    ) -> &Arc<Mutex<Option<LspResolverIdentityIndexMemo>>> {
        &self.state.resolver_identity_index_memo
    }

    fn query_style_index_incomplete(&self) -> bool {
        self.state.style_index_incomplete
    }

    fn query_source_type_fact_workspace_index_incomplete(&self) -> bool {
        self.state.source_type_fact_workspace_index_incomplete
    }
}

// The dispatched query lane moves snapshots onto the worker thread; keep that
// property checked at compile time independent of the worker code shape.
const _: () = {
    const fn assert_send<T: Send>() {}
    assert_send::<LspQuerySnapshotV0>();
};
