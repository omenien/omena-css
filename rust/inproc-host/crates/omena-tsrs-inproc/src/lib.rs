//! In-process Rust TypeScript 7.1 type-fact oracle backed by `oxc-project/tsrs`.
//!
//! Links `tsrs_api` and `tsrs_vfs` (including embedded TypeScript 7.1 `lib.*.d.ts`)
//! directly inside the Omena Rust host process so `omena-lsp-server`, `omena-cli`,
//! and `@omena/napi` resolve exact finite TypeScript literal domains with zero
//! child processes, zero stdio pipes, and zero disk writes for unsaved overlays.

mod aliases;
mod issues;
mod mapper;
mod request;
pub use issues::MapperIssue;
pub use request::collect_with_oracle;
mod editor;
mod reads;
pub use editor::{OverlayMode, OverlayUpdate};
use reads::ProjectReads;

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
use tsrs_vfs::{Entries, FS, FileInfo, FileMode, bundled, osvfs};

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

type OverlayDocuments = BTreeMap<String, OverlayDocumentEntry>;
type SharedOverlayMap = Arc<RwLock<Arc<OverlayDocuments>>>;

/// The handle and the exact input observed by the reader advance together.
/// Different workspaces may retain different revisions of a shared document.
struct AppliedSnapshot {
    handle: serde_json::Value,
    documents: Arc<OverlayDocuments>,
}

/// Overlay VFS that serves unsaved in-memory editor buffers directly to `tsrs`
/// while delegating on-disk project files and `node_modules` to `osvfs`.
struct OmenaOverlayFs<B: FS> {
    base: B,
    reads: ProjectReads,
    overlays: SharedOverlayMap,
}

fn normalize_overlay_key(path: &str) -> String {
    path.replace('\\', "/")
}

impl<B: FS> OmenaOverlayFs<B> {
    #[cfg(test)]
    fn new(base: B, overlays: SharedOverlayMap) -> Self {
        Self {
            base,
            overlays,
            reads: ProjectReads::default(),
        }
    }

    fn overlay_content(&self, path: &str) -> Option<Arc<str>> {
        let key = normalize_overlay_key(path);
        let guard = self.overlays.read().ok()?;
        if guard.is_empty() {
            return None;
        }
        let target = if guard.contains_key(&key) {
            key.clone()
        } else {
            self.observed_alias(&key)
        };
        let content = Arc::clone(&guard.get(&target)?.content);
        drop(guard);
        let mut reads = self.reads.lock().unwrap_or_else(|e| e.into_inner());
        reads.mark_overlay(key);
        reads.mark_overlay(target);
        Some(content)
    }

    fn observed_alias(&self, path: &str) -> String {
        let real = aliases::destination(path);
        if real != path {
            self.reads
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .aliases(path, real.clone());
        }
        real
    }

    fn virtual_prefix(&self, path: &str) -> Option<String> {
        let entries = self.overlays.read().ok()?;
        if entries.is_empty() {
            return None;
        }
        let prefix = |base: &str| {
            let key = format!("{}/", base.trim_end_matches('/'));
            entries
                .range(key.clone()..)
                .next()
                .is_some_and(|(p, _)| p.starts_with(&key))
                .then_some(key)
        };
        prefix(&normalize_overlay_key(path)).or_else(|| prefix(&self.observed_alias(path)))
    }

    fn virtual_dir(&self, path: &str) -> bool {
        self.virtual_prefix(path).is_some()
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
        let exists = self.base.file_exists(path);
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .existence(path, exists);
        if self.overlays.read().is_ok_and(|o| o.is_empty()) {
            self.observed_alias(path);
        }
        exists
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if let Some(text) = self.overlay_content(path) {
            return Some(text.to_string());
        }
        let text = self.base.read_file(path);
        if text.is_some() {
            self.observed_alias(path);
        }
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .files(path, text.as_deref().map(Arc::from));
        text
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
        let exists = self.base.directory_exists(path);
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .directories(path, exists);
        exists || self.virtual_dir(path)
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let mut result = self.base.get_accessible_entries(path);
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listings(path, result.clone());
        let Some(prefix) = self.virtual_prefix(path) else {
            return result;
        };
        let Ok(entries) = self.overlays.read() else {
            return result;
        };
        let mut paths = entries
            .range(prefix.clone()..)
            .take_while(|(key, _)| key.starts_with(&prefix))
            .peekable();
        if paths.peek().is_none() {
            return result;
        }
        let mut files = BTreeSet::from_iter(result.files);
        let mut directories = BTreeSet::from_iter(result.directories);
        for (key, _) in paths {
            let child = &key[prefix.len()..];
            if let Some((name, _)) = child.split_once('/') {
                directories.insert(name.to_string());
            } else {
                files.insert(child.to_string());
            }
        }
        result.files = files.into_iter().collect();
        result.directories = directories.into_iter().collect();
        result
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        let disk = self.base.stat(path);
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stats(path, disk.clone());
        let content = self.overlay_content(path);
        if content.is_none() && (disk.is_some() || !self.virtual_dir(path)) {
            return disk;
        }
        let key = normalize_overlay_key(path);
        let name = key.trim_end_matches('/').rsplit('/').next()?.to_owned();
        Some(FileInfo {
            name,
            size: content.as_ref().map_or(0, |s| s.len() as i64),
            mode: content.map_or(FileMode::Dir, |_| FileMode::None),
            mod_time: None,
        })
    }

    fn realpath(&self, path: &str) -> String {
        let exists = self.base.file_exists(path);
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .existence(path, exists);
        if !exists && (self.overlay_content(path).is_some() || self.virtual_dir(path)) {
            // Keep the editor's lexical identity for an unsaved path. Reads
            // through directory links still consult the same editor bytes.
            return normalize_overlay_key(path);
        }
        let real = self.base.realpath(path);
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paths(path, real.clone());
        real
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

    fn between(previous: &OverlayDocuments, current: &OverlayDocuments, disk: &impl FS) -> Self {
        let mut diff = Self::default();
        for (path, entry) in current {
            match previous.get(path) {
                Some(old)
                    if Arc::ptr_eq(&entry.content, &old.content)
                        || (entry.content_hash == old.content_hash
                            && entry.content == old.content) => {}
                None if !disk.file_exists(path) => {
                    diff.created.insert(path.clone());
                }
                _ => {
                    diff.changed.insert(path.clone());
                }
            }
        }
        for path in previous.keys().filter(|path| !current.contains_key(*path)) {
            if disk.file_exists(path) {
                diff.changed.insert(path.clone());
            } else {
                diff.deleted.insert(path.clone());
            }
        }
        diff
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
    session: Option<Arc<Session>>,
    base: Option<AppliedSnapshot>,
    reads: ProjectReads,
    incremental_update_count: Arc<AtomicU64>,
    session_creation_count: Arc<AtomicUsize>,
}

impl fmt::Debug for TsrsInProcessTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TsrsInProcessTransport")
            .field("resident", &self.session.is_some())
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
        reads: ProjectReads,
        incremental_update_count: Arc<AtomicU64>,
        session_creation_count: Arc<AtomicUsize>,
    ) -> Self {
        Self {
            overlays,
            session: None,
            base: None,
            reads,
            incremental_update_count,
            session_creation_count,
        }
    }

    fn session_for_workspace(&mut self, workspace_root: &str) -> Arc<Session> {
        if let Some(existing) = self.session.as_ref() {
            return Arc::clone(existing);
        }
        let overlay_fs = OmenaOverlayFs {
            base: osvfs::fs(),
            overlays: Arc::clone(&self.overlays),
            reads: Arc::clone(&self.reads),
        };
        let wrapped_fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(overlay_fs));
        let mut options = SessionOptions::new(
            workspace_root.to_string(),
            bundled::default_lib_path(),
            Arc::clone(&wrapped_fs),
            false,
        );
        // tsrs 7.1.0 gates its mapper host on both fields. Its only possible
        // destination here is LocalMapper. No OS process spawner or npm
        // executor is supplied. Re-audit this boundary on every tsrs upgrade.
        options.content_mapper_spawner = Some(Arc::new(mapper::LocalMapper {
            fs: wrapped_fs,
            reads: Arc::clone(&self.reads),
        }));
        options.run_external_code = options.content_mapper_spawner.is_some();
        let session = Session::new(options);
        self.session_creation_count.fetch_add(1, Ordering::Relaxed);
        self.session = Some(Arc::clone(&session));
        session
    }

    fn release_pinned_snapshot(session: &Session, snapshot: &serde_json::Value) {
        if let Ok(bytes) = serde_json::to_vec(&serde_json::json!({ "snapshot": snapshot })) {
            let _ = session.handle_request("release", bytes.as_slice());
        }
    }

    fn extract_method_and_params(
        &self,
        method: &str,
        frame: &[u8],
        documents: &Arc<OverlayDocuments>,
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
            if let Some(base) = self.base.as_ref() {
                let base_snapshot = &base.handle;
                let pending = if Arc::ptr_eq(&base.documents, documents) {
                    PendingOverlayChanges::default()
                } else {
                    PendingOverlayChanges::between(&base.documents, documents, &osvfs::fs())
                };
                let mut pending = pending;
                // An edit of the physical file must notify the actual spelling
                // used by each importer as well, including previously absent files.
                let reads = self.reads.lock().unwrap_or_else(|e| e.into_inner());
                let mut notifications = BTreeMap::new();
                for doc in pending
                    .changed
                    .iter()
                    .chain(&pending.created)
                    .chain(&pending.deleted)
                {
                    for other in reads.aliases_for(doc) {
                        if !documents.contains_key(other) && !base.documents.contains_key(other) {
                            notifications.insert(other.clone(), doc.clone());
                        }
                    }
                }
                for (alias, doc) in notifications {
                    if pending.created.contains(&doc) {
                        pending.created.insert(alias);
                    } else if pending.deleted.contains(&doc) {
                        pending.deleted.insert(alias);
                    } else {
                        pending.changed.insert(alias);
                    }
                }
                drop(reads);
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
        let documents = self
            .overlays
            .read()
            .map(|guard| Arc::clone(&guard))
            .map_err(|_| {
                TsgoJsonRpcIoErrorV0::Io(std::io::Error::other("overlay inputs unavailable"))
            })?;
        let (effective_method, params) = self.extract_method_and_params(
            request.method.as_str(),
            request.frame.as_slice(),
            &documents,
        )?;

        // Keep our pinned base snapshot alive across batches so subsequent edits
        // reuse the incremental snapshot graph; previous snapshots are released
        // immediately once replaced.
        if effective_method == "release"
            && let Some(handle) = params.get("snapshot")
            && self.base.as_ref().map(|base| &base.handle) == Some(handle)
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
                if let Some(stale) = self.base.take() {
                    Self::release_pinned_snapshot(session.as_ref(), &stale.handle);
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
                if final_method == "getDefaultProjectForFile" {
                    issues::capture(&session, &self.reads, &params, &result);
                }
                if matches!(final_method, "createSnapshot" | "updateSnapshot")
                    && let Some(new_snapshot) = result
                        .get("snapshot")
                        .filter(|value| {
                            value.is_u64() || value.as_str().is_some_and(|s| !s.is_empty())
                        })
                        .cloned()
                {
                    if final_method == "updateSnapshot" {
                        self.incremental_update_count
                            .fetch_add(1, Ordering::Relaxed);
                    }
                    if let Some(previous) = self.base.replace(AppliedSnapshot {
                        handle: new_snapshot.clone(),
                        documents,
                    }) && previous.handle != new_snapshot
                    {
                        Self::release_pinned_snapshot(session.as_ref(), &previous.handle);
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

    fn recover_workspace(&mut self, _workspace_root: &str) -> Result<bool, TsgoJsonRpcIoErrorV0> {
        let base = self.base.take();
        if let Some(session) = self.session.take() {
            if let Some(base) = base {
                Self::release_pinned_snapshot(&session, &base.handle);
            }
            session.close();
        }
        let mut inputs = self.reads.lock().unwrap_or_else(|e| e.into_inner());
        let blocked = std::mem::take(&mut inputs.issues.blocked_configs);
        *inputs = reads::DiskReads::default();
        inputs.issues.blocked_configs = blocked;
        Ok(true)
    }
}

impl Drop for TsrsInProcessTransport {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            session.close();
        }
    }
}

/// First-party in-process `SourceTypeFactOracleV0` backed by `oxc-project/tsrs`.
pub struct TsrsInProcessTypeFactOracleV0 {
    overlays: SharedOverlayMap,
    incremental_update_count: Arc<AtomicU64>,
    session_creation_count: Arc<AtomicUsize>,
    overlay_allocation_count: Arc<AtomicU64>,
    projects: BTreeMap<(String, String), ProjectReader>,
    owners: BTreeMap<String, editor::DocumentOwner>,
    tick: u64,
    fingerprint: String,
    last_snapshot_id: u64,
}

struct ProjectReader {
    provider: TsgoJsonRpcTypeFactProviderV0<TsrsInProcessTransport>,
    reads: ProjectReads,
    documents: SharedOverlayMap,
    last_use: u64,
    cached: Option<(
        TsgoTypeFactRequestV0,
        TsgoSpanTypeFactRequestV0,
        TsgoTypeFactCollectionResultV0,
    )>,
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
        let overlays: SharedOverlayMap = Arc::default();
        let incremental_update_count = Arc::new(AtomicU64::new(0));
        let session_creation_count = Arc::new(AtomicUsize::new(0));
        let overlay_allocation_count = Arc::new(AtomicU64::new(0));
        Self {
            overlays,
            incremental_update_count,
            session_creation_count,
            overlay_allocation_count,
            projects: BTreeMap::new(),
            tick: 0,
            owners: BTreeMap::new(),
            fingerprint: "inproc:tsrs-7.1.0:omena-mapper-v2".to_string(),
            last_snapshot_id: 0,
        }
    }

    pub fn close_workspace(&mut self, root: &str) -> usize {
        let count = self.projects.len();
        self.projects.retain(|(project, _), _| project != root);
        count - self.projects.len()
    }

    fn reader(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        current: Arc<OverlayDocuments>,
    ) -> &mut ProjectReader {
        const CAPACITY: usize = 32;
        self.tick = self.tick.saturating_add(1);
        let key = (request.workspace_root.clone(), request.config_path.clone());
        let stale = self.projects.get(&key).is_some_and(|reader| {
            let prev = reader.documents.read().unwrap_or_else(|e| e.into_inner());
            let inputs = reader.reads.lock().unwrap_or_else(|e| e.into_inner());
            !Arc::ptr_eq(&prev, &current)
                && changed_configuration(&prev, &current, &inputs, &request.config_path)
        });
        if stale {
            self.projects.remove(&key);
        }
        if !self.projects.contains_key(&key)
            && self.projects.len() >= CAPACITY
            && let Some(lru) = self
                .projects
                .iter()
                .min_by_key(|(_, p)| p.last_use)
                .map(|(k, _)| k.clone())
        {
            self.projects.remove(&lru);
        }
        let reader = self.projects.entry(key).or_insert_with(|| {
            let reads = ProjectReads::default();
            let documents = SharedOverlayMap::default();
            let transport = TsrsInProcessTransport::new_with_shared(
                Arc::clone(&documents),
                Arc::clone(&reads),
                Arc::clone(&self.incremental_update_count),
                Arc::clone(&self.session_creation_count),
            );
            ProjectReader {
                provider: TsgoJsonRpcTypeFactProviderV0::new(transport),
                reads,
                documents,
                last_use: self.tick,
                cached: None,
            }
        });
        let mut installed = reader.documents.write().unwrap_or_else(|e| e.into_inner());
        if !Arc::ptr_eq(&installed, &current)
            && (installed.len() != current.len()
                || current.iter().any(|(p, v)| {
                    installed.get(p).is_none_or(|old| {
                        !Arc::ptr_eq(&old.content, &v.content) && old.content != v.content
                    })
                }))
        {
            reader.cached = None;
            *installed = current;
        }
        drop(installed);
        reader.last_use = self.tick;
        reader
    }

    pub fn mapper_issues_for(&self, root: &str, config: &str) -> Vec<MapperIssue> {
        let Some(reader) = self.projects.get(&(root.to_owned(), config.to_owned())) else {
            return Vec::new();
        };
        let reads = reader.reads.lock().unwrap_or_else(|e| e.into_inner());
        reads
            .issues
            .refused
            .union(&reads.issues.diagnostics)
            .cloned()
            .collect()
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

// Changes to code are delivered as incremental file notifications. Only
// configuration or mapper inputs consulted by this project require a cold
// session. Failed lookups and overlay-only inputs also count as reads.
fn changed_configuration(
    prev: &OverlayDocuments,
    current: &OverlayDocuments,
    reads: &reads::DiskReads,
    config: &str,
) -> bool {
    prev.keys().chain(current.keys()).any(|p| {
        (p == config
            || ((p.ends_with(".json") || p.ends_with(".jsonc") || p.ends_with("/index.cjs"))
                && (reads.observed(p) || reads.aliases_for(p).next().is_some())))
            && prev.get(p).map(|v| &v.content) != current.get(p).map(|v| &v.content)
    })
}

impl SourceTypeFactOracleV0 for TsrsInProcessTypeFactOracleV0 {
    fn provider_id(&self) -> &'static str {
        "tsrs-inproc"
    }

    fn may_have_read(&self, root: &str, config: &str, path: &str) -> bool {
        let Some(reader) = self.projects.get(&(root.to_string(), config.to_string())) else {
            return true;
        };
        let Ok(reads) = reader.reads.lock() else {
            return true;
        };
        let normalized = normalize_overlay_key(path);
        if normalized == config || reads.affected_by(&normalized) {
            return true;
        }
        let target = aliases::destination(&normalized);
        target != normalized && reads.affected_by(&target)
    }

    fn release_workspace(&mut self, workspace_root: &str) {
        self.close_workspace(workspace_root);
    }

    fn engine_fingerprint(&self) -> &str {
        self.fingerprint.as_str()
    }

    fn sync_overlay_documents(&mut self, snapshot_id: u64, overlays: &[TypeFactDocumentOverlayV0]) {
        // V0 is one complete editor document set, including shared files
        // outside the root. Never consume the changes on behalf of other readers.
        self.owners.clear();
        self.install_documents(overlays, None);
        self.last_snapshot_id = snapshot_id;
    }

    fn collect_type_facts_batch(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        span_request: &TsgoSpanTypeFactRequestV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<TsgoTypeFactCollectionResultV0, TsgoJsonRpcProviderErrorV0> {
        if request.workspace_root != span_request.workspace_root
            || request.config_path != span_request.config_path
        {
            return Err(TsgoJsonRpcProviderErrorV0::RpcError {
                method: "collect".into(),
                message: "Mismatched position and span projects.".into(),
            });
        }
        if cancellation.is_cancelled() {
            return Err(TsgoJsonRpcProviderErrorV0::Cancelled {
                phase: "beforeBatch",
            });
        }
        let mut conflict_retry = false;
        let mut disk_retry = false;
        loop {
            let docs = Arc::clone(&self.overlays.read().unwrap_or_else(|e| e.into_inner()));
            let aliases =
                aliases::EditorPaths::observe(docs.keys().cloned()).map_err(|message| {
                    TsgoJsonRpcProviderErrorV0::RpcError {
                        method: "resolveEditorPaths".into(),
                        message,
                    }
                })?;
            let reader = self.reader(request, aliases.view(&docs));
            if let Some((positions, spans, result)) = &reader.cached
                && positions == request
                && spans == span_request
            {
                if aliases.current()
                    && reader
                        .reads
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .current(osvfs::fs())
                {
                    if cancellation.is_cancelled() {
                        return Err(TsgoJsonRpcProviderErrorV0::Cancelled {
                            phase: "beforeCacheHit",
                        });
                    }
                    return Ok(result.clone());
                }
                self.projects
                    .remove(&(request.workspace_root.clone(), request.config_path.clone()));
                if cancellation.is_cancelled() {
                    return Err(TsgoJsonRpcProviderErrorV0::Cancelled {
                        phase: "staleCacheHit",
                    });
                }
                if disk_retry {
                    break;
                }
                disk_retry = true;
                conflict_retry = false;
                continue;
            }
            reader.cached = None;
            reader
                .reads
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .issues
                .begin();
            let result =
                reader
                    .provider
                    .collect_type_facts_batch(request, span_request, cancellation);
            // Editor input is immutable while this batch holds &mut self.
            // The filesystem can change independently while tsrs works.
            if !aliases.current()
                || !reader
                    .reads
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .current(osvfs::fs())
            {
                self.projects
                    .remove(&(request.workspace_root.clone(), request.config_path.clone()));
                if cancellation.is_cancelled() {
                    return Err(TsgoJsonRpcProviderErrorV0::Cancelled {
                        phase: "staleBatch",
                    });
                }
                if disk_retry {
                    break;
                }
                disk_retry = true;
                conflict_retry = false;
                continue;
            }
            if cancellation.is_cancelled() {
                return Err(TsgoJsonRpcProviderErrorV0::Cancelled {
                    phase: "beforePublication",
                });
            }
            let result = result?;
            let conflicts = {
                let inputs = reader.reads.lock().unwrap_or_else(|e| e.into_inner());
                let issues = &inputs.issues;
                (!issues.conflicted_configs.is_subset(&issues.blocked_configs))
                    .then(|| issues.conflicted_configs.clone())
            };
            if let Some(conflicts) = conflicts {
                // tsrs can choose the first of two invalid registrations.
                // Re-run the same project with just Omena's disputed mapping
                // withheld. Keep ordinary expressions and other projects live.
                let key = (request.workspace_root.clone(), request.config_path.clone());
                let Some(old) = self.projects.remove(&key) else {
                    break;
                };
                if conflict_retry {
                    break;
                }
                let old_reads = Arc::clone(&old.reads);
                drop(old);
                let reader = self.reader(request, aliases.view(&docs));
                let mut reads = reader.reads.lock().unwrap_or_else(|e| e.into_inner());
                *reads = std::mem::take(&mut *old_reads.lock().unwrap_or_else(|e| e.into_inner()));
                reads.issues.blocked_configs.extend(conflicts);
                conflict_retry = true;
                continue;
            }
            reader.cached = Some((request.clone(), span_request.clone(), result.clone()));
            return Ok(result);
        }
        Err(TsgoJsonRpcProviderErrorV0::RpcError {
            method: "revalidateProjectInputs".into(),
            message: "Project inputs changed during TypeScript analysis.".into(),
        })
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

    // A mapper-enabled project and a trusted, explicitly supplied virtual
    // project are separate inputs. Do not execute the project's command just
    // to recover the finite keys of an in-memory CSS declaration.
    #[test]
    fn overlay_project_preserves_css_keys_across_edits_without_running_a_mapper()
    -> Result<(), Box<dyn std::error::Error>> {
        use omena_tsgo_client::TsgoSpanTypeFactTargetV0;
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("omena-tsrs-map-{}-{unique}", std::process::id()));
        std::fs::create_dir(&root)?;
        let project = r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler","types":[]},"files":["main.ts"],"contentMappers":[{"package":"fixture-only"}]}"#;
        let package = root.join("node_modules/fixture-only");
        std::fs::create_dir_all(&package)?;
        std::fs::write(
            package.join("package.json"),
            r#"{"name":"fixture-only","version":"0.0.1","typescript":{"contentMapper":{"compilerOptions":[],"dynamicConfig":false,"exec":["must-never-run"],"extensions":[".module.css"]}}}"#,
        )?;
        std::fs::write(root.join("tsconfig.json"), project)?;
        let source = "import s from './button.module.css'; declare const key: keyof typeof s; export const selected = s[key];";
        std::fs::write(root.join("main.ts"), source)?;
        std::fs::write(root.join("button.module.css"), ".primary{} .other{}")?;
        let path = |name: &str| root.join(name).to_string_lossy().into_owned();
        let position = source.rfind("key").ok_or("expected indexed access")? as u32;
        let virtual_config = path("tsconfig.fixture.json");
        let request = TsgoTypeFactRequestV0 {
            workspace_root: path(""),
            config_path: virtual_config.clone(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: path("main.ts"),
                expression_id: "key".into(),
                position,
            }],
        };
        let spans = TsgoSpanTypeFactRequestV0::new(
            request.workspace_root.clone(),
            virtual_config.clone(),
            vec![TsgoSpanTypeFactTargetV0::new(
                path("main.ts"),
                "key-span".into(),
                position,
                position + 3,
            )],
        );
        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        let sidecar = path("button.module.css.d.ts");
        std::fs::write(
            &sidecar,
            "declare const s: { stale: string }; export default s;",
        )?;
        for (rev, key) in [(1, "primary"), (2, "secondary"), (3, "primary")] {
            oracle.sync_overlay_documents(
                rev,
                &[
                    TypeFactDocumentOverlayV0 {
                        file_path: virtual_config.clone(),
                        content: r#"{"extends":"./tsconfig.json","contentMappers":[]}"#.into(),
                    },
                    TypeFactDocumentOverlayV0 {
                        file_path: sidecar.clone(),
                        content: format!(
                            "declare const s: {{ {key}: string, other: string }}; export default s;"
                        ),
                    },
                    TypeFactDocumentOverlayV0 {
                        file_path: path("button.module.css"),
                        content: format!(".{key}{{}} .other{{}}"),
                    },
                ],
            );
            let out =
                oracle.collect_type_facts_batch(&request, &spans, &TsgoNeverCancelledTokenV0)?;
            assert_eq!(
                out.type_fact_entries[0].resolved_type.values,
                ["other", key]
            );
            assert_eq!(out.span_type_fact_entries[0].outcome, "resolved");
            assert_eq!(
                out.span_type_fact_entries[0].resolved_type.values,
                ["other", key]
            );
        }
        assert_eq!(oracle.session_creation_count(), 1);
        assert_eq!(oracle.incremental_update_count(), 2);
        assert!(!root.join("tsconfig.fixture.json").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("tsconfig.json"))?,
            project
        );
        assert!(std::fs::read_to_string(sidecar)?.contains("stale"));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn overlay_paths_have_consistent_stat_and_directory_views()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        let fs = OmenaOverlayFs::new(osvfs::fs(), Arc::clone(&oracle.overlays));
        let parent = std::env::temp_dir().join(format!("omena-overlay-{}", std::process::id()));
        let root = normalize_overlay_key(&parent.to_string_lossy());
        let file = format!("{root}/nested/button.module.css.d.ts");
        let text = "export const 버튼 = '🍎';";
        oracle.sync_overlay_documents(
            1,
            &[TypeFactDocumentOverlayV0 {
                file_path: file.clone(),
                content: text.to_owned(),
            }],
        );
        assert!(fs.directory_exists(&root));
        assert!(fs.stat(&root).ok_or("directory missing")?.is_dir());
        assert_eq!(fs.get_accessible_entries(&root).directories, ["nested"]);
        assert_eq!(
            fs.get_accessible_entries(&format!("{root}/nested")).files,
            ["button.module.css.d.ts"]
        );
        assert_eq!(
            fs.stat(&file).ok_or("file missing")?.size(),
            text.len() as i64
        );
        assert_eq!(fs.realpath(&file), file);
        assert!(!parent.exists());
        oracle.sync_overlay_documents(2, &[]);
        assert!(!fs.directory_exists(&root));
        assert!(!fs.file_exists(&file));
        assert!(fs.stat(&file).is_none());
        Ok(())
    }

    #[test]
    fn workspace_consumption_is_independent_even_for_shared_imports()
    -> Result<(), Box<dyn std::error::Error>> {
        use omena_tsgo_client::TsgoSpanTypeFactTargetV0;
        struct Cancel;
        impl TsgoCancellationTokenV0 for Cancel {
            fn is_cancelled(&self) -> bool {
                true
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "omena-readers-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir)?;
        let shared = dir.join("shared.module.css.d.ts");
        let decl = |name: &str| {
            format!("declare const s: {{ {name}: string, other: string }}; export default s;")
        };
        std::fs::write(&shared, decl("disk"))?;
        let source = "import s from '../shared.module.css'; declare const key: keyof typeof s; export const value = s[key];";
        let pos = source.rfind("key").ok_or("key missing")? as u32;
        let mut requests = Vec::new();
        for root in [dir.join("one"), dir.join("two")] {
            std::fs::create_dir(&root)?;
            std::fs::write(root.join("main.ts"), source)?;
            std::fs::write(
                root.join("tsconfig.json"),
                r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","types":[]},"files":["main.ts"]}"#,
            )?;
            let file = root.join("main.ts").to_string_lossy().to_string();
            let workspace = root.to_string_lossy().to_string();
            let config = root.join("tsconfig.json").to_string_lossy().to_string();
            requests.push((
                TsgoTypeFactRequestV0 {
                    workspace_root: workspace.clone(),
                    config_path: config.clone(),
                    targets: vec![TsgoTypeFactTargetV0 {
                        file_path: file.clone(),
                        expression_id: "key".into(),
                        position: pos,
                    }],
                },
                TsgoSpanTypeFactRequestV0::new(
                    workspace,
                    config,
                    vec![TsgoSpanTypeFactTargetV0::new(
                        file,
                        "span".into(),
                        pos,
                        pos + 3,
                    )],
                ),
            ));
        }
        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        for (rev, key, readers) in [
            (1, "first", &[0, 1][..]),
            (2, "next", &[1, 0]),
            (3, "edited", &[0]),
            (4, "again", &[0, 1]),
            (5, "disk", &[1, 0]),
        ] {
            let overlays = if key == "disk" {
                Vec::new()
            } else {
                vec![TypeFactDocumentOverlayV0 {
                    file_path: shared.to_string_lossy().into_owned(),
                    content: decl(key),
                }]
            };
            oracle.sync_overlay_documents(rev, &overlays);
            if rev == 2 {
                let (request, spans) = &requests[0];
                assert!(
                    oracle
                        .collect_type_facts_batch(request, spans, &Cancel)
                        .is_err()
                );
            }
            for &index in readers {
                let (request, spans) = &requests[index];
                let result =
                    oracle.collect_type_facts_batch(request, spans, &TsgoNeverCancelledTokenV0)?;
                let mut expected = [key, "other"];
                expected.sort();
                assert_eq!(
                    result.type_fact_entries[0].resolved_type.values, expected,
                    "root {index}, revision {rev}"
                );
                assert_eq!(
                    result.span_type_fact_entries[0].resolved_type.values,
                    expected
                );
            }
        }
        assert_eq!(oracle.session_creation_count(), 2);
        assert_eq!(oracle.incremental_update_count(), 7);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
