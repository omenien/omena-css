//! Shared resident incremental workspace engine memo & cooperative cancellation
//! shared across `OmenaSdkWorkspaceV0`, `omena-lsp-server`, and `omenad`.

use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use crate::{
    IncrementalRevisionV0, OmenaError, OmenaErrorClassV0, OmenaErrorContextV0,
    OmenaErrorRecoverabilityV0, OmenaErrorSeverityV0, OmenaQueryStyleResolutionInputsV0,
    OmenaSdkDiagnosticsResponseV0,
};

static NEXT_SNAPSHOT_NONCE: AtomicU64 = AtomicU64::new(1);

const MAX_CONTENT_ADDRESSED_MEMO_ENTRIES: usize = 4_096;

pub(crate) fn next_snapshot_nonce() -> u64 {
    NEXT_SNAPSHOT_NONCE.fetch_add(1, Ordering::Relaxed)
}

/// Cooperative cancellation token shared across resident workspace queries and
/// daemon/LSP worker tasks.
#[derive(Debug, Clone, Default)]
pub(crate) struct WorkspaceEngineCancellationTokenV0 {
    cancelled: Arc<AtomicBool>,
}

impl WorkspaceEngineCancellationTokenV0 {
    pub(crate) fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub(crate) fn check_cancelled(&self) -> Result<(), OmenaError> {
        if self.is_cancelled() {
            return Err(OmenaError {
                class: OmenaErrorClassV0::Analysis,
                message: "workspace engine query was cancelled".to_string(),
                context: OmenaErrorContextV0 {
                    code: "workspace.query-cancelled".to_string(),
                    severity: OmenaErrorSeverityV0::Error,
                    recoverability: OmenaErrorRecoverabilityV0::Retry,
                    evidence: Vec::new(),
                },
            });
        }
        Ok(())
    }
}

pub(crate) fn fnv64_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    const PRIME: u64 = 0x00000100000001b3;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
    }
    hash
}

pub(crate) fn fnv64_source_content(content: &str) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    fnv64_bytes(OFFSET, content.as_bytes())
}

pub(crate) fn compute_snapshot_file_hashes(
    style_sources: &BTreeMap<String, String>,
) -> BTreeMap<String, u64> {
    let mut hashes = BTreeMap::new();
    for (path, source) in style_sources {
        hashes.insert(path.clone(), fnv64_source_content(source.as_str()));
    }
    hashes
}

pub(crate) fn compute_workspace_inputs_digest(
    file_hashes: &BTreeMap<String, u64>,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    let mut digest = OFFSET;
    for (path, hash) in file_hashes {
        digest = fnv64_bytes(digest, path.as_bytes());
        digest = fnv64_bytes(digest, &[0]);
        digest = fnv64_bytes(digest, &hash.to_le_bytes());
        digest = fnv64_bytes(digest, &[0xff]);
    }
    if let Ok(encoded) = serde_json::to_vec(resolution_inputs) {
        digest = fnv64_bytes(digest, encoded.as_slice());
    }
    digest
}

/// Content-addressed incremental resident cache that isolates diverged
/// workspace clones even when they share the same linear `IncrementalRevisionV0`,
/// while preserving unchanged files across snapshots without cross-clone eviction.
#[derive(Debug)]
pub(crate) struct WorkspaceEngineMemoV0 {
    pub(crate) cached_snapshot_nonce: u64,
    pub(crate) cached_revision: IncrementalRevisionV0,
    pub(crate) active_cancellation: WorkspaceEngineCancellationTokenV0,
    pub(crate) content_hashes: BTreeMap<String, u64>,
    pub(crate) style_summary: BTreeMap<(String, u64), serde_json::Value>,
    pub(crate) hover_candidates: BTreeMap<(String, u64), serde_json::Value>,
    pub(crate) diagnostics: BTreeMap<(String, u64), OmenaSdkDiagnosticsResponseV0>,
    pub(crate) consumer_check: BTreeMap<(String, u64), serde_json::Value>,
    pub(crate) semantic_graph: BTreeMap<u64, Arc<omena_semantic::SemanticGraphV0>>,
    pub(crate) cache_hits: u64,
    pub(crate) cache_misses: u64,
    pub(crate) preserved_entries_on_revision_bump: u64,
}

impl Default for WorkspaceEngineMemoV0 {
    fn default() -> Self {
        Self {
            cached_snapshot_nonce: 0,
            cached_revision: IncrementalRevisionV0 { value: 0 },
            active_cancellation: WorkspaceEngineCancellationTokenV0::new(),
            content_hashes: BTreeMap::new(),
            style_summary: BTreeMap::new(),
            hover_candidates: BTreeMap::new(),
            diagnostics: BTreeMap::new(),
            consumer_check: BTreeMap::new(),
            semantic_graph: BTreeMap::new(),
            cache_hits: 0,
            cache_misses: 0,
            preserved_entries_on_revision_bump: 0,
        }
    }
}

impl WorkspaceEngineMemoV0 {
    pub(crate) fn sync_snapshot_with_hashes(
        &mut self,
        snapshot_nonce: u64,
        revision: IncrementalRevisionV0,
        file_hashes: &BTreeMap<String, u64>,
    ) {
        if self.cached_snapshot_nonce == snapshot_nonce && snapshot_nonce != 0 {
            return;
        }
        let Self {
            cached_snapshot_nonce,
            cached_revision,
            active_cancellation,
            content_hashes,
            style_summary,
            hover_candidates,
            diagnostics,
            consumer_check,
            preserved_entries_on_revision_bump,
            ..
        } = self;

        if *cached_snapshot_nonce != 0 && *cached_revision != revision {
            active_cancellation.cancel();
            let _ = std::mem::replace(
                active_cancellation,
                WorkspaceEngineCancellationTokenV0::new(),
            );
        }

        if !content_hashes.is_empty() {
            let mut retained_paths = 0u64;
            for (path, new_hash) in file_hashes {
                if BTreeMap::get(content_hashes, path) == Some(new_hash) {
                    let key = (path.clone(), *new_hash);
                    if style_summary.contains_key(&key) {
                        retained_paths = retained_paths.saturating_add(1);
                    }
                    if hover_candidates.contains_key(&key) {
                        retained_paths = retained_paths.saturating_add(1);
                    }
                    if consumer_check.contains_key(&key) {
                        retained_paths = retained_paths.saturating_add(1);
                    }
                }
            }
            let _ = diagnostics.len();
            let next_preserved = preserved_entries_on_revision_bump.saturating_add(retained_paths);
            let _ = std::mem::replace(preserved_entries_on_revision_bump, next_preserved);
        }
        let _ = std::mem::replace(cached_snapshot_nonce, snapshot_nonce);
        let _ = std::mem::replace(cached_revision, revision);
        let _ = std::mem::replace(content_hashes, file_hashes.clone());
    }

    pub(crate) fn insert_style_summary(
        &mut self,
        style_path: String,
        content_hash: u64,
        value: serde_json::Value,
    ) {
        let Self { style_summary, .. } = self;
        if style_summary.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES {
            style_summary.clear();
        }
        style_summary.insert((style_path, content_hash), value);
    }

    pub(crate) fn insert_hover_candidates(
        &mut self,
        style_path: String,
        content_hash: u64,
        value: serde_json::Value,
    ) {
        let Self {
            hover_candidates, ..
        } = self;
        if hover_candidates.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES {
            hover_candidates.clear();
        }
        hover_candidates.insert((style_path, content_hash), value);
    }

    pub(crate) fn insert_diagnostics(
        &mut self,
        style_path: String,
        workspace_digest: u64,
        value: OmenaSdkDiagnosticsResponseV0,
    ) {
        let Self { diagnostics, .. } = self;
        if diagnostics.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES {
            diagnostics.clear();
        }
        diagnostics.insert((style_path, workspace_digest), value);
    }

    pub(crate) fn insert_consumer_check(
        &mut self,
        style_path: String,
        content_hash: u64,
        value: serde_json::Value,
    ) {
        let Self { consumer_check, .. } = self;
        if consumer_check.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES {
            consumer_check.clear();
        }
        consumer_check.insert((style_path, content_hash), value);
    }

    pub(crate) fn insert_semantic_graph(
        &mut self,
        workspace_digest: u64,
        graph: Arc<omena_semantic::SemanticGraphV0>,
    ) {
        let Self { semantic_graph, .. } = self;
        if semantic_graph.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES {
            semantic_graph.clear();
        }
        semantic_graph.insert(workspace_digest, graph);
    }
}
