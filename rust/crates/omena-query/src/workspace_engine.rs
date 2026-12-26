//! Shared resident incremental workspace engine memo & cooperative cancellation
//! shared across `OmenaSdkWorkspaceV0`, `omena-lsp-server`, and `omenad`.

use std::collections::{BTreeMap, BTreeSet};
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

/// Lifetime of immutable document products shared by a workspace's query
/// hosts. A handle conveys no right to publish, cancel or read a snapshot.
/// Text, effective dialect and path are always checked by the owner.
#[derive(Clone, Default)]
pub struct OmenaWorkspaceEngineV0(Arc<std::sync::Mutex<WorkspaceEngineMemoV0>>);

impl std::fmt::Debug for OmenaWorkspaceEngineV0 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OmenaWorkspaceEngineV0")
            .finish_non_exhaustive()
    }
}

impl PartialEq for OmenaWorkspaceEngineV0 {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for OmenaWorkspaceEngineV0 {}

impl OmenaWorkspaceEngineV0 {
    pub(crate) fn document(
        &self,
        nonce: u64,
        path: &str,
        hash: u64,
        source: &str,
        dialect: crate::OmenaParserStyleDialect,
    ) -> Arc<ResidentStyleV0> {
        // The memo lock covers interning only. Parsing and all derived
        // projections are initialized lazily outside it, including on workers.
        let mut retired = Vec::new();
        let result = match self.0.lock() {
            Ok(mut memo) => memo.document(nonce, path, hash, source, dialect, &mut retired),
            Err(_) => Arc::new(ResidentStyleV0::new(path, source, dialect)),
        };
        // Dropping a large CST must not stall unrelated cache hits.
        drop(retired);
        result
    }
    pub fn cache_hits(&self) -> u64 {
        self.0.lock().map_or(0, |m| m.cache_hits)
    }
    pub fn preserved_entry_count(&self) -> u64 {
        self.0
            .lock()
            .map_or(0, |m| m.preserved_entries_on_revision_bump)
    }
}

#[derive(Debug, Default)]
struct WorkspaceEngineMemoV0 {
    // FNV identifies a candidate, never an equal program. The key also
    // contains the original path. Verify the effective dialect on each hit.
    documents: BTreeMap<(String, u64), CachedStyle>,
    recency: BTreeSet<(u64, (String, u64))>,
    clock: u64,
    retained_bytes: usize,
    pub(crate) cache_hits: u64,
    pub(crate) preserved_entries_on_revision_bump: u64,
}

#[derive(Debug)]
struct CachedStyle {
    nonce: u64,
    touched: u64,
    document: Arc<ResidentStyleV0>,
}

impl WorkspaceEngineMemoV0 {
    fn retire(&mut self, key: &(String, u64), retired: &mut Vec<Arc<ResidentStyleV0>>) {
        if let Some(old) = self.documents.remove(key) {
            self.recency.remove(&(old.touched, key.clone()));
            self.retained_bytes -= key.0.len() + old.document.len();
            retired.push(old.document);
        }
    }
    pub(crate) fn document(
        &mut self,
        nonce: u64,
        path: &str,
        hash: u64,
        source: &str,
        dialect: crate::OmenaParserStyleDialect,
        retired: &mut Vec<Arc<ResidentStyleV0>>,
    ) -> Arc<ResidentStyleV0> {
        let key = (path.to_owned(), hash);
        self.clock = self.clock.wrapping_add(1);
        if let Some(item) = self.documents.get_mut(&key)
            && item.document.matches(source, dialect)
        {
            self.cache_hits = self.cache_hits.saturating_add(1);
            if item.nonce != nonce {
                self.preserved_entries_on_revision_bump =
                    self.preserved_entries_on_revision_bump.saturating_add(1);
                item.nonce = nonce;
            }
            self.recency.remove(&(item.touched, key.clone()));
            item.touched = self.clock;
            self.recency.insert((self.clock, key));
            return Arc::clone(&item.document);
        }
        let document = Arc::new(ResidentStyleV0::new(path, source, dialect));
        let bytes = path.len().saturating_add(source.len());
        if bytes <= MAX_RESIDENT_INPUT_BYTES {
            self.retire(&key, retired);
            // Keep the current text and one undo. Readers holding older
            // snapshots keep their Arc independently of this history.
            let versions = self
                .documents
                .range((key.0.clone(), 0)..=(key.0.clone(), u64::MAX));
            if versions.clone().nth(1).is_some()
                && let Some((victim, _)) = versions.min_by_key(|(_, v)| v.touched)
            {
                self.retire(&victim.clone(), retired);
            }
            while self.documents.len() >= MAX_CONTENT_ADDRESSED_MEMO_ENTRIES
                || self.retained_bytes.saturating_add(bytes) > MAX_RESIDENT_INPUT_BYTES
            {
                let Some((_, victim)) = self.recency.first().cloned() else {
                    break;
                };
                self.retire(&victim, retired);
            }
            self.recency.insert((self.clock, key.clone()));
            self.documents.insert(
                key,
                CachedStyle {
                    nonce,
                    touched: self.clock,
                    document: Arc::clone(&document),
                },
            );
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
        let a = memo.document(
            1,
            path,
            7,
            ".aa{}",
            crate::OmenaParserStyleDialect::Css,
            &mut Vec::new(),
        );
        let b = memo.document(
            2,
            path,
            7,
            ".bb{}",
            crate::OmenaParserStyleDialect::Css,
            &mut Vec::new(),
        );
        let again = memo.document(
            3,
            path,
            7,
            ".bb{}",
            crate::OmenaParserStyleDialect::Css,
            &mut Vec::new(),
        );
        assert_eq!(a.summary().selector_names, ["aa"]);
        assert_eq!(b.summary().selector_names, ["bb"]);
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(Arc::ptr_eq(&b, &again));
        assert_eq!(memo.retained_bytes, path.len() + 5);
        assert_eq!(memo.cache_hits, 1);
        assert_eq!(memo.preserved_entries_on_revision_bump, 1);
    }

    #[test]
    fn history_is_bounded_by_path_and_total_capacity_without_clearing_hot_entries()
    -> Result<(), String> {
        let engine = OmenaWorkspaceEngineV0::default();
        let get = |path: &str, text: &str| {
            engine.document(
                0,
                path,
                fnv64_source_content(text),
                text,
                crate::OmenaParserStyleDialect::Css,
            )
        };
        let pinned = get("edits.css", ".first{}");
        for n in 0..20 {
            let _ = get("edits.css", &format!(".a{n}{{}}"));
        }
        assert_eq!(pinned.summary().selector_names, ["first"]);
        let recent = get("edits.css", ".a18{}");
        let _ = get("edits.css", ".final{}");
        assert!(Arc::ptr_eq(&recent, &get("edits.css", ".a18{}")));
        assert_eq!(
            engine.0.lock().map_err(|e| e.to_string())?.documents.len(),
            2
        );
        for n in 0..MAX_CONTENT_ADDRESSED_MEMO_ENTRIES {
            let _ = get(&format!("{n}.css"), ".test{}");
            if n % 128 == 0 {
                let _ = get("edits.css", ".a18{}");
            }
        }
        assert!(Arc::ptr_eq(&recent, &get("edits.css", ".a18{}")));
        let cache = engine.0.lock().map_err(|e| e.to_string())?;
        assert_eq!(cache.documents.len(), MAX_CONTENT_ADDRESSED_MEMO_ENTRIES);
        assert_eq!(cache.documents.len(), cache.recency.len());
        assert_eq!(
            cache.retained_bytes,
            cache
                .documents
                .iter()
                .map(|((path, _), x)| path.len() + x.document.len())
                .sum::<usize>()
        );
        Ok(())
    }
}
