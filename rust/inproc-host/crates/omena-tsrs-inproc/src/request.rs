//! Common request boundary for the companion addon and in-process CLI.
//! The caller owns transport lifetime, the oracle owns project state.
use super::{MapperIssue, OverlayUpdate, TsrsInProcessTypeFactOracleV0};
use omena_tsgo_client::{
    SourceTypeFactOracleV0, TsgoNeverCancelledTokenV0, TsgoSpanTypeFactRequestV0,
    TsgoSpanTypeFactResultEntryV0, TsgoSpanTypeFactTargetV0, TsgoTypeFactRequestV0,
    TsgoTypeFactResultEntryV0, TsgoTypeFactTargetV0, TypeFactDocumentOverlayV0,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    workspace_root: String,
    config_path: String,
    #[serde(default)]
    targets: Vec<TsgoTypeFactTargetV0>,
    #[serde(default)]
    span_targets: Vec<TsgoSpanTypeFactTargetV0>,
    #[serde(default)]
    overlays: Vec<TypeFactDocumentOverlayV0>,
    #[serde(default)]
    snapshot_revision: u64,
    #[serde(default)]
    overlay_update: Option<OverlayUpdate>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Output<'a> {
    provider_id: &'static str,
    engine_fingerprint: &'a str,
    type_fact_entries: Vec<TsgoTypeFactResultEntryV0>,
    span_type_fact_entries: Vec<TsgoSpanTypeFactResultEntryV0>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    mapper_issues: Vec<MapperIssue>,
}

pub fn collect_with_oracle(
    oracle: &mut TsrsInProcessTypeFactOracleV0,
    input_json: &str,
) -> Result<String, String> {
    let input: Input =
        serde_json::from_str(input_json).map_err(|err| format!("invalid input JSON: {err}"))?;
    if let Some(update) = input.overlay_update {
        oracle.apply_overlay_update(input.snapshot_revision, update, &input.overlays)?;
    } else if !input.overlays.is_empty() || input.snapshot_revision > 0 {
        if oracle.has_overlay_owners() {
            return Err("A global overlay snapshot cannot replace active editor owners.".into());
        }
        oracle.sync_overlay_documents(input.snapshot_revision, &input.overlays);
    }
    let request = TsgoTypeFactRequestV0 {
        workspace_root: input.workspace_root,
        config_path: input.config_path,
        targets: input.targets,
    };
    let spans = TsgoSpanTypeFactRequestV0::new(
        request.workspace_root.clone(),
        request.config_path.clone(),
        input.span_targets,
    );
    let collected = oracle
        .collect_type_facts_batch(&request, &spans, &TsgoNeverCancelledTokenV0)
        .map_err(|err| format!("tsrs in-process type-fact collection failed: {err:?}"))?;
    let output = Output {
        provider_id: oracle.provider_id(),
        engine_fingerprint: oracle.engine_fingerprint(),
        type_fact_entries: collected.type_fact_entries,
        span_type_fact_entries: collected.span_type_fact_entries,
        mapper_issues: oracle.mapper_issues_for(&request.workspace_root, &request.config_path),
    };
    serde_json::to_string(&output).map_err(|err| format!("failed to serialize output JSON: {err}"))
}
