use crate::LspShellState;
use crate::cache_limits::{
    DEFAULT_PERSISTENT_CACHE_LIMITS, PersistentCacheLimitsV0, ensure_cache_root_attribution,
    read_cache_shard_with_limits, write_cache_shard_atomically_with_limits,
};
use crate::protocol::file_uri_to_path;
use omena_sif::{compute_omena_sif_leaf_hash_v1, write_omena_canonical_json_bytes_v1};
use omena_tsgo_client::{
    TSGO_SPAN_TYPE_FACT_REASON_VOCABULARY_V0, TsgoResolvedTypeV0, TsgoSpanTypeFactResultEntryV0,
    TsgoTypeFactResultEntryV0,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const SOURCE_TYPE_FACT_SIDECAR_PRODUCT: &str = "omena-lsp-server.source-type-fact-sidecar";
const SOURCE_TYPE_FACT_SIDECAR_DIR: &str = "source-type-fact-cache-v1";
const SOURCE_TYPE_FACT_SIDECAR_LIMITS: PersistentCacheLimitsV0 = DEFAULT_PERSISTENT_CACHE_LIMITS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceTypeFactSidecarFreshnessV0 {
    pub(crate) environment_fingerprint: String,
    pub(crate) tsgo_binary_fingerprint: String,
    pub(crate) collection_provenance: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceTypeFactSidecarRefusalReasonV0 {
    Environment,
    Binary,
    Digest,
    Schema,
}

impl SourceTypeFactSidecarRefusalReasonV0 {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Binary => "binary",
            Self::Digest => "digest",
            Self::Schema => "schema",
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceTypeFactSidecarLoadV0 {
    Miss,
    Refused(SourceTypeFactSidecarRefusalReasonV0),
    Hit(Vec<TsgoTypeFactResultEntryV0>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceTypeFactSidecarLoadWithSpanV0 {
    Miss,
    Refused(SourceTypeFactSidecarRefusalReasonV0),
    Hit {
        entries: Vec<TsgoTypeFactResultEntryV0>,
        span_entries: Option<(String, Vec<TsgoSpanTypeFactResultEntryV0>)>,
    },
}

#[cfg(test)]
pub(crate) fn load_source_type_fact_sidecar_with_freshness(
    state: &LspShellState,
    workspace_folder_uri: Option<&str>,
    document_uri: &str,
    key: &str,
    freshness: &SourceTypeFactSidecarFreshnessV0,
) -> SourceTypeFactSidecarLoadV0 {
    match load_source_type_fact_sidecar_with_span_entries(
        state,
        workspace_folder_uri,
        document_uri,
        key,
        freshness,
    ) {
        SourceTypeFactSidecarLoadWithSpanV0::Miss => SourceTypeFactSidecarLoadV0::Miss,
        SourceTypeFactSidecarLoadWithSpanV0::Refused(reason) => {
            SourceTypeFactSidecarLoadV0::Refused(reason)
        }
        SourceTypeFactSidecarLoadWithSpanV0::Hit { entries, .. } => {
            SourceTypeFactSidecarLoadV0::Hit(entries)
        }
    }
}

pub(crate) fn load_source_type_fact_sidecar_with_span_entries(
    state: &LspShellState,
    workspace_folder_uri: Option<&str>,
    document_uri: &str,
    key: &str,
    freshness: &SourceTypeFactSidecarFreshnessV0,
) -> SourceTypeFactSidecarLoadWithSpanV0 {
    let Some(path) = source_type_fact_sidecar_path(state, workspace_folder_uri, document_uri)
    else {
        return SourceTypeFactSidecarLoadWithSpanV0::Miss;
    };
    let Some(bytes) = read_source_type_fact_shard(path.as_path(), &SOURCE_TYPE_FACT_SIDECAR_LIMITS)
    else {
        return SourceTypeFactSidecarLoadWithSpanV0::Miss;
    };
    let Ok(shard) = serde_json::from_slice::<Value>(bytes.as_slice()) else {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Schema,
        );
    };
    if shard.pointer("/schemaVersion").and_then(Value::as_str) != Some("1")
        || shard.pointer("/product").and_then(Value::as_str)
            != Some(SOURCE_TYPE_FACT_SIDECAR_PRODUCT)
        || shard.pointer("/workspaceFolderUri").and_then(Value::as_str) != workspace_folder_uri
    {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Schema,
        );
    }
    if shard
        .pointer("/environmentFingerprint")
        .and_then(Value::as_str)
        != Some(freshness.environment_fingerprint.as_str())
    {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Environment,
        );
    }
    if shard
        .pointer("/tsgoBinaryFingerprint")
        .and_then(Value::as_str)
        != Some(freshness.tsgo_binary_fingerprint.as_str())
    {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Binary,
        );
    }
    if shard.pointer("/key").and_then(Value::as_str) != Some(key) {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Digest,
        );
    }
    let Some(payload) = shard.pointer("/payload") else {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Schema,
        );
    };
    let Some(payload_digest) = source_type_fact_sidecar_digest(payload) else {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Digest,
        );
    };
    if shard.pointer("/payloadDigest").and_then(Value::as_str) != Some(payload_digest.as_str()) {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Digest,
        );
    }
    let Some(entries) = source_type_fact_entries_from_payload(payload) else {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Schema,
        );
    };
    let Some(span_entries) = source_type_fact_span_entries_from_payload(payload) else {
        return SourceTypeFactSidecarLoadWithSpanV0::Refused(
            SourceTypeFactSidecarRefusalReasonV0::Schema,
        );
    };
    SourceTypeFactSidecarLoadWithSpanV0::Hit {
        entries,
        span_entries,
    }
}

#[cfg(test)]
pub(crate) fn store_source_type_fact_sidecar_with_freshness(
    state: &LspShellState,
    workspace_folder_uri: Option<&str>,
    document_uri: &str,
    key: &str,
    entries: &[TsgoTypeFactResultEntryV0],
    freshness: &SourceTypeFactSidecarFreshnessV0,
) -> bool {
    store_source_type_fact_sidecar_with_span_entries(
        state,
        workspace_folder_uri,
        document_uri,
        key,
        entries,
        None,
        freshness,
    )
}

pub(crate) fn store_source_type_fact_sidecar_with_span_entries(
    state: &LspShellState,
    workspace_folder_uri: Option<&str>,
    document_uri: &str,
    key: &str,
    entries: &[TsgoTypeFactResultEntryV0],
    span_entries: Option<(&str, &[TsgoSpanTypeFactResultEntryV0])>,
    freshness: &SourceTypeFactSidecarFreshnessV0,
) -> bool {
    let Some(path) = source_type_fact_sidecar_path(state, workspace_folder_uri, document_uri)
    else {
        return false;
    };
    let payload = match span_entries {
        Some((span_digest, span_rows)) => json!({
            "entries": entries,
            "entryCount": entries.len(),
            "spanTargetsDigest": span_digest,
            "spanEntries": span_rows,
            "spanEntryCount": span_rows.len(),
        }),
        None => json!({
            "entries": entries,
            "entryCount": entries.len(),
        }),
    };
    let Some(payload_digest) = source_type_fact_sidecar_digest(&payload) else {
        return false;
    };
    let shard = json!({
        "schemaVersion": "1",
        "product": SOURCE_TYPE_FACT_SIDECAR_PRODUCT,
        "key": key,
        "workspaceFolderUri": workspace_folder_uri,
        "environmentFingerprint": freshness.environment_fingerprint,
        "tsgoBinaryFingerprint": freshness.tsgo_binary_fingerprint,
        "collectionProvenance": freshness.collection_provenance,
        "payloadDigest": payload_digest,
        "payload": payload,
    });
    let Ok(bytes) = write_omena_canonical_json_bytes_v1(&shard) else {
        return false;
    };
    if write_source_type_fact_shard(
        path.as_path(),
        bytes.as_slice(),
        &SOURCE_TYPE_FACT_SIDECAR_LIMITS,
    ) {
        if let Some(dir) = path.parent() {
            crate::disk_cache::ensure_omena_cache_root_markers(dir);
            ensure_cache_root_attribution(dir, workspace_folder_uri.unwrap_or(document_uri));
        }
        return true;
    }
    false
}

fn read_source_type_fact_shard(path: &Path, limits: &PersistentCacheLimitsV0) -> Option<Vec<u8>> {
    read_cache_shard_with_limits(path, limits)
}

fn write_source_type_fact_shard(
    path: &Path,
    bytes: &[u8],
    limits: &PersistentCacheLimitsV0,
) -> bool {
    write_cache_shard_atomically_with_limits(path, bytes, limits)
}

fn source_type_fact_sidecar_path(
    state: &LspShellState,
    workspace_folder_uri: Option<&str>,
    document_uri: &str,
) -> Option<PathBuf> {
    let workspace_folder_uri = workspace_folder_uri?;
    let root = file_uri_to_path(workspace_folder_uri)?;
    if !state
        .workspace_runtime_registry
        .folder_snapshots()
        .iter()
        .any(|folder| folder.uri == workspace_folder_uri)
    {
        return None;
    }
    // Stable address (identity, never content): one file per document,
    // overwritten in place; the content key is a load-verified shard field.
    let address = crate::disk_cache::stable_cache_shard_address(
        SOURCE_TYPE_FACT_SIDECAR_PRODUCT,
        &[workspace_folder_uri, document_uri],
    )?;
    let hex = address.strip_prefix("blake3:")?.to_string();
    if hex.is_empty() || !hex.chars().all(|character| character.is_ascii_hexdigit()) {
        return None;
    }
    crate::cache_root::resolved_workspace_cache_dir(
        &state.resolution.cache_storage,
        workspace_folder_uri,
        root.as_path(),
        SOURCE_TYPE_FACT_SIDECAR_DIR,
    )
    .map(|dir| dir.join(format!("{hex}.json")))
}

fn source_type_fact_sidecar_digest(value: &Value) -> Option<String> {
    let bytes = write_omena_canonical_json_bytes_v1(value).ok()?;
    Some(
        compute_omena_sif_leaf_hash_v1(bytes.as_slice())
            .as_str()
            .to_string(),
    )
}

fn source_type_fact_entries_from_payload(
    payload: &Value,
) -> Option<Vec<TsgoTypeFactResultEntryV0>> {
    let entries = payload
        .get("entries")?
        .as_array()?
        .iter()
        .map(source_type_fact_entry_from_value)
        .collect::<Option<Vec<_>>>()?;
    let entry_count = payload.get("entryCount")?.as_u64()? as usize;
    if entry_count != entries.len() {
        return None;
    }
    Some(entries)
}

fn source_type_fact_span_entries_from_payload(
    payload: &Value,
) -> Option<Option<(String, Vec<TsgoSpanTypeFactResultEntryV0>)>> {
    let has_any = payload.get("spanTargetsDigest").is_some()
        || payload.get("spanEntries").is_some()
        || payload.get("spanEntryCount").is_some();
    if !has_any {
        return Some(None);
    }
    let digest = payload.get("spanTargetsDigest")?.as_str()?.to_string();
    let entries = payload
        .get("spanEntries")?
        .as_array()?
        .iter()
        .map(source_type_fact_span_entry_from_value)
        .collect::<Option<Vec<_>>>()?;
    let entry_count = payload.get("spanEntryCount")?.as_u64()? as usize;
    if entry_count != entries.len() {
        return None;
    }
    Some(Some((digest, entries)))
}

fn source_type_fact_span_entry_from_value(value: &Value) -> Option<TsgoSpanTypeFactResultEntryV0> {
    let file_path = value.get("filePath")?.as_str()?.to_string();
    let expression_id = value.get("expressionId")?.as_str()?.to_string();
    let reason_raw = value.get("reason")?.as_str()?;
    let reason = TSGO_SPAN_TYPE_FACT_REASON_VOCABULARY_V0
        .iter()
        .copied()
        .find(|&candidate| candidate == reason_raw)?;
    let span_exact = value.get("spanExact")?.as_bool()?;
    let non_nullish_member_count = value.get("nonNullishMemberCount")?.as_u64()? as usize;
    let resolved_member_count = value.get("resolvedMemberCount")?.as_u64()? as usize;
    match value.get("outcome")?.as_str()? {
        "resolved" => {
            if !span_exact || non_nullish_member_count != resolved_member_count {
                return None;
            }
            let resolved_type =
                source_type_fact_resolved_type_from_value(value.get("resolvedType")?)?;
            Some(TsgoSpanTypeFactResultEntryV0::resolved(
                file_path,
                expression_id,
                reason,
                non_nullish_member_count,
                resolved_type,
            ))
        }
        "refused" => Some(TsgoSpanTypeFactResultEntryV0::refused(
            file_path,
            expression_id,
            reason,
            span_exact,
            non_nullish_member_count,
            resolved_member_count,
        )),
        _ => None,
    }
}

fn source_type_fact_entry_from_value(value: &Value) -> Option<TsgoTypeFactResultEntryV0> {
    Some(TsgoTypeFactResultEntryV0 {
        file_path: value.get("filePath")?.as_str()?.to_string(),
        expression_id: value.get("expressionId")?.as_str()?.to_string(),
        resolved_type: source_type_fact_resolved_type_from_value(value.get("resolvedType")?)?,
    })
}

fn source_type_fact_resolved_type_from_value(value: &Value) -> Option<TsgoResolvedTypeV0> {
    let kind = match value.get("kind")?.as_str()? {
        "union" => "union",
        "unresolvable" => "unresolvable",
        _ => return None,
    };
    let values = value
        .get("values")?
        .as_array()?
        .iter()
        .map(|value| value.as_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    Some(TsgoResolvedTypeV0 { kind, values })
}

#[cfg(test)]
pub(crate) fn source_type_fact_sidecar_file_path_for_test(
    state: &LspShellState,
    workspace_folder_uri: Option<&str>,
    document_uri: &str,
) -> Option<PathBuf> {
    source_type_fact_sidecar_path(state, workspace_folder_uri, document_uri)
}

#[cfg(test)]
mod cache_limit_tests {
    use super::*;
    use crate::protocol::path_to_file_uri;

    #[test]
    fn source_type_fact_store_enforces_reachable_count_byte_and_shard_limits() {
        let root = std::env::temp_dir().join(format!(
            "omena-source-type-fact-store-limits-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(root.as_path());
        assert!(std::fs::create_dir_all(root.join("src")).is_ok());
        let workspace_uri = path_to_file_uri(root.as_path());
        let mut state = LspShellState::default();
        let editor_workspace_storage = root.join("editor-storage").join("workspace");
        state.resolution.cache_storage = crate::cache_root::LspCacheStorageConfigV0 {
            initialization_global_storage: Some(root.join("editor-storage").join("global")),
            initialization_workspace_storage: Some(editor_workspace_storage.clone()),
            location: crate::cache_root::CacheLocationV0::Editor,
            ..crate::cache_root::LspCacheStorageConfigV0::default()
        };
        state
            .workspace_runtime_registry
            .insert(workspace_uri.clone(), workspace_uri.clone());
        let freshness = SourceTypeFactSidecarFreshnessV0 {
            environment_fingerprint: "environment:fixture".to_string(),
            tsgo_binary_fingerprint: "binary:fixture".to_string(),
            collection_provenance: json!({"fixture": true}),
        };
        let default_document_uri = path_to_file_uri(root.join("src/default-limit.tsx").as_path());
        let default_path = source_type_fact_sidecar_path(
            &state,
            Some(workspace_uri.as_str()),
            default_document_uri.as_str(),
        );
        assert!(default_path.is_some(), "source-type-fact default path");
        let Some(default_path) = default_path else {
            return;
        };
        assert!(
            default_path.starts_with(editor_workspace_storage.as_path()),
            "source-type-fact production cap exercise must use the resolved editor root"
        );
        if let Some(parent) = default_path.parent() {
            assert!(std::fs::create_dir_all(parent).is_ok());
        }
        let oversized_key = "x".repeat(
            usize::try_from(SOURCE_TYPE_FACT_SIDECAR_LIMITS.max_shard_bytes)
                .unwrap_or(8 * 1024 * 1024)
                + 1,
        );
        assert!(
            !store_source_type_fact_sidecar_with_freshness(
                &state,
                Some(workspace_uri.as_str()),
                default_document_uri.as_str(),
                oversized_key.as_str(),
                &[],
                &freshness,
            ),
            "source-type-fact default max-shard constant must refuse the real store"
        );
        assert!(!default_path.exists());
        let cache_dir = default_path.parent();
        assert!(cache_dir.is_some(), "source-type-fact default cache dir");
        if let Some(cache_dir) = cache_dir {
            crate::cache_limits::assert_production_store_enforces_default_count_and_total(
                "source-type-fact-sidecar",
                cache_dir,
                default_path.as_path(),
                || {
                    let _ = store_source_type_fact_sidecar_with_freshness(
                        &state,
                        Some(workspace_uri.as_str()),
                        default_document_uri.as_str(),
                        "blake3:default-cap-fixture",
                        &[],
                        &freshness,
                    );
                },
            );
        }

        crate::cache_limits::assert_real_cache_store_enforces_reachable_limits(
            "source-type-fact-sidecar",
            write_source_type_fact_shard,
            read_source_type_fact_shard,
        );
        eprintln!(
            "storeEntryCaps cache=source-type-fact-sidecar resolvedEditorRoot=true defaultCount=true defaultTotalBytes=true defaultMaxShardRefused=true lowLevelCount=true lowLevelTotalBytes=true lowLevelShardBytes=true"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn source_type_fact_sidecar_round_trips_span_entries() {
        let root = std::env::temp_dir().join(format!(
            "omena-source-type-fact-span-sidecar-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(root.as_path());
        assert!(std::fs::create_dir_all(root.join("src")).is_ok());
        let workspace_uri = path_to_file_uri(root.as_path());
        let mut state = LspShellState::default();
        state.resolution.cache_storage = crate::cache_root::LspCacheStorageConfigV0 {
            initialization_global_storage: Some(root.join("editor-storage").join("global")),
            initialization_workspace_storage: Some(root.join("editor-storage").join("workspace")),
            location: crate::cache_root::CacheLocationV0::Editor,
            ..crate::cache_root::LspCacheStorageConfigV0::default()
        };
        state
            .workspace_runtime_registry
            .insert(workspace_uri.clone(), workspace_uri.clone());
        let freshness = SourceTypeFactSidecarFreshnessV0 {
            environment_fingerprint: "environment:span-fixture".to_string(),
            tsgo_binary_fingerprint: "inproc:tsrs-7.1.0-rc.1".to_string(),
            collection_provenance: json!({"fixture": "span"}),
        };
        let document_uri = path_to_file_uri(root.join("src/App.tsx").as_path());
        let span_entry = TsgoSpanTypeFactResultEntryV0::resolved(
            root.join("src/App.tsx").to_string_lossy().to_string(),
            "expr-span-1".to_string(),
            omena_tsgo_client::TSGO_SPAN_TYPE_FACT_REASON_EXACT_FINITE_DOMAIN_V0,
            2,
            TsgoResolvedTypeV0 {
                kind: "union",
                values: vec!["ghost".to_string(), "primary".to_string()],
            },
        );
        assert!(store_source_type_fact_sidecar_with_span_entries(
            &state,
            Some(workspace_uri.as_str()),
            document_uri.as_str(),
            "blake3:span-key-1",
            &[],
            Some((
                "blake3:span-targets-digest",
                std::slice::from_ref(&span_entry),
            )),
            &freshness,
        ));
        let loaded = load_source_type_fact_sidecar_with_span_entries(
            &state,
            Some(workspace_uri.as_str()),
            document_uri.as_str(),
            "blake3:span-key-1",
            &freshness,
        );
        assert_eq!(
            loaded,
            SourceTypeFactSidecarLoadWithSpanV0::Hit {
                entries: Vec::new(),
                span_entries: Some(("blake3:span-targets-digest".to_string(), vec![span_entry])),
            }
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
