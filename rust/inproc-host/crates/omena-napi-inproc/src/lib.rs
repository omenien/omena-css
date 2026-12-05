//! Node N-API bindings exposing Omena's in-process `oxc-project/tsrs` TypeScript 7.1
//! type-fact oracle directly to `@omena/eslint-plugin`, `@omena/vite-plugin`,
//! `@omena/postcss-plugin`, and Node verification tooling.

use std::sync::Mutex;

use napi::{Error as NapiError, Result as NapiResult};
use napi_derive::napi;
use omena_tsgo_client::{
    SourceTypeFactOracleV0, TsgoNeverCancelledTokenV0, TsgoSpanTypeFactRequestV0,
    TsgoSpanTypeFactTargetV0, TsgoTypeFactRequestV0, TsgoTypeFactTargetV0,
    TypeFactDocumentOverlayV0,
};
use omena_tsrs_inproc::TsrsInProcessTypeFactOracleV0;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NapiCollectTypeFactsInputV0 {
    workspace_root: String,
    config_path: String,
    #[serde(default)]
    targets: Vec<NapiPositionTargetV0>,
    #[serde(default)]
    span_targets: Vec<NapiSpanTargetV0>,
    #[serde(default)]
    overlays: Vec<TypeFactDocumentOverlayV0>,
    #[serde(default)]
    snapshot_revision: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NapiPositionTargetV0 {
    file_path: String,
    expression_id: String,
    position: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NapiSpanTargetV0 {
    file_path: String,
    expression_id: String,
    start_position: u32,
    end_position: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NapiCollectTypeFactsOutputV0 {
    provider_id: &'static str,
    engine_fingerprint: String,
    type_fact_entries: Vec<omena_tsgo_client::TsgoTypeFactResultEntryV0>,
    span_type_fact_entries: Vec<omena_tsgo_client::TsgoSpanTypeFactResultEntryV0>,
}

fn collect_with_oracle(
    oracle: &mut TsrsInProcessTypeFactOracleV0,
    input_json: &str,
) -> Result<String, String> {
    let input: NapiCollectTypeFactsInputV0 =
        serde_json::from_str(input_json).map_err(|err| format!("invalid input JSON: {err}"))?;
    if !input.overlays.is_empty() || input.snapshot_revision > 0 {
        oracle.sync_overlay_documents(input.snapshot_revision, input.overlays.as_slice());
    }
    let request = TsgoTypeFactRequestV0 {
        workspace_root: input.workspace_root.clone(),
        config_path: input.config_path.clone(),
        targets: input
            .targets
            .into_iter()
            .map(|target| TsgoTypeFactTargetV0 {
                file_path: target.file_path,
                expression_id: target.expression_id,
                position: target.position,
            })
            .collect(),
    };
    let span_request = TsgoSpanTypeFactRequestV0::new(
        input.workspace_root,
        input.config_path,
        input
            .span_targets
            .into_iter()
            .map(|target| {
                TsgoSpanTypeFactTargetV0::new(
                    target.file_path,
                    target.expression_id,
                    target.start_position,
                    target.end_position,
                )
            })
            .collect(),
    );
    let collected = oracle
        .collect_type_facts_batch(&request, &span_request, &TsgoNeverCancelledTokenV0)
        .map_err(|err| format!("tsrs in-process type-fact collection failed: {err:?}"))?;
    let output = NapiCollectTypeFactsOutputV0 {
        provider_id: oracle.provider_id(),
        engine_fingerprint: oracle.engine_fingerprint().to_string(),
        type_fact_entries: collected.type_fact_entries,
        span_type_fact_entries: collected.span_type_fact_entries,
    };
    serde_json::to_string(&output).map_err(|err| format!("failed to serialize output JSON: {err}"))
}

/// One-shot in-process `tsrs` TypeScript 7.1 type-fact collection for Node plugins.
#[napi]
pub fn collect_type_facts_in_process_json(input_json: String) -> NapiResult<String> {
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    collect_with_oracle(&mut oracle, input_json.as_str()).map_err(NapiError::from_reason)
}

/// Long-lived stateful in-process `tsrs` session for warm ESLint / Vite / PostCSS plugin runs.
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
    pub fn provider_id(&self) -> NapiResult<String> {
        let guard = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        Ok(guard.provider_id().to_string())
    }

    #[napi]
    pub fn engine_fingerprint(&self) -> NapiResult<String> {
        let guard = self
            .oracle
            .lock()
            .map_err(|_| NapiError::from_reason("tsrs session lock poisoned"))?;
        Ok(guard.engine_fingerprint().to_string())
    }

    #[napi]
    pub fn collect_type_facts_json(&self, input_json: String) -> NapiResult<String> {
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
