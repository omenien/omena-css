//! Editor documents keep their original path. Resolve directory symlinks even
//! for a file which only exists in the editor. Never merge module identities
//! or change TypeScript's choice of config, importer or module specifier.
use super::{OverlayDocuments, normalize_overlay_key};
use std::{collections::BTreeMap, path::Path, sync::Arc};

pub(super) fn destination(path: &str) -> String {
    let p = Path::new(path);
    if !p.is_absolute() || path.starts_with("//") {
        return path.to_owned();
    }
    for candidate in p.ancestors() {
        if let Ok(real) = candidate.canonicalize()
            && let Ok(rest) = p.strip_prefix(candidate)
        {
            let resolved = if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
            let resolved = normalize_overlay_key(&resolved.to_string_lossy());
            #[cfg(windows)]
            let resolved = resolved.strip_prefix("//?/").unwrap_or(&resolved);
            return resolved.to_string();
        }
    }
    path.to_owned()
}

#[derive(Default)]
pub(super) struct EditorPaths {
    targets: BTreeMap<String, String>,
}
impl EditorPaths {
    pub fn observe(paths: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut targets = BTreeMap::new();
        for path in paths {
            let real = destination(&path);
            if let Some(other) = targets.insert(real, path.clone())
                && other != path
            {
                return Err("An editor file has multiple owners or aliases.".into());
            }
        }
        Ok(Self { targets })
    }
    pub fn current(&self) -> bool {
        self.targets
            .iter()
            .all(|(target, path)| destination(path) == *target)
    }
    pub fn view(&self, docs: &Arc<OverlayDocuments>) -> Arc<OverlayDocuments> {
        let mut result = Arc::clone(docs);
        for (real, owner) in &self.targets {
            if real != owner
                && let Some(entry) = docs.get(owner)
            {
                Arc::make_mut(&mut result).insert(real.clone(), entry.clone());
            }
        }
        result
    }
}
