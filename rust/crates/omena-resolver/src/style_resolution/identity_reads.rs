//! Filesystem observations behind an in-graph identity decision. A process
//! invalidation means "check these again", not "the workspace changed".
//! Record hits as well as misses, even when another query primed the cache.
use super::*;
use std::cell::Cell;

thread_local! {
    static CURRENT: Cell<Option<IdentityReads>> = const { Cell::new(None) };
}

// Bound retained history across edits. Overflow only disables reuse across
// an invalidation. The next epoch starts with an empty witness.
const MAX_READS: usize = 65_536;

#[derive(Debug, Default)]
pub struct IdentityReads {
    canonical: BTreeMap<PathBuf, Option<String>>,
    links: BTreeMap<PathBuf, Option<PathBuf>>,
    incomplete: bool,
}

impl IdentityReads {
    /// Evaluate a synchronous workspace query, accumulating dependencies
    /// across incremental commits. A green Salsa child won't re-read them.
    pub fn observe<T>(&mut self, query: impl FnOnce() -> T) -> T {
        let previous = CURRENT.replace(Some(std::mem::take(self)));
        let mut reset = Reset {
            reads: self,
            previous,
            finished: false,
        };
        let output = query();
        reset.finished = true;
        output
    }

    pub fn unchanged(&self) -> bool {
        !self.incomplete
            && self.canonical.iter().all(|(path, value)| {
                canonicalize_omena_resolver_style_identity_existing_path(path) == *value
            })
            && self
                .links
                .iter()
                .all(|(path, value)| read_link_omena_resolver_style_identity_path(path) == *value)
    }
}

struct Reset<'a> {
    reads: &'a mut IdentityReads,
    previous: Option<IdentityReads>,
    finished: bool,
}

impl Drop for Reset<'_> {
    fn drop(&mut self) {
        // Unwinding and nested scopes cannot silently forget a dependency.
        if let Some(outer) = &mut self.previous {
            outer.incomplete = true;
        }
        *self.reads = CURRENT.replace(self.previous.take()).unwrap_or_default();
        self.reads.incomplete |= !self.finished;
    }
}

fn record(read: impl FnOnce(&mut IdentityReads) -> bool) {
    let Some(mut reads) = CURRENT.take() else {
        return;
    };
    if !reads.incomplete {
        reads.incomplete =
            reads.canonical.len() + reads.links.len() >= MAX_READS || !read(&mut reads);
    }
    CURRENT.set(Some(reads));
}

fn consistent<T: Eq + Clone>(
    entries: &mut BTreeMap<PathBuf, Option<T>>,
    path: &Path,
    value: &Option<T>,
) -> bool {
    if let Some(first) = entries.get(path) {
        first == value
    } else {
        entries.insert(path.to_owned(), value.clone());
        true
    }
}

pub(super) fn canonical(path: &Path, value: &Option<String>) {
    record(|reads| consistent(&mut reads.canonical, path, value));
}

pub(super) fn link(path: &Path, value: &Option<PathBuf>) {
    record(|reads| consistent(&mut reads.links, path, value));
}
