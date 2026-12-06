//! In-process Rust TypeScript 7.1 type-fact oracle backed by `oxc-project/tsrs`.
//!
//! Links `tsrs_api` and `tsrs_vfs` (including embedded TypeScript 7.1 `lib.*.d.ts`)
//! directly inside the Omena Rust host process so `omena-lsp-server`, `omena-cli`,
//! and `@omena/napi` resolve exact finite TypeScript literal domains with zero
//! child processes, zero stdio pipes, and zero disk writes for unsaved overlays.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use base64::Engine as _;
use omena_tsgo_client::{
    SourceTypeFactOracleV0, TsgoCancellationTokenV0, TsgoJsonRpcIoErrorV0,
    TsgoJsonRpcOutboundRequestV0, TsgoJsonRpcProviderErrorV0, TsgoJsonRpcProviderTransportV0,
    TsgoJsonRpcTypeFactProviderV0, TsgoSpanTypeFactRequestV0, TsgoTypeFactCollectionResultV0,
    TsgoTypeFactRequestV0, TypeFactDocumentOverlayV0,
};
use tsrs_api::{Handler, Response, Session, SessionOptions};
use tsrs_vfs::{Entries, FS, FileInfo, bundled, osvfs};

#[derive(Debug, Clone)]
struct OverlayDocumentEntry {
    content_hash: u64,
    content: Arc<str>,
}

fn fnv64_overlay_content(text: &str) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x00000100000001b3;
    let mut hash = OFFSET;
    for byte in text.as_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
    }
    hash
}

type SharedOverlayMap = Arc<RwLock<BTreeMap<String, OverlayDocumentEntry>>>;

/// Overlay VFS that serves unsaved in-memory editor buffers directly to `tsrs`
/// while delegating on-disk project files and `node_modules` to `osvfs`.
struct OmenaOverlayFs<B: FS> {
    base: B,
    overlays: SharedOverlayMap,
}

fn normalize_overlay_key(path: &str) -> String {
    path.replace('\\', "/")
}

impl<B: FS> OmenaOverlayFs<B> {
    fn new(base: B, overlays: SharedOverlayMap) -> Self {
        Self { base, overlays }
    }

    fn overlay_content(&self, path: &str) -> Option<String> {
        let key = normalize_overlay_key(path);
        let guard = self.overlays.read().ok()?;
        guard
            .get(key.as_str())
            .map(|entry| entry.content.to_string())
    }
}

impl<B: FS> FS for OmenaOverlayFs<B> {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.base.use_case_sensitive_file_names()
    }

    fn file_exists(&self, path: &str) -> bool {
        if self.overlay_content(path).is_some() {
            return true;
        }
        self.base.file_exists(path)
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if let Some(text) = self.overlay_content(path) {
            return Some(text);
        }
        self.base.read_file(path)
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
        self.base.write_file(path, data)
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
        self.base.append_file(path, data)
    }

    fn remove(&self, path: &str) -> Result<(), String> {
        self.base.remove(path)
    }

    fn chtimes(&self, path: &str, a_time: SystemTime, m_time: SystemTime) -> Result<(), String> {
        self.base.chtimes(path, a_time, m_time)
    }

    fn directory_exists(&self, path: &str) -> bool {
        self.base.directory_exists(path)
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        self.base.get_accessible_entries(path)
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        self.base.stat(path)
    }

    fn realpath(&self, path: &str) -> String {
        self.base.realpath(path)
    }
}

#[derive(Debug, Default, Clone)]
struct PendingOverlayChanges {
    changed: BTreeSet<String>,
    created: BTreeSet<String>,
    deleted: BTreeSet<String>,
}

impl PendingOverlayChanges {
    fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.created.is_empty() && self.deleted.is_empty()
    }

    fn take_for_workspace(&mut self) -> Self {
        std::mem::take(self)
    }
}

/// In-process `TsgoJsonRpcProviderTransportV0` dispatching directly into
/// `tsrs_api::Session::handle_request` without spawning any child process.
///
/// Retains live `tsrs_api::Session` instances and pinned base snapshot handles
/// per workspace so editor overlay edits advance via incremental `updateSnapshot`
/// (`fileNotifications`) instead of tearing down and rebuilding the session.
pub struct TsrsInProcessTransport {
    overlays: SharedOverlayMap,
    pending_changes: Arc<RwLock<PendingOverlayChanges>>,
    sessions: BTreeMap<String, Arc<Session>>,
    base_snapshots: BTreeMap<String, serde_json::Value>,
    incremental_update_count: Arc<AtomicU64>,
    session_creation_count: Arc<AtomicUsize>,
}

impl fmt::Debug for TsrsInProcessTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TsrsInProcessTransport")
            .field("workspace_count", &self.sessions.len())
            .field(
                "incremental_update_count",
                &self.incremental_update_count.load(Ordering::Relaxed),
            )
            .finish()
    }
}

impl TsrsInProcessTransport {
    fn new_with_shared(
        overlays: SharedOverlayMap,
        pending_changes: Arc<RwLock<PendingOverlayChanges>>,
        incremental_update_count: Arc<AtomicU64>,
        session_creation_count: Arc<AtomicUsize>,
    ) -> Self {
        Self {
            overlays,
            pending_changes,
            sessions: BTreeMap::new(),
            base_snapshots: BTreeMap::new(),
            incremental_update_count,
            session_creation_count,
        }
    }

    fn session_for_workspace(&mut self, workspace_root: &str) -> Arc<Session> {
        if let Some(existing) = self.sessions.get(workspace_root) {
            return Arc::clone(existing);
        }
        let overlay_fs = OmenaOverlayFs::new(osvfs::fs(), Arc::clone(&self.overlays));
        let wrapped_fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(overlay_fs));
        let options = SessionOptions::new(
            workspace_root.to_string(),
            bundled::default_lib_path(),
            wrapped_fs,
            false,
        );
        let session = Session::new(options);
        self.session_creation_count.fetch_add(1, Ordering::Relaxed);
        self.sessions
            .insert(workspace_root.to_string(), Arc::clone(&session));
        session
    }

    fn release_pinned_snapshot(session: &Session, snapshot: &serde_json::Value) {
        if let Ok(bytes) = serde_json::to_vec(&serde_json::json!({ "snapshot": snapshot })) {
            let _ = session.handle_request("release", bytes.as_slice());
        }
    }

    fn extract_method_and_params(
        &mut self,
        workspace_root: &str,
        method: &str,
        frame: &[u8],
    ) -> Result<(String, serde_json::Value), TsgoJsonRpcIoErrorV0> {
        let header_end = frame
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or_else(|| {
                TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "missing JSON-RPC Content-Length header separator",
                ))
            })?;
        let body = &frame[(header_end + 4)..];
        let payload: serde_json::Value = serde_json::from_slice(body).map_err(|err| {
            TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            ))
        })?;
        let params = payload
            .get("params")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));

        // TypeScript 7.1 / tsrs 7.1 split initial snapshot creation (`createSnapshot`)
        // from incremental snapshot updates (`updateSnapshot` with a parent snapshot ID).
        // When we already hold a pinned base snapshot for this workspace, advance it
        // incrementally using `changes.fileNotifications` instead of rebuilding from scratch.
        if method == "updateSnapshot"
            && params
                .get("snapshot")
                .is_none_or(serde_json::Value::is_null)
        {
            let pending = self
                .pending_changes
                .write()
                .map(|mut guard| guard.take_for_workspace())
                .unwrap_or_default();
            if let Some(base_snapshot) = self.base_snapshots.get(workspace_root).cloned() {
                let mut changes_obj = serde_json::Map::new();
                if let Some(open_projects) = params.get("openProjects") {
                    changes_obj.insert("openProjects".to_string(), open_projects.clone());
                } else if let Some(open_project) = params.get("openProject") {
                    changes_obj.insert(
                        "openProjects".to_string(),
                        serde_json::Value::Array(vec![open_project.clone()]),
                    );
                }
                if !pending.is_empty() {
                    let mut notifications = serde_json::Map::new();
                    if !pending.changed.is_empty() {
                        notifications.insert(
                            "changed".to_string(),
                            serde_json::json!(pending.changed.into_iter().collect::<Vec<_>>()),
                        );
                    }
                    if !pending.created.is_empty() {
                        notifications.insert(
                            "created".to_string(),
                            serde_json::json!(pending.created.into_iter().collect::<Vec<_>>()),
                        );
                    }
                    if !pending.deleted.is_empty() {
                        notifications.insert(
                            "deleted".to_string(),
                            serde_json::json!(pending.deleted.into_iter().collect::<Vec<_>>()),
                        );
                    }
                    changes_obj.insert(
                        "fileNotifications".to_string(),
                        serde_json::Value::Object(notifications),
                    );
                }
                let incremental_params = serde_json::json!({
                    "snapshot": base_snapshot,
                    "changes": serde_json::Value::Object(changes_obj),
                });
                return Ok(("updateSnapshot".to_string(), incremental_params));
            }
            return Ok(("createSnapshot".to_string(), params));
        }

        Ok((method.to_string(), params))
    }
}

impl TsgoJsonRpcProviderTransportV0 for TsrsInProcessTransport {
    fn send_json_rpc_request(
        &mut self,
        workspace_root: &str,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
        let (effective_method, params) = self.extract_method_and_params(
            workspace_root,
            request.method.as_str(),
            request.frame.as_slice(),
        )?;

        // Keep our pinned base snapshot alive across batches so subsequent edits
        // reuse the incremental snapshot graph; previous snapshots are released
        // immediately once replaced.
        if effective_method == "release"
            && let Some(handle) = params.get("snapshot")
            && self.base_snapshots.get(workspace_root) == Some(handle)
        {
            return Ok(Some(serde_json::json!({
                "jsonrpc": "2.0",
                "id": request.id,
                "result": true,
            })));
        }

        let params_bytes = serde_json::to_vec(&params).map_err(|err| {
            TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            ))
        })?;
        let session = self.session_for_workspace(workspace_root);
        let response = session.handle_request(effective_method.as_str(), params_bytes.as_slice());

        // If an incremental `updateSnapshot` ever fails (e.g. stale base handle),
        // fall back cleanly to `createSnapshot` on the same resident session.
        let (final_method, response) = match response {
            Err(_) if effective_method == "updateSnapshot" => {
                if let Some(stale) = self.base_snapshots.remove(workspace_root) {
                    Self::release_pinned_snapshot(session.as_ref(), &stale);
                }
                let fallback_params = params
                    .get("changes")
                    .and_then(|changes| changes.get("openProjects"))
                    .map(|open_projects| serde_json::json!({ "openProjects": open_projects }))
                    .unwrap_or_else(|| serde_json::json!({}));
                let fallback_bytes = serde_json::to_vec(&fallback_params).map_err(|err| {
                    TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        err.to_string(),
                    ))
                })?;
                (
                    "createSnapshot",
                    session.handle_request("createSnapshot", fallback_bytes.as_slice()),
                )
            }
            other => (effective_method.as_str(), other),
        };

        let envelope = match response {
            Ok(Response::Json(json_text)) => {
                let result: serde_json::Value =
                    serde_json::from_str(json_text.as_str()).map_err(|err| {
                        TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            err.to_string(),
                        ))
                    })?;
                if matches!(final_method, "createSnapshot" | "updateSnapshot")
                    && let Some(new_snapshot) = result
                        .get("snapshot")
                        .filter(|value| value.is_number() || value.is_string())
                        .cloned()
                {
                    if final_method == "updateSnapshot" {
                        self.incremental_update_count
                            .fetch_add(1, Ordering::Relaxed);
                    }
                    if let Some(previous) = self
                        .base_snapshots
                        .insert(workspace_root.to_string(), new_snapshot.clone())
                        && previous != new_snapshot
                    {
                        Self::release_pinned_snapshot(session.as_ref(), &previous);
                    }
                }
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": request.id,
                    "result": result,
                })
            }
            Ok(Response::Binary(bytes)) => serde_json::json!({
                "jsonrpc": "2.0",
                "id": request.id,
                "result": {
                    "data": base64::engine::general_purpose::STANDARD.encode(bytes),
                },
            }),
            Err(api_error) => serde_json::json!({
                "jsonrpc": "2.0",
                "id": request.id,
                "error": {
                    "code": -32603,
                    "message": api_error.to_string(),
                },
            }),
        };
        Ok(Some(envelope))
    }

    fn recover_workspace(&mut self, workspace_root: &str) -> Result<bool, TsgoJsonRpcIoErrorV0> {
        self.base_snapshots.remove(workspace_root);
        self.sessions.remove(workspace_root);
        Ok(true)
    }
}

/// First-party in-process `SourceTypeFactOracleV0` backed by `oxc-project/tsrs`.
pub struct TsrsInProcessTypeFactOracleV0 {
    overlays: SharedOverlayMap,
    pending_changes: Arc<RwLock<PendingOverlayChanges>>,
    incremental_update_count: Arc<AtomicU64>,
    session_creation_count: Arc<AtomicUsize>,
    overlay_allocation_count: Arc<AtomicU64>,
    provider: TsgoJsonRpcTypeFactProviderV0<TsrsInProcessTransport>,
    fingerprint: String,
    last_snapshot_id: u64,
}

impl fmt::Debug for TsrsInProcessTypeFactOracleV0 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TsrsInProcessTypeFactOracleV0")
            .field("fingerprint", &self.fingerprint)
            .field("last_snapshot_id", &self.last_snapshot_id)
            .finish()
    }
}

impl Default for TsrsInProcessTypeFactOracleV0 {
    fn default() -> Self {
        Self::new()
    }
}

impl TsrsInProcessTypeFactOracleV0 {
    pub fn new() -> Self {
        let overlays: SharedOverlayMap = Arc::new(RwLock::new(BTreeMap::new()));
        let pending_changes = Arc::new(RwLock::new(PendingOverlayChanges::default()));
        let incremental_update_count = Arc::new(AtomicU64::new(0));
        let session_creation_count = Arc::new(AtomicUsize::new(0));
        let overlay_allocation_count = Arc::new(AtomicU64::new(0));
        let transport = TsrsInProcessTransport::new_with_shared(
            Arc::clone(&overlays),
            Arc::clone(&pending_changes),
            Arc::clone(&incremental_update_count),
            Arc::clone(&session_creation_count),
        );
        Self {
            overlays,
            pending_changes,
            incremental_update_count,
            session_creation_count,
            overlay_allocation_count,
            provider: TsgoJsonRpcTypeFactProviderV0::new(transport),
            fingerprint: "inproc:tsrs-7.1.0-rc.1".to_string(),
            last_snapshot_id: 0,
        }
    }

    pub fn incremental_update_count(&self) -> u64 {
        self.incremental_update_count.load(Ordering::Relaxed)
    }

    pub fn session_creation_count(&self) -> usize {
        self.session_creation_count.load(Ordering::Relaxed)
    }

    pub fn overlay_allocation_count(&self) -> u64 {
        self.overlay_allocation_count.load(Ordering::Relaxed)
    }
}

impl SourceTypeFactOracleV0 for TsrsInProcessTypeFactOracleV0 {
    fn provider_id(&self) -> &'static str {
        "tsrs-inproc"
    }

    fn engine_fingerprint(&self) -> &str {
        self.fingerprint.as_str()
    }

    fn sync_overlay_documents(&mut self, snapshot_id: u64, overlays: &[TypeFactDocumentOverlayV0]) {
        let mut changed = Vec::new();
        let mut created = Vec::new();
        let mut deleted = Vec::new();
        let mut seen_keys = BTreeSet::new();
        let disk_fs = osvfs::fs();

        if let Ok(mut guard) = self.overlays.write() {
            for overlay in overlays {
                let key = normalize_overlay_key(overlay.file_path.as_str());
                let next_hash = fnv64_overlay_content(overlay.content.as_str());
                seen_keys.insert(key.clone());

                let unchanged = guard.get(key.as_str()).is_some_and(|existing| {
                    existing.content_hash == next_hash
                        && existing.content.as_ref() == overlay.content.as_str()
                });
                if unchanged {
                    continue;
                }

                let existed_before = guard.contains_key(key.as_str());
                self.overlay_allocation_count
                    .fetch_add(1, Ordering::Relaxed);
                guard.insert(
                    key.clone(),
                    OverlayDocumentEntry {
                        content_hash: next_hash,
                        content: Arc::from(overlay.content.as_str()),
                    },
                );
                if existed_before || disk_fs.file_exists(key.as_str()) {
                    changed.push(key);
                } else {
                    created.push(key);
                }
            }

            let removed_keys = guard
                .keys()
                .filter(|path| !seen_keys.contains(path.as_str()))
                .cloned()
                .collect::<Vec<_>>();
            for old_path in removed_keys {
                guard.remove(old_path.as_str());
                if disk_fs.file_exists(old_path.as_str()) {
                    changed.push(old_path);
                } else {
                    deleted.push(old_path);
                }
            }
        }

        if let Ok(mut pending) = self.pending_changes.write() {
            pending.changed.extend(changed);
            pending.created.extend(created);
            pending.deleted.extend(deleted);
        }
        self.last_snapshot_id = snapshot_id;
    }

    fn collect_type_facts_batch(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        span_request: &TsgoSpanTypeFactRequestV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<TsgoTypeFactCollectionResultV0, TsgoJsonRpcProviderErrorV0> {
        self.provider
            .collect_type_facts_batch(request, span_request, cancellation)
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use omena_tsgo_client::{TsgoNeverCancelledTokenV0, TsgoTypeFactTargetV0};

    #[test]
    fn resolves_real_typescript_union_literals_in_process_via_tsrs()
    -> Result<(), Box<dyn std::error::Error>> {
        let workspace_root =
            std::env::temp_dir().join(format!("omena-tsrs-inproc-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&workspace_root);
        std::fs::create_dir_all(workspace_root.join("src"))?;
        let tsconfig_path = workspace_root.join("tsconfig.json");
        std::fs::write(
            &tsconfig_path,
            r#"{"compilerOptions":{"strict":true,"jsx":"preserve","noEmit":true},"include":["src/**/*"]}"#,
        )?;
        let source_path = workspace_root.join("src/Button.tsx");
        let source_text = "type Variant = 'primary' | 'ghost';\nexport function pick(variant: Variant) { return variant; }\n";
        std::fs::write(&source_path, source_text)?;
        let variant_pos = source_text
            .rfind("variant")
            .ok_or("locate return variant identifier")? as u32;

        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        let request = TsgoTypeFactRequestV0 {
            workspace_root: workspace_root.to_string_lossy().to_string(),
            config_path: tsconfig_path.to_string_lossy().to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: source_path.to_string_lossy().to_string(),
                expression_id: "expr-variant".to_string(),
                position: variant_pos,
            }],
        };
        let span_request = TsgoSpanTypeFactRequestV0::new(
            workspace_root.to_string_lossy().to_string(),
            tsconfig_path.to_string_lossy().to_string(),
            Vec::new(),
        );
        let result = oracle
            .collect_type_facts_batch(&request, &span_request, &TsgoNeverCancelledTokenV0)
            .map_err(|err| format!("tsrs inproc oracle failed: {err:?}"))?;

        assert_eq!(result.type_fact_entries.len(), 1);
        let entry = &result.type_fact_entries[0];
        assert_eq!(entry.resolved_type.kind, "union");
        assert_eq!(
            entry.resolved_type.values,
            vec!["ghost".to_string(), "primary".to_string()]
        );

        // Now push an unsaved in-memory overlay WITHOUT touching disk and verify
        // tsrs resolves the updated union directly from OmenaOverlayFs.
        let unsaved_text = "type Variant = 'danger' | 'outline';\nexport function pick(variant: Variant) { return variant; }\n";
        let unsaved_pos = unsaved_text
            .rfind("variant")
            .ok_or("locate return variant identifier in overlay")? as u32;
        oracle.sync_overlay_documents(
            2,
            &[TypeFactDocumentOverlayV0 {
                file_path: source_path.to_string_lossy().to_string(),
                content: unsaved_text.to_string(),
            }],
        );
        let overlay_request = TsgoTypeFactRequestV0 {
            workspace_root: workspace_root.to_string_lossy().to_string(),
            config_path: tsconfig_path.to_string_lossy().to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: source_path.to_string_lossy().to_string(),
                expression_id: "expr-variant-overlay".to_string(),
                position: unsaved_pos,
            }],
        };
        let overlay_result = oracle
            .collect_type_facts_batch(&overlay_request, &span_request, &TsgoNeverCancelledTokenV0)
            .map_err(|err| format!("tsrs overlay oracle failed: {err:?}"))?;
        assert_eq!(overlay_result.type_fact_entries.len(), 1);
        assert_eq!(
            overlay_result.type_fact_entries[0].resolved_type.values,
            vec!["danger".to_string(), "outline".to_string()]
        );

        let _ = std::fs::remove_dir_all(&workspace_root);
        Ok(())
    }

    #[test]
    fn parity_matches_all_repo_type_fact_backend_fixtures_including_path_alias_non_ascii_and_exact_span()
    -> Result<(), Box<dyn std::error::Error>> {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .ok_or("resolve repo root from CARGO_MANIFEST_DIR")?;
        let fixtures_root = repo_root.join("test/_fixtures/type-fact-backend-parity");
        let mut oracle = TsrsInProcessTypeFactOracleV0::new();

        // 1. literal-union: position target + exact-span targets (call, computed, nested template, arithmetic)
        {
            let ws = std::fs::canonicalize(fixtures_root.join("literal-union"))?;
            let tsconfig = ws.join("tsconfig.json");
            let app = ws.join("src/App.ts");
            let text = std::fs::read_to_string(&app)?;
            let cx_variant_pos = text.rfind("variant").ok_or("locate cx(variant)")? as u32;
            let span_of = |needle: &str| -> Result<(u32, u32), Box<dyn std::error::Error>> {
                let start = text
                    .rfind(needle)
                    .ok_or_else(|| format!("locate span {needle}"))?;
                Ok((start as u32, (start + needle.len()) as u32))
            };
            let (call_s, call_e) = span_of("pickTone()")?;
            let (comp_s, comp_e) = span_of("themeByKey[themeKey]")?;
            let (nest_s, nest_e) = span_of("`nested-${nestedVariant}` as const")?;
            let (arith_s, arith_e) = span_of("\"arithmetic-\" + variant")?;
            let (log_s, log_e) = span_of("enabled && logicalTone()")?;

            let req = TsgoTypeFactRequestV0 {
                workspace_root: ws.to_string_lossy().to_string(),
                config_path: tsconfig.to_string_lossy().to_string(),
                targets: vec![TsgoTypeFactTargetV0 {
                    file_path: app.to_string_lossy().to_string(),
                    expression_id: "literal-union:variant".to_string(),
                    position: cx_variant_pos,
                }],
            };
            let span_req = TsgoSpanTypeFactRequestV0::new(
                ws.to_string_lossy().to_string(),
                tsconfig.to_string_lossy().to_string(),
                vec![
                    omena_tsgo_client::TsgoSpanTypeFactTargetV0::new(
                        app.to_string_lossy().to_string(),
                        "span:call".to_string(),
                        call_s,
                        call_e,
                    ),
                    omena_tsgo_client::TsgoSpanTypeFactTargetV0::new(
                        app.to_string_lossy().to_string(),
                        "span:computed".to_string(),
                        comp_s,
                        comp_e,
                    ),
                    omena_tsgo_client::TsgoSpanTypeFactTargetV0::new(
                        app.to_string_lossy().to_string(),
                        "span:nested".to_string(),
                        nest_s,
                        nest_e,
                    ),
                    omena_tsgo_client::TsgoSpanTypeFactTargetV0::new(
                        app.to_string_lossy().to_string(),
                        "span:arithmetic".to_string(),
                        arith_s,
                        arith_e,
                    ),
                    omena_tsgo_client::TsgoSpanTypeFactTargetV0::new(
                        app.to_string_lossy().to_string(),
                        "span:logical".to_string(),
                        log_s,
                        log_e,
                    ),
                ],
            );
            let res = oracle
                .collect_type_facts_batch(&req, &span_req, &TsgoNeverCancelledTokenV0)
                .map_err(|err| format!("literal-union parity failed: {err:?}"))?;
            assert_eq!(res.type_fact_entries.len(), 1);
            assert_eq!(
                res.type_fact_entries[0].resolved_type.values,
                vec!["button-primary".to_string(), "button-secondary".to_string()]
            );
            let by_id = |id: &str| {
                res.span_type_fact_entries
                    .iter()
                    .find(|e| e.expression_id == id)
                    .cloned()
            };
            assert_eq!(
                by_id("span:call").map(|e| e.resolved_type.values),
                Some(vec![
                    "call-primary".to_string(),
                    "call-secondary".to_string()
                ])
            );
            assert_eq!(
                by_id("span:computed").map(|e| e.resolved_type.values),
                Some(vec![
                    "computed-alpha".to_string(),
                    "computed-beta".to_string()
                ])
            );
            assert_eq!(
                by_id("span:nested").map(|e| e.resolved_type.values),
                Some(vec![
                    "nested-large-strong".to_string(),
                    "nested-small-soft".to_string()
                ])
            );
            assert_eq!(
                by_id("span:arithmetic").map(|e| (e.outcome, e.reason)),
                Some(("refused", "nonExactDomain"))
            );
            assert_eq!(
                by_id("span:logical").map(|e| (
                    e.outcome,
                    e.reason,
                    e.non_nullish_member_count,
                    e.resolved_member_count
                )),
                Some(("refused", "nonExactUnionMember", 2, 1))
            );
        }

        // 2. path-alias: tsconfig `#tokens/classes` cross-file alias resolution
        {
            let ws = std::fs::canonicalize(fixtures_root.join("path-alias"))?;
            let tsconfig = ws.join("tsconfig.json");
            let app = ws.join("src/App.ts");
            let text = std::fs::read_to_string(&app)?;
            let pos = text.rfind("buttonClass").ok_or("locate buttonClass")? as u32;
            let req = TsgoTypeFactRequestV0 {
                workspace_root: ws.to_string_lossy().to_string(),
                config_path: tsconfig.to_string_lossy().to_string(),
                targets: vec![TsgoTypeFactTargetV0 {
                    file_path: app.to_string_lossy().to_string(),
                    expression_id: "path-alias:buttonClass".to_string(),
                    position: pos,
                }],
            };
            let span_req = TsgoSpanTypeFactRequestV0::new(
                ws.to_string_lossy().to_string(),
                tsconfig.to_string_lossy().to_string(),
                Vec::new(),
            );
            let res = oracle
                .collect_type_facts_batch(&req, &span_req, &TsgoNeverCancelledTokenV0)
                .map_err(|err| format!("path-alias parity failed: {err:?}"))?;
            assert_eq!(res.type_fact_entries.len(), 1);
            assert_eq!(
                res.type_fact_entries[0].resolved_type.values,
                vec!["button-primary".to_string(), "button-secondary".to_string()]
            );
        }

        // 3. non-ascii-exact-span: Korean + Unicode arrow preceding UTF-16 span
        {
            let ws = std::fs::canonicalize(fixtures_root.join("non-ascii-exact-span"))?;
            let tsconfig = ws.join("tsconfig.json");
            let app = ws.join("src/App.ts");
            let text = std::fs::read_to_string(&app)?;
            let byte_start = text.rfind("tone").ok_or("locate tone")?;
            let utf16_start = text[..byte_start].encode_utf16().count();
            let utf16_end = utf16_start + "tone".encode_utf16().count();
            let req = TsgoTypeFactRequestV0 {
                workspace_root: ws.to_string_lossy().to_string(),
                config_path: tsconfig.to_string_lossy().to_string(),
                targets: Vec::new(),
            };
            let span_req = TsgoSpanTypeFactRequestV0::new(
                ws.to_string_lossy().to_string(),
                tsconfig.to_string_lossy().to_string(),
                vec![omena_tsgo_client::TsgoSpanTypeFactTargetV0::new(
                    app.to_string_lossy().to_string(),
                    "non-ascii:tone".to_string(),
                    utf16_start as u32,
                    utf16_end as u32,
                )],
            );
            let res = oracle
                .collect_type_facts_batch(&req, &span_req, &TsgoNeverCancelledTokenV0)
                .map_err(|err| format!("non-ascii-exact-span parity failed: {err:?}"))?;
            assert_eq!(res.span_type_fact_entries.len(), 1);
            assert!(res.span_type_fact_entries[0].span_exact);
            assert_eq!(
                res.span_type_fact_entries[0].resolved_type.values,
                vec!["card-large".to_string(), "card-small".to_string()]
            );
        }

        // 4. composite: 10-member template-literal union `btn-${Variant}-active`
        {
            let ws = std::fs::canonicalize(fixtures_root.join("composite"))?;
            let tsconfig = ws.join("tsconfig.json");
            let app = ws.join("src/App.ts");
            let text = std::fs::read_to_string(&app)?;
            let pos = text.rfind("className").ok_or("locate className")? as u32;
            let req = TsgoTypeFactRequestV0 {
                workspace_root: ws.to_string_lossy().to_string(),
                config_path: tsconfig.to_string_lossy().to_string(),
                targets: vec![TsgoTypeFactTargetV0 {
                    file_path: app.to_string_lossy().to_string(),
                    expression_id: "composite:className".to_string(),
                    position: pos,
                }],
            };
            let span_req = TsgoSpanTypeFactRequestV0::new(
                ws.to_string_lossy().to_string(),
                tsconfig.to_string_lossy().to_string(),
                Vec::new(),
            );
            let res = oracle
                .collect_type_facts_batch(&req, &span_req, &TsgoNeverCancelledTokenV0)
                .map_err(|err| format!("composite parity failed: {err:?}"))?;
            assert_eq!(res.type_fact_entries.len(), 1);
            assert_eq!(res.type_fact_entries[0].resolved_type.values.len(), 10);
            assert_eq!(
                res.type_fact_entries[0].resolved_type.values[0],
                "btn-a-active"
            );
            assert_eq!(
                res.type_fact_entries[0].resolved_type.values[9],
                "btn-j-active"
            );
        }

        Ok(())
    }

    #[test]
    fn reuses_resident_tsrs_session_incrementally_across_overlay_edits()
    -> Result<(), Box<dyn std::error::Error>> {
        let workspace_root = std::env::temp_dir().join(format!(
            "omena-tsrs-inproc-incremental-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&workspace_root);
        std::fs::create_dir_all(workspace_root.join("src"))?;
        let tsconfig_path = workspace_root.join("tsconfig.json");
        std::fs::write(
            &tsconfig_path,
            r#"{"compilerOptions":{"strict":true,"jsx":"preserve","noEmit":true},"include":["src/**/*"]}"#,
        )?;
        let source_path = workspace_root.join("src/Button.tsx");
        let initial_text = "type Variant = 'primary' | 'ghost';\nexport function pick(variant: Variant) { return variant; }\n";
        std::fs::write(&source_path, initial_text)?;

        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        let initial_pos = initial_text.rfind("variant").ok_or("locate variant")? as u32;
        let first_req = TsgoTypeFactRequestV0 {
            workspace_root: workspace_root.to_string_lossy().to_string(),
            config_path: tsconfig_path.to_string_lossy().to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: source_path.to_string_lossy().to_string(),
                expression_id: "expr-variant".to_string(),
                position: initial_pos,
            }],
        };
        let empty_span = TsgoSpanTypeFactRequestV0::new(
            workspace_root.to_string_lossy().to_string(),
            tsconfig_path.to_string_lossy().to_string(),
            Vec::new(),
        );
        let first =
            oracle.collect_type_facts_batch(&first_req, &empty_span, &TsgoNeverCancelledTokenV0)?;
        assert_eq!(
            first.type_fact_entries[0].resolved_type.values,
            vec!["ghost".to_string(), "primary".to_string()]
        );
        assert_eq!(oracle.session_creation_count(), 1);
        assert_eq!(oracle.incremental_update_count(), 0);

        // Apply an unsaved overlay edit without touching disk and verify incremental updateSnapshot reuse.
        let edited_text = "type Variant = 'primary' | 'danger';\nexport function pick(variant: Variant) { return variant; }\n";
        oracle.sync_overlay_documents(
            2,
            &[TypeFactDocumentOverlayV0 {
                file_path: source_path.to_string_lossy().to_string(),
                content: edited_text.to_string(),
            }],
        );
        let edited_pos = edited_text.rfind("variant").ok_or("locate variant")? as u32;
        let second_req = TsgoTypeFactRequestV0 {
            workspace_root: workspace_root.to_string_lossy().to_string(),
            config_path: tsconfig_path.to_string_lossy().to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: source_path.to_string_lossy().to_string(),
                expression_id: "expr-variant".to_string(),
                position: edited_pos,
            }],
        };
        let second = oracle.collect_type_facts_batch(
            &second_req,
            &empty_span,
            &TsgoNeverCancelledTokenV0,
        )?;
        assert_eq!(
            second.type_fact_entries[0].resolved_type.values,
            vec!["danger".to_string(), "primary".to_string()]
        );
        assert_eq!(
            oracle.session_creation_count(),
            1,
            "resident tsrs Session must be reused across overlay edits"
        );
        assert_eq!(
            oracle.incremental_update_count(),
            1,
            "second batch must advance via incremental updateSnapshot"
        );

        let _ = std::fs::remove_dir_all(&workspace_root);
        Ok(())
    }

    #[test]
    fn overlay_sync_allocates_only_for_changed_documents() {
        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        let mut batch = (0..50)
            .map(|idx| TypeFactDocumentOverlayV0 {
                file_path: format!("/virtual/ws/src/File{idx}.tsx"),
                content: format!("export const v{idx} = 'c{idx}';"),
            })
            .collect::<Vec<_>>();

        oracle.sync_overlay_documents(1, batch.as_slice());
        assert_eq!(oracle.overlay_allocation_count(), 50);

        // Re-syncing identical 50 buffers incurs ZERO allocations.
        oracle.sync_overlay_documents(2, batch.as_slice());
        assert_eq!(oracle.overlay_allocation_count(), 50);

        // Editing 1 of 50 buffers incurs EXACTLY 1 allocation.
        batch[17].content = "export const v17 = 'updated';".to_string();
        oracle.sync_overlay_documents(3, batch.as_slice());
        assert_eq!(oracle.overlay_allocation_count(), 51);
    }
}
