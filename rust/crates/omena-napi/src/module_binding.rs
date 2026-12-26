//! Objects crossing the selected-module boundary. Keep the original JS object until
//! the owning serde model validates it (including unknown fields and integer widths).
use napi::bindgen_prelude::{Function, JsObjectValue, Object};
use napi_derive::napi;
use omena_query::{
    OmenaBundlerHostInputPlanV0, OmenaBundlerHostSourceRequestsV0, OmenaSdkResponsePartitionV0,
    OmenaSdkSnapshotResponseV0,
};

#[napi(object, object_from_js = false)]
pub struct OmenaNapiRequestsV0 {
    #[napi(js_name = "protocolVersion", ts_type = "'0'")]
    pub protocol_version: String,
    pub complete: bool,
    #[napi(ts_type = "readonly OmenaBundlerHostSourceOccurrenceV0[]")]
    pub occurrences: serde_json::Value,
}

impl OmenaNapiRequestsV0 {
    pub(crate) fn from_query(result: OmenaBundlerHostSourceRequestsV0) -> napi::Result<Self> {
        Ok(Self {
            protocol_version: result.protocol_version,
            complete: result.complete,
            occurrences: serde_json::to_value(result.occurrences)?,
        })
    }
}

#[napi(object, object_from_js = false)]
pub struct OmenaNapiPlanV0 {
    #[napi(ts_type = "readonly OmenaBundlerHostDependencyV0[]")]
    pub requests: Option<serde_json::Value>,
    pub dialect: String,
    pub planned_pass_ids: Vec<String>,
    pub composition_imports: Vec<String>,
    pub value_imports: Option<Vec<String>>,
    pub stylesheet_imports: Option<Vec<String>>,
}

impl OmenaNapiPlanV0 {
    pub(crate) fn from_query(plan: OmenaBundlerHostInputPlanV0) -> napi::Result<Self> {
        Ok(Self {
            requests: plan.requests.map(serde_json::to_value).transpose()?,
            dialect: plan.dialect,
            planned_pass_ids: plan.planned_pass_ids,
            composition_imports: plan.composition_imports,
            value_imports: plan.value_imports,
            stylesheet_imports: plan.stylesheet_imports,
        })
    }
}

#[napi(object, object_from_js = false)]
pub struct OmenaNapiModuleSnapshotV0 {
    #[napi(ts_type = "OmenaWorkspaceSnapshotIdV0")]
    pub snapshot_id: serde_json::Value,
    #[napi(ts_type = "OmenaSdkResponsePartitionV0")]
    pub partition: &'static str,
    pub workspace_root: String,
}

fn partition(value: OmenaSdkResponsePartitionV0) -> &'static str {
    match value {
        OmenaSdkResponsePartitionV0::Public => "public",
        OmenaSdkResponsePartitionV0::Debug => "debug",
    }
}

fn snapshot(id: omena_query::OmenaWorkspaceSnapshotIdV0) -> napi::Result<serde_json::Value> {
    if id.value > (1u64 << 53) - 1 {
        return Err(napi::Error::from_reason(
            "Snapshot id exceeds the JS safe integer range",
        ));
    }
    Ok(serde_json::to_value(id)?)
}

impl OmenaNapiModuleSnapshotV0 {
    pub(crate) fn from_query(value: OmenaSdkSnapshotResponseV0) -> napi::Result<Self> {
        Ok(Self {
            snapshot_id: snapshot(value.snapshot_id)?,
            partition: partition(value.partition),
            workspace_root: value.workspace_root,
        })
    }
}

#[napi(object, object_from_js = false)]
pub struct OmenaNapiEntryResponseV0<'env> {
    #[napi(ts_type = "OmenaWorkspaceSnapshotIdV0")]
    pub snapshot_id: serde_json::Value,
    #[napi(ts_type = "OmenaSdkResponsePartitionV0")]
    pub partition: &'static str,
    #[napi(ts_type = "OmenaSdkModuleBuildResultV0")]
    pub payload: Object<'env>,
}

impl OmenaNapiEntryResponseV0<'_> {
    pub(crate) fn from_query(
        env: napi::Env,
        id: omena_query::OmenaWorkspaceSnapshotIdV0,
        response_partition: OmenaSdkResponsePartitionV0,
        payload: serde_json::Value,
    ) -> napi::Result<Self> {
        // N-API's generic map serializer assigns properties. JSON.parse defines
        // own data properties even for literal CSS keys named "__proto__".
        let json: napi::JSON = env.get_global()?.get_named_property_unchecked("JSON")?;
        let parse: Function<String, Object<'_>> = json.get_named_property("parse")?;
        Ok(Self {
            snapshot_id: snapshot(id)?,
            partition: partition(response_partition),
            payload: parse.call(serde_json::to_string(&payload)?)?,
        })
    }
}
