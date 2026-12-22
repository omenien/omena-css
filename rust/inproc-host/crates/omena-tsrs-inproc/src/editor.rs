//! Ownership is explicit. Readers in different workspaces may share one
//! producer's documents, but a partial update cannot close a peer's files.
use super::{
    OverlayDocumentEntry, TsrsInProcessTypeFactOracleV0, fnv64_overlay_content,
    normalize_overlay_key,
};
use omena_tsgo_client::TypeFactDocumentOverlayV0;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    path::{Component, Path},
    sync::{Arc, atomic::Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayMode {
    Complete,
    Delta,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OverlayUpdate {
    pub owner: String,
    pub mode: OverlayMode,
    pub base_revision: u64,
    #[serde(default)]
    pub closed_paths: Vec<String>,
}

#[derive(Default)]
pub(super) struct DocumentOwner {
    revision: u64,
    paths: BTreeSet<String>,
}

fn admitted(path: &str) -> Result<String, String> {
    let p = Path::new(path);
    if !p.is_absolute()
        || p.components()
            .any(|part| matches!(part, Component::ParentDir))
        || path.contains('\0')
    {
        return Err("Editor file paths must be absolute and normalized.".to_string());
    }
    let normalized = normalize_overlay_key(path);
    if normalized
        != normalize_overlay_key(
            &p.components()
                .collect::<std::path::PathBuf>()
                .to_string_lossy(),
        )
    {
        return Err("Editor file path contains ambiguous components.".to_string());
    }
    Ok(normalized)
}

impl TsrsInProcessTypeFactOracleV0 {
    pub fn apply_overlay_update(
        &mut self,
        revision: u64,
        update: OverlayUpdate,
        documents: &[TypeFactDocumentOverlayV0],
    ) -> Result<(), String> {
        if self.owners.is_empty() && !self.overlays.read().is_ok_and(|d| d.is_empty()) {
            return Err(
                "Release the previous global document set before opening scoped overlays.".into(),
            );
        }
        if update.owner.trim().is_empty()
            || revision > 9_007_199_254_740_991
            || revision <= update.base_revision
            || self.owners.get(&update.owner).map_or(0, |o| o.revision) != update.base_revision
        {
            return Err("Missing owner, stale revision or incorrect overlay base.".into());
        }
        if update.mode == OverlayMode::Delta && !self.owners.contains_key(&update.owner) {
            return Err("An editor owner must begin with a complete update.".into());
        }
        if update.mode == OverlayMode::Complete && !update.closed_paths.is_empty() {
            return Err("A complete update closes by omission only.".into());
        }
        let mut changed = BTreeSet::new();
        let mut closed = BTreeSet::new();
        for doc in documents {
            let key = admitted(&doc.file_path)?;
            if self
                .owners
                .iter()
                .any(|(id, owner)| id != &update.owner && owner.paths.contains(&key))
                || !changed.insert(key)
            {
                return Err("Ambiguous document ownership or duplicate update.".into());
            }
        }
        for path in &update.closed_paths {
            let key = admitted(path)?;
            if changed.contains(&key)
                || !self
                    .owners
                    .get(&update.owner)
                    .is_some_and(|o| o.paths.contains(&key))
                || !closed.insert(key)
            {
                return Err("A close must name exactly one live document of its owner.".into());
            }
        }
        // Reject alias conflicts before advancing an owner or changing any text.
        super::aliases::EditorPaths::observe(
            self.owners
                .iter()
                .filter(|(name, _)| *name != &update.owner || update.mode == OverlayMode::Delta)
                .flat_map(|(_, o)| o.paths.iter())
                .filter(|path| !closed.contains(*path))
                .chain(changed.iter())
                .cloned(),
        )?;
        let owner = self.owners.entry(update.owner).or_default();
        if update.mode == OverlayMode::Complete {
            closed.extend(owner.paths.difference(&changed).cloned());
            owner.paths = changed;
        } else {
            owner.paths.retain(|p| !closed.contains(p));
            owner.paths.extend(changed);
        }
        owner.revision = revision;
        self.install_documents(documents, Some(&closed));
        Ok(())
    }

    pub fn release_overlay_owner(&mut self, name: &str, revision: u64) -> Result<(), String> {
        if self.owners.get(name).is_none_or(|s| s.revision != revision) {
            return Err("Cannot release a missing or superseded overlay owner.".into());
        }
        if let Some(owner) = self.owners.remove(name) {
            self.install_documents(&[], Some(&owner.paths));
        }
        Ok(())
    }

    pub fn has_overlay_owners(&self) -> bool {
        !self.owners.is_empty()
    }

    pub(super) fn install_documents(
        &mut self,
        overlays: &[TypeFactDocumentOverlayV0],
        closed: Option<&BTreeSet<String>>,
    ) {
        let mut current = self.overlays.write().unwrap_or_else(|err| err.into_inner());
        let mut seen = BTreeSet::new();
        for overlay in overlays {
            let path = normalize_overlay_key(&overlay.file_path);
            let hash = fnv64_overlay_content(&overlay.content);
            let unchanged = current.get(&path).is_some_and(|entry| {
                entry.content_hash == hash && entry.content.as_ref() == overlay.content
            });
            if !unchanged {
                self.overlay_allocation_count
                    .fetch_add(1, Ordering::Relaxed);
                Arc::make_mut(&mut current).insert(
                    path.clone(),
                    OverlayDocumentEntry {
                        content_hash: hash,
                        content: Arc::from(overlay.content.as_str()),
                    },
                );
            }
            seen.insert(path);
        }
        if let Some(closed) = closed {
            for path in closed {
                if current.contains_key(path) {
                    Arc::make_mut(&mut current).remove(path);
                }
            }
        } else if seen.len() != current.len() {
            Arc::make_mut(&mut current).retain(|key, _| seen.contains(key));
        }
    }
}
