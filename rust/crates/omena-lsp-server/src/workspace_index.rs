use crate::protocol::{
    file_uri_to_path, is_style_document_uri, normalize_path, path_to_file_uri, style_language_label,
};
use crate::source_document_cache::{
    load_source_document_index_sidecar, store_source_document_index_sidecar,
};
use crate::{
    LspShellState, LspTextDocumentState, LspWorkspaceFolderState,
    lsp_text_document_state_with_source_syntax_index,
};
use omena_query::{OmenaQueryStyleResolutionInputsV0, StyleLanguage};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const WORKSPACE_INDEX_FILE_LIMIT: usize = 512;
const WORKSPACE_STYLE_INDEX_DIR_LIMIT: usize = 2048;
const WORKSPACE_STYLE_INDEX_TIME_BUDGET_MS: u128 = 50;

pub(crate) fn index_workspace_style_files(state: &mut LspShellState) {
    let mut budget = WorkspaceStyleIndexBudget::with_defaults();
    index_workspace_style_files_with_budget(state, &mut budget);
    crate::admit_foreign_style_dependencies_for_indexed_style_documents(state);
    crate::refresh_external_sifs_for_state(state);
}

#[derive(Debug, Clone)]
pub struct LspWorkspaceIndexJobV0 {
    pub revision: u64,
    pub progress_token: Option<String>,
    pub folders: Vec<LspWorkspaceFolderState>,
    pub resolution_inputs_by_workspace_uri: BTreeMap<String, OmenaQueryStyleResolutionInputsV0>,
    pub indexed_document_hashes_by_uri: BTreeMap<String, String>,
    pub open_document_uris: BTreeSet<String>,
    pub pending_file_uris: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct LspWorkspaceIndexCacheStorageV0 {
    engine: omena_query::OmenaWorkspaceEngineV0,
    cache_storage: crate::cache_root::LspCacheStorageConfigV0,
}

#[derive(Debug, Clone)]
pub struct LspWorkspaceIndexResultV0 {
    pub revision: u64,
    pub progress_token: Option<String>,
    pub documents: Vec<LspTextDocumentState>,
    pub pending_file_uris: Vec<String>,
    pub indexed_count: usize,
    pub pending_file_count: usize,
    pub exhausted: bool,
}

/// Bounded worker completion. Pending work and incomplete evidence are
/// orthogonal. Failed reads never re-enter the continuation queue.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct IndexCoverage {
    pub(crate) source_failed: bool,
    pub(crate) style_failed: bool,
}
impl IndexCoverage {
    pub(crate) fn from_view(state: &dyn crate::LspQueryReadView) -> Self {
        Self {
            source_failed: state.query_source_type_fact_workspace_index_incomplete(),
            style_failed: state.query_style_index_incomplete(),
        }
    }
    pub(crate) fn any(&self) -> bool {
        self.source_failed || self.style_failed
    }
}

/// A set of precise failed reads, separate from work left to run. A watcher
/// may repair one path, but cannot certify a directory it never enumerated.
#[derive(Debug, Default)]
pub(crate) struct IndexFailures {
    sources: BTreeSet<String>,
    styles: BTreeSet<String>,
    directories: BTreeSet<PathBuf>,
    unknown: bool,
}

impl IndexFailures {
    fn record(&mut self, path: &Path) {
        let uri = path_to_file_uri(path);
        if workspace_index_language_id_for_path(path).is_none() {
            self.unknown = true;
        } else if is_style_document_uri(&uri) {
            self.styles.insert(uri);
        } else {
            self.sources.insert(uri);
        }
    }
    fn any(&self) -> bool {
        self.unknown
            || !self.directories.is_empty()
            || !self.styles.is_empty()
            || !self.sources.is_empty()
    }
    fn clear_uri(&mut self, uri: &str) -> bool {
        self.styles.remove(uri) || self.sources.remove(uri)
    }
    fn merge(&mut self, other: Self, superseded: &BTreeSet<String>) {
        self.unknown |= other.unknown;
        self.directories.extend(other.directories);
        self.styles.extend(
            other
                .styles
                .into_iter()
                .filter(|uri| !superseded.contains(uri)),
        );
        self.sources.extend(
            other
                .sources
                .into_iter()
                .filter(|uri| !superseded.contains(uri)),
        );
    }
    pub(crate) fn requires_rescan(&self, uri: &str) -> bool {
        if self.unknown {
            return true;
        }
        !self.directories.is_empty()
            && file_uri_to_path(uri).is_some_and(|path| {
                self.directories
                    .iter()
                    .any(|dir| path.starts_with(dir) || dir.starts_with(&path))
            })
    }
}

/// Edits seen after dispatch outrank either a worker success or failure.
/// Keep the journal only until this batch is admitted or superseded.
pub(crate) fn observe_index_edit(state: &mut LspShellState, uri: &str, readable_or_deleted: bool) {
    if state.index_pending {
        state.index_edits.insert(uri.to_owned());
    }
    let repaired = state.index_coverage.clear_uri(uri);
    if !readable_or_deleted
        && let Some(path) = file_uri_to_path(uri)
        && workspace_index_language_id_for_path(&path).is_some()
    {
        state.index_coverage.record(&path);
    } else if !repaired {
        return;
    }
    update_index_coverage(state, state.index_pending, false);
}

pub(crate) fn foreign_coverage_changed(state: &mut LspShellState, was_complete: bool) {
    if was_complete != state.foreign_read_gaps.is_empty() && !state.style_index_incomplete {
        coverage_changed(state, false);
    }
}

fn coverage_changed(state: &mut LspShellState, membership_advanced: bool) {
    state.invalidate_sdk_snapshots_before_owner_mutation();
    state.mark_style_workspace_snapshot_changed();
    if !state.external_sif_refresh_deferred {
        return;
    }
    let kind = crate::tide::TideInputKindV0::DocumentSet;
    if !membership_advanced {
        state.tide_input_changed(kind);
        if state.tide_republish_lane.in_flight() {
            state.tide_reopen_republish_window(crate::tide::TideDisownCauseV0::all(kind));
        }
    }
    if !state.index_pending {
        state
            .tide_republish_lane
            .deposit(crate::tide::TideRepublishDemandV0::All, state.tide_tick);
    }
}

#[derive(Debug)]
pub(crate) struct IndexBatch {
    pub(crate) result: LspWorkspaceIndexResultV0,
    pub(crate) coverage: IndexFailures,
}

/// An exhausted V0 result can carry either pending work or a terminal
/// partial index. Never use queue length as a completeness proof.
#[derive(Default)]
struct IndexScan {
    visited: BTreeSet<PathBuf>,
    coverage: IndexFailures,
}

impl IndexScan {
    fn entries(&mut self, dir: &Path) -> Vec<fs::DirEntry> {
        let Ok(actual) = fs::canonicalize(dir) else {
            self.coverage.directories.insert(dir.to_owned());
            return Vec::new();
        };
        if !self.visited.insert(actual) {
            return Vec::new();
        }
        let Ok(entries) = fs::read_dir(dir) else {
            self.coverage.directories.insert(dir.to_owned());
            return Vec::new();
        };
        let mut result = Vec::new();
        for entry in entries {
            match entry {
                Ok(e) => result.push(e),
                Err(_) => {
                    self.coverage.directories.insert(dir.to_owned());
                }
            }
        }
        result.sort_by_key(|entry| entry.path());
        result
    }

    fn read(&mut self, path: &Path) -> Option<String> {
        match fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(_) => {
                self.coverage.record(path);
                None
            }
        }
    }
}

fn update_index_coverage(state: &mut LspShellState, pending: bool, membership_advanced: bool) {
    let unknown =
        pending || state.index_coverage.unknown || !state.index_coverage.directories.is_empty();
    let source_incomplete = unknown || !state.index_coverage.sources.is_empty();
    let style_incomplete = unknown || !state.index_coverage.styles.is_empty();
    let finished = state.index_pending && !pending;
    state.index_pending = pending;
    if !finished
        && state.source_type_fact_workspace_index_incomplete == source_incomplete
        && state.style_index_incomplete == style_incomplete
    {
        return;
    }
    state.source_type_fact_workspace_index_incomplete = source_incomplete;
    state.style_index_incomplete = style_incomplete;
    // Completing even a partial scan admits positive facts. Unchanged
    // negative-evidence masks do not mean already published values agree.
    coverage_changed(state, membership_advanced);
}

pub fn prepare_background_workspace_index_job(state: &mut LspShellState) -> LspWorkspaceIndexJobV0 {
    state.index_coverage = IndexFailures::default();
    begin_background_job(state)
}

/// The loop and its worker share a monotonic origin. A completed worker
/// result is not evidence that the loop has admitted its documents.
pub(crate) fn trace_phase(revision: u64, phase: &str, documents: usize) {
    if !crate::omena_loop_trace_enabled() {
        return;
    }
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    crate::loop_trace!(
        "index-phase rev={} phase={} us={} count={}",
        revision,
        phase,
        START.get_or_init(Instant::now).elapsed().as_micros(),
        documents
    );
}

fn begin_background_job(state: &mut LspShellState) -> LspWorkspaceIndexJobV0 {
    let revision = state.workspace_index_revision.saturating_add(1);
    trace_phase(revision, "request", state.documents.len());
    let folders = state.workspace_runtime_registry.folder_snapshots();
    state.index_edits.clear();
    update_index_coverage(state, !folders.is_empty(), false);
    state.workspace_index_revision = revision;
    let job = LspWorkspaceIndexJobV0 {
        revision: state.workspace_index_revision,
        progress_token: None,
        folders,
        resolution_inputs_by_workspace_uri: state
            .resolution
            .workspace_style_resolution_inputs
            .clone(),
        indexed_document_hashes_by_uri: state
            .documents
            .values()
            .map(|document| (document.uri.clone(), document.text_hash.clone()))
            .collect(),
        open_document_uris: state
            .open_document_uris
            .iter()
            .flat_map(|file_id| {
                [
                    state
                        .document_for_file_id(*file_id)
                        .map(|document| document.uri.clone()),
                    state
                        .document_storage_uri_for_file_id(*file_id)
                        .map(ToString::to_string),
                ]
                .into_iter()
                .flatten()
            })
            .collect(),
        pending_file_uris: Vec::new(),
    };
    trace_phase(
        revision,
        "admitted",
        job.indexed_document_hashes_by_uri.len(),
    );
    job
}

pub fn prepare_background_workspace_index_cache_storage(
    state: &LspShellState,
) -> LspWorkspaceIndexCacheStorageV0 {
    LspWorkspaceIndexCacheStorageV0 {
        engine: state.workspace_engine.clone(),
        cache_storage: state.resolution.cache_storage.clone(),
    }
}

pub fn prepare_background_workspace_index_continuation_job(
    state: &mut LspShellState,
    pending_file_uris: Vec<String>,
) -> LspWorkspaceIndexJobV0 {
    let mut job = begin_background_job(state);
    job.pending_file_uris = pending_file_uris;
    job
}

pub fn collect_background_workspace_index(
    job: LspWorkspaceIndexJobV0,
) -> LspWorkspaceIndexResultV0 {
    collect_background_workspace_index_with_cache_storage(
        job,
        LspWorkspaceIndexCacheStorageV0 {
            engine: Default::default(),
            cache_storage: crate::cache_root::LspCacheStorageConfigV0::default(),
        },
    )
}

pub fn collect_background_workspace_index_with_cache_storage(
    job: LspWorkspaceIndexJobV0,
    cache_storage: LspWorkspaceIndexCacheStorageV0,
) -> LspWorkspaceIndexResultV0 {
    // V0 callers have no typed failure channel. Complete the outstanding
    // finite list after a read failure so a later V0 batch cannot silently
    // declare success. The stdio worker uses the bounded batch API below.
    let batch = collect_index_batch(&job, &cache_storage, true);
    batch.result
}

pub(crate) fn collect_index_batch(
    job: &LspWorkspaceIndexJobV0,
    cache_storage: &LspWorkspaceIndexCacheStorageV0,
    compatibility: bool,
) -> IndexBatch {
    let mut documents = Vec::new();
    let mut scan = IndexScan::default();
    let candidate_uris = if job.pending_file_uris.is_empty() {
        collect_workspace_index_candidate_uris(job, &mut scan)
    } else {
        job.pending_file_uris.clone()
    };
    let mut budget = WorkspaceStyleIndexBudget::with_defaults();
    let mut pending_file_uris = collect_workspace_index_documents_from_candidates(
        job,
        cache_storage,
        candidate_uris,
        &mut budget,
        &mut documents,
        &mut scan,
    );
    while compatibility && scan.coverage.any() && !pending_file_uris.is_empty() {
        pending_file_uris = collect_workspace_index_documents_from_candidates(
            job,
            cache_storage,
            pending_file_uris,
            &mut WorkspaceStyleIndexBudget::with_defaults(),
            &mut documents,
            &mut scan,
        );
    }
    let result = LspWorkspaceIndexResultV0 {
        revision: job.revision,
        progress_token: job.progress_token.clone(),
        indexed_count: documents.len(),
        documents,
        pending_file_count: pending_file_uris.len(),
        exhausted: !pending_file_uris.is_empty() || scan.coverage.any(),
        pending_file_uris,
    };
    IndexBatch {
        result,
        coverage: scan.coverage,
    }
}

pub fn apply_background_workspace_index_result(
    state: &mut LspShellState,
    result: LspWorkspaceIndexResultV0,
) -> bool {
    let unknown = result.exhausted && result.pending_file_uris.is_empty();
    apply_index_batch(
        state,
        IndexBatch {
            result,
            coverage: IndexFailures {
                unknown,
                ..Default::default()
            },
        },
    )
}

pub(crate) fn apply_index_batch(state: &mut LspShellState, batch: IndexBatch) -> bool {
    let IndexBatch { result, coverage } = batch;
    if result.revision != state.workspace_index_revision {
        return false;
    }
    let mut skipped_owner = false;
    let superseded = std::mem::take(&mut state.index_edits);
    let mut previous_bridge_sources = Vec::new();
    let mut indexed_style_uris = Vec::new();
    for document in result.documents {
        if superseded.contains(&document.uri) || state.has_open_document_uri(document.uri.as_str())
        {
            continue;
        }
        let Some(current_owner_uri) = state
            .workspace_runtime_registry
            .resolve_owner_uri(document.uri.as_str())
        else {
            skipped_owner = true;
            continue;
        };
        if document.workspace_folder_uri.as_deref() != Some(current_owner_uri.as_str()) {
            skipped_owner = true;
            continue;
        }
        let uri = document.uri.clone();
        if is_style_document_uri(uri.as_str()) {
            previous_bridge_sources.extend(crate::bridge_sources_for_style_uris(
                state,
                std::slice::from_ref(&uri),
            ));
            indexed_style_uris.push(uri.clone());
        }
        // Style admission publishes the corpus mark below; source-only
        // entries are independent text changes and still need their mark.
        if is_style_document_uri(uri.as_str()) {
            let _ = state.insert_index_batch_document(uri.as_str(), document);
        } else {
            state.insert_document(uri.as_str(), document);
        }
    }
    #[cfg(feature = "salsa-style-diagnostics")]
    if !indexed_style_uris.is_empty() {
        let mut host_slot = state.style_memo_host.borrow_mut();
        let host = host_slot.get_or_insert_with(|| {
            omena_query::OmenaQueryStyleMemoHostV0::with_engine(&state.workspace_engine)
        });
        host.register_style_paths(indexed_style_uris.iter().cloned());
    }
    let admitted_foreign_uris =
        crate::admit_foreign_style_dependencies_for_style_uris(state, indexed_style_uris.clone());
    let mut bridge_source_uris = indexed_style_uris;
    bridge_source_uris.extend(admitted_foreign_uris);
    let next_bridge_sources = crate::bridge_sources_for_style_uris(state, &bridge_source_uris);
    if state.external_sif_refresh_deferred && !bridge_source_uris.is_empty() {
        // Newly admitted style documents mutate the corpus input: the ledger
        // advance stales any in-flight SIF job built on the smaller corpus,
        // and the idempotent deposit owes ONE refresh whose settle gate holds
        // the flush until the index frontier passes — pending == 0. The
        // immediate arm keeps its delta-scoped invariant untouched.
        state.tide_input_changed(crate::tide::TideInputKindV0::DocumentSet);
        let affected_file_ids = bridge_source_uris
            .iter()
            .filter_map(|uri| state.document_file_id(uri))
            .collect::<Vec<_>>();
        state.tide_reopen_republish_window(crate::tide::TideDisownCauseV0::for_file_ids(
            crate::tide::TideInputKindV0::DocumentSet,
            affected_file_ids,
        ));
        crate::loop_trace!(
            "index-admit deposits sif demand (admitted={})",
            bridge_source_uris.len()
        );
        let tick = state.tide_tick;
        state
            .tide_sif_lane
            .deposit(crate::tide::TideSifDemandV0::refresh(), tick);
    }
    crate::refresh_external_sifs_for_bridge_source_delta(
        state,
        &bridge_source_uris,
        previous_bridge_sources.as_slice(),
        next_bridge_sources.as_slice(),
    );
    crate::loop_trace!(
        "index-apply admitted_style={} pending={} exhausted={}",
        bridge_source_uris.len(),
        result.pending_file_count,
        result.exhausted
    );
    state.workspace_index_pending_file_count = result.pending_file_count;
    state.index_coverage.merge(coverage, &superseded);
    if skipped_owner {
        state.index_coverage.unknown = true;
    }
    update_index_coverage(
        state,
        result.pending_file_count > 0 || !result.pending_file_uris.is_empty(),
        !bridge_source_uris.is_empty(),
    );
    if result.exhausted {
        state.workspace_style_index_exhausted_count += 1;
    }
    true
}

pub(crate) fn index_workspace_style_files_with_budget(
    state: &mut LspShellState,
    budget: &mut WorkspaceStyleIndexBudget,
) {
    let folders = state.workspace_runtime_registry.folder_snapshots();
    let mut scan = IndexScan::default();
    for folder in folders {
        if budget.should_stop() {
            break;
        }
        let Some(path) = file_uri_to_path(folder.uri.as_str()) else {
            continue;
        };
        index_workspace_style_files_from_dir(
            state,
            folder.uri.as_str(),
            path.as_path(),
            budget,
            &mut scan,
        );
    }
    if budget.exhausted {
        state.workspace_style_index_exhausted_count += 1;
    }
    state.index_coverage = scan.coverage;
    state.index_edits.clear();
    update_index_coverage(state, budget.exhausted, false);
}

fn index_workspace_style_files_from_dir(
    state: &mut LspShellState,
    workspace_folder_uri: &str,
    dir: &Path,
    budget: &mut WorkspaceStyleIndexBudget,
    scan: &mut IndexScan,
) {
    if budget.should_stop() || should_skip_workspace_index_dir(dir) {
        return;
    }
    budget.consume_dir();
    for entry in scan.entries(dir) {
        if budget.should_stop() {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            index_workspace_style_files_from_dir(
                state,
                workspace_folder_uri,
                path.as_path(),
                budget,
                scan,
            );
            continue;
        }
        let Some(language_id) = workspace_index_language_id_for_path(path.as_path()) else {
            continue;
        };
        let uri = path_to_file_uri(path.as_path());
        if state.contains_document_uri(uri.as_str()) {
            continue;
        }
        let Some(text) = scan.read(path.as_path()) else {
            continue;
        };
        let workspace_owner_uri = state
            .workspace_runtime_registry
            .resolve_owner_uri(uri.as_str())
            .unwrap_or_else(|| workspace_folder_uri.to_string());
        let resolution_inputs = state
            .resolution
            .workspace_style_resolution_inputs
            .get(workspace_owner_uri.as_str())
            .cloned()
            .unwrap_or_default();
        state.insert_document(
            uri.as_str(),
            crate::document_state::document_in_view(
                uri.clone(),
                Some(workspace_owner_uri),
                language_id,
                0,
                text,
                &resolution_inputs,
                &crate::document_state::open_style_view(state),
            ),
        );
        budget.consume_indexed_file();
    }
}

fn collect_workspace_index_candidate_uris(
    job: &LspWorkspaceIndexJobV0,
    scan: &mut IndexScan,
) -> Vec<String> {
    let mut uris = Vec::new();
    for folder in &job.folders {
        let Some(path) = file_uri_to_path(folder.uri.as_str()) else {
            continue;
        };
        collect_workspace_index_candidate_uris_from_dir(job, path.as_path(), uris.as_mut(), scan);
    }
    sort_workspace_index_candidate_uris(job, uris.as_mut_slice());
    uris.dedup();
    uris
}

fn sort_workspace_index_candidate_uris(job: &LspWorkspaceIndexJobV0, uris: &mut [String]) {
    let open_document_dirs = workspace_index_open_document_dirs(job);
    uris.sort_by(|left, right| {
        workspace_index_candidate_proximity_group(&open_document_dirs, left.as_str())
            .cmp(&workspace_index_candidate_proximity_group(
                &open_document_dirs,
                right.as_str(),
            ))
            .then_with(|| left.cmp(right))
    });
}

fn workspace_index_open_document_dirs(job: &LspWorkspaceIndexJobV0) -> BTreeSet<PathBuf> {
    job.open_document_uris
        .iter()
        .filter_map(|uri| {
            file_uri_to_path(uri.as_str()).and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .collect()
}

fn workspace_index_candidate_proximity_group(
    open_document_dirs: &BTreeSet<PathBuf>,
    uri: &str,
) -> u8 {
    file_uri_to_path(uri)
        .and_then(|path| {
            path.parent()
                .map(|parent| open_document_dirs.contains(parent))
        })
        .filter(|is_near_open_document| *is_near_open_document)
        .map_or(1, |_| 0)
}

fn collect_workspace_index_candidate_uris_from_dir(
    job: &LspWorkspaceIndexJobV0,
    dir: &Path,
    uris: &mut Vec<String>,
    scan: &mut IndexScan,
) {
    if should_skip_workspace_index_dir(dir) {
        return;
    }
    for entry in scan.entries(dir) {
        let path = entry.path();
        if path.is_dir() {
            collect_workspace_index_candidate_uris_from_dir(job, path.as_path(), uris, scan);
            continue;
        }
        if workspace_index_language_id_for_path(path.as_path()).is_none() {
            continue;
        }
        let uri = path_to_file_uri(path.as_path());
        if job.open_document_uris.contains(uri.as_str())
            || job
                .indexed_document_hashes_by_uri
                .contains_key(uri.as_str())
        {
            continue;
        }
        uris.push(uri);
    }
}

fn collect_workspace_index_documents_from_candidates(
    job: &LspWorkspaceIndexJobV0,
    storage: &LspWorkspaceIndexCacheStorageV0,
    candidate_uris: Vec<String>,
    budget: &mut WorkspaceStyleIndexBudget,
    documents: &mut Vec<LspTextDocumentState>,
    scan: &mut IndexScan,
) -> Vec<String> {
    let cache_storage = &storage.cache_storage;
    let view = crate::document_state::DocumentReadView {
        engine: storage.engine.clone(),
        utilities: Default::default(),
        sources: omena_query::SourceStyleViewV0::live(
            job.open_document_uris
                .iter()
                .filter(|uri| is_style_document_uri(uri))
                .map(String::as_str),
        )
        .into(),
    };
    let mut pending_file_uris = Vec::new();
    let mut attempted = false;
    for uri in candidate_uris {
        if job.open_document_uris.contains(uri.as_str())
            || job
                .indexed_document_hashes_by_uri
                .contains_key(uri.as_str())
        {
            continue;
        }
        if attempted && budget.should_stop() {
            pending_file_uris.push(uri);
            continue;
        }
        attempted = true;
        let Some(path) = file_uri_to_path(uri.as_str()) else {
            scan.coverage.unknown = true;
            continue;
        };
        let Some(language_id) = workspace_index_language_id_for_path(path.as_path()) else {
            scan.coverage.record(&path);
            continue;
        };
        let Some(text) = scan.read(path.as_path()) else {
            continue;
        };
        let workspace_owner_uri = resolve_background_workspace_owner_uri(job, uri.as_str())
            .or_else(|| {
                job.folders
                    .iter()
                    .find(|folder| uri.starts_with(folder.uri.as_str()))
                    .map(|folder| folder.uri.clone())
            });
        let resolution_inputs = workspace_owner_uri
            .as_ref()
            .and_then(|owner_uri| {
                job.resolution_inputs_by_workspace_uri
                    .get(owner_uri.as_str())
            })
            .cloned()
            .unwrap_or_default();
        let document = if !is_style_document_uri(uri.as_str())
            && let Some(sidecar) = load_source_document_index_sidecar(
                cache_storage,
                workspace_owner_uri.as_deref(),
                uri.as_str(),
                language_id.as_str(),
                text.as_str(),
                &resolution_inputs,
                &view.sources,
            ) {
            lsp_text_document_state_with_source_syntax_index(
                uri,
                workspace_owner_uri,
                language_id,
                0,
                text,
                sidecar.source_syntax_index,
                sidecar.source_type_fact_attempts,
                sidecar.has_unresolved_style_import,
            )
        } else {
            let document = crate::document_state::document_in_view(
                uri,
                workspace_owner_uri,
                language_id,
                0,
                text,
                &resolution_inputs,
                &view,
            );
            if !is_style_document_uri(document.uri.as_str()) {
                store_source_document_index_sidecar(
                    cache_storage,
                    document.workspace_folder_uri.as_deref(),
                    document.uri.as_str(),
                    document.language_id.as_str(),
                    document.text_hash.as_str(),
                    &resolution_inputs,
                    &document.source_syntax_index,
                    document.source_type_fact_lexical_attempts.as_slice(),
                    document.has_unresolved_style_import,
                );
            }
            document
        };
        documents.push(document);
        budget.consume_indexed_file();
    }
    pending_file_uris
}

fn resolve_background_workspace_owner_uri(
    job: &LspWorkspaceIndexJobV0,
    document_uri: &str,
) -> Option<String> {
    let document_path = file_uri_to_path(document_uri).map(normalize_path);
    job.folders
        .iter()
        .filter_map(|folder| {
            background_workspace_owner_score(folder, document_uri, document_path.as_deref())
                .map(|score| (score, folder.uri.clone()))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, uri)| uri)
}

fn background_workspace_owner_score(
    folder: &LspWorkspaceFolderState,
    document_uri: &str,
    document_path: Option<&Path>,
) -> Option<(u8, usize, usize)> {
    if let (Some(root_path), Some(document_path)) = (
        file_uri_to_path(folder.uri.as_str()).map(normalize_path),
        document_path,
    ) && !root_path.as_os_str().is_empty()
        && (document_path == root_path || document_path.starts_with(root_path.as_path()))
    {
        return Some((1, root_path.components().count(), folder.uri.len()));
    }

    if document_uri == folder.uri
        || document_uri
            .strip_prefix(folder.uri.as_str())
            .is_some_and(|suffix| suffix.starts_with('/'))
    {
        return Some((0, 0, folder.uri.len()));
    }

    None
}

pub(crate) struct WorkspaceStyleIndexBudget {
    remaining_files: usize,
    remaining_dirs: usize,
    started_at: Instant,
    time_budget_ms: u128,
    pub(crate) exhausted: bool,
}

impl WorkspaceStyleIndexBudget {
    pub(crate) fn with_defaults() -> Self {
        Self::with_limits(
            WORKSPACE_INDEX_FILE_LIMIT,
            WORKSPACE_STYLE_INDEX_DIR_LIMIT,
            WORKSPACE_STYLE_INDEX_TIME_BUDGET_MS,
        )
    }

    pub(crate) fn with_limits(
        remaining_files: usize,
        remaining_dirs: usize,
        time_budget_ms: u128,
    ) -> Self {
        Self {
            remaining_files,
            remaining_dirs,
            started_at: Instant::now(),
            time_budget_ms,
            exhausted: false,
        }
    }

    fn should_stop(&mut self) -> bool {
        if self.remaining_files == 0
            || self.remaining_dirs == 0
            || self.started_at.elapsed().as_millis() >= self.time_budget_ms
        {
            self.exhausted = true;
            return true;
        }
        false
    }

    fn consume_dir(&mut self) {
        self.remaining_dirs = self.remaining_dirs.saturating_sub(1);
    }

    fn consume_indexed_file(&mut self) {
        self.remaining_files = self.remaining_files.saturating_sub(1);
    }
}

pub(crate) fn should_skip_workspace_index_dir(dir: &Path) -> bool {
    dir.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            matches!(
                name,
                ".cache"
                    | ".git"
                    | ".next"
                    | ".turbo"
                    | "build"
                    | "coverage"
                    | "node_modules"
                    | "out"
                    | "target"
            )
        })
}

fn workspace_index_language_id_for_path(path: &Path) -> Option<String> {
    if let Some(language) = StyleLanguage::from_module_path(path.to_string_lossy().as_ref()) {
        return Some(style_language_label(language).to_string());
    }
    source_language_id_for_path(path).map(str::to_string)
}

pub(crate) fn workspace_index_language_id_for_uri(uri: &str) -> Option<String> {
    let path = file_uri_to_path(uri)?;
    workspace_index_language_id_for_path(path.as_path())
}

fn source_language_id_for_path(path: &Path) -> Option<&'static str> {
    let file_name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if file_name.ends_with(".d.ts") {
        return Some("typescript");
    }
    if file_name.ends_with(".html.eex") {
        return Some("html-eex");
    }
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("typescriptreact"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("javascriptreact"),
        "vue" => Some("vue"),
        "html" => Some("html"),
        "svelte" => Some("svelte"),
        "astro" => Some("astro"),
        "md" => Some("markdown"),
        "mdx" => Some("mdx"),
        "liquid" => Some("liquid"),
        "twig" => Some("twig"),
        "njk" => Some("nunjucks"),
        "hbs" => Some("handlebars"),
        "erb" => Some("erb"),
        "ejs" => Some("ejs"),
        "heex" => Some("heex"),
        _ => None,
    }
}
