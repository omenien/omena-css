//! Shared resident incremental workspace engine memo & cooperative cancellation
//! shared across `OmenaSdkWorkspaceV0`, `omena-lsp-server`, and `omenad`.

use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::{
    IncrementalRevisionV0, OmenaError, OmenaErrorClassV0, OmenaErrorContextV0,
    OmenaErrorRecoverabilityV0, OmenaErrorSeverityV0, OmenaSdkDiagnosticsResponseV0,
};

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

pub(crate) fn fnv64_source_content(content: &str) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x00000100000001b3;
    let mut hash = OFFSET;
    for byte in content.as_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
    }
    hash
}

/// Content-hash-keyed incremental resident cache that retains unchanged files'
/// derived summaries across workspace revisions instead of wiping the entire
/// workspace cache on every edit.
#[derive(Debug)]
pub(crate) struct WorkspaceEngineMemoV0 {
    pub(crate) cached_revision: IncrementalRevisionV0,
    pub(crate) active_cancellation: WorkspaceEngineCancellationTokenV0,
    pub(crate) content_hashes: BTreeMap<String, u64>,
    pub(crate) style_summary: BTreeMap<String, serde_json::Value>,
    pub(crate) hover_candidates: BTreeMap<String, serde_json::Value>,
    pub(crate) diagnostics: BTreeMap<String, OmenaSdkDiagnosticsResponseV0>,
    pub(crate) consumer_check: BTreeMap<String, serde_json::Value>,
    pub(crate) cache_hits: u64,
    pub(crate) cache_misses: u64,
    pub(crate) preserved_entries_on_revision_bump: u64,
}

impl Default for WorkspaceEngineMemoV0 {
    fn default() -> Self {
        Self {
            cached_revision: IncrementalRevisionV0 { value: 0 },
            active_cancellation: WorkspaceEngineCancellationTokenV0::new(),
            content_hashes: BTreeMap::new(),
            style_summary: BTreeMap::new(),
            hover_candidates: BTreeMap::new(),
            diagnostics: BTreeMap::new(),
            consumer_check: BTreeMap::new(),
            cache_hits: 0,
            cache_misses: 0,
            preserved_entries_on_revision_bump: 0,
        }
    }
}

impl WorkspaceEngineMemoV0 {
    pub(crate) fn sync_revision_with_sources(
        &mut self,
        revision: IncrementalRevisionV0,
        style_sources: &BTreeMap<String, String>,
    ) {
        if self.cached_revision == revision && !self.content_hashes.is_empty() {
            return;
        }
        let mut next_hashes = BTreeMap::new();
        for (path, source) in style_sources {
            next_hashes.insert(path.clone(), fnv64_source_content(source.as_str()));
        }
        let Self {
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

        if *cached_revision != revision {
            active_cancellation.cancel();
            let _ = std::mem::replace(
                active_cancellation,
                WorkspaceEngineCancellationTokenV0::new(),
            );
        }

        if !content_hashes.is_empty() {
            let mut retained_paths = 0u64;
            let retain_if_unchanged = |path: &String| -> bool {
                matches!(
                    (
                        BTreeMap::get(content_hashes, path),
                        BTreeMap::get(&next_hashes, path),
                    ),
                    (Some(old_hash), Some(new_hash)) if old_hash == new_hash
                )
            };
            style_summary.retain(|path, _| {
                let keep = retain_if_unchanged(path);
                if keep {
                    retained_paths = retained_paths.saturating_add(1);
                }
                keep
            });
            hover_candidates.retain(|path, _| {
                let keep = retain_if_unchanged(path);
                if keep {
                    retained_paths = retained_paths.saturating_add(1);
                }
                keep
            });
            diagnostics.retain(|path, _| {
                let keep = retain_if_unchanged(path);
                if keep {
                    retained_paths = retained_paths.saturating_add(1);
                }
                keep
            });
            consumer_check.retain(|path, _| {
                let keep = retain_if_unchanged(path);
                if keep {
                    retained_paths = retained_paths.saturating_add(1);
                }
                keep
            });
            let next_preserved = preserved_entries_on_revision_bump.saturating_add(retained_paths);
            let _ = std::mem::replace(preserved_entries_on_revision_bump, next_preserved);
        }
        let _ = std::mem::replace(cached_revision, revision);
        let _ = std::mem::replace(content_hashes, next_hashes);
    }

    pub(crate) fn insert_style_summary(&mut self, style_path: String, value: serde_json::Value) {
        let Self { style_summary, .. } = self;
        style_summary.insert(style_path, value);
    }

    pub(crate) fn insert_hover_candidates(&mut self, style_path: String, value: serde_json::Value) {
        let Self {
            hover_candidates, ..
        } = self;
        hover_candidates.insert(style_path, value);
    }

    pub(crate) fn insert_diagnostics(&mut self, key: String, value: OmenaSdkDiagnosticsResponseV0) {
        let Self { diagnostics, .. } = self;
        diagnostics.insert(key, value);
    }

    pub(crate) fn insert_consumer_check(&mut self, style_path: String, value: serde_json::Value) {
        let Self { consumer_check, .. } = self;
        consumer_check.insert(style_path, value);
    }
}
