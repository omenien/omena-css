//! In-process Rust TypeScript 7.1 type-fact oracle backed by `oxc-project/tsrs`.
//!
//! Links `tsrs_api` and `tsrs_vfs` (including embedded TypeScript 7.1 `lib.*.d.ts`)
//! directly inside the Omena Rust host process so `omena-lsp-server`, `omena-cli`,
//! and `@omena/napi` resolve exact finite TypeScript literal domains with zero
//! child processes, zero stdio pipes, and zero disk writes for unsaved overlays.

use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, RwLock},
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

type SharedOverlayMap = Arc<RwLock<BTreeMap<String, String>>>;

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
        guard.get(key.as_str()).cloned()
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

/// In-process `TsgoJsonRpcProviderTransportV0` dispatching directly into
/// `tsrs_api::Session::handle_request` without spawning any child process.
pub struct TsrsInProcessTransport {
    overlays: SharedOverlayMap,
    sessions: BTreeMap<String, Arc<Session>>,
}

impl fmt::Debug for TsrsInProcessTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TsrsInProcessTransport")
            .field("workspace_count", &self.sessions.len())
            .finish()
    }
}

impl TsrsInProcessTransport {
    pub fn new(overlays: SharedOverlayMap) -> Self {
        Self {
            overlays,
            sessions: BTreeMap::new(),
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
        self.sessions
            .insert(workspace_root.to_string(), Arc::clone(&session));
        session
    }

    fn extract_method_and_params(
        method: &str,
        frame: &[u8],
    ) -> Result<(String, Vec<u8>), TsgoJsonRpcIoErrorV0> {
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
        // TypeScript 7.1 split initial snapshot creation (`createSnapshot`) from
        // incremental snapshot updates (`updateSnapshot` with a parent snapshot ID).
        let effective_method = if method == "updateSnapshot"
            && params
                .get("snapshot")
                .is_none_or(serde_json::Value::is_null)
        {
            "createSnapshot".to_string()
        } else {
            method.to_string()
        };
        let params_bytes = serde_json::to_vec(&params).map_err(|err| {
            TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            ))
        })?;
        Ok((effective_method, params_bytes))
    }
}

impl TsgoJsonRpcProviderTransportV0 for TsrsInProcessTransport {
    fn send_json_rpc_request(
        &mut self,
        workspace_root: &str,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
        let (effective_method, params_bytes) =
            Self::extract_method_and_params(request.method.as_str(), request.frame.as_slice())?;
        let session = self.session_for_workspace(workspace_root);
        let envelope =
            match session.handle_request(effective_method.as_str(), params_bytes.as_slice()) {
                Ok(Response::Json(json_text)) => {
                    let result: serde_json::Value = serde_json::from_str(json_text.as_str())
                        .map_err(|err| {
                            TsgoJsonRpcIoErrorV0::Io(std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                err.to_string(),
                            ))
                        })?;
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
        self.sessions.remove(workspace_root);
        Ok(true)
    }
}

/// First-party in-process `SourceTypeFactOracleV0` backed by `oxc-project/tsrs`.
pub struct TsrsInProcessTypeFactOracleV0 {
    overlays: SharedOverlayMap,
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
        let transport = TsrsInProcessTransport::new(Arc::clone(&overlays));
        Self {
            overlays,
            provider: TsgoJsonRpcTypeFactProviderV0::new(transport),
            fingerprint: "inproc:tsrs-7.1.0-beta.tsrs9".to_string(),
            last_snapshot_id: 0,
        }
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
        if let Ok(mut guard) = self.overlays.write() {
            guard.clear();
            for overlay in overlays {
                guard.insert(
                    normalize_overlay_key(overlay.file_path.as_str()),
                    overlay.content.clone(),
                );
            }
        }
        if snapshot_id != self.last_snapshot_id {
            self.last_snapshot_id = snapshot_id;
            // Recreate session snapshots cleanly when workspace overlays advance.
            let fresh_transport = TsrsInProcessTransport::new(Arc::clone(&self.overlays));
            self.provider = TsgoJsonRpcTypeFactProviderV0::new(fresh_transport);
        }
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
}
