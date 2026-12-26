//! Transform pass registry and DAG planner for the post-v5 omena-css track.
//!
//! This crate consumes `omena-transform-cst` contracts. It does not duplicate
//! transform metadata; its job is to register safe mutations, cascade-proven
//! combinations, conservative lowerings, and emission boundaries as a
//! DAG-respecting execution plan for downstream transform crates.

pub use omena_cascade::CustomPropertyLeastFixedPointSummaryV0;

mod domains;
mod evaluation;
pub use evaluation::{
    PreparedStylesheetV0, StaticScssModuleUseEvaluation,
    derive_scss_use_aware_static_stylesheet_module_evaluation_source,
    derive_static_stylesheet_module_evaluation,
    materialize_transform_module_evaluation_native_edits, scss_module_rules,
};
mod helpers;
mod model;
mod registry;
mod runtime;

pub use domains::cascade_flatten::peers::{CascadePeerSetV0, CascadePeersV0};
pub use domains::css_modules_values::resolve_static_css_modules_local_value_resolutions_from_source;
pub use domains::number::reduce_static_numeric_expression;
pub use domains::static_eval::{StaticSupportsProofCandidateV0, check_static_supports_conditions};
pub use domains::vendor_prefix::StaleVendorPrefixRemovalProofCandidateV0;
pub use model::*;
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use the TransformCatalog metadata types; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub use omena_lawvere::{
    LawvereDifferentialCommutativityWitnessV0, LawvereModelTraceV0, TransformPassParallelPlanV0,
};
#[cfg(feature = "transform-catalog-trace")]
pub use omena_lawvere::{
    ReorderabilityCertificateV0, TransformCatalogDifferentialCommutativityWitnessV0,
    TransformCatalogModelTraceV0, TransformCatalogTransformPassParallelPlanV0,
};
pub use omena_value_lattice::{
    StaticSrgbColorWithAlpha, can_shorten_hex_pairs, compress_hex_color_token_text,
    compress_number_prefix, compress_numeric_token_text, format_css_number, numeric_prefix_end,
    parse_basic_named_static_color_with_alpha, parse_color_function_value, parse_color_mix_value,
    parse_numeric_value_with_unit, parse_oklab_oklch_value, parse_reducible_abs_value,
    parse_reducible_calc_value, parse_reducible_clamp_value, parse_reducible_exp_value,
    parse_reducible_hypot_value, parse_reducible_log_value, parse_reducible_max_value,
    parse_reducible_min_value, parse_reducible_mod_value, parse_reducible_pow_value,
    parse_reducible_rem_value, parse_reducible_round_value, parse_reducible_sign_value,
    parse_reducible_sqrt_value, parse_static_hsl_function_color_with_alpha,
    parse_static_hwb_function_color_with_alpha, parse_static_rgb_function_color_with_alpha,
    parse_static_srgb_color, parse_static_srgb_color_with_alpha, shorten_hex_pairs,
    shortest_static_srgb_color_with_alpha_text,
};
pub use registry::{
    inline_css_imports, inline_css_imports_for_static_module_evaluation,
    parse_static_css_cascade_value, restore_less_inline_literal_placeholders,
    summarize_static_css_custom_property_fixed_point_from_source,
};
pub use runtime::executor::{
    classify_transform_reachability_precision,
    execute_transform_passes_on_module_with_dialect_context_and_closed_world_bundle,
    execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle,
    execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle_and_retained_class_names,
    execute_transform_passes_on_source, execute_transform_passes_on_source_with_dialect,
    execute_transform_passes_on_source_with_dialect_and_context,
    execute_transform_passes_on_source_with_dialect_and_context_without_lex_cache_for_measurement,
    execute_transform_passes_on_source_with_dialect_and_context_without_semantic_trust_for_measurement,
    execute_transform_passes_on_source_with_dialect_context_and_closed_world_bundle,
    execute_transform_passes_on_source_with_dialect_context_and_policy,
    execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_and_precision,
    execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_precision_and_policy,
};
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
pub use runtime::executor::{
    evaluate_lawvere_reorderability_with_differential_corpus,
    execute_transform_passes_on_source_with_lawvere_trace,
    execute_transform_passes_on_source_with_lawvere_trace_and_dialect,
};
#[cfg(feature = "transform-catalog-trace")]
pub use runtime::executor::{
    evaluate_transform_catalog_reorderability_with_differential_corpus,
    execute_transform_passes_on_source_with_transform_catalog_trace,
    execute_transform_passes_on_source_with_transform_catalog_trace_and_dialect,
};
pub use runtime::fuzz::{run_transform_cascade_safe_fuzz_case, run_transform_fuzz_seed_corpus};
pub use runtime::incremental::{
    execute_transform_passes_incremental_with_database, transform_pass_incremental_graph_input,
};
pub use runtime::lex_cache::{
    reset_transform_lex_cache_splice_telemetry, transform_lex_cache_splice_telemetry_snapshot,
};
pub use runtime::observation_projection::{
    TransformExecutableCascadeWinnerEquivalenceV0, TransformExecutableObservationProjectionV0,
    TransformExecutableObservationReportV0, compare_transform_cascade_winner_observation_v0,
    execute_transform_pass_selector_matching_observation_v0,
};
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
pub use runtime::planner::plan_transform_passes_parallel_lawvere_layers;
#[cfg(feature = "transform-catalog-trace")]
pub use runtime::planner::plan_transform_passes_parallel_transform_catalog_layers;
pub use runtime::planner::{
    checked_transform_plan_report, default_transform_pass_registry, implemented_mutation_pass_ids,
    plan_transform_passes, plan_transform_passes_checked,
    summarize_omena_transform_passes_boundary,
};
pub use runtime::semantic_preservation::{
    ExternalCssCstCoverageV0, ExternalCssSemanticChangeClassificationV0,
    ExternalCssSemanticChangeKindV0, ExternalCssSemanticChangeV0, ExternalCssSemanticDiffV0,
    ExternalCssSemanticEntryV0, TransformSemanticPreservationDecisionV0,
    compare_external_css_semantic_changes_v0, compare_transform_css_semantics_v0,
    external_css_adoption_boundary_is_complete_v0, external_css_semantic_diff_is_total_v0,
};
pub use runtime::structural_shadow::{
    TransformStructuralIrPipelineShadowFixtureInputV0, TransformStructuralIrShadowFixtureInputV0,
    summarize_structural_ir_pipeline_shadow_equivalence_for_fixtures_v0,
    summarize_structural_ir_shadow_equivalence_for_fixtures_v0,
    summarize_structural_ir_shadow_equivalence_v0,
};
pub use runtime::winner_equality::compare_transform_winner_equality_for_conformance_v0;

/// Expand a CSS Nesting selector against its canonical parent selector.
///
/// This is exposed for analysis/query layers that must compare selectors in
/// their resolved form without running the full transform pipeline.
pub fn expand_css_nested_selector(parent_selector: &str, nested_selector: &str) -> Option<String> {
    domains::nesting::expand_nested_selector(parent_selector, nested_selector)
}

/// Return proof candidates for stale vendor-prefix removals.
///
/// Each candidate identifies both the removable prefixed declaration and the
/// exact unprefixed peer that must survive for the rewrite to be considered.
pub fn collect_stale_vendor_prefix_removal_proof_candidates_from_source(
    source: &str,
    dialect: omena_parser::StyleDialect,
) -> Vec<StaleVendorPrefixRemovalProofCandidateV0> {
    domains::vendor_prefix::collect_stale_vendor_prefix_removal_proof_candidates_with_lexer(
        source, dialect, None,
    )
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "each fixture supplies a concrete snapshot member"
)]
fn fixture_module_id(path: impl AsRef<str>) -> omena_parser::ModuleIdV0 {
    let path = path.as_ref();
    omena_resolver::SnapshotModuleV0::from_source(path, "")
        .resolve(&[])
        .expect("valid module fixture")
}

#[cfg(test)]
mod tests;

/// Exact matrix consumed by vendor-prefix planning and target snapshot identity.
#[must_use]
pub fn vendor_prefix_matrix_source() -> &'static str {
    domains::vendor_prefix::VENDOR_PREFIX_MATRIX_SOURCE
}
