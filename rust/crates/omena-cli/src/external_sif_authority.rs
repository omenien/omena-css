use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use omena_query::{
    OmenaQueryExternalSifInputV0, OmenaQueryStyleResolutionInputsV0, OmenaQueryStyleSourceInputV0,
    resolve_local_style_diagnostic_inputs,
    resolve_omena_query_bridge_external_sifs_for_style_sources,
};
use omena_sif::{
    compute_omena_sif_artifact_hash_v1, normalize_omena_sif_location_spelling_v1,
    read_omena_lock_json_v1, read_omena_sif_json_v1,
};

use crate::{
    dispatch::ParsedCliExternalSifArgumentsV0,
    io::read_source,
    lock::resolve_lock_relative_path,
    paths::{cli_path_to_file_uri, path_string},
};

/// The only CLI input shape that can request external-SIF artifact reads.
///
/// Paths enter this type at an explicit command boundary. Automated product
/// paths use [`Self::none`], so workspace discovery cannot silently become a
/// lock authority.
#[derive(Debug, Clone)]
pub(crate) struct CliExternalSifSelectionV0 {
    explicit_sif_paths: Vec<PathBuf>,
    explicit_lockfile: Option<PathBuf>,
}

impl CliExternalSifSelectionV0 {
    pub(crate) fn from_parsed_cli_arguments(arguments: ParsedCliExternalSifArgumentsV0) -> Self {
        let (explicit_sif_paths, explicit_lockfile) = arguments.into_parts();
        Self {
            explicit_sif_paths,
            explicit_lockfile,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_test_arguments(
        explicit_sif_paths: Vec<PathBuf>,
        explicit_lockfile: Option<PathBuf>,
    ) -> Self {
        Self {
            explicit_sif_paths,
            explicit_lockfile,
        }
    }

    pub(crate) const fn none() -> Self {
        Self {
            explicit_sif_paths: Vec::new(),
            explicit_lockfile: None,
        }
    }

    pub(crate) fn has_explicit_sif_paths(&self) -> bool {
        !self.explicit_sif_paths.is_empty()
    }

    pub(crate) fn without_lock_fallback(mut self) -> Self {
        self.explicit_lockfile = None;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CliExternalSifLockFailureModeV0 {
    Refuse,
    SurfaceDiagnostic,
}

#[derive(Debug, Clone)]
pub(crate) struct CliExternalSifLockErrorV0 {
    lockfile: PathBuf,
    message: String,
}

impl CliExternalSifLockErrorV0 {
    pub(crate) fn lockfile(&self) -> &Path {
        self.lockfile.as_path()
    }

    pub(crate) fn message(&self) -> &str {
        self.message.as_str()
    }
}

/// Opaque output from the sole CLI external-SIF authority boundary.
///
/// Callers receive only the already-reconciled sequence. They cannot append a
/// lock result ahead of local regeneration because the lock reader and the
/// owned vector both remain private to this module.
#[derive(Debug, Clone)]
pub(crate) struct CliExternalSifAuthorityResolutionV0 {
    external_sifs: Vec<OmenaQueryExternalSifInputV0>,
    pub(crate) selected_sources: Vec<OmenaQueryStyleSourceInputV0>,
    lock_error: Option<CliExternalSifLockErrorV0>,
}

impl CliExternalSifAuthorityResolutionV0 {
    pub(crate) fn external_sifs(&self) -> &[OmenaQueryExternalSifInputV0] {
        self.external_sifs.as_slice()
    }

    pub(crate) fn lock_error(&self) -> Option<&CliExternalSifLockErrorV0> {
        self.lock_error.as_ref()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum CliSifInputV0 {
    /// Editable documents own their bytes and the set of imports to traverse.
    CurrentDocuments,
    /// A bundle needs evidence for every regenerated dependency, including a
    /// file already supplied as a source. Local evidence precedes the lock.
    FileArtifacts,
}

/// Resolve every CLI external-SIF source with one fixed authority order:
/// explicit SIF artifacts, locally regenerated bridge artifacts, then the
/// explicitly selected lock as a fallback for still-uncovered URLs.
pub(crate) fn resolve_cli_external_sif_authority(
    selection: &CliExternalSifSelectionV0,
    workspace_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    input: CliSifInputV0,
    lock_failure_mode: CliExternalSifLockFailureModeV0,
) -> Result<CliExternalSifAuthorityResolutionV0, String> {
    let invocation_directory = std::env::current_dir()
        .map_err(|error| format!("failed to resolve the CLI invocation directory: {error}"))?;
    let explicit_sifs = read_explicit_external_sifs(selection.explicit_sif_paths.as_slice())?;
    let (regenerated, selected_sources) = match input {
        CliSifInputV0::CurrentDocuments => resolve_local_style_diagnostic_inputs(
            workspace_sources,
            &explicit_sifs,
            resolution_inputs,
        ),
        CliSifInputV0::FileArtifacts => (
            resolve_omena_query_bridge_external_sifs_for_style_sources(
                workspace_sources,
                &explicit_sifs,
                resolution_inputs,
            ),
            Vec::new(),
        ),
    };

    let (lock_sifs, lock_error) = match selection.explicit_lockfile.as_deref() {
        Some(lockfile) => match read_explicit_lock_external_sifs(lockfile) {
            Ok(lock_sifs) => (lock_sifs, None),
            Err(message) if lock_failure_mode == CliExternalSifLockFailureModeV0::Refuse => {
                return Err(message);
            }
            Err(message) => (
                Vec::new(),
                Some(CliExternalSifLockErrorV0 {
                    lockfile: lockfile.to_path_buf(),
                    message,
                }),
            ),
        },
        None => (Vec::new(), None),
    };

    let mut external_sifs = Vec::new();
    let mut covered = BTreeSet::new();
    for (candidates, multiple_instances) in [
        (explicit_sifs, false),
        (regenerated.external_sifs, true),
        (lock_sifs, false),
    ] {
        // A stronger authority shadows weaker tiers. Within regeneration
        // the same spelling can denote several admitted physical instances.
        let mut tier_coverage = BTreeSet::new();
        for candidate in candidates {
            let outer_url = candidate.canonical_url.clone();
            let resolved_url = candidate.sif.canonical_url.clone();
            let coverage_keys = [
                resolved_external_sif_coverage_key(
                    outer_url.as_str(),
                    invocation_directory.as_path(),
                ),
                resolved_external_sif_coverage_key(
                    resolved_url.as_str(),
                    invocation_directory.as_path(),
                ),
            ];
            if coverage_keys.iter().any(|key| covered.contains(key)) {
                continue;
            }
            if multiple_instances {
                tier_coverage.extend(coverage_keys);
            } else {
                covered.extend(coverage_keys);
            }
            external_sifs.push(candidate);
        }
        covered.extend(tier_coverage);
    }
    Ok(CliExternalSifAuthorityResolutionV0 {
        external_sifs,
        selected_sources,
        lock_error,
    })
}

/// Resolve existing local-file spellings to the identity used for precedence.
///
/// Every spelling first passes through the same `file://` and path-separator
/// normalization used by bundle matching. Absolute native paths and regular
/// files spelled relative to the captured CLI invocation directory are then
/// canonicalized. This collapses symlink, `.` and `..` spellings according to
/// the host filesystem. The candidate retains its authored URL bytes. Non-file
/// URI schemes, directories and spellings that do not resolve to an existing
/// regular file retain their normalized spelling as the precedence identity.
fn resolved_external_sif_coverage_key(canonical_url: &str, invocation_directory: &Path) -> String {
    let normalized_location = normalize_omena_sif_location_spelling_v1(canonical_url);
    let file_path = if normalized_location.contains("://") {
        None
    } else {
        let path = Path::new(normalized_location.as_str());
        Some(if path.is_absolute() {
            path.to_path_buf()
        } else {
            invocation_directory.join(path)
        })
    };
    file_path
        .and_then(|path| fs::canonicalize(path).ok())
        .filter(|path| path.is_file())
        .map(|path| {
            normalize_omena_sif_location_spelling_v1(cli_path_to_file_uri(path.as_path()).as_str())
        })
        .unwrap_or(normalized_location)
}

fn read_explicit_external_sifs(
    paths: &[PathBuf],
) -> Result<Vec<OmenaQueryExternalSifInputV0>, String> {
    paths
        .iter()
        .map(|path| {
            let sif_json = read_source(path)?;
            let sif = read_omena_sif_json_v1(&sif_json)
                .map_err(|error| format!("failed to parse SIF {}: {error}", path_string(path)))?;
            Ok(OmenaQueryExternalSifInputV0 {
                admitted_resolution_edges: Vec::new(),
                canonical_url: sif.canonical_url.clone(),
                sif,
            })
        })
        .collect()
}

fn read_explicit_lock_external_sifs(
    lockfile: &Path,
) -> Result<Vec<OmenaQueryExternalSifInputV0>, String> {
    let lockfile_source = read_source(lockfile)?;
    let lock = read_omena_lock_json_v1(&lockfile_source)
        .map_err(|error| format!("failed to parse {}: {error}", path_string(lockfile)))?;
    lock.entries
        .iter()
        .map(|entry| {
            let sif_path = resolve_lock_relative_path(lockfile, &entry.sif_path);
            let sif_json = read_source(&sif_path)?;
            let sif = read_omena_sif_json_v1(&sif_json).map_err(|error| {
                format!("failed to parse SIF {}: {error}", path_string(&sif_path))
            })?;
            if sif.canonical_url != entry.canonical_url {
                return Err(format!(
                    "lock entry {} points to SIF {} with canonicalUrl {}",
                    entry.canonical_url,
                    path_string(&sif_path),
                    sif.canonical_url
                ));
            }
            let actual_sif_hash = compute_omena_sif_artifact_hash_v1(&sif).map_err(|error| {
                format!("failed to hash SIF {}: {error}", path_string(&sif_path))
            })?;
            if actual_sif_hash != entry.sif_hash {
                return Err(format!(
                    "lock entry {} expected sifHash {}, but SIF {} hashes to {}",
                    entry.canonical_url,
                    entry.sif_hash.as_str(),
                    path_string(&sif_path),
                    actual_sif_hash.as_str()
                ));
            }
            Ok(OmenaQueryExternalSifInputV0 {
                admitted_resolution_edges: Vec::new(),
                canonical_url: entry.canonical_url.clone(),
                sif,
            })
        })
        .collect()
}
