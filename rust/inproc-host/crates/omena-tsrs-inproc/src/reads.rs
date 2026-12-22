//! Revalidate only what tsrs consulted in this project. The overlay diff
//! handles current editor bytes. These are observations of the underlying
//! filesystem, including failed candidates and directory membership.
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    sync::{Arc, Mutex},
};
use tsrs_vfs::{Entries, FS, FileInfo};

#[derive(Default, Debug)]
pub(super) struct DiskReads {
    pub issues: super::issues::ProjectIssues,
    changed_during_read: bool,
    overlay_paths: BTreeSet<String>,
    pub files: BTreeMap<String, Option<Arc<str>>>,
    pub existence: BTreeMap<String, bool>,
    pub directories: BTreeMap<String, bool>,
    pub listings: BTreeMap<String, Entries>,
    pub aliases: BTreeMap<String, String>,
    pub paths: BTreeMap<String, String>,
    pub stats: BTreeMap<String, Option<FileInfo>>,
}

pub(super) type ProjectReads = Arc<Mutex<DiskReads>>;

// Keep the first observation. Re-reading different bytes during one
// computation is not repaired by seeing the original bytes again at the end.
macro_rules! observe {
    ($name:ident, $ty:ty) => {
        pub fn $name(&mut self, path: &str, value: $ty) {
            match self.$name.entry(path.to_owned()) {
                Entry::Vacant(slot) => {
                    slot.insert(value);
                }
                Entry::Occupied(slot) => self.changed_during_read |= *slot.get() != value,
            }
        }
    };
}

impl DiskReads {
    observe!(files, Option<Arc<str>>);
    observe!(existence, bool);
    observe!(directories, bool);
    observe!(listings, Entries);
    observe!(paths, String);
    observe!(stats, Option<FileInfo>);
    observe!(aliases, String);

    pub fn mark_overlay(&mut self, path: String) {
        self.overlay_paths.insert(path);
    }

    pub fn aliases_for(&self, doc: &str) -> impl Iterator<Item = &String> {
        self.aliases
            .iter()
            .filter(move |(_, real)| real.as_str() == doc)
            .map(|(p, _)| p)
    }
    pub fn observed(&self, path: &str) -> bool {
        self.files.contains_key(path)
            || self.existence.contains_key(path)
            || self.paths.contains_key(path)
            || self.stats.contains_key(path)
            || self.overlay_paths.contains(path)
    }

    pub fn affected_by(&self, path: &str) -> bool {
        if self.changed_during_read
            || self.observed(path)
            || self.aliases_for(path).next().is_some()
        {
            return true;
        }
        // A candidate absent at the last lookup can change the selected file.
        let mut cursor = std::path::Path::new(path).parent();
        while let Some(parent) = cursor {
            let Some(folder) = parent.to_str() else {
                return true;
            };
            if self.directories.get(folder) == Some(&false) {
                return true;
            }
            if let Some(listing) = self.listings.get(folder) {
                let Some(name) = std::path::Path::new(path)
                    .strip_prefix(parent)
                    .ok()
                    .and_then(|rest| rest.iter().next())
                    .and_then(|part| part.to_str())
                else {
                    return true;
                };
                if !listing
                    .files
                    .iter()
                    .chain(&listing.directories)
                    .any(|entry| entry == name)
                {
                    return true;
                }
                break;
            }
            cursor = parent.parent();
        }
        false
    }

    pub fn current(&self, disk: &dyn FS) -> bool {
        // Same size and mtime do not prove equal bytes. The bundled TypeScript
        // libraries sit above this VFS and never participate in disk checks.
        !self.changed_during_read
            && self
                .existence
                .iter()
                .all(|(p, v)| disk.file_exists(p) == *v)
            && self
                .directories
                .iter()
                .all(|(p, v)| disk.directory_exists(p) == *v)
            && self
                .listings
                .iter()
                .all(|(p, v)| disk.get_accessible_entries(p) == *v)
            && self
                .aliases
                .iter()
                .all(|(p, v)| super::aliases::destination(p) == *v)
            && self.paths.iter().all(|(p, v)| disk.realpath(p) == *v)
            && self.stats.iter().all(|(p, v)| disk.stat(p) == *v)
            && self
                .files
                .iter()
                .all(|(p, v)| disk.read_file(p).as_deref() == v.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replaced_then_restored_bytes_cannot_validate_a_mixed_result() {
        let mut reads = DiskReads::default();
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let disk = tsrs_vfs::osvfs::fs();
        let original = disk.read_file(file).map(Arc::from);
        reads.files(file, original.clone());
        assert!(reads.current(disk));
        reads.files(file, None);
        reads.files(file, original);
        assert!(!reads.current(disk));
    }
}
