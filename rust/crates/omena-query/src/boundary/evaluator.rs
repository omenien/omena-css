use omena_query_transform_runner::{
    NATIVE_CSS_STATIC_EVAL_DIALECT_RESTRICTION_V0, NATIVE_CSS_STATIC_EVAL_OPT_IN_POLICY_V0,
    NATIVE_CSS_STATIC_EVAL_SPEC_SNAPSHOT_V0,
};
#[allow(deprecated)]
use omena_scss_eval::OmenaScssEvalControlFlowWideningWitnessV0;
use omena_scss_eval::{
    OmenaScssEvalControlFlowAscendingChainWitnessV0, OmenaScssEvalControlFlowOracleCorpusReportV0,
    OmenaScssEvalControlFlowPropagationDepthWitnessV0, OmenaScssEvalStaticStylesheetEvaluationV0,
    OmenaScssEvalStaticStylesheetOracleCorpusReportV0, OmenaScssEvalStaticValueResolutionReportV0,
    analyze_scss_control_flow_values, derive_static_stylesheet_module_evaluation,
    summarize_native_css_function_call_evaluations, summarize_native_css_function_surface,
    summarize_native_css_if_function_decisions, summarize_native_css_static_edit_plan,
    summarize_scss_call_return_ir, summarize_scss_control_flow_ir,
    summarize_scss_control_flow_oracle_corpus, summarize_scss_control_flow_prune_reachability,
    summarize_static_stylesheet_oracle_corpus, summarize_static_stylesheet_value_resolution,
};
use serde::Serialize;

use crate::{
    EngineInputV2, OMENA_QUERY_CURRENT_SCHEMA_VERSION, OmenaParserStyleDialect,
    OmenaQueryScssEvalCallReturnIrSummaryV0, OmenaQueryScssEvalControlFlowIrSummaryV0,
    OmenaQueryScssEvalControlFlowPruneReachabilityV0, OmenaQueryScssEvalControlFlowValueAnalysisV0,
    OmenaQueryScssEvalNativeCssFunctionCallEvaluationSurfaceV0,
    OmenaQueryScssEvalNativeCssFunctionSurfaceV0,
    OmenaQueryScssEvalNativeCssIfFunctionDecisionSurfaceV0,
    OmenaQueryScssEvalNativeCssStaticEditPlanV0,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryScssEvaluatorControlFlowSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub mode: &'static str,
    pub dialect: &'static str,
    pub value_type: &'static str,
    pub supported_dialect: bool,
    pub flat_css_cfg_built: bool,
    pub merged_cross_file_graph: bool,
    pub control_flow_block_count: usize,
    pub control_flow_branch_block_count: usize,
    pub control_flow_loop_block_count: usize,
    pub control_flow_back_edge_count: usize,
    pub call_return_node_count: usize,
    pub call_return_edge_count: usize,
    pub call_resolved_return_value_count: usize,
    pub exact_call_resolved_return_value_count: usize,
    pub value_analysis_converged: bool,
    pub value_analysis_iteration_count: usize,
    pub value_analysis_widened_to_top_count: usize,
    pub prune_reachability_available: bool,
    pub prune_reachability_converged: bool,
    pub prune_reachability_flat_css_cfg_built: bool,
    pub prune_reachability_have_terminals_changed: bool,
    pub prune_reachability_reachable_block_count: usize,
    pub prune_reachability_unreachable_block_count: usize,
    pub ready_surfaces: Vec<&'static str>,
    pub control_flow_ir: Option<OmenaQueryScssEvalControlFlowIrSummaryV0>,
    pub value_analysis: Option<OmenaQueryScssEvalControlFlowValueAnalysisV0>,
    pub prune_reachability: Option<OmenaQueryScssEvalControlFlowPruneReachabilityV0>,
    pub call_return_ir: Option<OmenaQueryScssEvalCallReturnIrSummaryV0>,
}

#[allow(deprecated)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryScssEvaluatorControlFlowOracleCorpusSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub mode: &'static str,
    pub value_type: &'static str,
    pub node_key_type: &'static str,
    pub recursion_cap: usize,
    pub fixture_count: usize,
    pub scss_fixture_count: usize,
    pub sass_fixture_count: usize,
    pub supported_fixture_count: usize,
    pub rejected_flat_css_fixture_count: usize,
    pub control_flow_fixture_count: usize,
    pub branch_fixture_count: usize,
    pub loop_fixture_count: usize,
    pub back_edge_fixture_count: usize,
    pub call_return_fixture_count: usize,
    pub resolved_call_return_fixture_count: usize,
    pub top_call_return_fixture_count: usize,
    pub recursive_call_fixture_count: usize,
    pub converged_value_analysis_fixture_count: usize,
    pub widened_to_top_fixture_count: usize,
    pub propagation_depth_witness_widened_to_top_count: usize,
    pub propagation_depth_witness_converged: bool,
    pub ascending_chain_witness_converged: bool,
    pub ascending_chain_witness_result_kind: &'static str,
    #[deprecated(
        since = "0.4.0",
        note = "use propagation_depth_witness_widened_to_top_count"
    )]
    pub widening_witness_widened_to_top_count: usize,
    #[deprecated(since = "0.4.0", note = "use propagation_depth_witness_converged")]
    pub widening_witness_converged: bool,
    pub prune_reachability_fixture_count: usize,
    pub prune_reachability_changed_fixture_count: usize,
    pub prune_reachability_flat_css_cfg_built_count: usize,
    pub flat_css_cfg_built_count: usize,
    pub merged_cross_file_graph_count: usize,
    pub all_supported_fixtures_converged: bool,
    pub no_flat_css_cfg_built: bool,
    pub no_merged_cross_file_graph: bool,
    pub propagation_depth_witness: OmenaScssEvalControlFlowPropagationDepthWitnessV0,
    pub ascending_chain_witness: OmenaScssEvalControlFlowAscendingChainWitnessV0,
    #[allow(deprecated)]
    #[deprecated(since = "0.4.0", note = "use propagation_depth_witness")]
    pub widening_witness: OmenaScssEvalControlFlowWideningWitnessV0,
    pub corpus: OmenaScssEvalControlFlowOracleCorpusReportV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryNativeCssEvaluatorSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub mode: &'static str,
    pub dialect: &'static str,
    pub supported_dialect: bool,
    pub native_static_eval_spec_snapshot: &'static str,
    pub native_static_eval_opt_in_policy: &'static str,
    pub native_static_eval_dialect_restriction: &'static str,
    pub native_static_eval_explicit_opt_in_required: bool,
    pub native_function_surface_available: bool,
    pub native_function_call_evaluation_available: bool,
    pub native_static_edit_plan_available: bool,
    pub if_function_decision_available: bool,
    pub native_function_count: usize,
    pub native_function_parameter_count: usize,
    pub native_function_typed_parameter_count: usize,
    pub native_function_result_count: usize,
    pub native_function_call_count: usize,
    pub native_function_call_foldable_count: usize,
    pub native_function_call_preserved_count: usize,
    pub native_function_call_structural_error_count: usize,
    pub native_function_call_runtime_dependent_count: usize,
    pub native_function_call_missing_result_count: usize,
    pub native_static_edit_count: usize,
    pub native_static_edit_output_changed: bool,
    pub if_function_count: usize,
    pub if_function_foldable_count: usize,
    pub if_function_preserved_count: usize,
    pub if_function_static_supports_branch_count: usize,
    pub if_function_runtime_branch_count: usize,
    pub ready_surfaces: Vec<&'static str>,
    pub native_function_surface: Option<OmenaQueryScssEvalNativeCssFunctionSurfaceV0>,
    pub native_function_call_evaluations:
        Option<OmenaQueryScssEvalNativeCssFunctionCallEvaluationSurfaceV0>,
    pub native_static_edit_plan: Option<OmenaQueryScssEvalNativeCssStaticEditPlanV0>,
    pub if_function_decisions: Option<OmenaQueryScssEvalNativeCssIfFunctionDecisionSurfaceV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryStaticStylesheetEvaluatorSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub mode: &'static str,
    pub dialect: &'static str,
    pub value_type: &'static str,
    pub supported_dialect: bool,
    pub product_output_source: &'static str,
    pub legacy_output_retained_as_oracle: bool,
    pub legacy_output_consumed_until_cutover: bool,
    pub evaluation_available: bool,
    pub value_resolution_available: bool,
    pub native_edit_output: Option<String>,
    pub divergence_count: usize,
    pub all_legacy_declaration_values_preserved: bool,
    pub native_replacement_count: usize,
    pub native_replacement_legacy_reflection_count: usize,
    pub native_replacement_legacy_unreflected_count: usize,
    pub native_edit_count: usize,
    pub native_value_edit_count: usize,
    pub native_structural_edit_count: usize,
    pub native_edit_output_matches_evaluated_css: bool,
    pub native_value_reference_count: usize,
    pub native_resolved_value_count: usize,
    pub native_raw_value_count: usize,
    pub native_top_value_count: usize,
    pub native_cycle_value_count: usize,
    pub native_fuel_exhausted_value_count: usize,
    pub native_unresolved_reference_value_count: usize,
    pub native_unsupported_dynamic_value_count: usize,
    pub evaluation: Option<OmenaScssEvalStaticStylesheetEvaluationV0>,
    pub value_resolution: Option<OmenaScssEvalStaticValueResolutionReportV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryStaticStylesheetEvaluatorOracleCorpusSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub mode: &'static str,
    pub value_type: &'static str,
    pub product_output_source: &'static str,
    pub legacy_output_retained_as_oracle_count: usize,
    pub legacy_output_consumed_until_cutover_count: usize,
    pub all_legacy_outputs_retained_as_oracle: bool,
    pub fixture_count: usize,
    pub scss_fixture_count: usize,
    pub sass_fixture_count: usize,
    pub less_fixture_count: usize,
    pub evaluated_fixture_count: usize,
    pub missing_evaluation_count: usize,
    pub divergence_count: usize,
    pub native_replacement_count: usize,
    pub native_replacement_legacy_reflection_count: usize,
    pub native_replacement_legacy_unreflected_count: usize,
    pub native_edit_count: usize,
    pub native_value_edit_count: usize,
    pub native_structural_edit_count: usize,
    pub scss_control_flow_value_truthiness_count: usize,
    pub scss_control_flow_contextual_truthiness_fallback_count: usize,
    pub scss_control_flow_contextual_truthiness_conflict_count: usize,
    pub scss_control_flow_prune_reachability_fixture_count: usize,
    pub scss_control_flow_prune_reachability_changed_fixture_count: usize,
    pub scss_control_flow_prune_reachability_flat_css_cfg_built_count: usize,
    pub native_edit_output_match_count: usize,
    pub native_value_reference_count: usize,
    pub native_resolved_value_count: usize,
    pub native_raw_value_count: usize,
    pub native_top_value_count: usize,
    pub native_cycle_value_count: usize,
    pub native_fuel_exhausted_value_count: usize,
    pub native_unresolved_reference_value_count: usize,
    pub native_unsupported_dynamic_value_count: usize,
    pub all_legacy_declaration_values_preserved: bool,
    pub all_native_edit_outputs_match_evaluated_css: bool,
    pub native_product_output_corpus_ready: bool,
    pub corpus: OmenaScssEvalStaticStylesheetOracleCorpusReportV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryStaticLifExportsSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub mode: &'static str,
    pub dialect: &'static str,
    pub source_syntax: &'static str,
    pub sif_superset: bool,
    pub less_specific_export_count: usize,
    pub less_variable_count: usize,
    pub less_mixin_count: usize,
    pub less_detached_ruleset_count: usize,
    pub less_variable_names: Vec<String>,
    pub less_mixin_names: Vec<String>,
    pub less_detached_ruleset_names: Vec<String>,
    pub sif_variable_count: usize,
    pub sif_mixin_count: usize,
    pub sif_function_count: usize,
    pub sif_placeholder_count: usize,
    pub sif_forward_count: usize,
    pub exports: omena_sif::OmenaLifExportsV1,
}

pub fn summarize_omena_query_static_stylesheet_evaluator_from_source(
    source: &str,
    dialect: OmenaParserStyleDialect,
) -> Result<
    OmenaQueryStaticStylesheetEvaluatorSummaryV0,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let evaluation = derive_static_stylesheet_module_evaluation(source, dialect)?;
    let value_resolution = evaluation
        .as_ref()
        .map(|evaluation| evaluation.value_resolution.clone())
        .or_else(|| summarize_static_stylesheet_value_resolution(source, dialect));
    let oracle = evaluation.as_ref().map(|evaluation| &evaluation.oracle);
    let supported_dialect = matches!(
        dialect,
        OmenaParserStyleDialect::Scss
            | OmenaParserStyleDialect::Sass
            | OmenaParserStyleDialect::Less
    );

    Ok(OmenaQueryStaticStylesheetEvaluatorSummaryV0 {
        schema_version: OMENA_QUERY_CURRENT_SCHEMA_VERSION,
        product: "omena-query.static-stylesheet-evaluator",
        mode: "oracleOnly",
        dialect: omena_query_boundary_style_dialect_label(dialect),
        value_type: "AbstractCssValueV0",
        supported_dialect,
        product_output_source: evaluation
            .as_ref()
            .map_or("none", |evaluation| evaluation.product_output_source),
        legacy_output_retained_as_oracle: evaluation
            .as_ref()
            .is_some_and(|evaluation| evaluation.legacy_output_retained_as_oracle),
        legacy_output_consumed_until_cutover: evaluation
            .as_ref()
            .is_some_and(|evaluation| evaluation.legacy_output_consumed_until_cutover),
        evaluation_available: evaluation.is_some(),
        value_resolution_available: value_resolution.is_some(),
        native_edit_output: evaluation
            .as_ref()
            .map(|evaluation| evaluation.native_edit_output.clone()),
        divergence_count: oracle.map_or(0, |oracle| oracle.divergence_count),
        all_legacy_declaration_values_preserved: oracle
            .is_some_and(|oracle| oracle.all_legacy_declaration_values_preserved),
        native_replacement_count: evaluation
            .as_ref()
            .map_or(0, |evaluation| evaluation.replacement_count),
        native_replacement_legacy_reflection_count: evaluation.as_ref().map_or(0, |evaluation| {
            evaluation.native_replacement_legacy_reflection_count
        }),
        native_replacement_legacy_unreflected_count: evaluation.as_ref().map_or(0, |evaluation| {
            evaluation.native_replacement_legacy_unreflected_count
        }),
        native_edit_count: evaluation
            .as_ref()
            .map_or(0, |evaluation| evaluation.native_edit_count),
        native_value_edit_count: evaluation
            .as_ref()
            .map_or(0, |evaluation| evaluation.native_value_edit_count),
        native_structural_edit_count: evaluation
            .as_ref()
            .map_or(0, |evaluation| evaluation.native_structural_edit_count),
        native_edit_output_matches_evaluated_css: evaluation
            .as_ref()
            .is_some_and(|evaluation| evaluation.native_edit_output_matches_evaluated_css),
        native_value_reference_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.reference_count),
        native_resolved_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.resolved_count),
        native_raw_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.raw_count),
        native_top_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.top_count),
        native_cycle_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.cycle_count),
        native_fuel_exhausted_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.fuel_exhausted_count),
        native_unresolved_reference_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.unresolved_reference_count),
        native_unsupported_dynamic_value_count: value_resolution
            .as_ref()
            .map_or(0, |resolution| resolution.unsupported_dynamic_count),
        evaluation,
        value_resolution,
    })
}

pub fn summarize_omena_query_static_stylesheet_evaluator_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
) -> Result<
    Option<OmenaQueryStaticStylesheetEvaluatorSummaryV0>,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let Some(target) = input
        .styles
        .iter()
        .find(|style| style.file_path == target_style_path)
    else {
        return Ok(None);
    };
    let Some(source) = target.source.as_deref() else {
        return Ok(None);
    };
    Ok(Some(
        summarize_omena_query_static_stylesheet_evaluator_from_source(
            source,
            omena_query_style_dialect_for_path(target_style_path),
        )?,
    ))
}

pub fn summarize_omena_query_static_lif_exports_from_source(
    source: &str,
    dialect: OmenaParserStyleDialect,
) -> OmenaQueryStaticLifExportsSummaryV0 {
    let source_syntax = omena_query_boundary_sif_source_syntax(dialect);
    let exports = omena_sif::generate_static_omena_lif_exports_v1(
        omena_sif::OmenaSifStaticGeneratorInputV1 {
            canonical_url: "memory:omena-query-static-lif",
            source,
            syntax: source_syntax.clone(),
        },
    );
    let less_variable_names = exports
        .less_variables
        .iter()
        .map(|variable| variable.name.clone())
        .collect::<Vec<_>>();
    let less_mixin_names = exports
        .less_mixins
        .iter()
        .map(|mixin| mixin.name.clone())
        .collect::<Vec<_>>();
    let less_detached_ruleset_names = exports
        .less_detached_rulesets
        .iter()
        .map(|ruleset| ruleset.name.clone())
        .collect::<Vec<_>>();

    OmenaQueryStaticLifExportsSummaryV0 {
        schema_version: OMENA_QUERY_CURRENT_SCHEMA_VERSION,
        product: "omena-query.static-lif-exports",
        mode: "staticInterfaceOnly",
        dialect: omena_query_boundary_style_dialect_label(dialect),
        source_syntax: omena_query_boundary_sif_source_syntax_label(source_syntax),
        sif_superset: true,
        less_specific_export_count: exports.less_variables.len()
            + exports.less_mixins.len()
            + exports.less_detached_rulesets.len(),
        less_variable_count: exports.less_variables.len(),
        less_mixin_count: exports.less_mixins.len(),
        less_detached_ruleset_count: exports.less_detached_rulesets.len(),
        less_variable_names,
        less_mixin_names,
        less_detached_ruleset_names,
        sif_variable_count: exports.sif_exports.variables.len(),
        sif_mixin_count: exports.sif_exports.mixins.len(),
        sif_function_count: exports.sif_exports.functions.len(),
        sif_placeholder_count: exports.sif_exports.placeholders.len(),
        sif_forward_count: exports.sif_exports.forwards.len(),
        exports,
    }
}

pub fn summarize_omena_query_static_lif_exports_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
) -> Option<OmenaQueryStaticLifExportsSummaryV0> {
    let target = input
        .styles
        .iter()
        .find(|style| style.file_path == target_style_path)?;
    let source = target.source.as_deref()?;
    Some(summarize_omena_query_static_lif_exports_from_source(
        source,
        omena_query_style_dialect_for_path(target_style_path),
    ))
}

pub fn summarize_omena_query_static_stylesheet_evaluator_oracle_corpus() -> Result<
    OmenaQueryStaticStylesheetEvaluatorOracleCorpusSummaryV0,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let corpus = summarize_static_stylesheet_oracle_corpus()?;
    Ok(OmenaQueryStaticStylesheetEvaluatorOracleCorpusSummaryV0 {
        schema_version: OMENA_QUERY_CURRENT_SCHEMA_VERSION,
        product: "omena-query.static-stylesheet-evaluator-oracle-corpus",
        mode: corpus.mode,
        value_type: corpus.value_type,
        product_output_source: corpus.product_output_source,
        legacy_output_retained_as_oracle_count: corpus.legacy_output_retained_as_oracle_count,
        legacy_output_consumed_until_cutover_count: corpus
            .legacy_output_consumed_until_cutover_count,
        all_legacy_outputs_retained_as_oracle: corpus.all_legacy_outputs_retained_as_oracle,
        fixture_count: corpus.fixture_count,
        scss_fixture_count: corpus.scss_fixture_count,
        sass_fixture_count: corpus.sass_fixture_count,
        less_fixture_count: corpus.less_fixture_count,
        evaluated_fixture_count: corpus.evaluated_fixture_count,
        missing_evaluation_count: corpus.missing_evaluation_count,
        divergence_count: corpus.divergence_count,
        native_replacement_count: corpus.native_replacement_count,
        native_replacement_legacy_reflection_count: corpus
            .native_replacement_legacy_reflection_count,
        native_replacement_legacy_unreflected_count: corpus
            .native_replacement_legacy_unreflected_count,
        native_edit_count: corpus.native_edit_count,
        native_value_edit_count: corpus.native_value_edit_count,
        native_structural_edit_count: corpus.native_structural_edit_count,
        scss_control_flow_value_truthiness_count: corpus.scss_control_flow_value_truthiness_count,
        scss_control_flow_contextual_truthiness_fallback_count: corpus
            .scss_control_flow_contextual_truthiness_fallback_count,
        scss_control_flow_contextual_truthiness_conflict_count: corpus
            .scss_control_flow_contextual_truthiness_conflict_count,
        scss_control_flow_prune_reachability_fixture_count: corpus
            .scss_control_flow_prune_reachability_fixture_count,
        scss_control_flow_prune_reachability_changed_fixture_count: corpus
            .scss_control_flow_prune_reachability_changed_fixture_count,
        scss_control_flow_prune_reachability_flat_css_cfg_built_count: corpus
            .scss_control_flow_prune_reachability_flat_css_cfg_built_count,
        native_edit_output_match_count: corpus.native_edit_output_match_count,
        native_value_reference_count: corpus.native_value_reference_count,
        native_resolved_value_count: corpus.native_resolved_value_count,
        native_raw_value_count: corpus.native_raw_value_count,
        native_top_value_count: corpus.native_top_value_count,
        native_cycle_value_count: corpus.native_cycle_value_count,
        native_fuel_exhausted_value_count: corpus.native_fuel_exhausted_value_count,
        native_unresolved_reference_value_count: corpus.native_unresolved_reference_value_count,
        native_unsupported_dynamic_value_count: corpus.native_unsupported_dynamic_value_count,
        all_legacy_declaration_values_preserved: corpus.all_legacy_declaration_values_preserved,
        all_native_edit_outputs_match_evaluated_css: corpus
            .all_native_edit_outputs_match_evaluated_css,
        native_product_output_corpus_ready: corpus.native_product_output_corpus_ready,
        corpus,
    })
}

pub fn summarize_omena_query_scss_evaluator_control_flow_from_source(
    source: &str,
    dialect: OmenaParserStyleDialect,
) -> Result<
    OmenaQueryScssEvaluatorControlFlowSummaryV0,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let control_flow_ir = summarize_scss_control_flow_ir(source, dialect)?;
    let value_analysis = analyze_scss_control_flow_values(source, dialect)?;
    let prune_reachability = summarize_scss_control_flow_prune_reachability(source, dialect)?;
    let call_return_ir = summarize_scss_call_return_ir(source, dialect)?;
    let supported_dialect = matches!(
        dialect,
        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
    );

    Ok(OmenaQueryScssEvaluatorControlFlowSummaryV0 {
        schema_version: OMENA_QUERY_CURRENT_SCHEMA_VERSION,
        product: "omena-query.scss-evaluator-control-flow",
        mode: "oracleOnly",
        dialect: omena_query_boundary_style_dialect_label(dialect),
        value_type: "AbstractCssValueV0",
        supported_dialect,
        flat_css_cfg_built: control_flow_ir
            .as_ref()
            .is_some_and(|summary| summary.flat_css_cfg_built),
        merged_cross_file_graph: control_flow_ir
            .as_ref()
            .is_some_and(|summary| summary.merged_cross_file_graph),
        control_flow_block_count: control_flow_ir
            .as_ref()
            .map_or(0, |summary| summary.block_count),
        control_flow_branch_block_count: control_flow_ir
            .as_ref()
            .map_or(0, |summary| summary.branch_block_count),
        control_flow_loop_block_count: control_flow_ir
            .as_ref()
            .map_or(0, |summary| summary.loop_block_count),
        control_flow_back_edge_count: control_flow_ir
            .as_ref()
            .map_or(0, |summary| summary.back_edge_count),
        call_return_node_count: call_return_ir
            .as_ref()
            .map_or(0, |summary| summary.node_count),
        call_return_edge_count: call_return_ir
            .as_ref()
            .map_or(0, |summary| summary.edge_count),
        call_resolved_return_value_count: call_return_ir
            .as_ref()
            .map_or(0, |summary| summary.call_resolved_return_value_count),
        exact_call_resolved_return_value_count: call_return_ir
            .as_ref()
            .map_or(0, |summary| summary.exact_call_resolved_return_value_count),
        value_analysis_converged: value_analysis
            .as_ref()
            .is_some_and(|summary| summary.converged),
        value_analysis_iteration_count: value_analysis
            .as_ref()
            .map_or(0, |summary| summary.iteration_count),
        value_analysis_widened_to_top_count: value_analysis
            .as_ref()
            .map_or(0, |summary| summary.widened_to_top_count),
        prune_reachability_available: prune_reachability.is_some(),
        prune_reachability_converged: prune_reachability
            .as_ref()
            .is_some_and(|summary| summary.converged),
        prune_reachability_flat_css_cfg_built: prune_reachability
            .as_ref()
            .is_some_and(|summary| summary.flat_css_cfg_built),
        prune_reachability_have_terminals_changed: prune_reachability
            .as_ref()
            .is_some_and(|summary| summary.have_terminals_changed),
        prune_reachability_reachable_block_count: prune_reachability
            .as_ref()
            .map_or(0, |summary| summary.reachable_block_count),
        prune_reachability_unreachable_block_count: prune_reachability
            .as_ref()
            .map_or(0, |summary| summary.unreachable_block_count),
        ready_surfaces: vec![
            "scssEvaluatorControlFlowIr",
            "scssEvaluatorControlFlowValueAnalysis",
            "scssEvaluatorControlFlowPruneReachability",
            "scssEvaluatorCallReturnIr",
        ],
        control_flow_ir,
        value_analysis,
        prune_reachability,
        call_return_ir,
    })
}

pub fn summarize_omena_query_scss_evaluator_control_flow_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
) -> Result<
    Option<OmenaQueryScssEvaluatorControlFlowSummaryV0>,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let Some(target) = input
        .styles
        .iter()
        .find(|style| style.file_path == target_style_path)
    else {
        return Ok(None);
    };
    let Some(source) = target.source.as_deref() else {
        return Ok(None);
    };
    Ok(Some(
        summarize_omena_query_scss_evaluator_control_flow_from_source(
            source,
            omena_query_style_dialect_for_path(target_style_path),
        )?,
    ))
}

pub fn summarize_omena_query_native_css_evaluator_from_source(
    source: &str,
    dialect: OmenaParserStyleDialect,
) -> Result<OmenaQueryNativeCssEvaluatorSummaryV0, omena_scss_eval::StableNodeKeyCollisionErrorV0> {
    let native_function_surface = summarize_native_css_function_surface(source, dialect);
    let native_function_call_evaluations =
        summarize_native_css_function_call_evaluations(source, dialect)?;
    let native_static_edit_plan = summarize_native_css_static_edit_plan(source, dialect)?;
    let if_function_decisions = summarize_native_css_if_function_decisions(source, dialect);
    let supported_dialect = dialect == OmenaParserStyleDialect::Css;

    Ok(OmenaQueryNativeCssEvaluatorSummaryV0 {
        schema_version: OMENA_QUERY_CURRENT_SCHEMA_VERSION,
        product: "omena-query.native-css-evaluator",
        mode: "oracleOnlyPruneButKeep",
        dialect: omena_query_boundary_style_dialect_label(dialect),
        supported_dialect,
        native_static_eval_spec_snapshot: NATIVE_CSS_STATIC_EVAL_SPEC_SNAPSHOT_V0,
        native_static_eval_opt_in_policy: NATIVE_CSS_STATIC_EVAL_OPT_IN_POLICY_V0,
        native_static_eval_dialect_restriction: NATIVE_CSS_STATIC_EVAL_DIALECT_RESTRICTION_V0,
        native_static_eval_explicit_opt_in_required: true,
        native_function_surface_available: native_function_surface.is_some(),
        native_function_call_evaluation_available: native_function_call_evaluations.is_some(),
        native_static_edit_plan_available: native_static_edit_plan.is_some(),
        if_function_decision_available: if_function_decisions.is_some(),
        native_function_count: native_function_surface
            .as_ref()
            .map_or(0, |summary| summary.function_count),
        native_function_parameter_count: native_function_surface
            .as_ref()
            .map_or(0, |summary| summary.parameter_count),
        native_function_typed_parameter_count: native_function_surface
            .as_ref()
            .map_or(0, |summary| summary.typed_parameter_count),
        native_function_result_count: native_function_surface
            .as_ref()
            .map_or(0, |summary| summary.result_count),
        native_function_call_count: native_function_call_evaluations
            .as_ref()
            .map_or(0, |summary| summary.call_count),
        native_function_call_foldable_count: native_function_call_evaluations
            .as_ref()
            .map_or(0, |summary| summary.foldable_call_count),
        native_function_call_preserved_count: native_function_call_evaluations
            .as_ref()
            .map_or(0, |summary| summary.preserved_call_count),
        native_function_call_structural_error_count: native_function_call_evaluations
            .as_ref()
            .map_or(0, |summary| summary.structural_error_count),
        native_function_call_runtime_dependent_count: native_function_call_evaluations
            .as_ref()
            .map_or(0, |summary| summary.runtime_dependent_call_count),
        native_function_call_missing_result_count: native_function_call_evaluations
            .as_ref()
            .map_or(0, |summary| summary.missing_result_count),
        native_static_edit_count: native_static_edit_plan
            .as_ref()
            .map_or(0, |summary| summary.edit_count),
        native_static_edit_output_changed: native_static_edit_plan
            .as_ref()
            .is_some_and(|summary| summary.output_changed),
        if_function_count: if_function_decisions
            .as_ref()
            .map_or(0, |summary| summary.function_count),
        if_function_foldable_count: if_function_decisions
            .as_ref()
            .map_or(0, |summary| summary.foldable_function_count),
        if_function_preserved_count: if_function_decisions
            .as_ref()
            .map_or(0, |summary| summary.preserved_function_count),
        if_function_static_supports_branch_count: if_function_decisions
            .as_ref()
            .map_or(0, |summary| summary.static_supports_branch_count),
        if_function_runtime_branch_count: if_function_decisions
            .as_ref()
            .map_or(0, |summary| summary.runtime_branch_count),
        ready_surfaces: vec![
            "nativeCssFunctionSurface",
            "nativeCssFunctionCallEvaluationSurface",
            "nativeCssStaticEditPlanSurface",
            "nativeCssIfFunctionDecisionSurface",
        ],
        native_function_surface,
        native_function_call_evaluations,
        native_static_edit_plan,
        if_function_decisions,
    })
}

pub fn summarize_omena_query_native_css_evaluator_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
) -> Result<
    Option<OmenaQueryNativeCssEvaluatorSummaryV0>,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let Some(target) = input
        .styles
        .iter()
        .find(|style| style.file_path == target_style_path)
    else {
        return Ok(None);
    };
    let Some(source) = target.source.as_deref() else {
        return Ok(None);
    };
    Ok(Some(
        summarize_omena_query_native_css_evaluator_from_source(
            source,
            omena_query_style_dialect_for_path(target_style_path),
        )?,
    ))
}

#[allow(deprecated)]
pub fn summarize_omena_query_scss_evaluator_control_flow_oracle_corpus() -> Result<
    OmenaQueryScssEvaluatorControlFlowOracleCorpusSummaryV0,
    omena_scss_eval::StableNodeKeyCollisionErrorV0,
> {
    let corpus = summarize_scss_control_flow_oracle_corpus()?;
    Ok(OmenaQueryScssEvaluatorControlFlowOracleCorpusSummaryV0 {
        schema_version: OMENA_QUERY_CURRENT_SCHEMA_VERSION,
        product: "omena-query.scss-evaluator-control-flow-oracle-corpus",
        mode: corpus.mode,
        value_type: corpus.value_type,
        node_key_type: corpus.node_key_type,
        recursion_cap: corpus.recursion_cap,
        fixture_count: corpus.fixture_count,
        scss_fixture_count: corpus.scss_fixture_count,
        sass_fixture_count: corpus.sass_fixture_count,
        supported_fixture_count: corpus.supported_fixture_count,
        rejected_flat_css_fixture_count: corpus.rejected_flat_css_fixture_count,
        control_flow_fixture_count: corpus.control_flow_fixture_count,
        branch_fixture_count: corpus.branch_fixture_count,
        loop_fixture_count: corpus.loop_fixture_count,
        back_edge_fixture_count: corpus.back_edge_fixture_count,
        call_return_fixture_count: corpus.call_return_fixture_count,
        resolved_call_return_fixture_count: corpus.resolved_call_return_fixture_count,
        top_call_return_fixture_count: corpus.top_call_return_fixture_count,
        recursive_call_fixture_count: corpus.recursive_call_fixture_count,
        converged_value_analysis_fixture_count: corpus.converged_value_analysis_fixture_count,
        widened_to_top_fixture_count: corpus.widened_to_top_fixture_count,
        propagation_depth_witness_widened_to_top_count: corpus
            .propagation_depth_witness_widened_to_top_count,
        propagation_depth_witness_converged: corpus.propagation_depth_witness_converged,
        ascending_chain_witness_converged: corpus.ascending_chain_witness_converged,
        ascending_chain_witness_result_kind: corpus.ascending_chain_witness_result_kind,
        widening_witness_widened_to_top_count: corpus.widening_witness_widened_to_top_count,
        widening_witness_converged: corpus.widening_witness_converged,
        prune_reachability_fixture_count: corpus.prune_reachability_fixture_count,
        prune_reachability_changed_fixture_count: corpus.prune_reachability_changed_fixture_count,
        prune_reachability_flat_css_cfg_built_count: corpus
            .prune_reachability_flat_css_cfg_built_count,
        flat_css_cfg_built_count: corpus.flat_css_cfg_built_count,
        merged_cross_file_graph_count: corpus.merged_cross_file_graph_count,
        all_supported_fixtures_converged: corpus.all_supported_fixtures_converged,
        no_flat_css_cfg_built: corpus.no_flat_css_cfg_built,
        no_merged_cross_file_graph: corpus.no_merged_cross_file_graph,
        propagation_depth_witness: corpus.propagation_depth_witness.clone(),
        ascending_chain_witness: corpus.ascending_chain_witness.clone(),
        widening_witness: corpus.widening_witness.clone(),
        corpus,
    })
}

fn omena_query_style_dialect_for_path(style_path: &str) -> OmenaParserStyleDialect {
    if style_path.ends_with(".sass") {
        OmenaParserStyleDialect::Sass
    } else if style_path.ends_with(".scss") {
        OmenaParserStyleDialect::Scss
    } else if style_path.ends_with(".less") {
        OmenaParserStyleDialect::Less
    } else {
        OmenaParserStyleDialect::Css
    }
}

fn omena_query_boundary_style_dialect_label(dialect: OmenaParserStyleDialect) -> &'static str {
    match dialect {
        OmenaParserStyleDialect::Css => "css",
        OmenaParserStyleDialect::Scss => "scss",
        OmenaParserStyleDialect::Sass => "sass",
        OmenaParserStyleDialect::Less => "less",
    }
}

fn omena_query_boundary_sif_source_syntax(
    dialect: OmenaParserStyleDialect,
) -> omena_sif::OmenaSifSourceSyntaxV1 {
    match dialect {
        OmenaParserStyleDialect::Css => omena_sif::OmenaSifSourceSyntaxV1::Css,
        OmenaParserStyleDialect::Scss => omena_sif::OmenaSifSourceSyntaxV1::Scss,
        OmenaParserStyleDialect::Sass => omena_sif::OmenaSifSourceSyntaxV1::Sass,
        OmenaParserStyleDialect::Less => omena_sif::OmenaSifSourceSyntaxV1::Less,
    }
}

fn omena_query_boundary_sif_source_syntax_label(
    syntax: omena_sif::OmenaSifSourceSyntaxV1,
) -> &'static str {
    match syntax {
        omena_sif::OmenaSifSourceSyntaxV1::Css => "css",
        omena_sif::OmenaSifSourceSyntaxV1::Scss => "scss",
        omena_sif::OmenaSifSourceSyntaxV1::Sass => "sass",
        omena_sif::OmenaSifSourceSyntaxV1::Less => "less",
    }
}
