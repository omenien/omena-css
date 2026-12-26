//! Typed producers for source, resolution, and semantic engine-input facts.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, de};

pub mod engine_contract_v2_idl_generated;
mod expression_domain;
mod expression_index;
pub use expression_index::ExpressionIndex;
mod expression_semantics;
mod query_plan;
mod selector_usage;
mod semantic;
mod source_resolution;
mod source_side;
#[cfg(test)]
mod test_support;
mod type_facts;

pub use expression_domain::collect_expression_domain_flow_graphs;
pub use expression_domain::summarize_expression_domain_call_site_flow_analysis_input;
pub use expression_domain::summarize_expression_domain_candidates_input;
pub use expression_domain::summarize_expression_domain_canonical_candidate_bundle_input;
pub use expression_domain::summarize_expression_domain_canonical_producer_signal_input;
pub use expression_domain::summarize_expression_domain_control_flow_analysis_input;
pub use expression_domain::summarize_expression_domain_evaluator_candidates_input;
pub use expression_domain::summarize_expression_domain_flow_analysis_input;
pub use expression_domain::summarize_expression_domain_fragments_input;
pub use expression_domain::summarize_expression_domain_plan_input;
pub use expression_domain::summarize_expression_domain_provenance_explanations_input;
pub use expression_domain::summarize_expression_domain_reduced_product_iteration_input;
pub use expression_semantics::summarize_expression_semantics_candidates_input;
pub use expression_semantics::summarize_expression_semantics_canonical_candidate_bundle_input;
pub use expression_semantics::summarize_expression_semantics_canonical_producer_signal_input;
pub use expression_semantics::summarize_expression_semantics_evaluator_candidates_input;
pub use expression_semantics::summarize_expression_semantics_fragments_input;
pub use expression_semantics::summarize_expression_semantics_match_fragments_input;
pub use expression_semantics::summarize_expression_semantics_query_fragments_input;
pub use query_plan::summarize_query_plan_input;
pub use selector_usage::summarize_selector_usage_candidates_input;
pub use selector_usage::summarize_selector_usage_canonical_candidate_bundle_input;
pub use selector_usage::summarize_selector_usage_canonical_producer_signal_input;
pub use selector_usage::summarize_selector_usage_evaluator_candidates_input;
pub use selector_usage::summarize_selector_usage_fragments_input;
pub use selector_usage::summarize_selector_usage_plan_input;
pub use selector_usage::summarize_selector_usage_query_fragments_input;
pub use semantic::summarize_semantic_canonical_candidate_bundle_input;
pub use semantic::summarize_semantic_canonical_producer_signal_input;
pub use semantic::summarize_semantic_evaluator_candidates_input;
pub use source_resolution::summarize_source_resolution_candidates_input;
pub use source_resolution::summarize_source_resolution_canonical_candidate_bundle_input;
pub use source_resolution::summarize_source_resolution_canonical_producer_signal_input;
pub use source_resolution::summarize_source_resolution_evaluator_candidates_input;
pub use source_resolution::summarize_source_resolution_fragments_input;
pub use source_resolution::summarize_source_resolution_match_fragments_input;
pub use source_resolution::summarize_source_resolution_plan_input;
pub use source_resolution::summarize_source_resolution_query_fragments_input;
pub use source_side::summarize_source_side_canonical_candidate_bundle_input;
pub use source_side::summarize_source_side_canonical_producer_signal_input;
pub use source_side::summarize_source_side_evaluator_candidates_input;
pub use type_facts::summarize_type_fact_input;
pub type EngineWorkspace = engine_contract_v2_idl_generated::EngineWorkspaceV1Json;
impl EngineInputV2 {
    /// Typed callers may provide an explicit root to relate absolute and
    /// workspace-relative spellings. Never infer one from a common suffix.
    pub fn with_workspace_root(mut self, root: &str) -> Self {
        if let Some(workspace) = self.workspace.as_mut() {
            workspace.root = root.to_owned();
            return self;
        }
        self.workspace = Some(EngineWorkspace {
            root: root.to_owned(),
            classname_transform: engine_contract_v2_idl_generated::ClassnameTransformModeJson::AsIs,
            settings_key: "native".to_owned(),
        });
        self
    }

    pub fn untransformed_bindings(&self) -> bool {
        self.workspace.as_ref().is_none_or(|w| {
            w.classname_transform
                == engine_contract_v2_idl_generated::ClassnameTransformModeJson::AsIs
        })
    }
}
pub type EngineInputWireV2 = engine_contract_v2_idl_generated::EngineInputV2Json;
pub type StringTypeFactsV2 = engine_contract_v2_idl_generated::StringTypeFactsV2Json;
pub type Utf16CodeUnitLengthV2 = engine_contract_v2_idl_generated::Utf16CodeUnitLengthV2Json;
pub type TypeFactControlFlowBlockV2 =
    engine_contract_v2_idl_generated::TypeFactControlFlowBlockV2Json;
pub type TypeFactControlFlowGraphV2 =
    engine_contract_v2_idl_generated::TypeFactControlFlowGraphV2Json;
pub type TypeFactEntryV2 = engine_contract_v2_idl_generated::TypeFactEntryV2Json;

#[derive(Debug)]
pub struct EngineInputV2 {
    pub workspace: Option<engine_contract_v2_idl_generated::EngineWorkspaceV1Json>,
    pub version: String,
    pub sources: Vec<SourceAnalysisInputV2>,
    pub styles: Vec<StyleAnalysisInputV2>,
    pub type_facts: Vec<TypeFactEntryV2>,
}

impl<'de> Deserialize<'de> for EngineInputV2 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        EngineInputWireV2::deserialize(deserializer)?
            .try_into()
            .map_err(de::Error::custom)
    }
}

impl TryFrom<EngineInputWireV2> for EngineInputV2 {
    type Error = serde_json::Error;

    fn try_from(value: EngineInputWireV2) -> Result<Self, Self::Error> {
        Ok(Self {
            workspace: Some(value.workspace),
            version: value.version,
            sources: value
                .sources
                .into_iter()
                .map(SourceAnalysisInputV2::try_from)
                .collect::<Result<Vec<_>, _>>()?,
            styles: value
                .styles
                .into_iter()
                .map(StyleAnalysisInputV2::try_from)
                .collect::<Result<Vec<_>, _>>()?,
            type_facts: value.type_facts,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceAnalysisInputV2 {
    pub file_path: String,
    pub document: SourceDocumentV2,
}

impl TryFrom<engine_contract_v2_idl_generated::SourceAnalysisInputV2Json>
    for SourceAnalysisInputV2
{
    type Error = serde_json::Error;

    fn try_from(
        value: engine_contract_v2_idl_generated::SourceAnalysisInputV2Json,
    ) -> Result<Self, Self::Error> {
        Ok(Self {
            file_path: value.file_path,
            document: SourceDocumentV2 {
                file_path: value.document.file_path,
                style_imports: value.document.style_imports,
                class_expressions: value
                    .document
                    .class_expressions
                    .into_iter()
                    .map(|expression| ClassExpressionInputV2 {
                        id: expression.id,
                        kind: expression.kind,
                        scss_module_path: expression.scss_module_path,
                        range: expression.range.into(),
                        class_name: expression.class_name,
                        root_binding_decl_id: expression.root_binding_decl_id,
                        access_path: expression.access_path,
                    })
                    .collect(),
            },
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDocumentV2 {
    pub file_path: Option<String>,
    pub style_imports:
        Option<Vec<engine_contract_v2_idl_generated::EngineStyleImportBindingV2Json>>,
    pub class_expressions: Vec<ClassExpressionInputV2>,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct PositionV2 {
    pub line: usize,
    pub character: usize,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct RangeV2 {
    pub start: PositionV2,
    pub end: PositionV2,
}

impl From<engine_contract_v2_idl_generated::EnginePositionV2Json> for PositionV2 {
    fn from(value: engine_contract_v2_idl_generated::EnginePositionV2Json) -> Self {
        Self {
            line: value.line,
            character: value.character,
        }
    }
}

impl From<engine_contract_v2_idl_generated::EngineRangeV2Json> for RangeV2 {
    fn from(value: engine_contract_v2_idl_generated::EngineRangeV2Json) -> Self {
        Self {
            start: value.start.into(),
            end: value.end.into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BemSuffixInfoV2 {
    pub raw_token_range: RangeV2,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassExpressionInputV2 {
    pub id: String,
    pub kind: String,
    pub scss_module_path: String,
    pub range: RangeV2,
    pub class_name: Option<String>,
    pub root_binding_decl_id: Option<String>,
    pub access_path: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleAnalysisInputV2 {
    pub file_path: String,
    #[serde(default)]
    pub source: Option<String>,
    pub document: StyleDocumentV2,
}

impl TryFrom<engine_contract_v2_idl_generated::StyleAnalysisInputV2Json> for StyleAnalysisInputV2 {
    type Error = serde_json::Error;

    fn try_from(
        value: engine_contract_v2_idl_generated::StyleAnalysisInputV2Json,
    ) -> Result<Self, Self::Error> {
        Ok(Self {
            file_path: value.file_path,
            source: value.source,
            document: StyleDocumentV2 {
                file_path: value.document.file_path,
                selectors: value
                    .document
                    .selectors
                    .into_iter()
                    .map(|selector| StyleSelectorV2 {
                        name: selector.name,
                        view_kind: selector.view_kind,
                        canonical_name: selector.canonical_name,
                        range: selector.range.into(),
                        nested_safety: selector.nested_safety,
                        composes: selector.composes,
                        bem_suffix: selector.bem_suffix.map(|suffix| BemSuffixInfoV2 {
                            raw_token_range: suffix.raw_token_range.into(),
                        }),
                    })
                    .collect(),
            },
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleDocumentV2 {
    pub file_path: Option<String>,
    pub selectors: Vec<StyleSelectorV2>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleSelectorV2 {
    pub name: String,
    pub view_kind: String,
    pub canonical_name: Option<String>,
    pub range: RangeV2,
    pub nested_safety: Option<String>,
    pub composes: Option<Vec<engine_contract_v2_idl_generated::EngineComposesRefV2Json>>,
    pub bem_suffix: Option<BemSuffixInfoV2>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeFactInputSummaryV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub type_fact_count: usize,
    pub distinct_fact_files: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub constrained_kinds: BTreeMap<String, usize>,
    pub finite_value_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryPlanSummaryV0 {
    schema_version: &'static str,
    input_version: String,
    expression_semantics_ids: Vec<String>,
    source_expression_resolution_ids: Vec<String>,
    selector_usage_ids: Vec<String>,
    total_query_count: usize,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainPlanSummaryV0 {
    schema_version: &'static str,
    input_version: String,
    planned_expression_ids: Vec<String>,
    value_domain_kinds: BTreeMap<String, usize>,
    value_constraint_kinds: BTreeMap<String, usize>,
    constraint_detail_counts: ConstraintDetailCounts,
    finite_value_count: usize,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainFragmentV0 {
    pub expression_id: String,
    pub file_path: String,
    pub value_domain_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
    pub finite_value_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<ExpressionDomainFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainCandidateV0 {
    pub expression_id: String,
    pub file_path: String,
    pub value_domain_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
    pub finite_value_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub candidates: Vec<ExpressionDomainCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainCanonicalCandidateBundleV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub plan_summary: ExpressionDomainPlanSummaryV0,
    pub fragments: Vec<ExpressionDomainFragmentV0>,
    pub candidates: Vec<ExpressionDomainCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainEvaluatorCandidatePayloadV0 {
    pub expression_id: String,
    pub value_domain_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
    pub finite_value_count: usize,
    pub value_domain_derivation: omena_abstract_value::ReducedClassValueDerivationV0,
    pub value_domain_provenance_tree: omena_abstract_value::AbstractClassValueProvenanceTreeV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainEvaluatorCandidateV0 {
    pub kind: &'static str,
    pub file_path: String,
    pub query_id: String,
    pub payload: ExpressionDomainEvaluatorCandidatePayloadV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainEvaluatorCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub results: Vec<ExpressionDomainEvaluatorCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainCanonicalProducerSignalV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub canonical_bundle: ExpressionDomainCanonicalCandidateBundleV0,
    pub evaluator_candidates: ExpressionDomainEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainProvenanceExplanationsV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub input_version: String,
    pub explanation_count: usize,
    pub explanations: Vec<ExpressionDomainProvenanceExplanationV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainProvenanceExplanationV0 {
    pub expression_id: String,
    pub file_path: String,
    pub input_fact_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_constraint_kind: Option<String>,
    pub reduced_kind: &'static str,
    pub derivation: omena_abstract_value::ReducedClassValueDerivationV0,
    pub provenance_tree: omena_abstract_value::AbstractClassValueProvenanceTreeV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainFlowAnalysisV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub input_version: String,
    pub analyses: Vec<ExpressionDomainFlowAnalysisEntryV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainFlowAnalysisEntryV0 {
    pub graph_id: String,
    pub file_path: String,
    pub analysis: omena_abstract_value::ClassValueFlowAnalysisV0,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionDomainFlowGraphEntryV0 {
    pub graph_id: String,
    pub file_path: String,
    pub graph: omena_abstract_value::ClassValueFlowGraphV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainControlFlowAnalysisV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub input_version: String,
    pub analyses: Vec<ExpressionDomainControlFlowAnalysisEntryV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainControlFlowAnalysisEntryV0 {
    pub graph_id: String,
    pub file_path: String,
    pub analysis: omena_abstract_value::ClassValueControlFlowAnalysisV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainCallSiteFlowAnalysisV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub input_version: String,
    pub zero_cfa: omena_abstract_value::KLimitedCallSiteFlowAnalysisV0,
    pub one_cfa: omena_abstract_value::KLimitedCallSiteFlowAnalysisV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainReducedProductIterationV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub input_version: String,
    pub iteration_count: usize,
    pub iterations: Vec<ExpressionDomainReducedProductIterationEntryV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionDomainReducedProductIterationEntryV0 {
    pub expression_id: String,
    pub file_path: String,
    pub input_value_kind: String,
    pub axis_constraint_count: usize,
    pub iteration: omena_abstract_value::ReducedClassValueProductIterationV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsagePlanSummaryV0 {
    schema_version: &'static str,
    input_version: String,
    canonical_selector_names: Vec<String>,
    view_kind_counts: BTreeMap<String, usize>,
    nested_safety_counts: BTreeMap<String, usize>,
    composed_selector_count: usize,
    total_composes_refs: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageFragmentV0 {
    pub ordinal: usize,
    pub view_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nested_safety: Option<String>,
    pub composes_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<SelectorUsageFragmentV0>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageQueryFragmentV0 {
    pub query_id: String,
    pub canonical_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nested_safety: Option<String>,
    pub composes_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageQueryFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<SelectorUsageQueryFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageCandidateV0 {
    pub query_id: String,
    pub canonical_name: String,
    pub file_path: String,
    pub total_references: usize,
    pub direct_reference_count: usize,
    pub editable_direct_reference_count: usize,
    pub exact_reference_count: usize,
    pub inferred_or_better_reference_count: usize,
    pub has_expanded_references: bool,
    pub has_style_dependency_references: bool,
    pub has_any_references: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub candidates: Vec<SelectorUsageCandidateV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageEvaluatorCandidatePayloadV0 {
    pub canonical_name: String,
    pub total_references: usize,
    pub direct_reference_count: usize,
    pub editable_direct_reference_count: usize,
    pub exact_reference_count: usize,
    pub inferred_or_better_reference_count: usize,
    pub has_expanded_references: bool,
    pub has_style_dependency_references: bool,
    pub has_any_references: bool,
    pub all_sites: Vec<SelectorUsageReferenceSiteV0>,
    pub editable_direct_sites: Vec<SelectorUsageEditableDirectSiteV0>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageReferenceSiteV0 {
    pub file_path: String,
    pub range: RangeV2,
    pub expansion: String,
    pub reference_kind: String,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageEditableDirectSiteV0 {
    pub file_path: String,
    pub range: RangeV2,
    pub class_name: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageEvaluatorCandidateV0 {
    pub kind: &'static str,
    pub file_path: String,
    pub query_id: String,
    pub payload: SelectorUsageEvaluatorCandidatePayloadV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageEvaluatorCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub results: Vec<SelectorUsageEvaluatorCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageCanonicalCandidateBundleV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub query_fragments: Vec<SelectorUsageQueryFragmentV0>,
    pub fragments: Vec<SelectorUsageFragmentV0>,
    pub candidates: Vec<SelectorUsageCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsageCanonicalProducerSignalV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub canonical_bundle: SelectorUsageCanonicalCandidateBundleV0,
    pub evaluator_candidates: SelectorUsageEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionPlanSummaryV0 {
    schema_version: &'static str,
    input_version: String,
    planned_expression_ids: Vec<String>,
    expression_kind_counts: BTreeMap<String, usize>,
    distinct_style_file_paths: Vec<String>,
    symbol_ref_with_binding_count: usize,
    style_access_count: usize,
    style_access_path_depth_sum: usize,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionQueryFragmentV0 {
    pub query_id: String,
    pub expression_id: String,
    pub expression_kind: String,
    pub style_file_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionQueryFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<SourceResolutionQueryFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionMatchFragmentV0 {
    pub query_id: String,
    pub expression_id: String,
    pub style_file_path: String,
    pub selector_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finite_values: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionMatchFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<SourceResolutionMatchFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionCandidateV0 {
    pub query_id: String,
    pub expression_id: String,
    pub style_file_path: String,
    pub selector_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finite_values: Option<Vec<String>>,
    pub selector_certainty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty: Option<String>,
    pub selector_certainty_shape_kind: String,
    pub selector_certainty_shape_label: String,
    pub value_certainty_shape_kind: String,
    pub value_certainty_shape_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub candidates: Vec<SourceResolutionCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionCanonicalCandidateBundleV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub query_fragments: Vec<SourceResolutionQueryFragmentV0>,
    pub fragments: Vec<SourceResolutionFragmentV0>,
    pub match_fragments: Vec<SourceResolutionMatchFragmentV0>,
    pub candidates: Vec<SourceResolutionCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionEvaluatorCandidatePayloadV0 {
    pub expression_id: String,
    pub style_file_path: String,
    pub selector_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finite_values: Option<Vec<String>>,
    pub selector_certainty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty: Option<String>,
    pub selector_certainty_shape_kind: String,
    pub selector_certainty_shape_label: String,
    pub value_certainty_shape_kind: String,
    pub value_certainty_shape_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionEvaluatorCandidateV0 {
    pub kind: &'static str,
    pub file_path: String,
    pub query_id: String,
    pub payload: SourceResolutionEvaluatorCandidatePayloadV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionEvaluatorCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub results: Vec<SourceResolutionEvaluatorCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionCanonicalProducerSignalV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub canonical_bundle: SourceResolutionCanonicalCandidateBundleV0,
    pub evaluator_candidates: SourceResolutionEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSideCanonicalCandidateBundleV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub expression_semantics: ExpressionSemanticsCanonicalCandidateBundleV0,
    pub source_resolution: SourceResolutionCanonicalCandidateBundleV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSideEvaluatorCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub expression_semantics: ExpressionSemanticsEvaluatorCandidatesV0,
    pub source_resolution: SourceResolutionEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSideCanonicalProducerSignalV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub canonical_bundle: SourceSideCanonicalCandidateBundleV0,
    pub evaluator_candidates: SourceSideEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticCanonicalCandidateBundleV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub source_side: SourceSideCanonicalCandidateBundleV0,
    pub expression_domain: ExpressionDomainCanonicalCandidateBundleV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticEvaluatorCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub source_side: SourceSideEvaluatorCandidatesV0,
    pub expression_domain: ExpressionDomainEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticCanonicalProducerSignalV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub canonical_bundle: SemanticCanonicalCandidateBundleV0,
    pub evaluator_candidates: SemanticEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsFragmentV0 {
    query_id: String,
    expression_id: String,
    expression_kind: String,
    style_file_path: String,
    value_domain_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_may_include_other_chars: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsFragmentsV0 {
    schema_version: &'static str,
    input_version: String,
    fragments: Vec<ExpressionSemanticsFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsQueryFragmentV0 {
    pub query_id: String,
    pub expression_id: String,
    pub expression_kind: String,
    pub style_file_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsQueryFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<ExpressionSemanticsQueryFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsMatchFragmentV0 {
    pub query_id: String,
    pub expression_id: String,
    pub style_file_path: String,
    pub selector_names: Vec<String>,
    pub candidate_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finite_values: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsMatchFragmentsV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub fragments: Vec<ExpressionSemanticsMatchFragmentV0>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsCandidateV0 {
    pub query_id: String,
    pub expression_id: String,
    pub expression_kind: String,
    pub style_file_path: String,
    pub selector_names: Vec<String>,
    pub candidate_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finite_values: Option<Vec<String>>,
    pub value_domain_kind: String,
    pub selector_certainty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty: Option<String>,
    pub selector_certainty_shape_kind: String,
    pub selector_certainty_shape_label: String,
    pub value_certainty_shape_kind: String,
    pub value_certainty_shape_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub candidates: Vec<ExpressionSemanticsCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsCanonicalCandidateBundleV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub query_fragments: Vec<ExpressionSemanticsQueryFragmentV0>,
    pub fragments: Vec<ExpressionSemanticsFragmentV0>,
    pub match_fragments: Vec<ExpressionSemanticsMatchFragmentV0>,
    pub candidates: Vec<ExpressionSemanticsCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsEvaluatorCandidatePayloadV0 {
    pub expression_id: String,
    pub expression_kind: String,
    pub style_file_path: String,
    pub selector_names: Vec<String>,
    pub candidate_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finite_values: Option<Vec<String>>,
    pub value_domain_kind: String,
    pub selector_certainty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty: Option<String>,
    pub selector_certainty_shape_kind: String,
    pub selector_certainty_shape_label: String,
    pub value_certainty_shape_kind: String,
    pub value_certainty_shape_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
    pub value_domain_derivation: omena_abstract_value::ReducedClassValueDerivationV0,
    pub value_domain_provenance_tree: omena_abstract_value::AbstractClassValueProvenanceTreeV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsEvaluatorCandidateV0 {
    pub kind: &'static str,
    pub file_path: String,
    pub query_id: String,
    pub payload: ExpressionSemanticsEvaluatorCandidatePayloadV0,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsEvaluatorCandidatesV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub results: Vec<ExpressionSemanticsEvaluatorCandidateV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsCanonicalProducerSignalV0 {
    pub schema_version: &'static str,
    pub input_version: String,
    pub canonical_bundle: ExpressionSemanticsCanonicalCandidateBundleV0,
    pub evaluator_candidates: ExpressionSemanticsEvaluatorCandidatesV0,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionFragmentV0 {
    query_id: String,
    expression_id: String,
    style_file_path: String,
    value_certainty_shape_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_certainty_constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_min_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_max_len: Option<Utf16CodeUnitLengthV2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value_may_include_other_chars: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolutionFragmentsV0 {
    schema_version: &'static str,
    input_version: String,
    fragments: Vec<SourceResolutionFragmentV0>,
}

#[derive(Debug, Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ConstraintDetailCounts {
    pub prefix_count: usize,
    pub suffix_count: usize,
    pub min_len_count: usize,
    pub min_len_sum: usize,
    pub max_len_count: usize,
    pub max_len_sum: usize,
    pub char_must_count: usize,
    pub char_must_len_sum: usize,
    pub char_may_count: usize,
    pub char_may_len_sum: usize,
    pub may_include_other_chars_count: usize,
}

fn collect_constraint_detail_counts(
    counts: &mut ConstraintDetailCounts,
    details: ConstraintDetailInput<'_>,
) {
    if details.prefix.is_some() {
        counts.prefix_count += 1;
    }
    if details.suffix.is_some() {
        counts.suffix_count += 1;
    }
    if let Some(value) = details.min_len {
        counts.min_len_count += 1;
        counts.min_len_sum += value;
    }
    if let Some(value) = details.max_len {
        counts.max_len_count += 1;
        counts.max_len_sum += value;
    }
    if let Some(value) = details.char_must {
        counts.char_must_count += 1;
        counts.char_must_len_sum += value.len();
    }
    if let Some(value) = details.char_may {
        counts.char_may_count += 1;
        counts.char_may_len_sum += value.len();
    }
    if details.may_include_other_chars == Some(true) {
        counts.may_include_other_chars_count += 1;
    }
}

pub(crate) struct ConstraintDetailInput<'a> {
    pub(crate) prefix: Option<&'a String>,
    pub(crate) suffix: Option<&'a String>,
    pub(crate) min_len: Option<Utf16CodeUnitLengthV2>,
    pub(crate) max_len: Option<Utf16CodeUnitLengthV2>,
    pub(crate) char_must: Option<&'a String>,
    pub(crate) char_may: Option<&'a String>,
    pub(crate) may_include_other_chars: Option<bool>,
}

pub(crate) fn map_expression_value_domain_kind(facts: &StringTypeFactsV2) -> String {
    omena_abstract_value::expression_value_domain_kind_from_facts(&abstract_value_facts(facts))
}

pub(crate) fn map_reduced_expression_value_domain_kind(facts: &StringTypeFactsV2) -> String {
    omena_abstract_value::reduced_value_domain_kind_from_facts(&abstract_value_facts(facts))
        .to_string()
}

pub(crate) fn map_reduced_expression_value_domain_derivation(
    facts: &StringTypeFactsV2,
) -> omena_abstract_value::ReducedClassValueDerivationV0 {
    omena_abstract_value::reduced_class_value_derivation_from_facts(&abstract_value_facts(facts))
}

pub(crate) fn map_reduced_expression_value_domain_provenance_tree(
    facts: &StringTypeFactsV2,
) -> omena_abstract_value::AbstractClassValueProvenanceTreeV0 {
    let value =
        omena_abstract_value::reduced_abstract_class_value_from_facts(&abstract_value_facts(facts));
    omena_abstract_value::summarize_abstract_class_value_provenance_tree(&value)
}

pub(crate) fn map_value_certainty(facts: &StringTypeFactsV2) -> Option<String> {
    omena_abstract_value::value_certainty_from_facts(&abstract_value_facts(facts))
        .map(str::to_string)
}

pub(crate) fn map_value_certainty_shape_kind(facts: &StringTypeFactsV2) -> String {
    omena_abstract_value::value_certainty_shape_kind_from_facts(&abstract_value_facts(facts))
        .to_string()
}

pub(crate) fn map_value_certainty_shape_label(facts: &StringTypeFactsV2) -> String {
    omena_abstract_value::value_certainty_shape_label_from_facts(&abstract_value_facts(facts))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectorCertaintyProjectionV0 {
    pub(crate) certainty: String,
    pub(crate) shape_kind: String,
    pub(crate) shape_label: String,
}

/// Consumes the already-published flow-analysis signals when deriving selector certainty.
pub(crate) fn hedge_selector_certainty_for_flow(
    base: omena_abstract_value::SelectorProjectionCertaintyV0,
    graph_converged: bool,
    contains_flow_iteration_limit: bool,
) -> omena_abstract_value::SelectorProjectionCertaintyV0 {
    if graph_converged && !contains_flow_iteration_limit {
        base
    } else {
        omena_abstract_value::SelectorProjectionCertaintyV0::Possible
    }
}

pub(crate) fn map_selector_certainty_projection(
    facts: &StringTypeFactsV2,
    matched_selector_count: usize,
    selector_universe_count: usize,
    flow_hedge: Option<&expression_domain::ExpressionDomainSelectorCertaintyFlowHedgeV0>,
) -> SelectorCertaintyProjectionV0 {
    use omena_abstract_value::SelectorProjectionCertaintyV0;

    let abstract_facts = abstract_value_facts(facts);
    let base = match omena_abstract_value::selector_certainty_from_facts(
        &abstract_facts,
        matched_selector_count,
        selector_universe_count,
    ) {
        "exact" => SelectorProjectionCertaintyV0::Exact,
        "inferred" => SelectorProjectionCertaintyV0::Inferred,
        _ => SelectorProjectionCertaintyV0::Possible,
    };
    let certainty = flow_hedge.map_or(base, |hedge| {
        hedge_selector_certainty_for_flow(
            base,
            hedge.graph_converged,
            hedge.contains_flow_iteration_limit,
        )
    });
    let flow_demoted = base != SelectorProjectionCertaintyV0::Possible
        && certainty == SelectorProjectionCertaintyV0::Possible;

    if flow_demoted {
        return SelectorCertaintyProjectionV0 {
            certainty: "possible".to_string(),
            shape_kind: "unknown".to_string(),
            shape_label: "unknown".to_string(),
        };
    }

    SelectorCertaintyProjectionV0 {
        certainty: match certainty {
            SelectorProjectionCertaintyV0::Exact => "exact",
            SelectorProjectionCertaintyV0::Inferred => "inferred",
            SelectorProjectionCertaintyV0::Possible => "possible",
        }
        .to_string(),
        shape_kind: omena_abstract_value::selector_certainty_shape_kind_from_facts(
            &abstract_facts,
            matched_selector_count,
            selector_universe_count,
        )
        .to_string(),
        shape_label: omena_abstract_value::selector_certainty_shape_label_from_facts(
            &abstract_facts,
            matched_selector_count,
            selector_universe_count,
        ),
    }
}

pub(crate) fn finite_values_for_facts(facts: &StringTypeFactsV2) -> Option<Vec<String>> {
    omena_abstract_value::finite_values_from_facts(&abstract_value_facts(facts))
}

pub(crate) fn abstract_value_facts(
    facts: &StringTypeFactsV2,
) -> omena_abstract_value::ExternalStringTypeFactsV0 {
    omena_abstract_value::ExternalStringTypeFactsV0 {
        kind: facts.kind.clone(),
        constraint_kind: facts.constraint_kind.clone(),
        values: facts.values.clone(),
        prefix: facts.prefix.clone(),
        suffix: facts.suffix.clone(),
        min_len: facts.min_len,
        max_len: facts.max_len,
        char_must: facts.char_must.clone(),
        char_may: facts.char_may.clone(),
        may_include_other_chars: facts.may_include_other_chars,
    }
}

pub(crate) fn resolve_selector_names(
    style: &StyleAnalysisInputV2,
    facts: &StringTypeFactsV2,
) -> Vec<String> {
    match facts.kind.as_str() {
        "unknown" => Vec::new(),
        "top" => canonical_selector_names(style),
        "exact" | "finiteSet" => {
            let mut names = Vec::new();
            for value in facts.values.as_ref().into_iter().flatten() {
                if !matches_external_utf16_length_bounds(value, facts) {
                    continue;
                }
                push_canonical_match(style, value, &mut names);
            }
            names
        }
        "constrained" => resolve_constrained_selector_names(style, facts),
        _ => Vec::new(),
    }
}

fn resolve_constrained_selector_names(
    style: &StyleAnalysisInputV2,
    facts: &StringTypeFactsV2,
) -> Vec<String> {
    let mut names = Vec::new();

    for selector in &style.document.selectors {
        if !matches_selector_constraints(selector, facts) {
            continue;
        }
        let canonical_name = canonical_name_for_selector(style, selector);
        if let Some(canonical_name) = canonical_name
            && !names.contains(&canonical_name)
        {
            names.push(canonical_name);
        }
    }

    names
}

fn matches_selector_constraints(selector: &StyleSelectorV2, facts: &StringTypeFactsV2) -> bool {
    if !matches_external_utf16_length_bounds(&selector.name, facts) {
        return false;
    }

    match facts.constraint_kind.as_deref() {
        Some("prefix") => facts
            .prefix
            .as_ref()
            .is_some_and(|prefix| selector.name.starts_with(prefix)),
        Some("suffix") => facts
            .suffix
            .as_ref()
            .is_some_and(|suffix| selector.name.ends_with(suffix)),
        Some("prefixSuffix") => {
            let prefix_ok = facts
                .prefix
                .as_ref()
                .is_none_or(|prefix| selector.name.starts_with(prefix));
            let suffix_ok = facts
                .suffix
                .as_ref()
                .is_none_or(|suffix| selector.name.ends_with(suffix));
            prefix_ok && suffix_ok
        }
        Some("charInclusion") => matches_char_constraints(
            &selector.name,
            facts.char_must.as_deref().unwrap_or(""),
            facts.char_may.as_deref().unwrap_or(""),
            facts.may_include_other_chars.unwrap_or(false),
        ),
        Some("composite") => {
            let prefix_ok = facts
                .prefix
                .as_ref()
                .is_none_or(|prefix| selector.name.starts_with(prefix));
            let suffix_ok = facts
                .suffix
                .as_ref()
                .is_none_or(|suffix| selector.name.ends_with(suffix));
            prefix_ok
                && suffix_ok
                && matches_char_constraints(
                    &selector.name,
                    facts.char_must.as_deref().unwrap_or(""),
                    facts.char_may.as_deref().unwrap_or(""),
                    facts.may_include_other_chars.unwrap_or(false),
                )
        }
        _ => false,
    }
}

fn matches_external_utf16_length_bounds(value: &str, facts: &StringTypeFactsV2) -> bool {
    let value_length = omena_abstract_value::external_utf16_code_unit_length(value);
    facts.min_len.is_none_or(|min_len| value_length >= min_len)
        && facts.max_len.is_none_or(|max_len| value_length <= max_len)
}

fn matches_char_constraints(
    value: &str,
    must_chars: &str,
    may_chars: &str,
    may_include_other_chars: bool,
) -> bool {
    let value_chars: std::collections::BTreeSet<char> = value.chars().collect();
    let must_set: std::collections::BTreeSet<char> = must_chars.chars().collect();
    let may_set: std::collections::BTreeSet<char> = may_chars.chars().collect();

    if must_set.iter().any(|char| !value_chars.contains(char)) {
        return false;
    }
    if !may_include_other_chars && value_chars.iter().any(|char| !may_set.contains(char)) {
        return false;
    }
    true
}

fn push_canonical_match(style: &StyleAnalysisInputV2, view_name: &str, names: &mut Vec<String>) {
    if let Some(canonical_name) = canonical_name_for_view_name(style, view_name)
        && !names.contains(&canonical_name)
    {
        names.push(canonical_name);
    }
}

fn canonical_selector_names(style: &StyleAnalysisInputV2) -> Vec<String> {
    let mut names = Vec::new();
    for selector in &style.document.selectors {
        if selector.view_kind == "canonical"
            && let Some(canonical_name) = selector.canonical_name.clone()
            && !names.contains(&canonical_name)
        {
            names.push(canonical_name);
        }
    }
    names
}

pub(crate) fn canonical_selector_count(style: &StyleAnalysisInputV2) -> usize {
    canonical_selector_names(style).len()
}

fn canonical_name_for_selector(
    style: &StyleAnalysisInputV2,
    selector: &StyleSelectorV2,
) -> Option<String> {
    canonical_name_for_view_name(style, &selector.name)
}

fn canonical_name_for_view_name(style: &StyleAnalysisInputV2, view_name: &str) -> Option<String> {
    let matched = style
        .document
        .selectors
        .iter()
        .find(|selector| selector.name == view_name)?;
    let canonical = style.document.selectors.iter().find(|selector| {
        selector.view_kind == "canonical" && selector.canonical_name == matched.canonical_name
    });
    canonical
        .and_then(|selector| selector.canonical_name.clone())
        .or_else(|| matched.canonical_name.clone())
        .or_else(|| Some(matched.name.clone()))
}

#[cfg(test)]
pub(crate) fn configure_nonconvergent_selector_certainty_fixture(
    entry: &mut TypeFactEntryV2,
    exact_value: &str,
) {
    entry.facts = StringTypeFactsV2 {
        kind: "exact".to_string(),
        constraint_kind: None,
        values: Some(vec![exact_value.to_string()]),
        prefix: None,
        suffix: None,
        min_len: None,
        max_len: None,
        char_must: None,
        char_may: None,
        may_include_other_chars: None,
        provenance: None,
    };
    let mut graph = nonconvergent_selector_certainty_control_flow_graph();
    // The operand belongs to the += transfer, never to the observed result.
    graph.blocks[1].transfer_kind = "compoundAppendFacts".to_owned();
    graph.blocks[1].facts = Some(entry.facts.clone());
    entry.control_flow_graph = Some(graph);
}

#[cfg(test)]
fn nonconvergent_selector_certainty_control_flow_graph() -> TypeFactControlFlowGraphV2 {
    TypeFactControlFlowGraphV2 {
        entry_block_id: "seed".to_string(),
        blocks: vec![
            TypeFactControlFlowBlockV2 {
                id: "seed".to_string(),
                kind: "assignment".to_string(),
                transfer_kind: "assignFacts".to_string(),
                successor_block_ids: vec!["loop".to_string()],
                symbol_ordinal: None,
                variable_name: None,
                expression_kind: None,
                boundary_effect: "unknownBoundary".to_string(),
                facts: Some(StringTypeFactsV2 {
                    kind: "finiteSet".to_string(),
                    constraint_kind: None,
                    values: Some(vec!["a".to_string(), "b".to_string()]),
                    prefix: None,
                    suffix: None,
                    min_len: None,
                    max_len: None,
                    char_must: None,
                    char_may: None,
                    may_include_other_chars: None,
                    provenance: None,
                }),
            },
            TypeFactControlFlowBlockV2 {
                id: "loop".to_string(),
                kind: "loopBody".to_string(),
                transfer_kind: "concatFacts".to_string(),
                successor_block_ids: vec!["loop".to_string()],
                symbol_ordinal: None,
                variable_name: None,
                expression_kind: None,
                boundary_effect: "unknownBoundary".to_string(),
                facts: None,
            },
        ],
    }
}

#[cfg(test)]
mod selector_certainty_flow_tests {
    use super::{
        StringTypeFactsV2, hedge_selector_certainty_for_flow, map_selector_certainty_projection,
    };
    use omena_abstract_value::SelectorProjectionCertaintyV0;

    #[test]
    fn shared_flow_hedge_demotes_inferred_certainty_to_possible() {
        let certainty =
            hedge_selector_certainty_for_flow(SelectorProjectionCertaintyV0::Inferred, false, true);

        println!("selector-certainty shared hedge inferred->possible");
        assert_eq!(certainty, SelectorProjectionCertaintyV0::Possible);
    }

    #[test]
    fn no_flow_hedge_preserves_base_possible_certainty_shape() {
        let facts = StringTypeFactsV2 {
            kind: "exact".to_string(),
            constraint_kind: None,
            values: Some(vec!["absent".to_string()]),
            prefix: None,
            suffix: None,
            min_len: None,
            max_len: None,
            char_must: None,
            char_may: None,
            may_include_other_chars: None,
            provenance: None,
        };

        let projection = map_selector_certainty_projection(&facts, 0, 1, None);

        assert_eq!(projection.certainty, "possible");
        assert_eq!(projection.shape_kind, "unknown");
        assert_eq!(projection.shape_label, "unknown");
    }
}

#[cfg(test)]
mod engine_contract_v2_idl_typed_wire_tests {
    use super::{EngineInputV2, EngineInputWireV2};
    use serde_json::{Value, json};

    fn fixture() -> serde_json::Result<Value> {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../test/_fixtures/contract-parity-v2/type-fact-parity-v2.json"
        ))?;
        Ok(fixture["input"].clone())
    }

    #[test]
    fn typed_documents_preserve_full_hir_and_binding_payload() -> serde_json::Result<()> {
        let mut input = fixture()?;
        input["sources"][0]["bindingGraph"] = json!({
            "declarations": [{"id": "binding", "name": "styles", "kind": "import"}],
            "resolutions": [{"expressionId": "expression", "declarationId": null}]
        });
        let wire: EngineInputWireV2 = serde_json::from_value(input.clone())?;
        assert_eq!(serde_json::to_value(&wire)?, input);
        let projected = EngineInputV2::try_from(wire)?;
        assert!(!projected.sources[0].document.class_expressions.is_empty());
        assert!(!projected.styles[0].document.selectors.is_empty());
        Ok(())
    }

    #[test]
    fn typed_documents_reject_malformed_nested_contract_fields() -> serde_json::Result<()> {
        let original = fixture()?;
        let mut invalid = original.clone();
        invalid["styles"][0]["document"]["selectors"][0]["composes"] =
            json!([{"classNames": [false]}]);
        assert!(serde_json::from_value::<EngineInputWireV2>(invalid).is_err());
        let mut invalid = original.clone();
        invalid["sources"][0]["document"]["classExpressions"][0]["range"]["start"]["line"] =
            json!(-1);
        assert!(serde_json::from_value::<EngineInputWireV2>(invalid).is_err());
        let mut invalid = original;
        invalid["sources"][0]["bindingGraph"] = json!({
            "declarations": [], "resolutions": [{"expressionId": "expression"}]
        });
        assert!(serde_json::from_value::<EngineInputWireV2>(invalid).is_err());
        Ok(())
    }
}
