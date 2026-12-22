//! Companion Node-API bindings for the isolated in-process TypeScript oracle.

use std::sync::Mutex;

use napi::Error as NapiError;
use napi_derive::napi;
use omena_tsgo_client::SourceTypeFactOracleV0;
use omena_tsrs_inproc::{TsrsInProcessTypeFactOracleV0, collect_with_oracle};

/// Collect a single self-contained batch.
#[napi]
pub fn collect_type_facts_in_process_json(input_json: String) -> napi::Result<String> {
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    collect_with_oracle(&mut oracle, input_json.as_str()).map_err(NapiError::from_reason)
}

/// Resident in-process `tsrs` session with independent project readers.
#[napi]
pub struct OmenaTsrsInProcSessionV0 {
    oracle: Mutex<TsrsInProcessTypeFactOracleV0>,
}

#[napi]
impl OmenaTsrsInProcSessionV0 {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self {
            oracle: Mutex::new(TsrsInProcessTypeFactOracleV0::new()),
        }
    }

    #[napi]
    pub fn close_workspace(&self, workspace_root: String) -> napi::Result<u32> {
        let mut oracle = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        Ok(oracle.close_workspace(&workspace_root) as u32)
    }

    #[napi]
    pub fn release_overlay_owner(&self, owner: String, revision: f64) -> napi::Result<()> {
        let mut oracle = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        if !revision.is_finite()
            || revision <= 0.0
            || revision.fract() != 0.0
            || revision > 9_007_199_254_740_991.0
        {
            return Err(NapiError::from_reason("Invalid overlay owner revision."));
        }
        oracle
            .release_overlay_owner(&owner, revision as u64)
            .map_err(NapiError::from_reason)
    }

    #[napi]
    pub fn provider_id(&self) -> napi::Result<String> {
        let guard = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        Ok(guard.provider_id().to_string())
    }

    #[napi]
    pub fn engine_fingerprint(&self) -> napi::Result<String> {
        let guard = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        Ok(guard.engine_fingerprint().to_string())
    }

    #[napi]
    pub fn collect_type_facts_json(&self, input_json: String) -> napi::Result<String> {
        let mut guard = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        collect_with_oracle(&mut guard, input_json.as_str()).map_err(NapiError::from_reason)
    }
}

impl Default for OmenaTsrsInProcSessionV0 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn napi_inproc_session_resolves_union_and_overlay_without_child_process()
    -> Result<(), Box<dyn std::error::Error>> {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .ok_or("resolve repo root")?;
        let ws = std::fs::canonicalize(
            repo_root.join("test/_fixtures/type-fact-backend-parity/literal-union"),
        )?;
        let app = ws.join("src/App.ts");
        let text = std::fs::read_to_string(&app)?;
        let pos = text.rfind("variant").ok_or("locate variant")? as u32;

        let mut oracle = TsrsInProcessTypeFactOracleV0::new();
        let payload = json!({
            "workspaceRoot": ws.to_string_lossy(),
            "configPath": ws.join("tsconfig.json").to_string_lossy(),
            "targets": [{
                "filePath": app.to_string_lossy(),
                "expressionId": "napi:variant",
                "position": pos,
            }],
        });
        let raw = collect_with_oracle(&mut oracle, payload.to_string().as_str())
            .map_err(|err| format!("collect_with_oracle failed: {err}"))?;
        let parsed: serde_json::Value = serde_json::from_str(raw.as_str())?;
        assert_eq!(parsed["providerId"], "tsrs-inproc");
        assert_eq!(
            parsed["typeFactEntries"][0]["resolvedType"]["values"],
            json!(["button-primary", "button-secondary"])
        );
        Ok(())
    }
}
#[cfg(test)]
mod mapper_tests;
