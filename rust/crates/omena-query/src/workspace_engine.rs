//! Shared resident incremental workspace engine memo & cooperative cancellation
//! shared across `OmenaSdkWorkspaceV0`, `omena-lsp-server`, and `omenad`.

use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use crate::{
    OmenaError, OmenaErrorClassV0, OmenaErrorContextV0, OmenaErrorRecoverabilityV0,
    OmenaErrorSeverityV0, style::ResidentStyleV0,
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

// Bound the historical input set by count and bytes. A single large document
// remains usable by its caller without retaining it in the shared history.
const MAX_RESIDENT_INPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct WorkspaceEngineMemoV0 {
    // FNV identifies a candidate, never an equal program. The key also
    // contains the original path. Verify the effective dialect on each hit.
    documents: BTreeMap<(String, u64), (u64, Arc<ResidentStyleV0>)>,
    retained_bytes: usize,
    pub(crate) cache_hits: u64,
    pub(crate) preserved_entries_on_revision_bump: u64,
}

impl WorkspaceEngineMemoV0 {
    pub(crate) fn document(
        &mut self,
        nonce: u64,
        path: &str,
        hash: u64,
        source: &str,
        dialect: crate::OmenaParserStyleDialect,
    ) -> Arc<ResidentStyleV0> {
        let key = (path.to_owned(), hash);
        if let Some((previous, candidate)) = self.documents.get_mut(&key)
            && candidate.matches(source, dialect)
        {
            self.cache_hits = self.cache_hits.saturating_add(1);
            if *previous != nonce {
                self.preserved_entries_on_revision_bump =
                    self.preserved_entries_on_revision_bump.saturating_add(1);
                *previous = nonce;
            }
            return Arc::clone(candidate);
        }
        let document = Arc::new(ResidentStyleV0::new(path, source, dialect));
        let bytes = path.len().saturating_add(source.len());
        if bytes <= MAX_RESIDENT_INPUT_BYTES {
            if self.documents.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES
                || self.retained_bytes.saturating_add(bytes) > MAX_RESIDENT_INPUT_BYTES
            {
                self.documents.clear();
                self.retained_bytes = 0;
            }
            if let Some((_, old)) = self.documents.insert(key, (nonce, Arc::clone(&document))) {
                self.retained_bytes = self.retained_bytes.saturating_sub(path.len() + old.len());
            }
            self.retained_bytes += bytes;
        }
        document
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_fast_hash_and_equal_length_do_not_exchange_input_or_results() {
        let mut memo = WorkspaceEngineMemoV0::default();
        let path = "card.module.css";
        let a = memo.document(1, path, 7, ".aa{}", crate::OmenaParserStyleDialect::Css);
        let b = memo.document(2, path, 7, ".bb{}", crate::OmenaParserStyleDialect::Css);
        let again = memo.document(3, path, 7, ".bb{}", crate::OmenaParserStyleDialect::Css);
        assert_eq!(a.summary().selector_names, ["aa"]);
        assert_eq!(b.summary().selector_names, ["bb"]);
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(Arc::ptr_eq(&b, &again));
        assert_eq!(memo.retained_bytes, path.len() + 5);
        assert_eq!(memo.cache_hits, 1);
        assert_eq!(memo.preserved_entries_on_revision_bump, 1);
    }
}
