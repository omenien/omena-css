//! wasm-bindgen imports are declarations only. The owner of each request below
//! decodes its input and returns the corresponding versioned model. No host cast
//! can bypass serde validation.
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const BUNDLER_HOST_TYPES: &str =
    include_str!("../../../../packages/css-build-adapter/bundler-host-contract.generated.d.ts");

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "OmenaBundlerHostSourceRequestInputV0")]
    pub type SourceInputV0;
    #[wasm_bindgen(typescript_type = "OmenaBundlerHostSourceRequestsV0")]
    pub type SourceRequestsV0;
    #[wasm_bindgen(typescript_type = "OmenaBundlerHostPlanRequestV0")]
    pub type PlanRequestV0;
    #[wasm_bindgen(typescript_type = "OmenaBundlerHostInputPlanV0")]
    pub type InputPlanV0;
    #[wasm_bindgen(typescript_type = "OmenaBundlerHostModuleInputsV0")]
    pub type ModuleInputsV0;
    #[wasm_bindgen(typescript_type = "OmenaSdkSnapshotResponseV0")]
    pub type SnapshotV0;
    #[wasm_bindgen(typescript_type = "readonly EngineNapiStyleSourceInputV0[]")]
    pub type StylesV0;
    #[wasm_bindgen(typescript_type = "EngineNapiTargetTransformOptionsV0 | null | undefined")]
    pub type TargetOptionsV0;
    #[wasm_bindgen(typescript_type = "readonly string[] | null | undefined")]
    pub type PassesV0;
    #[wasm_bindgen(typescript_type = "EngineNapiTransformExecutionContextV0 | null | undefined")]
    pub type ContextV0;
    #[wasm_bindgen(
        typescript_type = "readonly EngineNapiStylePackageManifestV0[] | null | undefined"
    )]
    pub type ManifestsV0;
    #[wasm_bindgen(typescript_type = "EngineNapiConsumerBuildSummaryV0")]
    pub type BuildSummaryV0;
}

impl SourceRequestsV0 {
    pub(crate) fn encode(
        value: &omena_query::OmenaBundlerHostSourceRequestsV0,
    ) -> Result<Self, JsValue> {
        super::to_json_compatible_js_value(value).map(JsCast::unchecked_into)
    }
}

impl InputPlanV0 {
    pub(crate) fn encode(
        value: &omena_query::OmenaBundlerHostInputPlanV0,
    ) -> Result<Self, JsValue> {
        super::sdk_workspace::to_value(value).map(JsCast::unchecked_into)
    }
}

impl SnapshotV0 {
    pub(crate) fn encode(value: &omena_query::OmenaSdkSnapshotResponseV0) -> Result<Self, JsValue> {
        super::sdk_workspace::to_value(value).map(JsCast::unchecked_into)
    }
}

impl BuildSummaryV0 {
    pub(crate) fn encode(
        value: &omena_query::OmenaQueryConsumerBuildSummaryV0,
    ) -> Result<Self, JsValue> {
        super::to_json_compatible_js_value(value).map(JsCast::unchecked_into)
    }
}
