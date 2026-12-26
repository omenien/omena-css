//! Internal pure-Rust verification harness for Omena query transform, bundler-host,
//! and checker evidence gates.

use std::collections::BTreeSet;
use std::env;
use std::io::{self, Read};

use engine_input_producers::EngineInputV2;
use omena_abstract_value::{
    AbstractClassValueV0, ClassBoundaryEffectV0, ClassValueFlowGraphV0, ClassValueFlowNodeV0,
    ClassValueFlowTransferV0, CompositeClassValueInputV0, ExternalStringTypeFactsV0,
    KLimitedCallSiteFlowInputV0, abstract_class_value_kind, analyze_k_limited_call_site_flows,
    bottom_class_value, char_inclusion_class_value, composite_class_value, exact_class_value,
    external_string_type_facts_from_abstract_class_value, finite_set_class_value,
    prefix_class_value, prefix_suffix_class_value, suffix_class_value, top_class_value,
};
use omena_checker::{
    OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationV0,
    OmenaCheckerDemandSlicedMonotoneFactPropagationInputV0,
    OmenaCheckerDemandSlicedMonotoneFactPropagationReportInputV0,
    OmenaCheckerDynamicClassDomainInputV0, OmenaCheckerMTierEvaluationV0,
    evaluate_omena_checker_demand_sliced_monotone_fact_propagation_rules,
    evaluate_omena_checker_m_tier_rules, summarize_omena_checker_rule_enforcement_coverage_v0,
};
use omena_query::{
    OmenaBundlerHostProjectModuleRequestV0, OmenaQueryBuildVerificationProfileV0,
    OmenaQueryConsumerBuildOptionsV0, OmenaQueryStylePackageManifestV0,
    OmenaQueryStyleResolutionInputsV0, OmenaQueryStyleSourceInputV0,
    OmenaQueryTargetFeatureSupportV0, OmenaQueryTargetTransformOptionsV0,
    OmenaQueryTransformExecuteSummaryV0, OmenaQueryTransformExecutionContextV0,
    OmenaQueryTransformSemanticPreservationDecisionV0, OmenaQueryTransformStyleDialect,
    UnifiedHypergraphEdgeKindV0, UnifiedHypergraphHyperedgeV0,
    compare_omena_query_transform_css_semantics_v0, default_omena_query_transform_print_options,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_sources_with_context,
    execute_omena_query_consumer_build_style_sources_with_context_and_options,
    execute_omena_query_transform_passes_from_source_with_context,
    list_omena_query_transform_pass_summaries, project_omena_bundler_host_module_v0,
    safe_omena_query_minify_build_profile, semantic_omena_query_minify_build_profile,
    strict_omena_query_verification_build_profile,
    summarize_omena_query_native_css_evaluator_from_engine_input,
    summarize_omena_query_scss_evaluator_control_flow_from_engine_input,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_transform_context_from_sources,
    summarize_omena_query_transform_plan_from_source_with_context,
    summarize_omena_query_transform_plan_from_target_query_with_context,
};
use omena_streaming_ifds::{
    DemandSlicedMonotoneFactPropagationDemandReadinessInputV0,
    DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0,
    DemandSlicedMonotoneFactPropagationFallbackCauseV0,
    DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    DemandSlicedMonotoneFactPropagationSettleSoakReportV0,
    DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0,
    demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0,
    demand_sliced_monotone_fact_propagation_demand_eager_equivalence_v0,
    demand_sliced_monotone_fact_propagation_demand_readiness_v0,
    demand_sliced_monotone_fact_propagation_event_input_v0,
    demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_v0,
    demand_sliced_monotone_fact_propagation_settle_soak_revision_v0,
    demand_sliced_monotone_fact_propagation_summary_cache_entry_v0,
    run_demand_sliced_monotone_fact_propagation_exact_v0,
    run_demand_sliced_monotone_fact_propagation_settle_soak_v0,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetStyleEngineInputV0 {
    engine_input: EngineInputV2,
    target_style_path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceDiagnosticsForFileInputV0 {
    source_path: String,
    source_source: String,
    styles: Vec<OmenaQueryStyleSourceInputV0>,
    #[serde(default)]
    package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    #[serde(default)]
    resolution_inputs: OmenaQueryStyleResolutionInputsV0,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StyleSemanticGraphBatchStyleInputV0 {
    style_path: String,
    style_source: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StyleSemanticGraphPackageManifestInputV0 {
    package_json_path: String,
    package_json_source: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransformPlanInputV0 {
    style_path: String,
    style_source: String,
    #[serde(default = "default_transform_target_label")]
    target_label: String,
    #[serde(default)]
    target_query: Option<String>,
    #[serde(default)]
    target_support: TransformPlanTargetFeatureSupportInputV0,
    target_options: TransformPlanTargetOptionsInputV0,
    #[serde(default)]
    transform_context: OmenaQueryTransformExecutionContextV0,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransformContextInputV0 {
    target_style_path: String,
    styles: Vec<StyleSemanticGraphBatchStyleInputV0>,
    #[serde(default)]
    package_manifests: Vec<StyleSemanticGraphPackageManifestInputV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransformExecuteInputV0 {
    style_path: String,
    style_source: String,
    requested_pass_ids: Vec<String>,
    #[serde(default)]
    transform_context: OmenaQueryTransformExecutionContextV0,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransformExecuteBatchInputV0 {
    cases: Vec<TransformExecuteInputV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransformExecuteBatchOutputV0 {
    schema_version: &'static str,
    product: &'static str,
    case_count: usize,
    results: Vec<OmenaQueryTransformExecuteSummaryV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MinifyDifferentialBatchInputV0 {
    cases: Vec<MinifyDifferentialCaseInputV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MinifyDifferentialCaseInputV0 {
    label: String,
    source: String,
    lightning_output_css: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum MinifyProfileV0 {
    Safe,
    Semantic,
}

impl MinifyProfileV0 {
    fn pass_ids(self) -> Vec<String> {
        let profile = match self {
            Self::Safe => safe_omena_query_minify_build_profile(),
            Self::Semantic => semantic_omena_query_minify_build_profile(),
        };
        profile.pass_ids.into_iter().map(str::to_string).collect()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MinifyDifferentialBatchOutputV0 {
    schema_version: &'static str,
    product: &'static str,
    case_count: usize,
    results: Vec<MinifyDifferentialResultV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MinifyDifferentialResultV0 {
    label: String,
    profile: MinifyProfileV0,
    execution: OmenaQueryTransformExecuteSummaryV0,
    semantic_comparison: OmenaQueryTransformSemanticPreservationDecisionV0,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConsumerStyleSourceBuildInputV0 {
    style_path: String,
    style_source: String,
    #[serde(default)]
    requested_pass_ids: Vec<String>,
    #[serde(default)]
    target_query: Option<String>,
    #[serde(default)]
    target_options: TransformPlanTargetOptionsInputV0,
    #[serde(default)]
    transform_context: OmenaQueryTransformExecutionContextV0,
    #[serde(default)]
    verification_profile: OmenaQueryBuildVerificationProfileV0,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConsumerStyleSourcesBuildInputV0 {
    target_style_path: String,
    styles: Vec<OmenaQueryStyleSourceInputV0>,
    #[serde(default)]
    requested_pass_ids: Vec<String>,
    #[serde(default)]
    target_query: Option<String>,
    #[serde(default)]
    target_options: TransformPlanTargetOptionsInputV0,
    #[serde(default)]
    transform_context: OmenaQueryTransformExecutionContextV0,
    #[serde(default)]
    package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
}

fn default_transform_target_label() -> String {
    "explicit-feature-matrix".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransformPlanTargetFeatureSupportInputV0 {
    vendor_prefix_required: bool,
    supports_light_dark: bool,
    supports_color_mix: bool,
    supports_oklch_oklab: bool,
    supports_color_function: bool,
    #[serde(default = "default_true")]
    supports_relative_color: bool,
    supports_logical_properties: bool,
    supports_css_nesting: bool,
    supports_css_scope: bool,
    supports_cascade_layers: bool,
}

impl Default for TransformPlanTargetFeatureSupportInputV0 {
    fn default() -> Self {
        Self {
            vendor_prefix_required: false,
            supports_light_dark: true,
            supports_color_mix: true,
            supports_oklch_oklab: true,
            supports_color_function: true,
            supports_relative_color: true,
            supports_logical_properties: true,
            supports_css_nesting: true,
            supports_css_scope: true,
            supports_cascade_layers: true,
        }
    }
}

impl From<TransformPlanTargetFeatureSupportInputV0> for OmenaQueryTargetFeatureSupportV0 {
    fn from(input: TransformPlanTargetFeatureSupportInputV0) -> Self {
        Self {
            vendor_prefix_required: input.vendor_prefix_required,
            supports_light_dark: input.supports_light_dark,
            supports_color_mix: input.supports_color_mix,
            supports_oklch_oklab: input.supports_oklch_oklab,
            supports_color_function: input.supports_color_function,
            supports_relative_color: input.supports_relative_color,
            supports_logical_properties: input.supports_logical_properties,
            supports_css_nesting: input.supports_css_nesting,
            supports_css_scope: input.supports_css_scope,
            supports_cascade_layers: input.supports_cascade_layers,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransformPlanTargetOptionsInputV0 {
    allow_logical_to_physical: bool,
    allow_scope_flatten: bool,
    allow_layer_flatten: bool,
    enable_supports_static_eval: bool,
    enable_media_static_eval: bool,
    #[serde(default)]
    drop_dark_mode_media_queries: bool,
}

impl From<TransformPlanTargetOptionsInputV0> for OmenaQueryTargetTransformOptionsV0 {
    fn from(input: TransformPlanTargetOptionsInputV0) -> Self {
        Self {
            allow_logical_to_physical: input.allow_logical_to_physical,
            allow_scope_flatten: input.allow_scope_flatten,
            allow_layer_flatten: input.allow_layer_flatten,
            enable_supports_static_eval: input.enable_supports_static_eval,
            enable_media_static_eval: input.enable_media_static_eval,
            enable_container_static_eval: false,
            drop_dark_mode_media_queries: input.drop_dark_mode_media_queries,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerKLimitedFlowMTierEvaluationInputV0 {
    max_context_depth: usize,
    selector_universe: Vec<String>,
    contexts: Vec<OmenaCheckerKLimitedFlowContextInputV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerKLimitedFlowContextInputV0 {
    callee_key: String,
    call_site_stack: Vec<String>,
    value: OmenaCheckerAbstractClassValueInputV0,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum OmenaCheckerAbstractClassValueInputV0 {
    Bottom,
    Exact {
        value: String,
    },
    FiniteSet {
        values: Vec<String>,
    },
    Prefix {
        prefix: String,
    },
    Suffix {
        suffix: String,
    },
    PrefixSuffix {
        prefix: String,
        suffix: String,
        min_length: Option<usize>,
    },
    CharInclusion {
        #[serde(default)]
        must_chars: String,
        #[serde(default)]
        may_chars: String,
        #[serde(default)]
        may_include_other_chars: bool,
    },
    Composite {
        #[serde(default)]
        prefix: Option<String>,
        #[serde(default)]
        suffix: Option<String>,
        #[serde(default)]
        min_length: Option<usize>,
        #[serde(default)]
        must_chars: String,
        #[serde(default)]
        may_chars: String,
        #[serde(default)]
        may_include_other_chars: bool,
    },
    Top,
}

impl OmenaCheckerAbstractClassValueInputV0 {
    fn into_abstract_class_value(self) -> AbstractClassValueV0 {
        match self {
            Self::Bottom => bottom_class_value(),
            Self::Exact { value } => exact_class_value(value),
            Self::FiniteSet { values } => finite_set_class_value(values),
            Self::Prefix { prefix } => prefix_class_value(prefix, None),
            Self::Suffix { suffix } => suffix_class_value(suffix, None),
            Self::PrefixSuffix {
                prefix,
                suffix,
                min_length,
            } => prefix_suffix_class_value(prefix, suffix, min_length, None),
            Self::CharInclusion {
                must_chars,
                may_chars,
                may_include_other_chars,
            } => char_inclusion_class_value(must_chars, may_chars, None, may_include_other_chars),
            Self::Composite {
                prefix,
                suffix,
                min_length,
                must_chars,
                may_chars,
                may_include_other_chars,
            } => composite_class_value(CompositeClassValueInputV0 {
                prefix,
                suffix,
                min_length,
                must_chars,
                may_chars,
                may_include_other_chars,
                provenance: None,
            }),
            Self::Top => top_class_value(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerKLimitedFlowMTierEvaluationRunnerOutputV0 {
    schema_version: &'static str,
    product: &'static str,
    flow_product: &'static str,
    context_sensitivity: String,
    max_context_depth: usize,
    selector_universe_count: usize,
    context_count: usize,
    evaluation_count: usize,
    contexts: Vec<OmenaCheckerKLimitedFlowMTierContextOutputV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerKLimitedFlowMTierContextOutputV0 {
    callee_key: String,
    call_site_stack: Vec<String>,
    context_key: String,
    exit_value_kind: &'static str,
    exit_value: AbstractClassValueV0,
    evaluation_count: usize,
    rule_code_names: Vec<&'static str>,
    evaluations: Vec<OmenaCheckerMTierEvaluationV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationInputV0 {
    update_id: String,
    start_node_id: String,
    #[serde(default)]
    demand_target_node_ids: Vec<String>,
    #[serde(default)]
    settle_mode: Option<String>,
    #[serde(default)]
    fact_key_gate_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    #[serde(default)]
    deletion_corpus_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    #[serde(default)]
    complexity_slope_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    #[serde(default)]
    relocation_approval_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    hyperedges: Vec<DemandSlicedMonotoneFactPropagationHyperedgeInputV0>,
    events: Vec<DemandSlicedMonotoneFactPropagationEventRunnerInputV0>,
    #[serde(default)]
    previous_fact_keys: Vec<String>,
    #[serde(default)]
    settle_revisions: Vec<DemandSlicedMonotoneFactPropagationSettleSoakRevisionRunnerInputV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerDemandSlicedMonotoneFactPropagationSettleSoakInputV0 {
    #[serde(default)]
    settle_mode: Option<String>,
    #[serde(default)]
    settle_revisions: Vec<DemandSlicedMonotoneFactPropagationSettleSoakRevisionRunnerInputV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DemandSlicedMonotoneFactPropagationHyperedgeInputV0 {
    hyperedge_id: String,
    from: String,
    to: String,
    #[serde(default)]
    edge_kind: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DemandSlicedMonotoneFactPropagationEventRunnerInputV0 {
    event_id: String,
    revision: u64,
    node_id: String,
    value: OmenaCheckerAbstractClassValueInputV0,
    #[serde(default)]
    refinement_context_digest: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DemandSlicedMonotoneFactPropagationSettleSoakRevisionRunnerInputV0 {
    revision_id: String,
    #[serde(default)]
    start_node_ids: Vec<String>,
    #[serde(default)]
    target_node_ids: Vec<String>,
    hyperedges: Vec<DemandSlicedMonotoneFactPropagationHyperedgeInputV0>,
    events: Vec<DemandSlicedMonotoneFactPropagationEventRunnerInputV0>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationRunnerOutputV0 {
    schema_version: &'static str,
    product: &'static str,
    report_product: &'static str,
    settle_report_product: &'static str,
    demand_readiness_product: &'static str,
    event_count: usize,
    output_fact_count: usize,
    incremental_precision_parity_with_batch: bool,
    reachability_fallback_applied: bool,
    fact_fallback_applied: bool,
    demand_fact_key_gate_green: bool,
    demand_fact_key_gate_source_product: String,
    demand_fact_key_gate_artifact_sha256: String,
    demand_fact_key_gate_refusal: Option<&'static str>,
    demand_deletion_corpus_green: bool,
    demand_deletion_corpus_source_product: String,
    demand_deletion_corpus_artifact_sha256: String,
    demand_deletion_corpus_refusal: Option<&'static str>,
    demand_complexity_slope_green: bool,
    demand_complexity_slope_source_product: String,
    demand_complexity_slope_artifact_sha256: String,
    demand_complexity_slope_refusal: Option<&'static str>,
    demand_relocation_approval_green: bool,
    demand_relocation_approval_source_product: String,
    demand_relocation_approval_artifact_sha256: String,
    demand_relocation_approval_refusal: Option<&'static str>,
    demand_route_equivalence_product: &'static str,
    demand_route_comparison_kind: &'static str,
    demand_route_demand_fact_key_count: usize,
    demand_route_eager_fact_key_count: usize,
    demand_route_demand_fact_key_sha256: String,
    demand_route_eager_fact_key_sha256: String,
    demand_route_equivalent_to_eager: bool,
    demand_route_refusal: Option<&'static str>,
    demand_settle_requested_count: usize,
    demand_settle_equal_count: usize,
    demand_settle_divergence_count: usize,
    demand_settle_distinct_revision_count: usize,
    demand_settle_min_revision_count: usize,
    demand_settle_has_in_scc_edge_removal: bool,
    demand_settle_all_equal: bool,
    demand_readiness_green_precondition_count: usize,
    demand_primary_ready: bool,
    fact_key_route_scope: &'static str,
    fact_key_route_engine: &'static str,
    fact_key_route_relocation_gate_green: bool,
    evaluation_count: usize,
    rule_code_names: Vec<&'static str>,
    evaluations: Vec<OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationV0>,
}

fn run_minify_differential_batch(
    input: MinifyDifferentialBatchInputV0,
) -> MinifyDifferentialBatchOutputV0 {
    let case_count = input.cases.len();
    let mut results = Vec::with_capacity(case_count * 2);
    for case in input.cases {
        for profile in [MinifyProfileV0::Safe, MinifyProfileV0::Semantic] {
            let execution = execute_omena_query_transform_passes_from_source_with_context(
                &format!("{}.css", case.label),
                &case.source,
                &profile.pass_ids(),
                &OmenaQueryTransformExecutionContextV0::default(),
            );
            let semantic_comparison = compare_omena_query_transform_css_semantics_v0(
                &execution.execution.output_css,
                &case.lightning_output_css,
                OmenaQueryTransformStyleDialect::Css,
            );
            results.push(MinifyDifferentialResultV0 {
                label: case.label.clone(),
                profile,
                execution,
                semantic_comparison,
            });
        }
    }
    MinifyDifferentialBatchOutputV0 {
        schema_version: "0",
        product: "omena-query-harness.minify-differential-batch",
        case_count,
        results,
    }
}

fn run_transform_execute_batch(
    input: TransformExecuteBatchInputV0,
) -> Result<TransformExecuteBatchOutputV0, Box<dyn std::error::Error>> {
    let case_count = input.cases.len();
    let worker_count = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(case_count.max(1));
    let mut work = (0..worker_count)
        .map(|_| Vec::<(usize, TransformExecuteInputV0)>::new())
        .collect::<Vec<_>>();
    for (index, case) in input.cases.into_iter().enumerate() {
        work[index % worker_count].push((index, case));
    }
    let mut indexed_results = std::thread::scope(|scope| {
        let workers = work
            .into_iter()
            .map(|worker_cases| {
                scope.spawn(move || {
                    worker_cases
                        .into_iter()
                        .map(|(index, case)| {
                            let output =
                                execute_omena_query_transform_passes_from_source_with_context(
                                    &case.style_path,
                                    &case.style_source,
                                    &case.requested_pass_ids,
                                    &case.transform_context,
                                );
                            (index, output)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        let mut results = Vec::with_capacity(case_count);
        for worker in workers {
            let worker_results = worker
                .join()
                .map_err(|_| "transform batch worker panicked")?;
            results.extend(worker_results);
        }
        Ok::<_, &'static str>(results)
    })?;
    indexed_results.sort_by_key(|(index, _)| *index);
    let results = indexed_results
        .into_iter()
        .map(|(_, output)| output)
        .collect();
    Ok(TransformExecuteBatchOutputV0 {
        schema_version: "0",
        product: "omena-query-harness.transform-execute-batch",
        case_count,
        results,
    })
}

fn summarize_omena_checker_k_limited_flow_m_tier_evaluations(
    input: OmenaCheckerKLimitedFlowMTierEvaluationInputV0,
) -> OmenaCheckerKLimitedFlowMTierEvaluationRunnerOutputV0 {
    let selector_universe_count = input.selector_universe.len();
    let flow_inputs = input
        .contexts
        .iter()
        .map(|context| KLimitedCallSiteFlowInputV0 {
            callee_key: context.callee_key.clone(),
            call_site_stack: context.call_site_stack.clone(),
            graph: checker_k_limited_flow_graph(context),
            exit_node_id: "exit".to_string(),
        })
        .collect::<Vec<_>>();
    let flow = analyze_k_limited_call_site_flows(&flow_inputs, input.max_context_depth);
    let contexts = flow
        .entries
        .into_iter()
        .map(|entry| {
            let evaluations =
                evaluate_omena_checker_m_tier_rules(OmenaCheckerDynamicClassDomainInputV0 {
                    abstract_value: entry.exit_value.clone(),
                    selector_universe: input.selector_universe.clone(),
                });
            let rule_code_names = evaluations
                .iter()
                .map(|evaluation| evaluation.rule_code_name)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();

            OmenaCheckerKLimitedFlowMTierContextOutputV0 {
                callee_key: entry.callee_key,
                call_site_stack: entry.call_site_stack,
                context_key: entry.context_key,
                exit_value_kind: abstract_class_value_kind(&entry.exit_value),
                exit_value: entry.exit_value,
                evaluation_count: evaluations.len(),
                rule_code_names,
                evaluations,
            }
        })
        .collect::<Vec<_>>();
    let evaluation_count = contexts
        .iter()
        .map(|context| context.evaluation_count)
        .sum();

    OmenaCheckerKLimitedFlowMTierEvaluationRunnerOutputV0 {
        schema_version: "0",
        product: "omena-checker.k-limited-flow-m-tier-evaluations",
        flow_product: flow.product,
        context_sensitivity: flow.context_sensitivity,
        max_context_depth: flow.max_context_depth,
        selector_universe_count,
        context_count: contexts.len(),
        evaluation_count,
        contexts,
    }
}

fn checker_k_limited_flow_graph(
    context: &OmenaCheckerKLimitedFlowContextInputV0,
) -> ClassValueFlowGraphV0 {
    ClassValueFlowGraphV0 {
        context_key: None,
        nodes: vec![ClassValueFlowNodeV0 {
            id: "exit".to_string(),
            predecessors: Vec::new(),
            boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
            transfer: ClassValueFlowTransferV0::AssignFacts(checker_external_facts_from_value(
                &context.value,
            )),
        }],
    }
}

fn checker_external_facts_from_value(
    value: &OmenaCheckerAbstractClassValueInputV0,
) -> ExternalStringTypeFactsV0 {
    external_string_type_facts_from_abstract_class_value(&value.clone().into_abstract_class_value())
}

fn summarize_omena_checker_demand_sliced_monotone_fact_propagation_settle_soak(
    input: OmenaCheckerDemandSlicedMonotoneFactPropagationSettleSoakInputV0,
) -> Result<DemandSlicedMonotoneFactPropagationSettleSoakReportV0, Box<dyn std::error::Error>> {
    let settle_mode = input
        .settle_mode
        .clone()
        .unwrap_or_else(|| "serving".to_string());
    let settle_revisions =
        demand_sliced_monotone_fact_propagation_settle_soak_revisions(input.settle_revisions);
    let settle_report =
        run_demand_sliced_monotone_fact_propagation_settle_soak_v0(&settle_revisions);
    ensure_demand_sliced_monotone_fact_propagation_settle_mode(&settle_mode, &settle_report)?;
    Ok(settle_report)
}

fn summarize_omena_checker_demand_sliced_monotone_fact_propagation_evaluations(
    input: OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationInputV0,
) -> Result<
    OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationRunnerOutputV0,
    Box<dyn std::error::Error>,
> {
    let update_id = input.update_id.clone();
    let start_node_id = input.start_node_id.clone();
    let settle_mode = input
        .settle_mode
        .clone()
        .unwrap_or_else(|| "serving".to_string());
    let fact_key_gate_verdict = input.fact_key_gate_verdict;
    let deletion_corpus_verdict = input.deletion_corpus_verdict;
    let complexity_slope_verdict = input.complexity_slope_verdict;
    let relocation_approval_verdict = input.relocation_approval_verdict;
    let demand_target_node_ids = if input.demand_target_node_ids.is_empty() {
        vec![start_node_id.clone()]
    } else {
        input.demand_target_node_ids.clone()
    };
    let hyperedges = input
        .hyperedges
        .into_iter()
        .map(demand_sliced_monotone_fact_propagation_hyperedge)
        .collect::<Vec<_>>();
    let events = input
        .events
        .into_iter()
        .map(|event| {
            demand_sliced_monotone_fact_propagation_event_input_v0(
                event.event_id,
                event.revision,
                event.node_id,
                event.value.into_abstract_class_value(),
                event.refinement_context_digest,
            )
        })
        .collect::<Vec<_>>();
    let settle_revisions =
        demand_sliced_monotone_fact_propagation_settle_soak_revisions(input.settle_revisions);
    let previous_cache = if input.previous_fact_keys.is_empty() {
        Vec::new()
    } else {
        vec![
            demand_sliced_monotone_fact_propagation_summary_cache_entry_v0(
                start_node_id.clone(),
                Vec::new(),
                input.previous_fact_keys.clone(),
                true,
            ),
        ]
    };
    let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
        update_id.clone(),
        start_node_id.clone(),
        &hyperedges,
        &events,
        &DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0::default(),
        (!previous_cache.is_empty()).then_some(previous_cache.as_slice()),
    );
    let settle_report =
        run_demand_sliced_monotone_fact_propagation_settle_soak_v0(&settle_revisions);
    ensure_demand_sliced_monotone_fact_propagation_settle_mode(&settle_mode, &settle_report)?;
    let approval_readiness = demand_sliced_monotone_fact_propagation_demand_readiness_v0(
        DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
            fact_key_gate_verdict,
            deletion_corpus_verdict,
            complexity_slope_verdict,
            relocation_approval_verdict,
            settle_report: settle_report.clone(),
        },
    );
    let demand_route_equivalence =
        demand_sliced_monotone_fact_propagation_demand_eager_equivalence_v0(
            std::slice::from_ref(&start_node_id),
            demand_target_node_ids.as_slice(),
            &hyperedges,
            &events,
        );
    let demand_route_green =
        approval_readiness.demand_primary_ready && demand_route_equivalence.equivalent;
    let demand_route_refusal = if !approval_readiness.demand_primary_ready {
        Some("approval-bound readiness is not green")
    } else if !demand_route_equivalence.equivalent {
        Some("demand result diverged from independent eager result")
    } else {
        None
    };
    let route = demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_v0(
        demand_target_node_ids.as_slice(),
        demand_route_green,
    );
    let evaluations = evaluate_omena_checker_demand_sliced_monotone_fact_propagation_rules(
        OmenaCheckerDemandSlicedMonotoneFactPropagationInputV0 {
            reports: vec![
                OmenaCheckerDemandSlicedMonotoneFactPropagationReportInputV0 {
                    report_id: update_id,
                    incremental_precision_parity_with_batch: report
                        .incremental_precision_parity_with_batch,
                    reachability_fallback_applied: report.fallback_applied_for(
                        DemandSlicedMonotoneFactPropagationFallbackCauseV0::ReachabilityMismatch,
                    ),
                    fact_fallback_applied: report.fallback_applied_for(
                        DemandSlicedMonotoneFactPropagationFallbackCauseV0::FactMismatch,
                    ),
                },
            ],
        },
    );
    let rule_code_names = evaluations
        .iter()
        .map(|evaluation| evaluation.rule_code_name)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();

    Ok(
        OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationRunnerOutputV0 {
            schema_version: "0",
            product: "omena-checker.demand-sliced-monotone-fact-propagation-evaluations",
            report_product: report.product,
            settle_report_product: settle_report.product,
            demand_readiness_product: approval_readiness.product,
            event_count: report.event_count,
            output_fact_count: report.output_fact_count,
            incremental_precision_parity_with_batch: report.incremental_precision_parity_with_batch,
            reachability_fallback_applied: report.fallback_applied_for(
                DemandSlicedMonotoneFactPropagationFallbackCauseV0::ReachabilityMismatch,
            ),
            fact_fallback_applied: report.fallback_applied_for(
                DemandSlicedMonotoneFactPropagationFallbackCauseV0::FactMismatch,
            ),
            demand_fact_key_gate_green: approval_readiness.fact_key_gate_green,
            demand_fact_key_gate_source_product: approval_readiness.fact_key_gate.source_product,
            demand_fact_key_gate_artifact_sha256: approval_readiness.fact_key_gate.artifact_sha256,
            demand_fact_key_gate_refusal: approval_readiness.fact_key_gate.refusal,
            demand_deletion_corpus_green: approval_readiness.deletion_corpus_green,
            demand_deletion_corpus_source_product: approval_readiness
                .deletion_corpus
                .source_product,
            demand_deletion_corpus_artifact_sha256: approval_readiness
                .deletion_corpus
                .artifact_sha256,
            demand_deletion_corpus_refusal: approval_readiness.deletion_corpus.refusal,
            demand_complexity_slope_green: approval_readiness.complexity_slope_green,
            demand_complexity_slope_source_product: approval_readiness
                .complexity_slope
                .source_product,
            demand_complexity_slope_artifact_sha256: approval_readiness
                .complexity_slope
                .artifact_sha256,
            demand_complexity_slope_refusal: approval_readiness.complexity_slope.refusal,
            demand_relocation_approval_green: approval_readiness.relocation_approval_green,
            demand_relocation_approval_source_product: approval_readiness
                .relocation_approval
                .source_product,
            demand_relocation_approval_artifact_sha256: approval_readiness
                .relocation_approval
                .artifact_sha256,
            demand_relocation_approval_refusal: approval_readiness.relocation_approval.refusal,
            demand_route_equivalence_product: demand_route_equivalence.product,
            demand_route_comparison_kind: demand_route_equivalence.comparison_kind,
            demand_route_demand_fact_key_count: demand_route_equivalence.demand_fact_key_count,
            demand_route_eager_fact_key_count: demand_route_equivalence.eager_fact_key_count,
            demand_route_demand_fact_key_sha256: demand_route_equivalence.demand_fact_key_sha256,
            demand_route_eager_fact_key_sha256: demand_route_equivalence.eager_fact_key_sha256,
            demand_route_equivalent_to_eager: demand_route_equivalence.equivalent,
            demand_route_refusal,
            demand_settle_requested_count: settle_report.requested_revision_count,
            demand_settle_equal_count: settle_report.consecutive_equal_count,
            demand_settle_divergence_count: settle_report.divergence_count,
            demand_settle_distinct_revision_count: settle_report.distinct_revision_count,
            demand_settle_min_revision_count: settle_report.min_revision_count,
            demand_settle_has_in_scc_edge_removal: settle_report.has_in_scc_edge_removal,
            demand_settle_all_equal: settle_report.all_revisions_equal,
            demand_readiness_green_precondition_count: approval_readiness.green_precondition_count,
            demand_primary_ready: approval_readiness.demand_primary_ready,
            fact_key_route_scope: route.request_scope,
            fact_key_route_engine: route.fact_key_engine,
            fact_key_route_relocation_gate_green: route.relocation_gate_green,
            evaluation_count: evaluations.len(),
            rule_code_names,
            evaluations,
        },
    )
}

fn demand_sliced_monotone_fact_propagation_settle_soak_revisions(
    revisions: Vec<DemandSlicedMonotoneFactPropagationSettleSoakRevisionRunnerInputV0>,
) -> Vec<DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0> {
    if revisions.is_empty() {
        demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0()
    } else {
        revisions
            .into_iter()
            .map(demand_sliced_monotone_fact_propagation_settle_soak_revision)
            .collect::<Vec<_>>()
    }
}

fn ensure_demand_sliced_monotone_fact_propagation_settle_mode(
    settle_mode: &str,
    settle_report: &DemandSlicedMonotoneFactPropagationSettleSoakReportV0,
) -> Result<(), Box<dyn std::error::Error>> {
    if settle_mode == "soak" && !settle_report.all_revisions_equal {
        return Err(format!(
            "demand-sliced monotone fact propagation settle soak failed: requestedRevisions={} distinctRevisions={} divergences={}",
            settle_report.requested_revision_count,
            settle_report.distinct_revision_count,
            settle_report.divergence_count
        )
        .into());
    }
    if settle_mode != "serving" && settle_mode != "soak" {
        return Err(format!(
            "unsupported demand-sliced monotone fact propagation settle mode: {settle_mode}"
        )
        .into());
    }
    Ok(())
}

fn demand_sliced_monotone_fact_propagation_hyperedge(
    input: DemandSlicedMonotoneFactPropagationHyperedgeInputV0,
) -> UnifiedHypergraphHyperedgeV0 {
    let edge_kind = demand_sliced_monotone_fact_propagation_edge_kind(input.edge_kind.as_deref());
    UnifiedHypergraphHyperedgeV0 {
        schema_version: "0",
        product: "omena-query.unified-hypergraph-edge",
        layer_marker: "hypergraph-monotone-fact-propagation",
        feature_gate: "hypergraph-monotone-fact-propagation",
        source_summary_edge_id: input.hyperedge_id.clone(),
        source_edge_kind: edge_kind.as_wire_label(),
        source_status: "resolved",
        order_significant_tail: edge_kind.is_order_significant(),
        hyperedge_id: input.hyperedge_id,
        edge_kind,
        tail_node_ids: vec![input.from],
        head_node_id: input.to,
    }
}

fn demand_sliced_monotone_fact_propagation_settle_soak_revision(
    input: DemandSlicedMonotoneFactPropagationSettleSoakRevisionRunnerInputV0,
) -> DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0 {
    let hyperedges = input
        .hyperedges
        .into_iter()
        .map(demand_sliced_monotone_fact_propagation_hyperedge)
        .collect::<Vec<_>>();
    let events = input
        .events
        .into_iter()
        .map(|event| {
            demand_sliced_monotone_fact_propagation_event_input_v0(
                event.event_id,
                event.revision,
                event.node_id,
                event.value.into_abstract_class_value(),
                event.refinement_context_digest,
            )
        })
        .collect::<Vec<_>>();
    demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
        input.revision_id,
        input.start_node_ids,
        input.target_node_ids,
        hyperedges,
        events,
    )
}

fn demand_sliced_monotone_fact_propagation_edge_kind(
    value: Option<&str>,
) -> UnifiedHypergraphEdgeKindV0 {
    match value {
        Some("composesLocal") => UnifiedHypergraphEdgeKindV0::ComposesLocal,
        Some("composesGlobal") => UnifiedHypergraphEdgeKindV0::ComposesGlobal,
        Some("composesExternal") => UnifiedHypergraphEdgeKindV0::ComposesExternal,
        Some("sassUse") => UnifiedHypergraphEdgeKindV0::SassUse,
        Some("sassForward") => UnifiedHypergraphEdgeKindV0::SassForward,
        Some("sassImport") => UnifiedHypergraphEdgeKindV0::SassImport,
        Some("lessImport") => UnifiedHypergraphEdgeKindV0::LessImport,
        Some("lessModuleGraphClosure") => UnifiedHypergraphEdgeKindV0::LessModuleGraphClosure,
        Some("value") => UnifiedHypergraphEdgeKindV0::Value,
        Some("icss") => UnifiedHypergraphEdgeKindV0::Icss,
        Some("foreignReference") => UnifiedHypergraphEdgeKindV0::ForeignReference,
        _ => UnifiedHypergraphEdgeKindV0::ForeignReference,
    }
}

fn execute_command(
    command: &str,
    stdin: &str,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    match command {
        "bundler-host-resolve-module" => {
            let input: OmenaBundlerHostProjectModuleRequestV0 = serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(project_omena_bundler_host_module_v0(
                input,
            ))?)
        }
        "consumer-build-style-source" => {
            let input: ConsumerStyleSourceBuildInputV0 = serde_json::from_str(stdin)?;
            let output = if let Some(target_query) = input.target_query.as_deref() {
                execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options(
                    &input.style_path,
                    &[OmenaQueryStyleSourceInputV0 {
                        style_path: input.style_path.clone(),
                        style_source: input.style_source.clone(),
                    }],
                    target_query,
                    &input.transform_context,
                    input.target_options.into(),
                    &[],
                )
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?
            } else {
                execute_omena_query_consumer_build_style_sources_with_context_and_options(
                    &input.style_path,
                    &[OmenaQueryStyleSourceInputV0 {
                        style_path: input.style_path.clone(),
                        style_source: input.style_source.clone(),
                    }],
                    &input.requested_pass_ids,
                    &input.transform_context,
                    &[],
                    &OmenaQueryConsumerBuildOptionsV0 {
                        verification_profile: input.verification_profile,
                        ..OmenaQueryConsumerBuildOptionsV0::default()
                    },
                )
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?
            };
            Ok(serde_json::to_value(output)?)
        }
        "synthetic-usage-build" => {
            let input: ConsumerStyleSourcesBuildInputV0 = serde_json::from_str(stdin)?;
            let output = omena_query::synthetic_usage_fixture::build(
                &input.target_style_path,
                &input.styles,
                &input.requested_pass_ids,
                &input.transform_context,
                &input.package_manifests,
            )
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
            Ok(serde_json::to_value(output)?)
        }
        "synthetic-usage-transform" => {
            let input: TransformExecuteInputV0 = serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(
                omena_query::synthetic_usage_fixture::transform(
                    &input.style_path,
                    &input.style_source,
                    &input.requested_pass_ids,
                    &input.transform_context,
                ),
            )?)
        }
        "consumer-build-style-sources" => {
            let input: ConsumerStyleSourcesBuildInputV0 = serde_json::from_str(stdin)?;
            let output = if let Some(target_query) = input.target_query.as_deref() {
                execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options(
                    &input.target_style_path,
                    &input.styles,
                    target_query,
                    &input.transform_context,
                    input.target_options.into(),
                    &input.package_manifests,
                )
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?
            } else {
                execute_omena_query_consumer_build_style_sources_with_context(
                    &input.target_style_path,
                    &input.styles,
                    &input.requested_pass_ids,
                    &input.transform_context,
                    &input.package_manifests,
                )
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?
            };
            Ok(serde_json::to_value(output)?)
        }
        "consumer-transform-pass-list" => Ok(serde_json::to_value(
            list_omena_query_transform_pass_summaries(),
        )?),
        "consumer-strict-verification-profile" => Ok(serde_json::to_value(
            strict_omena_query_verification_build_profile(),
        )?),
        "input-scss-evaluator-control-flow" => {
            let input: TargetStyleEngineInputV0 = serde_json::from_str(stdin)?;
            let summary = summarize_omena_query_scss_evaluator_control_flow_from_engine_input(
                &input.engine_input,
                &input.target_style_path,
            )?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "missing SCSS control-flow evaluator target style: {}",
                        input.target_style_path
                    ),
                )
            })?;
            Ok(serde_json::to_value(summary)?)
        }
        "input-native-css-evaluator" => {
            let input: TargetStyleEngineInputV0 = serde_json::from_str(stdin)?;
            let summary = summarize_omena_query_native_css_evaluator_from_engine_input(
                &input.engine_input,
                &input.target_style_path,
            )?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "missing native CSS evaluator target style: {}",
                        input.target_style_path
                    ),
                )
            })?;
            Ok(serde_json::to_value(summary)?)
        }
        "source-diagnostics-for-file" => {
            let input: SourceDiagnosticsForFileInputV0 = serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(
                summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
                    &input.source_path,
                    &input.source_source,
                    &input.styles,
                    &input.package_manifests,
                    &input.resolution_inputs,
                ),
            )?)
        }
        "transform-plan" => {
            let input: TransformPlanInputV0 = serde_json::from_str(stdin)?;
            let output = if let Some(target_query) = input.target_query.as_deref() {
                summarize_omena_query_transform_plan_from_target_query_with_context(
                    &input.style_path,
                    &input.style_source,
                    target_query,
                    input.target_options.into(),
                    default_omena_query_transform_print_options(),
                    &input.transform_context,
                )
            } else {
                summarize_omena_query_transform_plan_from_source_with_context(
                    &input.style_path,
                    &input.style_source,
                    &input.target_label,
                    input.target_support.into(),
                    input.target_options.into(),
                    default_omena_query_transform_print_options(),
                    &input.transform_context,
                )
            };
            Ok(serde_json::to_value(output)?)
        }
        "transform-context" => {
            let input: TransformContextInputV0 = serde_json::from_str(stdin)?;
            let package_manifests = input
                .package_manifests
                .iter()
                .map(|manifest| OmenaQueryStylePackageManifestV0 {
                    package_json_path: manifest.package_json_path.clone(),
                    package_json_source: manifest.package_json_source.clone(),
                })
                .collect::<Vec<_>>();
            Ok(serde_json::to_value(
                summarize_omena_query_transform_context_from_sources(
                    &input.target_style_path,
                    input
                        .styles
                        .iter()
                        .map(|style| (style.style_path.as_str(), style.style_source.as_str())),
                    &package_manifests,
                ),
            )?)
        }
        "transform-execute" => {
            let input: TransformExecuteInputV0 = serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(
                execute_omena_query_transform_passes_from_source_with_context(
                    &input.style_path,
                    &input.style_source,
                    &input.requested_pass_ids,
                    &input.transform_context,
                ),
            )?)
        }
        "transform-execute-batch" => {
            let input: TransformExecuteBatchInputV0 = serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(run_transform_execute_batch(input)?)?)
        }
        "minify-differential-batch" => {
            let input: MinifyDifferentialBatchInputV0 = serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(run_minify_differential_batch(input))?)
        }
        "omena-checker-k-limited-flow-m-tier-evaluations" => {
            let input: OmenaCheckerKLimitedFlowMTierEvaluationInputV0 =
                serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(
                summarize_omena_checker_k_limited_flow_m_tier_evaluations(input),
            )?)
        }
        "omena-checker-demand-sliced-monotone-fact-propagation-evaluations" => {
            let input: OmenaCheckerDemandSlicedMonotoneFactPropagationEvaluationInputV0 =
                serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(
                summarize_omena_checker_demand_sliced_monotone_fact_propagation_evaluations(input)?,
            )?)
        }
        "omena-checker-demand-sliced-monotone-fact-propagation-settle-soak" => {
            let input: OmenaCheckerDemandSlicedMonotoneFactPropagationSettleSoakInputV0 =
                serde_json::from_str(stdin)?;
            Ok(serde_json::to_value(
                summarize_omena_checker_demand_sliced_monotone_fact_propagation_settle_soak(input)?,
            )?)
        }
        "omena-checker-rule-enforcement-coverage" => Ok(serde_json::to_value(
            summarize_omena_checker_rule_enforcement_coverage_v0(),
        )?),
        other => Err(format!("unsupported omena-query-harness command: {other}").into()),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = env::args()
        .nth(1)
        .ok_or("usage: omena-query-harness <subcommand>")?;
    let mut stdin = String::new();
    io::stdin().read_to_string(&mut stdin)?;
    let output = execute_command(command.as_str(), stdin.as_str())?;
    serde_json::to_writer_pretty(io::stdout(), &output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_transform_passes_and_rule_coverage() -> Result<(), Box<dyn std::error::Error>> {
        let passes = execute_command("consumer-transform-pass-list", "")?;
        assert!(passes.as_array().is_some_and(|items| !items.is_empty()));
        let profile = execute_command("consumer-strict-verification-profile", "")?;
        assert!(profile.is_object());
        let coverage = execute_command("omena-checker-rule-enforcement-coverage", "")?;
        assert!(coverage.is_object());
        Ok(())
    }
}
