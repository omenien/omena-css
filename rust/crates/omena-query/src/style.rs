use super::*;
use omena_parser::{
    ParsedSassIncludeFact, ParsedSelectorFact, ParsedStyleFacts, ParsedVariableFact,
    expand_nested_selector_from_cst,
};
use omena_syntax::{
    OmenaLineIndexV0, css_keyword,
    ident::{
        AuthoredPropertyTextV0, CanonicalClassKeyV0, CanonicalCustomPropertyNameV0,
        CanonicalPropertyKeyV0, ClassNameV0, is_ascii_word_continue, is_css_name_continue,
    },
};
use std::cell::RefCell;

use std::path::{Path, PathBuf};

#[cfg(test)]
thread_local! {
    static LINE_INDEX_SOURCE_SCAN_STEPS: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static LINE_INDEX_BUILD_COUNT: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
}

mod cascade_position;
mod custom_bindings;
#[cfg(feature = "test-support")]
pub use custom_bindings::inspect_custom_bindings_v0;
mod code_actions;
mod completion;
mod cross_file_hypergraph;
mod cross_file_summary;
mod diagnostic_suppressions;
pub use diagnostic_suppressions::style_diagnostic_strictness_label;
mod diagnostics;
mod dynamic_classname;
mod insights;
mod module_interface;
mod module_values;
pub(crate) use module_values::ModuleValues;
mod origin_inputs;
mod parser_facade;
mod registered_property_values;
#[cfg(feature = "salsa-memo")]
mod salsa_memo;
mod sass;
mod source_bindings;
mod usage_proof;
pub use source_bindings::project_omena_query_module_references;
#[cfg(feature = "test-support")]
pub use usage_proof::take_usage_support_ns;
pub(crate) use usage_proof::{
    ClassUsageExplanation, Usage as ClassUsageStatus, explain_class_usage,
};
mod source_refs;
mod stylesheet_evaluation;
mod substrate;
mod transform;
pub(crate) use transform::{compute_effective_pass_ids, snapshot_target_pass_ids};

fn canonical_class_key(name: &str) -> CanonicalClassKeyV0 {
    ClassNameV0::new(name).canonical_key()
}

#[cfg(test)]
pub(crate) use cascade_checker::cascade_declarations_collect_probe;
pub use cascade_position::{
    read_omena_query_cascade_at_position, read_omena_query_cascade_at_position_analysis_result,
    read_omena_query_cascade_at_position_from_graph,
    read_omena_query_cascade_at_position_with_categorical_evidence,
};
pub use code_actions::{
    summarize_omena_query_style_extract_code_actions,
    summarize_omena_query_style_inline_code_actions,
    summarize_omena_query_style_inline_code_actions_with_resolution_inputs,
    summarize_omena_query_style_refactor_code_actions,
    summarize_omena_query_style_refactor_code_actions_with_resolution_inputs,
};
pub use completion::{
    summarize_omena_query_source_completion_at_position,
    summarize_omena_query_source_completion_for_workspace_file,
    summarize_omena_query_source_completion_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_style_completion_at_position,
    summarize_omena_query_style_completion_candidate_documentation,
    summarize_omena_query_style_completion_candidate_documentation_for_workspace_file,
    summarize_omena_query_style_completion_candidate_documentation_for_workspace_file_with_substrate,
    summarize_omena_query_style_completion_for_workspace_file,
    summarize_omena_query_style_completion_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_style_completion_for_workspace_file_with_substrate,
};
#[cfg(feature = "hypergraph-monotone-fact-propagation")]
pub use cross_file_hypergraph::{
    summarize_omena_query_unified_cross_file_hypergraph,
    summarize_omena_query_unified_cross_file_scc_report,
};
use cross_file_summary::summarize_omena_query_cross_file_summary;
#[cfg(any(test, feature = "test-support"))]
pub use cross_file_summary::{
    read_workspace_cross_file_summary_direct_recompute_count_for_test,
    read_workspace_cross_file_summary_internal_compute_count_for_test,
    reset_workspace_cross_file_summary_direct_recompute_count_for_test,
    reset_workspace_cross_file_summary_internal_compute_count_for_test,
};
pub use cross_file_summary::{
    summarize_omena_query_categorical_design_system_cross_project_summary,
    summarize_omena_query_m4_axis_c_readiness,
    summarize_omena_query_source_selector_reference_cross_file_summary,
    summarize_omena_query_source_selector_reference_cross_file_summary_with_resolution_inputs,
    summarize_omena_query_workspace_cross_file_summary,
    summarize_omena_query_workspace_cross_file_summary_with_resolution_inputs,
};
#[cfg(test)]
pub(crate) use diagnostics::collect_omena_query_visible_sass_symbol_keys_for_workspace_file;
pub(in crate::style) use diagnostics::sass_module_source_is_workspace_local;
pub use diagnostics::{
    OmenaQueryCssModuleExportUsageStatusV0, OmenaQueryCssModuleExportUsageV0,
    OmenaQueryCssModulesExportUsageReportV0, OmenaQueryCssModulesUnusedExportDiagnosticV0,
    OmenaQueryCssModulesUnusedExportSkipReasonCountV0,
    OmenaQueryCssModulesUnusedExportSkipReasonV0, OmenaQueryExternalModuleModeV0,
    OmenaQueryStyleDiagnosticsRequestV0, summarize_omena_query_cascade_aware_style_diagnostics,
    summarize_omena_query_cascade_aware_style_diagnostics_with_deep_analysis,
    summarize_omena_query_css_modules_export_usage,
    summarize_omena_query_css_modules_local_composes_style_diagnostics,
    summarize_omena_query_css_modules_resolution_style_diagnostics,
    summarize_omena_query_missing_custom_property_diagnostics,
    summarize_omena_query_missing_extend_target_diagnostics,
    summarize_omena_query_missing_keyframes_diagnostics,
    summarize_omena_query_missing_sass_symbol_diagnostics,
    summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace,
    summarize_omena_query_sass_import_deprecation_hints,
    summarize_omena_query_sass_module_resolution_identity_diagnostics_for_workspace,
    summarize_omena_query_style_diagnostics, summarize_omena_query_style_diagnostics_for_file,
    summarize_omena_query_style_diagnostics_for_file_with_deep_analysis,
    summarize_omena_query_style_diagnostics_for_file_with_local_composes,
    summarize_omena_query_style_diagnostics_for_file_with_local_composes_and_deep_analysis,
    summarize_omena_query_style_diagnostics_for_workspace_file,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_complete_source_corpus,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_suppression_mode,
    summarize_omena_query_target_unresolved_sass_import_diagnostics_for_workspace_paths,
    summarize_omena_query_unused_selector_style_diagnostics,
    summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings,
};
#[cfg(feature = "salsa-memo")]
pub(in crate::style) use diagnostics::{
    OmenaQueryWorkspaceDiagnosticsSubstrateV0,
    collect_omena_query_workspace_diagnostics_substrate_from_entries,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode_with_substrate,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode_with_substrate_and_shared,
};
#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
pub use diagnostics::{
    read_unused_selector_shared_walk_count_for_test,
    reset_unused_selector_shared_walk_count_for_test,
};
pub use dynamic_classname::{
    OmenaQueryDynamicClassValueInputV0, OmenaQueryDynamicClassnameCallSiteV0,
    OmenaQueryDynamicClassnameMTierInputV0,
    summarize_omena_query_dynamic_classname_m_tier_diagnostics_with_context_depth,
};
pub use insights::{
    summarize_omena_query_style_insight_code_actions, summarize_omena_query_style_insights,
};
use module_interface::{
    EmittedClassNameIndexV0, summarize_css_modules_interface_bundle_from_projections,
};
pub use module_interface::{
    OmenaQueryCssModuleClassExportV0, OmenaQueryCssModuleClassReferenceV0,
    OmenaQueryCssModuleExportSourceSpanV0, OmenaQueryCssModuleIcssExportV0,
    OmenaQueryCssModuleInterfaceV0, OmenaQueryCssModulesInterfaceBundleV0,
    OmenaQueryCssModulesInterfaceSummaryViewV0,
    render_omena_query_css_module_typescript_declaration,
    render_omena_query_css_modules_interface_json,
    summarize_omena_query_css_modules_interface_summary_view,
};
pub use origin_inputs::{
    OmenaQueryCascadeOriginStylesheetV0, summarize_html_standard_user_agent_sample_v0,
    summarize_omena_query_cascade_origin_stylesheet_v0,
};
pub(crate) use parser_facade::omena_parser_dialect_for_style_path;
#[cfg(test)]
pub(crate) use parser_facade::style_facts_collect_probe;
use parser_facade::{
    collect_omena_query_omena_parser_style_facts_raw, omena_parser_style_dialect_label,
    omena_query_sass_symbol_fact_kind_is_reference,
    summarize_omena_query_omena_parser_style_facts_from_facts,
};
pub use parser_facade::{
    summarize_omena_query_omena_parser_css_modules_intermediate,
    summarize_omena_query_omena_parser_lex, summarize_omena_query_omena_parser_style_facts,
    summarize_omena_query_sass_module_source_edges, summarize_omena_query_style_document,
};
pub use registered_property_values::{
    OmenaQueryRegisteredCustomPropertyComputedValueV0,
    summarize_omena_query_registered_custom_property_computed_value_v0,
};
#[cfg(feature = "salsa-memo")]
#[allow(unused_imports)]
pub use salsa_memo::{
    CommittedStyleGraphDataV0, OmenaQueryCommittedStyleSemanticGraphV0,
    OmenaQueryCommittedWaveSubstrateV0, OmenaQueryElementComputedValueStatusV0,
    OmenaQueryElementComputedValueV0, OmenaQuerySourceFileInputV0,
    OmenaQueryStyleDiagnosticsWithSelectorV0, OmenaQueryStyleFileInputV0,
    OmenaQueryStyleMemoDatabaseV0, OmenaQueryStyleMemoHostV0,
    OmenaQueryStylePackageManifestInputV0, OmenaQueryStyleParallelResolveSyncV0,
    OmenaQueryStyleRevisionSelectorV0, OmenaQueryStyleWorkspaceInputV0,
    OmenaQueryStyleWorkspaceTransactionCommitV0, OmenaQueryStyleWorkspaceTransactionErrorV0,
    OmenaQueryStyleWorkspaceTransactionV0,
    memo_css_modules_cross_file_resolution_from_module_interfaces,
    memo_module_interface_projection,
    memo_sass_module_cross_file_resolution_from_module_interfaces,
    memo_sass_module_cross_file_resolution_with_external_sifs_from_module_interfaces,
    memo_sass_module_cross_file_resolution_without_manifests_from_module_interfaces,
    memo_sass_module_cross_file_resolution_without_path_mappings_from_module_interfaces,
    memo_source_element_computed_value, memo_source_element_parent_chain,
    memo_source_scope_proximity, prepare_committed_workspace_wave_substrate,
    resolve_committed_workspace_style_diagnostics_from_view,
    resolve_committed_workspace_style_diagnostics_from_view_with_external_mode,
    resolve_committed_workspace_style_diagnostics_from_view_with_external_mode_and_suppression_mode,
    resolve_committed_workspace_style_diagnostics_from_view_with_identity_index,
    resolve_committed_workspace_style_diagnostics_from_view_with_identity_index_and_wave_substrate,
};
#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
pub use salsa_memo::{
    read_committed_style_semantic_graph_compute_count_for_test,
    read_css_modules_cross_file_resolution_compute_count_for_test,
    read_css_modules_import_edge_resolution_probe_for_test,
    read_sass_module_edge_resolution_probe_for_test,
    reset_committed_style_semantic_graph_compute_count_for_test,
    reset_css_modules_cross_file_resolution_compute_count_for_test,
    reset_css_modules_import_edge_resolution_probe_for_test,
    reset_sass_module_edge_resolution_probe_for_test,
};
#[cfg(all(feature = "salsa-memo", feature = "test-support"))]
#[allow(unused_imports)]
pub use salsa_memo::{
    read_module_interface_projection_probe_for_test,
    read_source_workspace_projection_probe_for_test, read_style_fact_entry_probe_for_test,
    reset_module_interface_projection_probe_for_test,
    reset_source_workspace_projection_probe_for_test, reset_style_fact_entry_probe_for_test,
};
#[cfg(all(feature = "salsa-memo", test))]
#[allow(unused_imports)]
pub use salsa_memo::{
    read_source_element_computed_value_compute_count_for_test,
    read_source_element_parent_chain_run_paths_for_test,
    reset_source_element_computed_value_compute_count_for_test,
    reset_source_element_parent_chain_run_paths_for_test,
};
pub use sass::{
    is_omena_query_sass_symbol_candidate_kind, is_omena_query_sass_symbol_declaration_kind,
    is_omena_query_sass_symbol_reference_kind, is_sass_member_identifier,
    omena_query_sass_symbol_kind_from_candidate_kind, omena_query_sass_symbol_target_matches,
    resolve_omena_query_sass_forward_sources,
    resolve_omena_query_sass_module_use_sources_for_candidate,
    resolve_omena_query_sass_symbol_declarations, summarize_omena_query_sass_module_sources,
};
#[cfg(test)]
pub(crate) use source_refs::global_class_fallthrough_label_tests::empty_resolved_class_domain_precision_fixture;
mod resident;
pub(crate) use resident::ResidentStyleV0;
pub use source_refs::{
    OmenaWorkspaceMonikerInput, occurrences_for_monikers, omena_workspace_moniker,
    resolve_omena_query_selector_rename_edits, resolve_omena_query_source_candidate_selector_names,
    resolve_omena_query_source_provider_candidates,
    resolve_omena_query_style_selector_definitions_for_source_candidate,
    summarize_omena_query_global_class_fallthrough_diagnostic,
    summarize_omena_query_missing_selector_diagnostic, summarize_omena_query_refs_for_class,
    summarize_omena_query_refs_for_class_from_occurrence_index,
    summarize_omena_query_refs_for_workspace_class,
    summarize_omena_query_refs_for_workspace_class_with_resolution_inputs,
    summarize_omena_query_rename_plan, summarize_omena_query_rename_plan_for_workspace_class,
    summarize_omena_query_rename_plan_for_workspace_class_with_resolution_inputs,
    summarize_omena_query_rename_plan_from_occurrence_index,
    summarize_omena_query_source_baseline_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions,
    summarize_omena_query_source_diagnostics_for_file,
    summarize_omena_query_source_diagnostics_for_workspace_file,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_context_depth,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_identity_index,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_context_depth,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions,
    summarize_omena_query_source_selector_occurrence_index,
    summarize_omena_query_unresolved_source_resources,
    summarize_omena_query_workspace_occurrence_index_from_occurrences,
    summarize_omena_query_workspace_occurrence_index_from_source_occurrences,
};
pub(crate) use source_refs::{
    select_rename_plan_from_semantic_graph, workspace_graph_from_documents,
};
pub use substrate::{
    OMENA_QUERY_FRAGILE_GUARDED_WINNER_THRESHOLD_V0, summarize_omena_query_analyzed_graph,
    summarize_omena_query_custom_property_annotations, summarize_omena_query_fast_facts,
    summarize_omena_query_fragile_guarded_winner_v0, summarize_omena_query_style_edit_distance,
    summarize_omena_query_style_edit_distance_cascade_margin_bridge,
};
pub(crate) use transform::build_closed_world_bundle_for_single_style_source_context;
pub use transform::derive_omena_query_module_reachability_from_engine_input;
#[cfg(test)]
pub(crate) use transform::{
    LINKED_FALLBACK_EXACT_TOKEN_REASON, precision_floor_closed_set_observations,
};
#[allow(deprecated)]
pub use transform::{
    OmenaQueryBundlePlanInputV0, OmenaQueryTargetCheckV0, OmenaQueryTargetConsumerBuildInputsV0,
    attach_omena_query_consumer_build_bundle_summary,
    attach_omena_query_consumer_build_source_map_v3,
    attach_omena_query_consumer_build_source_map_v3_with_sources,
    attach_omena_query_consumer_build_source_map_v3_with_sources_and_resolution_inputs,
    check_omena_query_style_target, execute_omena_query_consumer_build_style_source,
    execute_omena_query_consumer_build_style_source_for_target_query,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_additional_passes_and_build_options,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes,
    execute_omena_query_consumer_build_style_source_for_target_query_with_options,
    execute_omena_query_consumer_build_style_source_with_context,
    execute_omena_query_consumer_build_style_source_with_context_and_options,
    execute_omena_query_consumer_build_style_source_with_engine_input_context,
    execute_omena_query_consumer_build_style_sources,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_build_inputs,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options_and_resolution_inputs,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_options_additional_passes_and_resolution_inputs,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_options,
    execute_omena_query_consumer_build_style_sources_with_context,
    execute_omena_query_consumer_build_style_sources_with_context_and_options,
    execute_omena_query_consumer_build_style_sources_with_context_and_resolution_inputs,
    execute_omena_query_consumer_build_style_sources_with_context_resolution_inputs_and_options,
    execute_omena_query_transform_passes_from_source,
    execute_omena_query_transform_passes_from_source_with_context,
    list_omena_query_transform_pass_summaries, run_omena_query_bundle,
    run_omena_query_bundle_for_style_sources_with_context,
    run_omena_query_bundle_with_evidence_for_style_sources_with_context,
    run_omena_query_bundle_with_execution_scope_evidence_and_options,
    run_omena_query_bundle_with_execution_scope_for_style_sources_with_context_and_options,
    run_omena_query_bundle_with_module_css_module_contexts_and_options,
    run_omena_query_bundle_with_module_css_module_contexts_for_style_sources_with_context_and_options,
    run_omena_query_bundle_with_module_reachability_and_execution_scope_evidence_and_options,
    run_omena_query_bundle_with_module_reachability_and_options,
    run_omena_query_bundle_with_semantic_inputs,
    run_omena_query_bundle_with_semantic_inputs_and_options,
    run_omena_query_bundle_with_token_ownership_census_and_options,
    summarize_omena_query_build_decision_coverage_refusal,
    summarize_omena_query_build_preflight_refusals,
    summarize_omena_query_bundle_code_split_source_map_v3,
    summarize_omena_query_bundle_code_split_workspace_plan, summarize_omena_query_bundle_evidence,
    summarize_omena_query_closed_world_outcome_for_style_source,
    summarize_omena_query_consumer_build_source_map_v3,
    summarize_omena_query_consumer_build_source_map_v3_with_resolution_inputs,
    summarize_omena_query_consumer_check_style_source,
    summarize_omena_query_transform_context_from_engine_input,
    summarize_omena_query_transform_context_from_sources,
    summarize_omena_query_transform_context_from_sources_with_resolution_inputs,
    summarize_omena_query_transform_plan_from_source,
    summarize_omena_query_transform_plan_from_source_with_context,
    summarize_omena_query_transform_plan_from_target_query,
    summarize_omena_query_transform_plan_from_target_query_with_context,
    validate_omena_query_closed_world_decision_parity,
};
pub(crate) use transform::{build_resident_module, verify_projected_tokens};
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
pub use transform::{
    execute_omena_query_transform_passes_from_source_with_lawvere_trace,
    execute_omena_query_transform_passes_from_source_with_transform_catalog_trace,
};

mod cascade_checker;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCascadeSectionOutcomeV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub selector: String,
    pub property: AuthoredPropertyTextV0,
    pub winning_value: String,
}

/// Pre-1.0 source and serialized-wire compatibility surface.
///
/// Owner: `omena-query` maintainers. Removal is not before 1.0 and requires
/// downstream migration plus zero audited non-compatibility uses.
#[deprecated(
    since = "0.4.0",
    note = "use OmenaQueryCascadeSectionOutcomeV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCascadeSiteOutcomeV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub selector: String,
    pub property: AuthoredPropertyTextV0,
    pub winning_value: String,
}

macro_rules! impl_cascade_outcome_identity {
    ($type_name:ty) => {
        #[allow(deprecated)]
        impl PartialEq for $type_name {
            fn eq(&self, other: &Self) -> bool {
                self.schema_version == other.schema_version
                    && self.product == other.product
                    && self.selector == other.selector
                    && self.property.to_standard_key() == other.property.to_standard_key()
                    && self.winning_value == other.winning_value
            }
        }

        #[allow(deprecated)]
        impl Eq for $type_name {}
    };
}

impl_cascade_outcome_identity!(OmenaQueryCascadeSectionOutcomeV0);
impl_cascade_outcome_identity!(OmenaQueryCascadeSiteOutcomeV0);

/// Project the CST-backed cascade declaration facts and ranker onto selector/property
/// outcomes.
///
/// The projection intentionally excludes custom properties because their
/// computed value depends on the workspace fixed point rather than one file.
#[allow(deprecated)]
pub fn summarize_omena_query_cascade_section_outcomes_from_source(
    source: &str,
) -> Vec<OmenaQueryCascadeSectionOutcomeV0> {
    let mut outcomes = cascade_checker::collect_query_replica_ensemble_site_outcomes(source)
        .into_iter()
        .filter_map(|property_outcome| {
            let omena_cascade::CascadeOutcome::Definite { winner, .. } = property_outcome.outcome
            else {
                return None;
            };
            let winning_value = match winner.value {
                omena_cascade::CascadeValue::Literal(value) => value,
                _ => winner.id,
            };
            Some(OmenaQueryCascadeSectionOutcomeV0 {
                schema_version: "0",
                product: "omena-query.cascade-section-outcome",
                selector: property_outcome.site.element_selector,
                property: property_outcome.site.property,
                winning_value,
            })
        })
        .collect::<Vec<_>>();
    outcomes.sort_by(|left, right| {
        left.selector
            .cmp(&right.selector)
            .then_with(|| {
                left.property
                    .to_standard_key()
                    .cmp(&right.property.to_standard_key())
            })
            .then_with(|| left.winning_value.cmp(&right.winning_value))
    });
    outcomes
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use summarize_omena_query_cascade_section_outcomes_from_source; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn summarize_omena_query_cascade_site_outcomes_from_source(
    source: &str,
) -> Vec<OmenaQueryCascadeSiteOutcomeV0> {
    summarize_omena_query_cascade_section_outcomes_from_source(source)
        .into_iter()
        .map(|outcome| OmenaQueryCascadeSiteOutcomeV0 {
            schema_version: outcome.schema_version,
            product: "omena-query.cascade-site-outcome",
            selector: outcome.selector,
            property: outcome.property,
            winning_value: outcome.winning_value,
        })
        .collect()
}

#[cfg(test)]
mod cascade_section_outcome_tests {
    use std::fmt::Write as _;

    use super::*;
    use sha2::{Digest, Sha256};

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut output = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            let _ = write!(&mut output, "{byte:02x}");
        }
        output
    }

    #[deprecated(
        since = "0.4.0",
        note = "legacy wire regression helper owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
    )]
    #[allow(deprecated)]
    fn compatibility_outcomes_serialized_v0(source: &str) -> Result<String, serde_json::Error> {
        serde_json::to_string(&summarize_omena_query_cascade_site_outcomes_from_source(
            source,
        ))
    }

    #[test]
    fn cascade_section_projection_uses_the_product_source_order_winner() {
        let outcomes = summarize_omena_query_cascade_section_outcomes_from_source(
            ".card { color: red; } .card { color: blue; }",
        );

        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].product, "omena-query.cascade-section-outcome");
        assert_eq!(outcomes[0].selector, ".card");
        assert_eq!(
            outcomes[0].property.to_standard_key(),
            AuthoredPropertyTextV0::new("color").to_standard_key()
        );
        assert_eq!(outcomes[0].winning_value, "blue");
    }

    #[test]
    #[allow(deprecated)]
    fn compatibility_projection_preserves_exact_serialized_bytes() -> Result<(), serde_json::Error>
    {
        let serialized =
            compatibility_outcomes_serialized_v0(".card { color: red; } .card { color: blue; }")?;
        assert_eq!(
            sha256_hex(serialized.as_bytes()),
            "061a1cadf92641c82fe69480884202bfebc1ec4f51693dccbbf8430cc76b890c"
        );
        Ok(())
    }
}

pub fn summarize_omena_query_style_semantic_graph_from_source(
    style_path: &str,
    style_source: &str,
    input: &EngineInputV2,
) -> Option<StyleSemanticGraphSummaryV0> {
    summarize_omena_bridge_style_semantic_graph_from_source(style_path, style_source, input)
}

pub fn read_omena_query_style_context_index(
    style_path: &str,
    style_source: &str,
    input: &EngineInputV2,
) -> Option<OmenaQueryStyleContextIndexV0> {
    let graph =
        summarize_omena_query_style_semantic_graph_from_source(style_path, style_source, input)?;
    Some(OmenaQueryStyleContextIndexV0 {
        schema_version: "0",
        product: "omena-query.style-context-index",
        style_path: style_path.to_string(),
        language: graph.language,
        context_index_source: graph.semantic_facts.context_index.product,
        context_index: graph.semantic_facts.context_index,
    })
}

pub fn summarize_omena_query_style_hover_candidates(
    style_path: &str,
    style_source: &str,
) -> Option<OmenaQueryStyleHoverCandidatesV0> {
    let dialect = omena_parser_dialect_for_style_path(style_path);
    let facts = collect_omena_query_omena_parser_style_facts_raw(style_source, dialect);
    Some(hover_candidates_from_facts(style_source, &facts))
}

fn hover_candidates_from_facts(
    style_source: &str,
    facts: &ParsedStyleFacts,
) -> OmenaQueryStyleHoverCandidatesV0 {
    let line_index = omena_query_line_index(style_source);
    hover_candidates_with_line_index(style_source, facts, &line_index)
}

fn hover_candidates_with_line_index(
    style_source: &str,
    facts: &ParsedStyleFacts,
    line_index: &OmenaLineIndexV0,
) -> OmenaQueryStyleHoverCandidatesV0 {
    let dialect = facts.dialect;
    let mut seen = BTreeSet::new();
    let mut candidates = Vec::new();
    collect_style_selector_hover_candidates_from_omena_parser_facts(
        style_source,
        line_index,
        facts.selectors.as_slice(),
        &mut seen,
        &mut candidates,
    );
    collect_custom_property_hover_candidates_from_omena_parser_facts(
        style_source,
        line_index,
        facts.variables.as_slice(),
        &mut seen,
        &mut candidates,
    );
    collect_sass_symbol_hover_candidates_from_omena_parser_facts(
        style_source,
        line_index,
        facts.sass_symbols.as_slice(),
        &mut seen,
        &mut candidates,
    );
    collect_sass_partial_evaluator_selector_candidates_from_omena_parser_facts(
        style_source,
        line_index,
        facts.sass_includes.as_slice(),
        &mut seen,
        &mut candidates,
    );
    candidates.sort();
    OmenaQueryStyleHoverCandidatesV0 {
        schema_version: "0",
        product: "omena-query.style-hover-candidates",
        language: omena_parser_style_dialect_label(dialect),
        candidates,
    }
}

pub fn summarize_omena_query_custom_property_occurrence_index(
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> OmenaQueryCustomPropertyOccurrenceIndexV0 {
    let mut occurrences = Vec::new();
    for style in style_sources {
        let dialect = omena_parser_dialect_for_style_path(style.style_path.as_str());
        let facts =
            collect_omena_query_omena_parser_style_facts_raw(style.style_source.as_str(), dialect);
        let line_index = omena_query_line_index(style.style_source.as_str());
        for fact in facts.variables {
            let kind = match fact.kind {
                ParsedVariableFactKind::CustomPropertyDeclaration => "customPropertyDeclaration",
                ParsedVariableFactKind::CustomPropertyReference => "customPropertyReference",
                _ => continue,
            };
            let Some(property_key) = fact.property_key else {
                // Custom-property facts without a parser-owned identity key are not
                // safe migration/index inputs. Keep the index fail-closed.
                continue;
            };
            let byte_span = ParserByteSpanV0 {
                start: u32::from(fact.range.start()) as usize,
                end: u32::from(fact.range.end()) as usize,
            };
            let Some(name) = fact.name.as_custom_property().cloned() else {
                continue;
            };
            occurrences.push(OmenaQueryCustomPropertyOccurrenceV0 {
                uri: style.style_path.clone(),
                name,
                property_key,
                range: parser_range_for_byte_span_with_line_index(
                    style.style_source.as_str(),
                    &line_index,
                    byte_span,
                ),
                byte_span,
                kind,
                has_fallback: fact.has_fallback,
                source: "omenaParserVariableFacts",
            });
        }
    }
    occurrences.sort();
    occurrences.dedup();
    OmenaQueryCustomPropertyOccurrenceIndexV0 {
        schema_version: "0",
        product: "omena-query.custom-property-occurrence-index",
        occurrence_count: occurrences.len(),
        occurrences,
        ready_surfaces: vec!["customPropertyOccurrenceIndex", "customPropertyMigration"],
    }
}

pub fn summarize_omena_query_style_hover_render_parts(
    source: &str,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
) -> OmenaQueryStyleHoverRenderPartsV0 {
    summarize_omena_query_style_hover_render_parts_with_branch_scope(
        source, kind, name, position, None, None, None,
    )
}

pub fn summarize_omena_query_style_hover_render_parts_for_hover_position(
    source: &str,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
) -> OmenaQueryStyleHoverRenderPartsV0 {
    let branch_scope = (kind == "selector")
        .then(|| selector_hover_branch_scope_at_position(source, None, name, position))
        .flatten();
    summarize_omena_query_style_hover_render_parts_with_branch_scope(
        source,
        kind,
        name,
        position,
        branch_scope,
        None,
        None,
    )
}

fn summarize_omena_query_style_hover_render_parts_with_branch_scope(
    source: &str,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
    selector_branch_scope: Option<HoverCascadeBranchScope>,
    precollected_target_declarations: Option<&[cascade_checker::QueryCheckerCascadeDeclaration]>,
    document: Option<&omena_parser::ParsedStyleDocumentV0>,
) -> OmenaQueryStyleHoverRenderPartsV0 {
    let mut parts = OmenaQueryStyleHoverRenderPartsV0 {
        schema_version: "0",
        product: "omena-query.style-hover-render-parts",
        snippet: String::new(),
        value: None,
        signature: None,
        property_value_narrowings: Vec::new(),
        render_source: "lineSnippet",
    };

    match kind {
        "selector" => {
            parts.snippet = rule_snippet_around_position(source, position).unwrap_or_else(|| {
                parts.render_source = "selectorFallback";
                format!(".{name} {{ ... }}")
            });
            if parts.render_source != "selectorFallback" {
                parts.render_source = "ruleSnippet";
            }
            parts.property_value_narrowings = match precollected_target_declarations {
                Some(declarations) => selector_property_value_narrowings_from_declarations(
                    declarations,
                    name,
                    selector_branch_scope.as_ref(),
                ),
                None => selector_property_value_narrowings_for_hover(
                    source,
                    name,
                    selector_branch_scope.as_ref(),
                ),
            };
        }
        "customPropertyReference" | "customPropertyDeclaration" => {
            parts.snippet = line_snippet_at_position(source, position).unwrap_or_default();
        }
        kind if is_sass_symbol_candidate_kind(kind) => {
            parts.snippet = line_snippet_at_position(source, position).unwrap_or_default();
            if sass_symbol_kind_from_candidate_kind(kind) == Some("variable")
                && is_sass_symbol_declaration_kind(kind)
            {
                let parsed;
                let doc = match document {
                    Some(doc) => doc,
                    None => {
                        parsed = omena_parser::ParsedStyleDocumentV0::new(
                            source,
                            OmenaParserStyleDialect::Scss,
                        );
                        &parsed
                    }
                };
                parts.value = sass_variable_declaration_at_position(doc, position);
            } else if matches!(
                sass_symbol_kind_from_candidate_kind(kind),
                Some("mixin" | "function")
            ) && is_sass_symbol_declaration_kind(kind)
                && let Some((signature, snippet)) =
                    sass_callable_definition_render_parts(source, position)
            {
                parts.signature = Some(signature);
                parts.snippet = snippet;
                parts.render_source = "callableBlockSnippet";
            }
        }
        _ => {
            parts.snippet = name.to_string();
            parts.render_source = "candidateNameFallback";
        }
    }

    parts
}

pub fn summarize_omena_query_style_hover_render_parts_for_workspace_file(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
) -> Option<OmenaQueryStyleHoverRenderPartsV0> {
    let target = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)?;
    let mut parts =
        summarize_omena_query_style_hover_render_parts(&target.style_source, kind, name, position);
    if kind == "selector" {
        let module_graph_narrowings = selector_property_value_narrowings_for_hover_module_graph(
            target_style_path,
            style_sources,
            package_manifests,
            resolution_inputs.bundler_path_mappings.as_slice(),
            resolution_inputs.tsconfig_path_mappings.as_slice(),
            name,
            None,
            resolution_inputs.sass_load_paths.as_deref(),
        );
        if !module_graph_narrowings.is_empty() {
            parts.property_value_narrowings = module_graph_narrowings;
        }
    }
    Some(parts)
}

pub fn summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
) -> Option<OmenaQueryStyleHoverRenderPartsV0> {
    let target = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)?;
    let branch_scope = (kind == "selector")
        .then(|| {
            selector_hover_branch_scope_at_position(&target.style_source, None, name, position)
        })
        .flatten();
    let mut parts = summarize_omena_query_style_hover_render_parts_with_branch_scope(
        &target.style_source,
        kind,
        name,
        position,
        branch_scope.clone(),
        None,
        None,
    );
    if kind == "selector" {
        let module_graph_narrowings = selector_property_value_narrowings_for_hover_module_graph(
            target_style_path,
            style_sources,
            package_manifests,
            resolution_inputs.bundler_path_mappings.as_slice(),
            resolution_inputs.tsconfig_path_mappings.as_slice(),
            name,
            branch_scope.as_ref(),
            resolution_inputs.sass_load_paths.as_deref(),
        );
        if !module_graph_narrowings.is_empty() {
            parts.property_value_narrowings = module_graph_narrowings;
        }
    }
    Some(parts)
}

/// Substrate-backed variant of
/// [`summarize_omena_query_style_hover_render_parts_for_workspace_file`]: the
/// name-independent collection (per-file cascade declarations + cross-file resolution)
/// comes precollected, so only the per-name narrowing runs here. The substrate MUST
/// have been built from the same `style_sources` (rfcs#63 E-ii).
pub fn summarize_omena_query_style_hover_render_parts_for_workspace_file_with_substrate(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    substrate: &OmenaQueryStyleCascadeNarrowingSubstrateV0,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
) -> Option<OmenaQueryStyleHoverRenderPartsV0> {
    let target = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)?;
    summarize_omena_query_style_hover_render_parts_for_target_with_substrate(
        target_style_path,
        &target.style_source,
        substrate,
        kind,
        name,
        position,
        // Mirror the non-substrate workspace-file variant: no hovered-branch narrowing.
        None,
    )
}

/// Substrate-backed variant of
/// `summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position`.
pub fn summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position_with_substrate(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    substrate: &OmenaQueryStyleCascadeNarrowingSubstrateV0,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
) -> Option<OmenaQueryStyleHoverRenderPartsV0> {
    let target = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)?;
    let branch_scope = (kind == "selector")
        .then(|| {
            selector_hover_branch_scope_at_position(
                &target.style_source,
                Some(substrate.line_index_for_style_path(target_style_path)?),
                name,
                position,
            )
        })
        .flatten();
    summarize_omena_query_style_hover_render_parts_for_target_with_substrate(
        target_style_path,
        &target.style_source,
        substrate,
        kind,
        name,
        position,
        branch_scope,
    )
}

fn summarize_omena_query_style_hover_render_parts_for_target_with_substrate(
    target_style_path: &str,
    target_style_source: &str,
    substrate: &OmenaQueryStyleCascadeNarrowingSubstrateV0,
    kind: &str,
    name: &str,
    position: ParserPositionV0,
    branch_scope: Option<HoverCascadeBranchScope>,
) -> Option<OmenaQueryStyleHoverRenderPartsV0> {
    let mut parts = summarize_omena_query_style_hover_render_parts_with_branch_scope(
        target_style_source,
        kind,
        name,
        position,
        branch_scope.clone(),
        substrate.declarations_for_style_path(target_style_path),
        substrate
            .entries
            .iter()
            .find(|entry| {
                entry.style_path == target_style_path
                    && entry.facts.style_source == target_style_source
            })
            .map(|entry| entry.facts.document()),
    );
    if kind == "selector" {
        let module_graph_narrowings =
            selector_property_value_narrowings_for_hover_module_graph_with_substrate(
                target_style_path,
                substrate,
                name,
                branch_scope.as_ref(),
            );
        if !module_graph_narrowings.is_empty() {
            parts.property_value_narrowings = module_graph_narrowings;
        }
    }
    Some(parts)
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct HoverCascadeBranchScope {
    condition_context: Vec<String>,
    layer_name: Option<String>,
    layer_order: Option<i32>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct HoverCascadeBranchMatch {
    span_len: usize,
    scope: HoverCascadeBranchScope,
}

type SelectorPropertyBranchKey = (
    CanonicalPropertyKeyV0,
    Vec<String>,
    Option<String>,
    Option<i32>,
);

/// Name-independent cascade-narrowing inputs precollected over a fixed style corpus
/// (rfcs#63 E-ii): per-file cascade declarations in `style_sources` order plus the
/// cross-file resolution. Building it costs one collection pass over the corpus; every
/// subsequent per-name narrowing (hover, completion documentation) is a cheap filter.
/// Only valid for the exact `(style_sources, package_manifests, resolution_inputs)` it
/// was built from — callers own that cache-key discipline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmenaQueryStyleCascadeNarrowingSubstrateV0 {
    entries: Vec<StyleCascadeNarrowingSubstrateEntry>,
    resolution: OmenaQuerySassModuleCrossFileResolutionV0,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StyleCascadeNarrowingSubstrateEntry {
    style_path: String,
    facts: OmenaQueryStyleFactEntry,
    declarations: Vec<cascade_checker::QueryCheckerCascadeDeclaration>,
    line_index: OmenaLineIndexV0,
}

impl OmenaQueryStyleCascadeNarrowingSubstrateV0 {
    fn line_index_for_style_path(&self, style_path: &str) -> Option<&OmenaLineIndexV0> {
        self.entries
            .iter()
            .find(|entry| entry.style_path == style_path)
            .map(|entry| &entry.line_index)
    }

    fn declarations_for_style_path(
        &self,
        style_path: &str,
    ) -> Option<&[cascade_checker::QueryCheckerCascadeDeclaration]> {
        self.entries
            .iter()
            .find(|entry| entry.style_path == style_path)
            .map(|entry| entry.declarations.as_slice())
    }

    pub(crate) fn visible_sass_symbol_keys_for_workspace_file(
        &self,
        target_style_path: &str,
        position: ParserPositionV0,
        package_manifests: &[OmenaQueryStylePackageManifestV0],
        external_sifs: &[OmenaQueryExternalSifInputV0],
        resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    ) -> BTreeSet<diagnostics::SassSymbolKey> {
        let facts_by_path = self
            .entries
            .iter()
            .map(|entry| (entry.style_path.as_str(), &entry.facts))
            .collect::<BTreeMap<_, _>>();
        let mut visible = diagnostics::collect_visible_sass_symbol_keys(
            target_style_path,
            &facts_by_path,
            &self.resolution,
            diagnostics::OmenaQueryExternalSifResolutionContext {
                package_manifests,
                bundler_path_mappings: resolution_inputs.bundler_path_mappings.as_slice(),
                tsconfig_path_mappings: resolution_inputs.tsconfig_path_mappings.as_slice(),
                external_sifs,
            },
        );
        if let Some(entry) = self
            .entries
            .iter()
            .find(|e| e.style_path == target_style_path)
        {
            let doc = entry.facts.document();
            if let Some(offset) = byte_offset_for_parser_position_with_line_index(
                doc.text(),
                &entry.line_index,
                position,
            ) {
                visible.extend(
                    doc.sass_bindings()
                        .visible_declarations(offset)
                        .map(|order| {
                            let decl = &doc.facts().sass_symbols[order];
                            (
                                decl.symbol_kind,
                                None,
                                omena_semantic::fold_sass_symbol_name(&decl.name),
                            )
                        }),
                );
            }
        }
        visible
    }
}

pub fn collect_omena_query_style_cascade_narrowing_substrate(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryStyleCascadeNarrowingSubstrateV0 {
    collect_omena_query_style_cascade_narrowing_substrate_with_external_sifs(
        style_sources,
        package_manifests,
        &[],
        resolution_inputs,
    )
}

pub fn collect_omena_query_style_cascade_narrowing_substrate_with_external_sifs(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryStyleCascadeNarrowingSubstrateV0 {
    #[cfg(feature = "salsa-memo")]
    {
        let mut host = OmenaQueryStyleMemoHostV0::new();
        if let Some(selector) = host.workspace_revision_selector(
            style_sources,
            &[],
            package_manifests,
            external_sifs,
            resolution_inputs,
        ) {
            return selector.style_cascade_narrowing_substrate();
        }
    }

    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let mut resolution = summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        package_manifests,
        resolution_inputs.bundler_path_mappings.as_slice(),
        resolution_inputs.tsconfig_path_mappings.as_slice(),
        resolution_inputs.sass_load_paths.as_deref(),
    );
    diagnostics::promote_sif_backed_external_edges(
        &mut resolution,
        diagnostics::OmenaQueryExternalSifResolutionContext {
            package_manifests,
            bundler_path_mappings: resolution_inputs.bundler_path_mappings.as_slice(),
            tsconfig_path_mappings: resolution_inputs.tsconfig_path_mappings.as_slice(),
            external_sifs,
        },
    );
    let entries = style_sources
        .iter()
        .filter_map(|source| {
            let facts = style_fact_entries
                .iter()
                .find(|entry| entry.style_path == source.style_path)
                .cloned()?;
            Some(StyleCascadeNarrowingSubstrateEntry {
                style_path: source.style_path.clone(),
                facts,
                declarations: cascade_checker::collect_query_checker_cascade_declarations(
                    source.style_source.as_str(),
                ),
                line_index: omena_query_line_index(source.style_source.as_str()),
            })
        })
        .collect();
    OmenaQueryStyleCascadeNarrowingSubstrateV0 {
        entries,
        resolution,
    }
}

fn selector_property_value_narrowings_for_hover(
    source: &str,
    name: &str,
    hovered_branch_scope: Option<&HoverCascadeBranchScope>,
) -> Vec<AbstractPropertyValueNarrowingV0> {
    let declarations = cascade_checker::collect_query_checker_cascade_declarations(source);
    selector_property_value_narrowings_from_declarations(
        declarations.as_slice(),
        name,
        hovered_branch_scope,
    )
}

fn selector_property_value_narrowings_from_declarations(
    declarations: &[cascade_checker::QueryCheckerCascadeDeclaration],
    name: &str,
    hovered_branch_scope: Option<&HoverCascadeBranchScope>,
) -> Vec<AbstractPropertyValueNarrowingV0> {
    let selector = format!(".{name}");
    let matching_declarations = declarations
        .iter()
        .filter(|declaration| declaration.input.selector.as_str() == selector)
        .collect::<Vec<_>>();
    let mut branch_keys = matching_declarations
        .iter()
        .map(|declaration| {
            (
                declaration.property_key.clone(),
                declaration.input.condition_context.clone(),
                declaration.input.layer_name.clone(),
                declaration.input.layer_order,
            )
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|(_, condition_context, _, _)| {
            cascade_checker::query_condition_context_static_supports_pruning_evidence(
                condition_context.as_slice(),
                hovered_branch_scope.map(|scope| scope.condition_context.as_slice()),
            )
            .is_none_or(|evidence| !evidence.pruned)
        })
        .collect::<Vec<_>>();
    branch_keys.sort();
    if let Some(hovered_branch_scope) = hovered_branch_scope {
        let filtered_branch_keys =
            filter_hovered_branch_keys(branch_keys.as_slice(), hovered_branch_scope);
        if !filtered_branch_keys.is_empty() {
            branch_keys = filtered_branch_keys;
        }
    }

    branch_keys
        .into_iter()
        .map(
            |(property_key, condition_context, layer_name, layer_order)| {
                let property_candidates = matching_declarations
                    .iter()
                    .filter(|declaration| declaration.property_key == property_key)
                    .map(|declaration| AbstractPropertyValueCandidateV0 {
                        property_name: declaration.input.property.clone(),
                        value: declaration.input.value.clone(),
                        pseudo_state: None,
                        condition_context: declaration.input.condition_context.clone(),
                        layer_name: declaration.input.layer_name.clone(),
                        layer_order: declaration.input.layer_order,
                        source_order: Some(declaration.input.source_order),
                        important: declaration.input.important,
                        same_selector_ordering: true,
                    })
                    .collect::<Vec<_>>();
                narrow_abstract_property_value_for_cascade_branch(
                    property_key.as_str(),
                    None,
                    condition_context.as_slice(),
                    layer_name.as_deref(),
                    layer_order,
                    true,
                    property_candidates.as_slice(),
                )
            },
        )
        .collect()
}

fn selector_property_value_narrowings_for_hover_module_graph(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    name: &str,
    hovered_branch_scope: Option<&HoverCascadeBranchScope>,
    sass_load_paths: Option<&[String]>,
) -> Vec<AbstractPropertyValueNarrowingV0> {
    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let resolution = summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        sass_load_paths,
    );
    let reachable_style_paths = diagnostics::collect_sass_module_graph_reachable_style_paths(
        target_style_path,
        &resolution,
    );
    if reachable_style_paths.len() <= 1 {
        return Vec::new();
    }

    let selector = format!(".{name}");
    let collected_declarations = style_sources
        .iter()
        .filter(|source| reachable_style_paths.contains(source.style_path.as_str()))
        .flat_map(|source| {
            cascade_checker::collect_query_checker_cascade_declarations(
                source.style_source.as_str(),
            )
        })
        .filter(|declaration| declaration.input.selector.as_str() == selector)
        .collect::<Vec<_>>();
    let matching_declarations = collected_declarations.iter().collect::<Vec<_>>();
    module_graph_narrowings_from_matching_declarations(
        matching_declarations.as_slice(),
        hovered_branch_scope,
    )
}

fn selector_property_value_narrowings_for_hover_module_graph_with_substrate(
    target_style_path: &str,
    substrate: &OmenaQueryStyleCascadeNarrowingSubstrateV0,
    name: &str,
    hovered_branch_scope: Option<&HoverCascadeBranchScope>,
) -> Vec<AbstractPropertyValueNarrowingV0> {
    let reachable_style_paths = diagnostics::collect_sass_module_graph_reachable_style_paths(
        target_style_path,
        &substrate.resolution,
    );
    if reachable_style_paths.len() <= 1 {
        return Vec::new();
    }

    let selector = format!(".{name}");
    let matching_declarations = substrate
        .entries
        .iter()
        .filter(|entry| reachable_style_paths.contains(entry.style_path.as_str()))
        .flat_map(|entry| entry.declarations.iter())
        .filter(|declaration| declaration.input.selector.as_str() == selector)
        .collect::<Vec<_>>();
    module_graph_narrowings_from_matching_declarations(
        matching_declarations.as_slice(),
        hovered_branch_scope,
    )
}

fn module_graph_narrowings_from_matching_declarations(
    matching_declarations: &[&cascade_checker::QueryCheckerCascadeDeclaration],
    hovered_branch_scope: Option<&HoverCascadeBranchScope>,
) -> Vec<AbstractPropertyValueNarrowingV0> {
    if matching_declarations.is_empty() {
        return Vec::new();
    }

    let mut branch_keys = matching_declarations
        .iter()
        .map(|declaration| {
            (
                declaration.property_key.clone(),
                declaration.input.condition_context.clone(),
                declaration.input.layer_name.clone(),
                declaration.input.layer_order,
            )
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|(_, condition_context, _, _)| {
            cascade_checker::query_condition_context_static_supports_pruning_evidence(
                condition_context.as_slice(),
                hovered_branch_scope.map(|scope| scope.condition_context.as_slice()),
            )
            .is_none_or(|evidence| !evidence.pruned)
        })
        .collect::<Vec<_>>();
    branch_keys.sort();
    if let Some(hovered_branch_scope) = hovered_branch_scope {
        let filtered_branch_keys =
            filter_hovered_branch_keys(branch_keys.as_slice(), hovered_branch_scope);
        if !filtered_branch_keys.is_empty() {
            branch_keys = filtered_branch_keys;
        }
    }

    branch_keys
        .into_iter()
        .map(
            |(property_key, condition_context, layer_name, layer_order)| {
                let property_candidates = matching_declarations
                    .iter()
                    .filter(|declaration| declaration.property_key == property_key)
                    .map(|declaration| AbstractPropertyValueCandidateV0 {
                        property_name: declaration.input.property.clone(),
                        value: declaration.input.value.clone(),
                        pseudo_state: None,
                        condition_context: declaration.input.condition_context.clone(),
                        layer_name: declaration.input.layer_name.clone(),
                        layer_order: declaration.input.layer_order,
                        source_order: Some(declaration.input.source_order),
                        important: declaration.input.important,
                        same_selector_ordering: false,
                    })
                    .collect::<Vec<_>>();
                let mut narrowed = narrow_abstract_property_value_for_cascade_branch(
                    property_key.as_str(),
                    None,
                    condition_context.as_slice(),
                    layer_name.as_deref(),
                    layer_order,
                    true,
                    property_candidates.as_slice(),
                );
                narrowed.stylesheet_scope = "moduleGraph";
                narrowed
            },
        )
        .collect()
}

fn filter_hovered_branch_keys(
    branch_keys: &[SelectorPropertyBranchKey],
    hovered_branch_scope: &HoverCascadeBranchScope,
) -> Vec<SelectorPropertyBranchKey> {
    branch_keys
        .iter()
        .filter(|(_, condition_context, layer_name, layer_order)| {
            condition_context == &hovered_branch_scope.condition_context
                && layer_name == &hovered_branch_scope.layer_name
                && layer_order == &hovered_branch_scope.layer_order
        })
        .cloned()
        .collect()
}

fn selector_hover_branch_scope_at_position(
    source: &str,
    line_index: Option<&OmenaLineIndexV0>,
    name: &str,
    position: ParserPositionV0,
) -> Option<HoverCascadeBranchScope> {
    let owned_line_index;
    let line_index = match line_index {
        Some(line_index) => line_index,
        None => {
            owned_line_index = omena_query_line_index(source);
            &owned_line_index
        }
    };
    let offset = byte_offset_for_parser_position_with_line_index(source, line_index, position)?;
    let selector = format!(".{name}");
    let mut layer_orders = BTreeMap::new();
    let mut next_layer_order = 0i32;
    let mut matches = Vec::new();
    collect_hover_selector_branch_scopes(
        source,
        0,
        source.len(),
        None,
        Vec::new(),
        None,
        None,
        &mut layer_orders,
        &mut next_layer_order,
        selector.as_str(),
        offset,
        &mut matches,
    );
    matches.sort();
    matches.into_iter().next().map(|matched| matched.scope)
}

#[allow(clippy::too_many_arguments)]
fn collect_hover_selector_branch_scopes(
    source: &str,
    start: usize,
    end: usize,
    parent_selector: Option<String>,
    condition_context: Vec<String>,
    layer_name: Option<String>,
    layer_order: Option<i32>,
    layer_orders: &mut BTreeMap<String, i32>,
    next_layer_order: &mut i32,
    target_selector: &str,
    hover_offset: usize,
    matches: &mut Vec<HoverCascadeBranchMatch>,
) {
    let mut index = start;
    while let Some(open_index) = find_hover_style_top_level_byte(source, index, end, b'{') {
        let Some(close_index) = matching_style_block_end(source, open_index, b'{', b'}') else {
            break;
        };
        if close_index > end {
            break;
        }
        let prelude_start = hover_style_prelude_start(source, start, open_index);
        let prelude = source[prelude_start..open_index].trim();
        let body_start = open_index + 1;

        if let Some(layer) = hover_layer_name_from_prelude(prelude) {
            let order = *layer_orders.entry(layer.clone()).or_insert_with(|| {
                let order = *next_layer_order;
                *next_layer_order += 1;
                order
            });
            collect_hover_selector_branch_scopes(
                source,
                body_start,
                close_index,
                parent_selector.clone(),
                condition_context.clone(),
                Some(layer),
                Some(order),
                layer_orders,
                next_layer_order,
                target_selector,
                hover_offset,
                matches,
            );
        } else if prelude.starts_with('@') {
            let mut nested_condition_context = condition_context.clone();
            nested_condition_context.push(normalize_hover_condition_prelude(prelude));
            collect_hover_selector_branch_scopes(
                source,
                body_start,
                close_index,
                parent_selector.clone(),
                nested_condition_context,
                layer_name.clone(),
                layer_order,
                layer_orders,
                next_layer_order,
                target_selector,
                hover_offset,
                matches,
            );
        } else if !prelude.is_empty() {
            let canonical_members = split_hover_selector_list(prelude)
                .into_iter()
                .map(|member| canonical_hover_selector(parent_selector.as_deref(), member.as_str()))
                .collect::<Vec<_>>();
            if canonical_members
                .iter()
                .any(|member| member == target_selector)
                && hover_offset >= prelude_start
                && hover_offset <= close_index
            {
                matches.push(HoverCascadeBranchMatch {
                    span_len: close_index.saturating_sub(prelude_start),
                    scope: HoverCascadeBranchScope {
                        condition_context: condition_context.clone(),
                        layer_name: layer_name.clone(),
                        layer_order,
                    },
                });
            }
            for canonical_selector in canonical_members {
                collect_hover_selector_branch_scopes(
                    source,
                    body_start,
                    close_index,
                    Some(canonical_selector),
                    condition_context.clone(),
                    layer_name.clone(),
                    layer_order,
                    layer_orders,
                    next_layer_order,
                    target_selector,
                    hover_offset,
                    matches,
                );
            }
        }

        index = close_index + 1;
    }
}

fn find_hover_style_top_level_byte(
    source: &str,
    start: usize,
    end: usize,
    needle: u8,
) -> Option<usize> {
    let mut index = start;
    let mut quote: Option<u8> = None;
    let mut paren_depth = 0usize;
    while index < end {
        let byte = source.as_bytes().get(index).copied()?;
        if let Some(quote_byte) = quote {
            if byte == b'\\' {
                index = advance_style_escaped_char(source, index, end);
            } else if byte == quote_byte {
                quote = None;
                index = advance_style_scan_cursor(source, index, end);
            } else {
                index = advance_style_scan_cursor(source, index, end);
            }
            continue;
        }
        if source[index..end].starts_with("/*")
            && let Some(close_offset) = source[index + 2..end].find("*/")
        {
            index += close_offset + 4;
            continue;
        }
        if byte == needle && paren_depth == 0 {
            return Some(index);
        }
        match byte {
            b'"' | b'\'' | b'`' => {
                quote = Some(byte);
                index = advance_style_scan_cursor(source, index, end);
            }
            b'(' => {
                paren_depth += 1;
                index = advance_style_scan_cursor(source, index, end);
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                index = advance_style_scan_cursor(source, index, end);
            }
            _ => index = advance_style_scan_cursor(source, index, end),
        }
    }
    None
}

fn hover_style_prelude_start(source: &str, search_start: usize, open_index: usize) -> usize {
    source[search_start..open_index]
        .rfind(['{', '}', ';'])
        .map(|offset| search_start + offset + 1)
        .unwrap_or(search_start)
}

fn hover_layer_name_from_prelude(prelude: &str) -> Option<String> {
    let rest = css_keyword(prelude.trim_start())
        .strip_prefix("@layer")?
        .trim();
    let name = rest
        .split(|ch: char| ch.is_ascii_whitespace() || matches!(ch, ',' | '{' | ';'))
        .next()
        .unwrap_or_default()
        .trim_matches(['"', '\'']);
    if name.is_empty() {
        Some("(anonymous-layer)".to_string())
    } else {
        Some(name.to_string())
    }
}

fn normalize_hover_condition_prelude(prelude: &str) -> String {
    prelude.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_hover_selector_list(prelude: &str) -> Vec<String> {
    let mut members = split_top_level_style_segments(prelude, 0, prelude.len(), b',')
        .into_iter()
        .filter_map(|(start, end)| {
            let member = prelude[start..end].trim();
            (!member.is_empty()).then(|| member.to_string())
        })
        .collect::<Vec<_>>();
    if members.is_empty() {
        members.push(prelude.trim().to_string());
    }
    members
}

fn canonical_hover_selector(parent_selector: Option<&str>, selector: &str) -> String {
    let selector = selector.trim();
    match parent_selector {
        Some(parent_selector) => expand_nested_selector_from_cst(
            parent_selector,
            selector,
            omena_parser::StyleDialect::Scss,
        )
        .unwrap_or_else(|| format!("{parent_selector} {selector}")),
        None => selector.to_string(),
    }
}

fn source_reference_text_selector_name(source: &str, span: ParserByteSpanV0) -> Option<String> {
    let text = source.get(span.start..span.end)?;
    if text.is_empty() {
        return None;
    }
    text.chars()
        .all(is_css_name_continue)
        .then(|| text.to_string())
}

pub fn summarize_omena_query_style_semantic_graph_batch_from_sources<'a>(
    styles: impl IntoIterator<Item = (&'a str, &'a str)>,
    input: &EngineInputV2,
) -> OmenaQueryStyleSemanticGraphBatchOutputV0 {
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests(
        styles,
        input,
        &[],
    )
}

pub fn summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests<'a>(
    styles: impl IntoIterator<Item = (&'a str, &'a str)>,
    input: &EngineInputV2,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryStyleSemanticGraphBatchOutputV0 {
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0 {
        package_manifests: package_manifests.to_vec(),
        ..OmenaQueryStyleResolutionInputsV0::default()
    };
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_resolution_inputs(
        styles,
        input,
        package_manifests,
        &resolution_inputs,
    )
}

pub fn summarize_omena_query_style_semantic_graph_batch_from_sources_with_resolution_inputs<'a>(
    styles: impl IntoIterator<Item = (&'a str, &'a str)>,
    input: &EngineInputV2,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryStyleSemanticGraphBatchOutputV0 {
    let style_sources = styles
        .into_iter()
        .map(|(style_path, style_source)| OmenaQueryStyleSourceInputV0 {
            style_path: style_path.to_string(),
            style_source: style_source.to_string(),
        })
        .collect::<Vec<_>>();
    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );

    #[cfg(feature = "salsa-memo")]
    {
        let mut host = OmenaQueryStyleMemoHostV0::new();
        if let Some(selector) = host.workspace_revision_selector_with_identity_index(
            style_sources.as_slice(),
            &[],
            package_manifests,
            &[],
            resolution_inputs,
            &resolver_identity_index,
        ) {
            return selector.style_semantic_graph_batch(input, package_manifests);
        }
    }

    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    let css_modules_resolution =
        summarize_css_modules_cross_file_resolution_with_resolution_inputs_and_identity_index(
            &style_fact_entries,
            package_manifests,
            resolution_inputs,
            &resolver_identity_index,
        );
    let sass_module_resolution = summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        package_manifests,
        &resolution_inputs.bundler_path_mappings,
        &resolution_inputs.tsconfig_path_mappings,
        resolution_inputs.sass_load_paths.as_deref(),
    );
    let cross_file_summary = summarize_omena_query_cross_file_summary(
        &style_fact_entries,
        &css_modules_resolution,
        &sass_module_resolution,
    );
    summarize_omena_query_style_semantic_graph_batch_from_committed_parts(
        style_sources.as_slice(),
        input,
        package_manifests,
        resolution_inputs,
        Some(&resolver_identity_index),
        OmenaQueryStyleSemanticGraphCommittedParts {
            style_fact_entries: style_fact_entries.as_slice(),
            cross_file_summary,
            css_modules_resolution,
            sass_module_resolution,
        },
    )
}

pub(in crate::style) struct OmenaQueryStyleSemanticGraphCommittedParts<'a> {
    pub style_fact_entries: &'a [OmenaQueryStyleFactEntry],
    pub cross_file_summary: OmenaQueryCrossFileSummaryV0,
    pub css_modules_resolution: OmenaQueryCssModulesCrossFileResolutionV0,
    pub sass_module_resolution: OmenaQuerySassModuleCrossFileResolutionV0,
}

pub(in crate::style) fn summarize_omena_query_style_semantic_graph_batch_from_committed_parts(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    input: &EngineInputV2,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    committed_parts: OmenaQueryStyleSemanticGraphCommittedParts<'_>,
) -> OmenaQueryStyleSemanticGraphBatchOutputV0 {
    let OmenaQueryStyleSemanticGraphCommittedParts {
        style_fact_entries,
        cross_file_summary,
        css_modules_resolution,
        sass_module_resolution,
    } = committed_parts;
    let workspace_declarations = style_fact_entries
        .iter()
        .flat_map(|entry| {
            collect_omena_bridge_design_token_workspace_declarations_from_source(
                entry.style_path.as_str(),
                entry.style_source.as_str(),
            )
        })
        .collect::<Vec<_>>();
    let owned_resolver_identity_index;
    let resolver_identity_index = match resolver_identity_index {
        Some(resolver_identity_index) => resolver_identity_index,
        None => {
            let available_style_paths = style_sources
                .iter()
                .map(|source| source.style_path.as_str())
                .collect::<BTreeSet<_>>();
            owned_resolver_identity_index =
                build_omena_resolver_style_module_confirmation_identity_index(
                    &available_style_paths,
                    resolution_inputs.disk_style_path_identities.as_slice(),
                );
            &owned_resolver_identity_index
        }
    };
    let graphs = style_sources
        .iter()
        .map(|source| OmenaQueryStyleSemanticGraphBatchEntryV0 {
                style_path: source.style_path.clone(),
                graph: {
                    let import_reachable_declarations =
                        filter_import_reachable_design_token_workspace_declarations(
                            source.style_path.as_str(),
                            style_fact_entries,
                            &workspace_declarations,
                            package_manifests,
                            OmenaQueryStylePathResolutionInputsV0::from_resolution_inputs(
                                resolution_inputs,
                            ),
                            Some(resolver_identity_index),
                        );
                    summarize_omena_bridge_style_semantic_graph_from_source_with_scoped_workspace_declarations(
                        source.style_path.as_str(),
                        source.style_source.as_str(),
                        input,
                        &import_reachable_declarations,
                        DesignTokenExternalDeclarationCandidateScopeV0::CrossFileImportGraph,
                    )
                },
            })
        .collect::<Vec<_>>();

    OmenaQueryStyleSemanticGraphBatchOutputV0 {
        schema_version: "0",
        product: "omena-semantic.style-semantic-graph-batch",
        cross_file_summary,
        css_modules_resolution,
        sass_module_resolution,
        graphs,
    }
}

/// Exact text and projected facts determine semantic equality. The CST
/// is an immutable backing store and its address does not affect equality.
struct OmenaQueryStyleParserMaterializationV0(
    std::panic::AssertUnwindSafe<std::sync::Arc<omena_parser::ParsedStyleDocumentV0>>,
);

impl Clone for OmenaQueryStyleParserMaterializationV0 {
    fn clone(&self) -> Self {
        Self(std::panic::AssertUnwindSafe(std::sync::Arc::clone(&self.0)))
    }
}

impl std::fmt::Debug for OmenaQueryStyleParserMaterializationV0 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ParsedStyleDocumentV0")
    }
}

impl PartialEq for OmenaQueryStyleParserMaterializationV0 {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for OmenaQueryStyleParserMaterializationV0 {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OmenaQueryStyleFactEntry(std::sync::Arc<StyleFactData>);

impl std::ops::Deref for OmenaQueryStyleFactEntry {
    type Target = StyleFactData;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq)]
struct StyleFactData {
    module_id: Option<omena_parser::ModuleIdV0>,
    compositions_complete: bool,
    style_path: String,
    style_source: String,
    facts: OmenaQueryOmenaParserStyleFactsV0,
    icss_export_values: BTreeMap<String, String>,
    module_literals: Vec<(String, String)>,
    class_export_source_spans: BTreeMap<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>,
    icss_export_source_spans: BTreeMap<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>,
    semantic_runtime_index: Option<omena_semantic::StyleRuntimeIndexFactsV0>,
    sass_module_public_variable_names: BTreeSet<String>,
    sass_module_public_mixin_names: BTreeSet<String>,
    sass_module_public_function_names: BTreeSet<String>,
    parser_materialization: OmenaQueryStyleParserMaterializationV0,
}

impl OmenaQueryStyleFactEntry {
    // The host's import inventory still contains CSS requests. Sass
    // symbol resolution, configuration and its incremental view see only
    // evaluated Sass edges, in exactly the parser's occurrence order.
    fn evaluated_sass_edges(&self) -> impl Iterator<Item = &OmenaQuerySassModuleEdgeFactV0> {
        self.facts
            .sass_module_edges
            .iter()
            .zip(&self.document().facts().sass_module_edges)
            .filter(|(_, edge)| {
                !matches!(
                    self.document().dialect(),
                    OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
                ) || !edge.is_plain_css_import(&self.style_source)
            })
            .map(|(edge, _)| edge)
    }

    fn document(&self) -> &omena_parser::ParsedStyleDocumentV0 {
        &self.parser_materialization.0
    }
    #[cfg(all(test, feature = "salsa-memo"))]
    fn parser_materialization_weak(&self) -> std::sync::Weak<omena_parser::ParsedStyleDocumentV0> {
        std::sync::Arc::downgrade(&self.parser_materialization.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmenaQueryModuleInterfaceProjectionV0 {
    // Kept with the semantic interface even when the resident projection
    // intentionally drops all CSS text. Origins belong to the location view.
    pub(crate) public_bindings: source_bindings::Table,
    pub style_path: String,
    pub style_selector_definitions: Vec<OmenaQueryStyleSelectorDefinitionV0>,
    pub css_modules_style_facts: omena_semantic::CssModulesCrossFileStyleFactsV0,
    pub custom_property_decl_names: BTreeSet<CanonicalCustomPropertyNameV0>,
    pub custom_property_ref_names: BTreeSet<CanonicalCustomPropertyNameV0>,
    pub style_dependency_sources: Vec<String>,
    pub sass_module_edges: Vec<OmenaQuerySassModuleEdgeFactV0>,
    pub sass_module_configurable_variable_names: BTreeSet<String>,
    pub sass_module_rule_configurations: Vec<OmenaQuerySassModuleRuleConfigurationSurfaceV0>,
}

#[cfg(feature = "salsa-memo")]
impl OmenaQueryModuleInterfaceProjectionV0 {
    // Use the same three edge lists that the resolution pass consumes.
    // A surface can contain local composes with no external specifier.
    fn has_css_module_import_edges(&self) -> bool {
        let facts = &self.css_modules_style_facts;
        !(facts.css_module_composes_edges.is_empty()
            && facts.css_module_value_import_edges.is_empty()
            && facts.icss_import_edges.is_empty())
    }
}

/// Complete equality surface for deciding whether a style edit can affect
/// downstream module consumers.
///
/// `module_interface` preserves the established compatibility projection,
/// while the Sass member sets keep variable, mixin, and function namespaces
/// distinct for invalidation decisions.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OmenaQueryModuleInterfaceChangeProjectionV0 {
    pub module_interface: OmenaQueryModuleInterfaceProjectionV0,
    pub sass_module_public_variable_names: BTreeSet<String>,
    pub sass_module_public_mixin_names: BTreeSet<String>,
    pub sass_module_public_function_names: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmenaQuerySassModuleRuleConfigurationSurfaceV0 {
    pub edge_kind: &'static str,
    pub rule_ordinal: usize,
    pub variable_overrides: BTreeMap<String, String>,
    pub forward_variable_overrides: BTreeMap<String, omena_semantic::SassModuleVariableOverrideV0>,
}

pub fn summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
) -> OmenaQuerySassModuleCrossFileResolutionV0 {
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0 {
        package_manifests: package_manifests.to_vec(),
        bundler_path_mappings: bundler_path_mappings.to_vec(),
        tsconfig_path_mappings: tsconfig_path_mappings.to_vec(),
        ..Default::default()
    };
    summarize_omena_query_sass_module_cross_file_resolution_with_inputs(
        style_sources,
        &resolution_inputs,
    )
}

pub fn summarize_omena_query_sass_module_cross_file_resolution_with_inputs(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQuerySassModuleCrossFileResolutionV0 {
    let package_manifests = &resolution_inputs.package_manifests;
    #[cfg(feature = "salsa-memo")]
    {
        let mut host = OmenaQueryStyleMemoHostV0::new();
        if let Some(selector) = host.workspace_revision_selector(
            style_sources,
            &[],
            package_manifests,
            &[],
            resolution_inputs,
        ) {
            return selector.sass_module_cross_file_resolution().clone();
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    record_sass_module_resolution_direct_recompute_for_test();

    let style_source_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = collect_omena_query_style_fact_entries(style_source_refs.as_slice());
    summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        package_manifests,
        &resolution_inputs.bundler_path_mappings,
        &resolution_inputs.tsconfig_path_mappings,
        resolution_inputs.sass_load_paths.as_deref(),
    )
}

fn collect_omena_query_style_fact_entries(
    style_sources: &[(&str, &str)],
) -> Vec<OmenaQueryStyleFactEntry> {
    collect_style_facts_for_inputs(style_sources, &[])
}

pub(crate) fn validate_preprocessed_inputs(
    sources: &[OmenaQueryStyleSourceInputV0],
    paths: &[String],
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let staged = paths.iter().collect::<BTreeSet<_>>();
    let known = sources
        .iter()
        .map(|s| &s.style_path)
        .collect::<BTreeSet<_>>();
    if known.len() != sources.len() || staged.len() != paths.len() || !staged.is_subset(&known) {
        return Err(
            "Each preprocessed input must identify a unique source in this snapshot.".into(),
        );
    }
    Ok(())
}

// Host-produced CSS retains its physical path for resolution, identity and
// source maps. Only the syntax of the bytes being observed changes.
pub(crate) fn input_dialect(
    path: &str,
    preprocessed_css_paths: &[String],
) -> OmenaParserStyleDialect {
    if preprocessed_css_paths.iter().any(|p| p == path) {
        OmenaParserStyleDialect::Css
    } else {
        omena_parser_dialect_for_style_path(path)
    }
}

fn collect_style_facts_for_inputs(
    style_sources: &[(&str, &str)],
    preprocessed_css_paths: &[String],
) -> Vec<OmenaQueryStyleFactEntry> {
    style_sources
        .iter()
        .map(|(path, source)| {
            collect_style_entry_with_dialect(
                path,
                source,
                input_dialect(path, preprocessed_css_paths),
            )
        })
        .collect()
}

fn collect_omena_query_style_fact_entry(
    style_path: &str,
    style_source: &str,
) -> OmenaQueryStyleFactEntry {
    collect_style_entry_with_dialect(
        style_path,
        style_source,
        omena_parser_dialect_for_style_path(style_path),
    )
}

fn collect_style_entry_with_dialect(
    style_path: &str,
    style_source: &str,
    dialect: OmenaParserStyleDialect,
) -> OmenaQueryStyleFactEntry {
    ResidentStyleV0::new(style_path, style_source, dialect)
        .entry()
        .clone()
}

fn collect_omena_query_style_fact_entry_from_raw(
    style_path: &str,
    style_source: &str,
    dialect: OmenaParserStyleDialect,
    raw_facts: ParsedStyleFacts,
    icss_export_values: BTreeMap<String, String>,
    module_literals: Vec<(String, String)>,
    parser_materialization: OmenaQueryStyleParserMaterializationV0,
) -> OmenaQueryStyleFactEntry {
    let mut class_export_source_spans =
        BTreeMap::<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>::new();
    for selector in &raw_facts.selectors {
        if selector.kind == omena_parser::ParsedSelectorFactKind::Class {
            class_export_source_spans
                .entry(selector.name.clone())
                .or_default()
                .push(OmenaQueryCssModuleExportSourceSpanV0 {
                    start: u32::from(selector.range.start()) as usize,
                    end: u32::from(selector.range.end()) as usize,
                });
        }
    }
    let mut icss_export_source_spans =
        BTreeMap::<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>::new();
    for icss in &raw_facts.icss {
        if icss.kind == omena_parser::ParsedIcssFactKind::ExportName {
            icss_export_source_spans
                .entry(icss.name.clone())
                .or_default()
                .push(OmenaQueryCssModuleExportSourceSpanV0 {
                    start: u32::from(icss.range.start()) as usize,
                    end: u32::from(icss.range.end()) as usize,
                });
        }
    }
    for value in &raw_facts.css_module_values {
        if value.kind == omena_parser::ParsedCssModuleValueFactKind::Definition {
            icss_export_source_spans
                .entry(value.name.clone())
                .or_default()
                .push(OmenaQueryCssModuleExportSourceSpanV0 {
                    start: usize::from(value.range.start()),
                    end: usize::from(value.range.end()),
                });
        }
    }
    for spans in class_export_source_spans.values_mut() {
        spans.sort();
        spans.dedup();
    }
    for spans in icss_export_source_spans.values_mut() {
        spans.sort();
        spans.dedup();
    }
    let (
        sass_module_public_variable_names,
        sass_module_public_mixin_names,
        sass_module_public_function_names,
    ) = sass_module_public_member_names_from_parser_facts(&raw_facts);
    let compositions_complete = parser_facade::composition_occurrences_bound(&raw_facts);
    let facts = summarize_omena_query_omena_parser_style_facts_from_facts(
        raw_facts,
        dialect,
        parser_materialization.0.sass_bindings(),
    );
    let semantic_runtime_index = semantic_runtime_index_from_query_style_facts(style_path, &facts);
    OmenaQueryStyleFactEntry(std::sync::Arc::new(StyleFactData {
        module_id: omena_resolver::SnapshotModuleV0::from_source(style_path, style_source)
            .resolve(&[])
            .ok(),
        compositions_complete,
        style_path: style_path.to_string(),
        style_source: style_source.to_string(),
        semantic_runtime_index,
        facts,
        icss_export_values,
        module_literals,
        class_export_source_spans,
        icss_export_source_spans,
        sass_module_public_variable_names,
        sass_module_public_mixin_names,
        sass_module_public_function_names,
        parser_materialization,
    }))
}

/// Per-document compatibility projection used by existing CSS Modules and
/// Sass resolution consumers. Call
/// [`summarize_omena_query_module_interface_change_projection`] when deciding
/// whether an edit can invalidate downstream module consumers.
pub fn summarize_omena_query_module_interface_projection(
    style_path: &str,
    style_source: &str,
) -> OmenaQueryModuleInterfaceProjectionV0 {
    module_interface_projection_for_query(&collect_omena_query_style_fact_entry(
        style_path,
        style_source,
    ))
}

/// Parse one style document and project every interface fact that can
/// invalidate a downstream module consumer.
pub fn summarize_omena_query_module_interface_change_projection(
    style_path: &str,
    style_source: &str,
) -> OmenaQueryModuleInterfaceChangeProjectionV0 {
    module_interface_change_projection_for_query(&collect_omena_query_style_fact_entry(
        style_path,
        style_source,
    ))
}

/// Local text is sufficient to declare class keys and string-valued ICSS exports.
/// No closure walk, token hashing, source discovery or transform is permitted here.
fn declaration_from_entry(
    entry: &OmenaQueryStyleFactEntry,
) -> Option<OmenaQueryCssModuleInterfaceV0> {
    module_interface::module_interface_from_projection(entry, None, &EmittedClassNameIndexV0::new())
}

pub fn summarize_omena_query_css_modules_interface_bundle(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryCssModulesInterfaceBundleV0 {
    match summarize_omena_query_css_modules_interface_bundle_inner(
        |module_instance| Ok::<_, std::convert::Infallible>(module_instance.clone()),
        style_sources,
        package_manifests,
        &[],
        None,
        None,
        None,
    ) {
        Ok((bundle, _, _)) => bundle,
        Err(unreachable) => match unreachable {},
    }
}

pub fn summarize_omena_query_css_modules_interface_bundle_with_module_identity_root(
    workspace_root: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Result<OmenaQueryCssModulesInterfaceBundleV0, String> {
    projected_css_modules(
        workspace_root,
        style_sources,
        package_manifests,
        &[],
        None,
        None,
        None,
    )
    .map(|(bundle, _, _)| bundle)
}

pub(crate) fn projected_css_modules(
    workspace_root: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    preprocessed_css_paths: &[String],
    workspace: Option<&crate::OmenaSdkWorkspaceV0>,
    selected: Option<&crate::sdk_workspace::ModuleTargets>,
    target: Option<&str>,
) -> Result<
    (
        OmenaQueryCssModulesInterfaceBundleV0,
        BTreeMap<String, String>,
        ModuleValues,
    ),
    String,
> {
    summarize_omena_query_css_modules_interface_bundle_inner(
        |module_instance| {
            transform::module_instance_key_relative_to_root(module_instance, workspace_root)
        },
        style_sources,
        package_manifests,
        preprocessed_css_paths,
        workspace,
        selected,
        target,
    )
}

fn summarize_omena_query_css_modules_interface_bundle_inner<E>(
    mut token_module_instance: impl FnMut(
        &omena_parser::ModuleInstanceKeyV0,
    ) -> Result<omena_parser::ModuleInstanceKeyV0, E>,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    preprocessed_css_paths: &[String],
    workspace: Option<&crate::OmenaSdkWorkspaceV0>,
    selected: Option<&crate::sdk_workspace::ModuleTargets>,
    target: Option<&str>,
) -> Result<
    (
        OmenaQueryCssModulesInterfaceBundleV0,
        BTreeMap<String, String>,
        ModuleValues,
    ),
    E,
> {
    let defaults = OmenaQueryStyleResolutionInputsV0::default();
    let resolution_inputs = workspace.map_or(&defaults, |w| w.resolution_inputs());
    // Borrow the original entries. Projecting one module must not clone the
    // workspace's sources, per-selector origins or unrelated language facts.
    let resident;
    let local;
    let mut entries = if let Some(workspace) = workspace {
        resident = style_sources
            .iter()
            .map(|s| {
                workspace.document_for_input(&s.style_path, &s.style_source, preprocessed_css_paths)
            })
            .collect::<Vec<_>>();
        resident
            .iter()
            .map(|document| document.entry())
            .collect::<Vec<_>>()
    } else {
        let refs = style_sources
            .iter()
            .map(|s| (s.style_path.as_str(), s.style_source.as_str()))
            .collect::<Vec<_>>();
        local = collect_style_facts_for_inputs(&refs, preprocessed_css_paths);
        local.iter().collect::<Vec<_>>()
    };
    entries.sort_by_key(|entry| entry.style_path.as_str());
    let mut emitted_class_names = EmittedClassNameIndexV0::new();
    for entry in &entries {
        // The interface projection records a refusal for invalid inputs.
        let Some(module) = entry.module_id.clone() else {
            continue;
        };
        let module_instance = omena_parser::ModuleInstanceKeyV0::unconfigured(module);
        let token_module_instance = token_module_instance(&module_instance)?;
        for rewrite in
            transform::derive_class_name_rewrites_for_module_instance(entry, &token_module_instance)
        {
            emitted_class_names.insert(
                (
                    module_instance.module().as_str().to_owned(),
                    rewrite.original_name,
                ),
                rewrite.rewritten_name,
            );
        }
    }
    let paths = entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let identities = selected.is_none().then(|| {
        build_omena_resolver_style_module_confirmation_identity_index(
            &paths,
            &resolution_inputs.disk_style_path_identities,
        )
    });
    let resolve = |path: &str, source: &str| {
        if let Some(host) = selected {
            return host.target(path, source);
        }
        resolve_style_module_source_with_resolution_inputs_and_identity_index(
            path,
            source,
            &paths,
            package_manifests,
            resolution_inputs,
            identities.as_ref(),
        )
    };
    let values = ModuleValues::resolve(entries.iter().copied(), resolve);
    let (bundle, failures) = summarize_css_modules_interface_bundle_from_projections(
        &entries,
        package_manifests,
        resolve,
        &emitted_class_names,
        target,
        &values,
    );
    Ok((bundle, failures, values))
}

fn module_interface_projection_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> OmenaQueryModuleInterfaceProjectionV0 {
    OmenaQueryModuleInterfaceProjectionV0 {
        public_bindings: source_bindings::Table::from_entry(entry),
        style_path: entry.style_path.clone(),
        style_selector_definitions: style_selector_definitions_for_query(entry),
        css_modules_style_facts: css_modules_cross_file_style_fact_for_query(entry),
        custom_property_decl_names: custom_property_decl_names_for_query(entry),
        custom_property_ref_names: custom_property_ref_names_for_query(entry),
        style_dependency_sources: collect_style_module_dependency_sources_from_facts(&entry.facts),
        sass_module_edges: entry.evaluated_sass_edges().cloned().collect(),
        sass_module_configurable_variable_names: sass_module_configurable_variable_names_for_query(
            entry,
        ),
        sass_module_rule_configurations: sass_module_rule_configuration_surfaces_for_query(entry),
    }
}

fn module_interface_change_projection_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> OmenaQueryModuleInterfaceChangeProjectionV0 {
    OmenaQueryModuleInterfaceChangeProjectionV0 {
        module_interface: module_interface_projection_for_query(entry),
        sass_module_public_variable_names: entry.sass_module_public_variable_names.clone(),
        sass_module_public_mixin_names: entry.sass_module_public_mixin_names.clone(),
        sass_module_public_function_names: entry.sass_module_public_function_names.clone(),
    }
}

fn sass_module_public_member_names_from_parser_facts(
    facts: &ParsedStyleFacts,
) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let variable_names = facts
        .variables
        .iter()
        .filter(|fact| fact.kind == ParsedVariableFactKind::ScssDeclaration && fact.is_top_level)
        .filter_map(|fact| fact.name.as_non_property())
        .filter_map(canonical_public_sass_member_name)
        .collect();
    let mixin_names = facts
        .sass_symbols
        .iter()
        .filter(|fact| fact.kind == ParsedSassSymbolFactKind::MixinDeclaration && fact.is_top_level)
        .filter_map(|fact| canonical_public_sass_member_name(fact.name.as_str()))
        .collect();
    let function_names = facts
        .sass_symbols
        .iter()
        .filter(|fact| {
            fact.kind == ParsedSassSymbolFactKind::FunctionDeclaration && fact.is_top_level
        })
        .filter_map(|fact| canonical_public_sass_member_name(fact.name.as_str()))
        .collect();
    (variable_names, mixin_names, function_names)
}

fn canonical_public_sass_member_name(name: &str) -> Option<String> {
    let name = name.trim().strip_prefix('$').unwrap_or_else(|| name.trim());
    (!name.is_empty() && !name.starts_with('-') && !name.starts_with('_'))
        .then(|| omena_semantic::fold_sass_symbol_name(name))
}

fn style_selector_definitions_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> Vec<OmenaQueryStyleSelectorDefinitionV0> {
    let candidates = hover_candidates_from_facts(&entry.style_source, entry.document().facts());
    selector_definitions_from_hover(&entry.style_path, &candidates)
}

fn selector_definitions_from_hover(
    style_path: &str,
    candidates: &OmenaQueryStyleHoverCandidatesV0,
) -> Vec<OmenaQueryStyleSelectorDefinitionV0> {
    let mut keyed_definitions = Vec::new();
    for candidate in candidates
        .candidates
        .iter()
        .filter(|candidate| candidate.kind == "selector")
    {
        let mut name = String::new();
        let _ = omena_syntax::ident::render_authored(&candidate.name, &mut name);
        let identity_key = canonical_class_key(&name);
        keyed_definitions.push((
            identity_key,
            OmenaQueryStyleSelectorDefinitionV0 {
                uri: style_path.to_owned(),
                name,
                range: candidate.range,
            },
        ));
    }
    keyed_definitions.sort_by_key(|(identity_key, definition)| {
        (
            definition.uri.clone(),
            definition.range.start.line,
            definition.range.start.character,
            identity_key.clone(),
        )
    });
    keyed_definitions.dedup_by(|(left_key, left), (right_key, right)| {
        left.uri == right.uri && left_key == right_key && left.range == right.range
    });
    keyed_definitions
        .into_iter()
        .map(|(_, definition)| definition)
        .collect()
}

fn custom_property_decl_names_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> BTreeSet<CanonicalCustomPropertyNameV0> {
    entry
        .semantic_runtime_index
        .as_ref()
        .map(|index| {
            index
                .custom_property_decl_names
                .iter()
                .map(AuthoredPropertyTextV0::to_custom_key)
                .collect()
        })
        .unwrap_or_else(|| {
            entry
                .facts
                .custom_property_decl_names
                .iter()
                .map(AuthoredPropertyTextV0::to_custom_key)
                .collect()
        })
}

fn custom_property_ref_names_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> BTreeSet<CanonicalCustomPropertyNameV0> {
    entry
        .semantic_runtime_index
        .as_ref()
        .map(|index| {
            index
                .custom_property_ref_names
                .iter()
                .map(AuthoredPropertyTextV0::to_custom_key)
                .collect()
        })
        .unwrap_or_else(|| {
            entry
                .facts
                .custom_property_ref_names
                .iter()
                .map(AuthoredPropertyTextV0::to_custom_key)
                .collect()
        })
}

fn sass_module_configurable_variable_names_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> BTreeSet<String> {
    #[cfg(test)]
    CONFIGURABLE_NAMES_DERIVATIONS.with(|count| count.set(count.get() + 1));
    if entry.document().dialect() != OmenaParserStyleDialect::Scss {
        return BTreeSet::new();
    }
    omena_scss_eval::derive_configurable_variable_names_from_facts(
        &entry.style_source,
        entry.document().facts(),
    )
}

fn sass_module_rule_configuration_surfaces_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> Vec<OmenaQuerySassModuleRuleConfigurationSurfaceV0> {
    let mut surfaces = Vec::new();
    let mut sass_use_rule_ordinal = 0usize;
    let mut sass_forward_rule_ordinal = 0usize;
    for edge in entry.evaluated_sass_edges() {
        match edge.kind {
            "sassUse" => {
                surfaces.push(OmenaQuerySassModuleRuleConfigurationSurfaceV0 {
                    edge_kind: edge.kind,
                    rule_ordinal: sass_use_rule_ordinal,
                    variable_overrides:
                        omena_semantic::derive_sass_module_rule_variable_overrides_at_ordinal(
                            entry.style_source.as_str(),
                            "@use",
                            sass_use_rule_ordinal,
                        ),
                    forward_variable_overrides: BTreeMap::new(),
                });
                sass_use_rule_ordinal += 1;
            }
            "sassForward" => {
                let forward_variable_overrides =
                    omena_semantic::derive_sass_module_forward_variable_overrides_at_ordinal(
                        entry.style_source.as_str(),
                        sass_forward_rule_ordinal,
                    );
                surfaces.push(OmenaQuerySassModuleRuleConfigurationSurfaceV0 {
                    edge_kind: edge.kind,
                    rule_ordinal: sass_forward_rule_ordinal,
                    variable_overrides: forward_variable_overrides
                        .iter()
                        .map(|(name, override_entry)| (name.clone(), override_entry.value.clone()))
                        .collect(),
                    forward_variable_overrides,
                });
                sass_forward_rule_ordinal += 1;
            }
            _ => {}
        }
    }
    surfaces
}

fn semantic_runtime_index_from_query_style_facts(
    style_path: &str,
    facts: &OmenaQueryOmenaParserStyleFactsV0,
) -> Option<omena_semantic::StyleRuntimeIndexFactsV0> {
    let language = semantic_runtime_index_language_for_style_path(style_path)?;
    Some(omena_semantic::StyleRuntimeIndexFactsV0 {
        schema_version: "0",
        product: "omena-semantic.style-runtime-index-facts",
        style_path: style_path.to_string(),
        language,
        class_selector_names: sorted_unique_query_strings(&facts.class_selector_names),
        custom_property_names: facts.custom_property_names.clone(),
        custom_property_decl_names: facts.custom_property_decl_names.clone(),
        custom_property_ref_names: facts.custom_property_ref_names.clone(),
        keyframe_names: sorted_unique_query_strings(&facts.keyframe_names),
        animation_reference_names: sorted_unique_query_strings(&facts.animation_reference_names),
        ready_surfaces: vec![
            "semanticRuntimeIndexFacts",
            "customPropertyRuntimeIndex",
            "keyframeRuntimeIndex",
        ],
    })
}

fn semantic_runtime_index_language_for_style_path(style_path: &str) -> Option<&'static str> {
    if style_path.ends_with(".module.css") || style_path.ends_with(".css") {
        Some("css")
    } else if style_path.ends_with(".module.scss") || style_path.ends_with(".scss") {
        Some("scss")
    } else if style_path.ends_with(".module.sass") || style_path.ends_with(".sass") {
        Some("sass")
    } else if style_path.ends_with(".module.less") || style_path.ends_with(".less") {
        Some("less")
    } else {
        None
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static SASS_MODULE_RESOLUTION_DIRECT_RECOMPUTES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
    static SASS_MODULE_RESOLUTION_INTERNAL_COMPUTES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn reset_sass_module_resolution_direct_recompute_count_for_test() {
    SASS_MODULE_RESOLUTION_DIRECT_RECOMPUTES.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub fn reset_sass_module_resolution_internal_compute_count_for_test() {
    SASS_MODULE_RESOLUTION_INTERNAL_COMPUTES.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub fn read_sass_module_resolution_direct_recompute_count_for_test() -> u64 {
    SASS_MODULE_RESOLUTION_DIRECT_RECOMPUTES.with(|count| count.get())
}

#[cfg(any(test, feature = "test-support"))]
pub fn read_sass_module_resolution_internal_compute_count_for_test() -> u64 {
    SASS_MODULE_RESOLUTION_INTERNAL_COMPUTES.with(|count| count.get())
}

#[cfg(any(test, feature = "test-support"))]
fn record_sass_module_resolution_direct_recompute_for_test() {
    SASS_MODULE_RESOLUTION_DIRECT_RECOMPUTES.with(|count| {
        count.set(count.get() + 1);
    });
}

#[cfg(any(test, feature = "test-support"))]
fn record_sass_module_resolution_internal_compute_for_test() {
    SASS_MODULE_RESOLUTION_INTERNAL_COMPUTES.with(|count| {
        count.set(count.get() + 1);
    });
}

/// Derive the load-path roots to try when joining a load-path-rooted `@use` (dart-sass
/// `--load-path`). Each in-graph style file contributes its ancestor directories: a path-shaped
/// specifier `src/scss/design-system.scss` is then joinable under any root `<R>` for which
/// `<R>/src/scss/design-system.scss` is itself in-graph. The resolver accepts only such existing
/// candidates, so over-collecting roots cannot fabricate a spurious edge. (RFC-0007-I, #49)
pub(crate) fn collect_load_path_roots(available_style_paths: &BTreeSet<&str>) -> Vec<String> {
    let mut roots = BTreeSet::new();
    for path in available_style_paths {
        let mut current = *path;
        // Walk up the directory chain on the normalized `/` separator. Style paths flowing
        // through the query layer are already forward-slash normalized by the resolver.
        while let Some(parent_end) = current.rfind('/') {
            if parent_end == 0 {
                // Keep the filesystem root (`/`) as a candidate load-path root.
                roots.insert("/".to_string());
                break;
            }
            let parent = &current[..parent_end];
            if !roots.insert(parent.to_string()) {
                // This ancestor (and therefore all of its ancestors) is already recorded.
                break;
            }
            current = parent;
        }
    }
    roots.into_iter().collect()
}

fn resolve_sass_edge(
    importer: &str,
    source: &str,
    edge_kind: &str,
    available: &BTreeSet<&str>,
    resolver: omena_resolver::SassResolverV0<'_>,
    index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> omena_resolver::SassResolutionV0 {
    use omena_resolver::SassDirectiveV0;
    let path = resolver_style_path(importer);
    if !matches!(
        omena_parser_dialect_for_style_path(importer),
        OmenaParserStyleDialect::Sass | OmenaParserStyleDialect::Scss
    ) {
        // CSS and Less keep their own import behavior. They do not have
        // Sass partial/ambiguity or extension-priority rules.
        return omena_resolver::SassResolutionV0 {
            resolution: summarize_omena_resolver_style_module_resolution_with_confirmation_inputs(
                &path,
                source,
                available,
                &[],
                resolver.manifests,
                resolver.bundler,
                resolver.tsconfig,
                &[],
                OmenaResolverStyleModuleConfirmationOptionsV0 {
                    identity_index: index,
                    ..Default::default()
                },
            ),
            ambiguous: Vec::new(),
        };
    }
    let kind = if edge_kind == "sassImport" {
        SassDirectiveV0::LegacyImport
    } else {
        SassDirectiveV0::Module
    };
    resolver.resolve_in_graph(&path, source, kind, available, index)
}

fn summarize_sass_module_cross_file_resolution(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    sass_load_paths: Option<&[String]>,
) -> OmenaQuerySassModuleCrossFileResolutionV0 {
    #[cfg(any(test, feature = "test-support"))]
    record_sass_module_resolution_internal_compute_for_test();

    let mut has_any_sass_module_edges = false;
    for entry in style_fact_entries {
        if entry.evaluated_sass_edges().next().is_some() {
            has_any_sass_module_edges = true;
            break;
        }
    }
    if !has_any_sass_module_edges {
        let empty_available_style_paths = BTreeSet::new();
        let empty_source_by_path = BTreeMap::new();
        let configurable_names_memo: RefCell<BTreeMap<String, BTreeSet<String>>> =
            RefCell::new(BTreeMap::new());
        let semantic_resolution = omena_semantic::summarize_sass_module_graph_resolution(
            style_fact_entries.len(),
            &[],
            &QuerySassModuleGraphConfigurationResolver {
                source_by_path: &empty_source_by_path,
                available_style_paths: &empty_available_style_paths,
                package_manifests,
                bundler_path_mappings,
                tsconfig_path_mappings,
                sass_load_paths,
                configurable_names_memo: &configurable_names_memo,
            },
        );
        return OmenaQuerySassModuleCrossFileResolutionV0 {
            schema_version: "0",
            product: "omena-query.sass-module-cross-file-resolution",
            status: "moduleGraphClosureResolved",
            resolution_scope: "batchModuleGraph",
            style_count: semantic_resolution.style_count,
            module_edge_count: semantic_resolution.module_edge_count,
            resolved_module_edge_count: semantic_resolution.resolved_module_edge_count,
            unresolved_module_edge_count: semantic_resolution.unresolved_module_edge_count,
            external_module_edge_count: semantic_resolution.external_module_edge_count,
            symlink_chain_edge_count: 0,
            symlink_chain_link_count: 0,
            configured_module_instance_count: semantic_resolution.configured_module_instance_count,
            edges: Default::default(),
            graph_closure_edge_count: semantic_resolution.graph_closure_edge_count,
            cycle_count: semantic_resolution.cycle_count,
            visibility_filter_count: semantic_resolution.visibility_filter_count,
            graph_closure_edges: Default::default(),
            cycles: Default::default(),
            capabilities: OmenaQuerySassModuleCrossFileResolutionCapabilitiesV0 {
                omena_parser_module_edge_consumption_ready: true,
                resolver_backed_source_resolution_ready: true,
                package_manifest_resolution_ready: true,
                external_module_filtering_ready: true,
                graph_closure_ready: true,
                cycle_detection_ready: true,
                namespace_show_hide_filter_ready: true,
                configured_module_instance_identity_ready: true,
                symlink_chain_metadata_ready: true,
            },
            next_priorities: Default::default(),
        };
    }

    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_available_style_paths = style_fact_entries
        .iter()
        .flat_map(|entry| {
            [
                entry.style_path.clone(),
                resolver_style_path(entry.style_path.as_str()),
            ]
        })
        .collect::<BTreeSet<_>>();
    let resolver_available_style_path_refs = resolver_available_style_paths
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let identity_index = std::cell::OnceCell::new();
    let resolver_package_manifests = package_manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect::<Vec<_>>();
    let source_by_path_cell: std::cell::OnceCell<BTreeMap<String, String>> =
        std::cell::OnceCell::new();
    let build_source_by_path = || {
        let mut map = BTreeMap::new();
        for entry in style_fact_entries {
            map.insert(entry.style_path.clone(), entry.style_source.clone());
        }
        map
    };
    let mut edges = Vec::new();

    for entry in style_fact_entries {
        let mut sass_use_rule_ordinal = 0usize;
        let mut sass_forward_rule_ordinal = 0usize;
        for edge in entry.evaluated_sass_edges() {
            let rule_ordinal = match edge.kind {
                "sassUse" => {
                    let rule_ordinal = sass_use_rule_ordinal;
                    sass_use_rule_ordinal += 1;
                    rule_ordinal
                }
                "sassForward" => {
                    let rule_ordinal = sass_forward_rule_ordinal;
                    sass_forward_rule_ordinal += 1;
                    rule_ordinal
                }
                _ => 0,
            };
            let resolved = resolve_sass_edge(
                &entry.style_path,
                &edge.source,
                edge.kind,
                &resolver_available_style_path_refs,
                omena_resolver::SassResolverV0 {
                    manifests: &resolver_package_manifests,
                    bundler: bundler_path_mappings,
                    tsconfig: tsconfig_path_mappings,
                    load_paths: sass_load_paths,
                },
                Some(identity_index.get_or_init(|| {
                    omena_resolver::build_omena_resolver_style_module_confirmation_identity_index(
                        &resolver_available_style_path_refs,
                        &[],
                    )
                })),
            );
            let resolution = resolved.resolution;
            let status = if resolution.resolution_kind == "externalIgnored" {
                "external"
            } else if resolution.resolved_style_path.is_some() {
                "resolved"
            } else {
                "unresolved"
            };
            let resolved_style_path =
                resolution
                    .resolved_style_path
                    .and_then(|resolved_style_path| {
                        canonical_available_style_path(
                            resolved_style_path.as_str(),
                            &available_style_paths,
                        )
                        .or(Some(resolved_style_path))
                    });
            let symlink_chain_link_count = resolution.symlink_chain.link_count;
            let symlink_chain_links = resolution
                .symlink_chain
                .links
                .into_iter()
                .map(|link| OmenaQuerySymlinkChainLinkV0 {
                    link_path: link.link_path,
                    target_path: link.target_path,
                    target_was_absolute: link.target_was_absolute,
                })
                .collect::<Vec<_>>();
            let configuration_evidence =
                transform::derive_static_scss_module_resolution_configuration_evidence(
                    entry.style_source.as_str(),
                    edge.kind,
                    rule_ordinal,
                    resolved_style_path.as_deref(),
                );
            let invalid_configuration_variable_names = if configuration_evidence
                .configuration_variable_names
                .is_empty()
            {
                Vec::new()
            } else {
                let source_by_path = source_by_path_cell.get_or_init(&build_source_by_path);
                resolved_style_path
                    .as_deref()
                    .and_then(|target_path| {
                        source_by_path.get(target_path).map(|target_source| {
                            let configurable_names = transform::derive_static_scss_module_configurable_variable_names_for_resolution(
                                target_path,
                                target_source,
                                &available_style_paths,
                                source_by_path,
                                package_manifests,
                                bundler_path_mappings,
                                tsconfig_path_mappings,
                            sass_load_paths,);
                            configuration_evidence
                                .configuration_variable_names
                                .iter()
                                .filter(|name| !configurable_names.contains(*name))
                                .cloned()
                                .collect::<Vec<_>>()
                        })
                    })
                    .unwrap_or_default()
            };
            edges.push(OmenaQuerySassModuleEdgeResolutionV0 {
                from_style_path: entry.style_path.clone(),
                edge_kind: edge.kind,
                source: edge.source.clone(),
                rule_ordinal,
                namespace_kind: edge.namespace_kind,
                namespace: edge.namespace.clone(),
                forward_prefix: edge.forward_prefix.clone(),
                visibility_filter_kind: edge.visibility_filter_kind,
                visibility_filter_names: edge.visibility_filter_names.clone(),
                resolved_style_path,
                status,
                resolution_kind: resolution.resolution_kind,
                ambiguous_candidates: resolved.ambiguous,
                candidate_count: resolution.candidate_count,
                symlink_chain_link_count,
                symlink_chain_links,
                configuration_signature: configuration_evidence.configuration_signature,
                configuration_variable_count: configuration_evidence.configuration_variable_count,
                invalid_configuration_variable_names,
                module_instance_identity_key: configuration_evidence.module_instance_identity_key,
            });
        }
    }

    edges.sort_by_key(|edge| {
        (
            edge.from_style_path.clone(),
            edge.edge_kind,
            edge.rule_ordinal,
            edge.source.clone(),
        )
    });
    let configurable_names_memo: RefCell<BTreeMap<String, BTreeSet<String>>> =
        RefCell::new(BTreeMap::new());
    let semantic_edges = sass_module_graph_edge_facts_for_query(&edges);
    let empty_source_by_path = BTreeMap::new();
    let mut has_resolved_edge = false;
    for edge in &edges {
        if edge.status == "resolved" {
            has_resolved_edge = true;
            break;
        }
    }
    let source_by_path_ref = if has_resolved_edge {
        source_by_path_cell.get_or_init(&build_source_by_path)
    } else {
        &empty_source_by_path
    };
    let semantic_resolution = omena_semantic::summarize_sass_module_graph_resolution(
        style_fact_entries.len(),
        semantic_edges.as_slice(),
        &QuerySassModuleGraphConfigurationResolver {
            source_by_path: source_by_path_ref,
            available_style_paths: &available_style_paths,
            package_manifests,
            bundler_path_mappings,
            tsconfig_path_mappings,
            sass_load_paths,
            configurable_names_memo: &configurable_names_memo,
        },
    );
    let graph_closure_edges = semantic_resolution
        .graph_closure_edges
        .into_iter()
        .map(|edge| OmenaQuerySassModuleGraphClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            target_style_path: edge.target_style_path,
            edge_kind: edge.edge_kind,
            depth: edge.depth,
            path: edge.path,
            namespace_kind: edge.namespace_kind,
            namespace: edge.namespace,
            forward_prefix: edge.forward_prefix,
            visibility_filter_kind: edge.visibility_filter_kind,
            visibility_filter_names: edge.visibility_filter_names,
            configuration_signature: edge.configuration_signature,
            configuration_variable_count: edge.configuration_variable_count,
            invalid_configuration_variable_names: edge.invalid_configuration_variable_names,
            module_instance_identity_key: edge.module_instance_identity_key,
        })
        .collect::<Vec<_>>();
    let cycles = semantic_resolution
        .cycles
        .into_iter()
        .map(|cycle| OmenaQuerySassModuleCycleV0 { path: cycle.path })
        .collect::<Vec<_>>();
    let mut symlink_chain_edge_count = 0usize;
    let mut symlink_chain_link_count = 0usize;
    for edge in &edges {
        if edge.symlink_chain_link_count > 0 {
            symlink_chain_edge_count += 1;
            symlink_chain_link_count += edge.symlink_chain_link_count;
        }
    }

    OmenaQuerySassModuleCrossFileResolutionV0 {
        schema_version: "0",
        product: "omena-query.sass-module-cross-file-resolution",
        status: "moduleGraphClosureResolved",
        resolution_scope: "batchModuleGraph",
        style_count: semantic_resolution.style_count,
        module_edge_count: semantic_resolution.module_edge_count,
        resolved_module_edge_count: semantic_resolution.resolved_module_edge_count,
        unresolved_module_edge_count: semantic_resolution.unresolved_module_edge_count,
        external_module_edge_count: semantic_resolution.external_module_edge_count,
        symlink_chain_edge_count,
        symlink_chain_link_count,
        configured_module_instance_count: semantic_resolution.configured_module_instance_count,
        edges,
        graph_closure_edge_count: semantic_resolution.graph_closure_edge_count,
        cycle_count: semantic_resolution.cycle_count,
        visibility_filter_count: semantic_resolution.visibility_filter_count,
        graph_closure_edges,
        cycles,
        capabilities: OmenaQuerySassModuleCrossFileResolutionCapabilitiesV0 {
            omena_parser_module_edge_consumption_ready: true,
            resolver_backed_source_resolution_ready: true,
            package_manifest_resolution_ready: true,
            external_module_filtering_ready: true,
            graph_closure_ready: true,
            cycle_detection_ready: true,
            namespace_show_hide_filter_ready: true,
            configured_module_instance_identity_ready: true,
            symlink_chain_metadata_ready: true,
        },
        next_priorities: Vec::new(),
    }
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
fn summarize_sass_module_edge_resolutions_for_module_interface(
    projection: &OmenaQueryModuleInterfaceProjectionV0,
    available_style_paths: &BTreeSet<&str>,
    resolver_available_style_path_refs: &BTreeSet<&str>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    sass_load_paths: Option<&[String]>,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    mut configurable_names_for_target: impl FnMut(&str) -> BTreeSet<String>,
) -> Vec<OmenaQuerySassModuleEdgeResolutionV0> {
    if projection.sass_module_edges.is_empty() {
        return Vec::new();
    }
    let resolver_package_manifests = package_manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect::<Vec<_>>();
    let mut edges = Vec::new();
    let mut sass_use_rule_ordinal = 0usize;
    let mut sass_forward_rule_ordinal = 0usize;
    for edge in &projection.sass_module_edges {
        let rule_ordinal = match edge.kind {
            "sassUse" => {
                let rule_ordinal = sass_use_rule_ordinal;
                sass_use_rule_ordinal += 1;
                rule_ordinal
            }
            "sassForward" => {
                let rule_ordinal = sass_forward_rule_ordinal;
                sass_forward_rule_ordinal += 1;
                rule_ordinal
            }
            _ => 0,
        };
        let resolved = resolve_sass_edge(
            &projection.style_path,
            &edge.source,
            edge.kind,
            resolver_available_style_path_refs,
            omena_resolver::SassResolverV0 {
                manifests: &resolver_package_manifests,
                bundler: bundler_path_mappings,
                tsconfig: tsconfig_path_mappings,
                load_paths: sass_load_paths,
            },
            resolver_identity_index,
        );
        let resolution = resolved.resolution;
        let status = if resolution.resolution_kind == "externalIgnored" {
            "external"
        } else if resolution.resolved_style_path.is_some() {
            "resolved"
        } else {
            "unresolved"
        };
        let resolved_style_path = resolution
            .resolved_style_path
            .and_then(|resolved_style_path| {
                canonical_available_style_path(resolved_style_path.as_str(), available_style_paths)
                    .or(Some(resolved_style_path))
            });
        let symlink_chain_link_count = resolution.symlink_chain.link_count;
        let symlink_chain_links = resolution
            .symlink_chain
            .links
            .into_iter()
            .map(|link| OmenaQuerySymlinkChainLinkV0 {
                link_path: link.link_path,
                target_path: link.target_path,
                target_was_absolute: link.target_was_absolute,
            })
            .collect::<Vec<_>>();
        let variable_overrides =
            sass_module_rule_variable_overrides_from_interface(projection, edge.kind, rule_ordinal);
        let invalid_configuration_variable_names = resolved_style_path
            .as_deref()
            .filter(|_| !variable_overrides.is_empty())
            .map(|target_path| {
                let configurable_names = configurable_names_for_target(target_path);
                variable_overrides
                    .keys()
                    .filter(|name| !configurable_names.contains(*name))
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let module_instance_identity_key = match edge.kind {
            "sassUse" | "sassForward" => resolved_style_path.as_deref().map(|target_path| {
                omena_semantic::summarize_sass_module_instance_identity_key(
                    target_path,
                    &variable_overrides,
                )
            }),
            _ => None,
        };
        edges.push(OmenaQuerySassModuleEdgeResolutionV0 {
            from_style_path: projection.style_path.clone(),
            edge_kind: edge.kind,
            source: edge.source.clone(),
            rule_ordinal,
            namespace_kind: edge.namespace_kind,
            namespace: edge.namespace.clone(),
            forward_prefix: edge.forward_prefix.clone(),
            visibility_filter_kind: edge.visibility_filter_kind,
            visibility_filter_names: edge.visibility_filter_names.clone(),
            resolved_style_path,
            status,
            resolution_kind: resolution.resolution_kind,
            ambiguous_candidates: resolved.ambiguous,
            candidate_count: resolution.candidate_count,
            symlink_chain_link_count,
            symlink_chain_links,
            configuration_signature: omena_semantic::summarize_sass_module_configuration_signature(
                &variable_overrides,
            ),
            configuration_variable_count: variable_overrides.len(),
            invalid_configuration_variable_names,
            module_instance_identity_key,
        });
    }
    edges.sort_by_key(|edge| {
        (
            edge.from_style_path.clone(),
            edge.edge_kind,
            edge.rule_ordinal,
            edge.source.clone(),
        )
    });
    edges
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn summarize_sass_module_cross_file_resolution_from_module_interfaces_and_edges(
    module_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    edges: Vec<OmenaQuerySassModuleEdgeResolutionV0>,
    configurable_names_by_path: &BTreeMap<String, BTreeSet<String>>,
) -> OmenaQuerySassModuleCrossFileResolutionV0 {
    let module_interface_by_path = module_interfaces
        .iter()
        .map(|projection| (projection.style_path.clone(), projection))
        .collect::<BTreeMap<_, _>>();
    let semantic_edges = sass_module_graph_edge_facts_for_query(&edges);
    let semantic_resolution = omena_semantic::summarize_sass_module_graph_resolution(
        module_interfaces.len(),
        semantic_edges.as_slice(),
        &ModuleInterfaceSassModuleGraphConfigurationResolver {
            module_interface_by_path: &module_interface_by_path,
            configurable_names_by_path,
        },
    );
    let graph_closure_edges = semantic_resolution
        .graph_closure_edges
        .into_iter()
        .map(|edge| OmenaQuerySassModuleGraphClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            target_style_path: edge.target_style_path,
            edge_kind: edge.edge_kind,
            depth: edge.depth,
            path: edge.path,
            namespace_kind: edge.namespace_kind,
            namespace: edge.namespace,
            forward_prefix: edge.forward_prefix,
            visibility_filter_kind: edge.visibility_filter_kind,
            visibility_filter_names: edge.visibility_filter_names,
            configuration_signature: edge.configuration_signature,
            configuration_variable_count: edge.configuration_variable_count,
            invalid_configuration_variable_names: edge.invalid_configuration_variable_names,
            module_instance_identity_key: edge.module_instance_identity_key,
        })
        .collect::<Vec<_>>();
    let cycles = semantic_resolution
        .cycles
        .into_iter()
        .map(|cycle| OmenaQuerySassModuleCycleV0 { path: cycle.path })
        .collect::<Vec<_>>();
    let mut symlink_chain_edge_count = 0usize;
    let mut symlink_chain_link_count = 0usize;
    for edge in &edges {
        if edge.symlink_chain_link_count > 0 {
            symlink_chain_edge_count += 1;
            symlink_chain_link_count += edge.symlink_chain_link_count;
        }
    }

    OmenaQuerySassModuleCrossFileResolutionV0 {
        schema_version: "0",
        product: "omena-query.sass-module-cross-file-resolution",
        status: "moduleGraphClosureResolved",
        resolution_scope: "batchModuleGraph",
        style_count: semantic_resolution.style_count,
        module_edge_count: semantic_resolution.module_edge_count,
        resolved_module_edge_count: semantic_resolution.resolved_module_edge_count,
        unresolved_module_edge_count: semantic_resolution.unresolved_module_edge_count,
        external_module_edge_count: semantic_resolution.external_module_edge_count,
        symlink_chain_edge_count,
        symlink_chain_link_count,
        configured_module_instance_count: semantic_resolution.configured_module_instance_count,
        edges,
        graph_closure_edge_count: semantic_resolution.graph_closure_edge_count,
        cycle_count: semantic_resolution.cycle_count,
        visibility_filter_count: semantic_resolution.visibility_filter_count,
        graph_closure_edges,
        cycles,
        capabilities: OmenaQuerySassModuleCrossFileResolutionCapabilitiesV0 {
            omena_parser_module_edge_consumption_ready: true,
            resolver_backed_source_resolution_ready: true,
            package_manifest_resolution_ready: true,
            external_module_filtering_ready: true,
            graph_closure_ready: true,
            cycle_detection_ready: true,
            namespace_show_hide_filter_ready: true,
            configured_module_instance_identity_ready: true,
            symlink_chain_metadata_ready: true,
        },
        next_priorities: Vec::new(),
    }
}

fn canonical_available_style_path(
    candidate: &str,
    available_style_paths: &BTreeSet<&str>,
) -> Option<String> {
    if available_style_paths.contains(candidate) {
        return Some(candidate.to_string());
    }
    let candidate_path = style_path_equivalence_key(candidate)?;
    available_style_paths
        .iter()
        .find(|available| {
            style_path_equivalence_key(available).as_deref() == Some(candidate_path.as_path())
        })
        .map(|available| (*available).to_string())
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn sass_module_rule_variable_overrides_from_interface(
    projection: &OmenaQueryModuleInterfaceProjectionV0,
    edge_kind: &'static str,
    rule_ordinal: usize,
) -> BTreeMap<String, String> {
    projection
        .sass_module_rule_configurations
        .iter()
        .find(|surface| surface.edge_kind == edge_kind && surface.rule_ordinal == rule_ordinal)
        .map(|surface| surface.variable_overrides.clone())
        .unwrap_or_default()
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn sass_module_forward_variable_overrides_from_interface(
    projection: &OmenaQueryModuleInterfaceProjectionV0,
    rule_ordinal: usize,
) -> BTreeMap<String, omena_semantic::SassModuleVariableOverrideV0> {
    sass_module_forward_variable_overrides_from_rule_configurations(
        projection.sass_module_rule_configurations.as_slice(),
        rule_ordinal,
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn sass_module_forward_variable_overrides_from_rule_configurations(
    rule_configurations: &[OmenaQuerySassModuleRuleConfigurationSurfaceV0],
    rule_ordinal: usize,
) -> BTreeMap<String, omena_semantic::SassModuleVariableOverrideV0> {
    rule_configurations
        .iter()
        .find(|surface| surface.edge_kind == "sassForward" && surface.rule_ordinal == rule_ordinal)
        .map(|surface| surface.forward_variable_overrides.clone())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
struct ModuleInterfaceSassModuleGraphConfigurationResolver<'a> {
    module_interface_by_path: &'a BTreeMap<String, &'a OmenaQueryModuleInterfaceProjectionV0>,
    configurable_names_by_path: &'a BTreeMap<String, BTreeSet<String>>,
}

impl omena_semantic::SassModuleGraphConfigurationResolverV0
    for ModuleInterfaceSassModuleGraphConfigurationResolver<'_>
{
    fn use_variable_overrides(
        &self,
        request: omena_semantic::SassModuleUseConfigurationRequestV0<'_>,
    ) -> BTreeMap<String, String> {
        self.module_interface_by_path
            .get(request.from_style_path)
            .map(|projection| {
                sass_module_rule_variable_overrides_from_interface(
                    projection,
                    "sassUse",
                    request.rule_ordinal,
                )
            })
            .unwrap_or_default()
    }

    fn forward_effective_variable_overrides(
        &self,
        request: omena_semantic::SassModuleForwardConfigurationRequestV0<'_>,
    ) -> BTreeMap<String, String> {
        let Some(projection) = self.module_interface_by_path.get(request.from_style_path) else {
            return BTreeMap::new();
        };
        let explicit_variable_overrides =
            sass_module_forward_variable_overrides_from_interface(projection, request.rule_ordinal);
        omena_semantic::derive_sass_forward_effective_variable_overrides(
            &explicit_variable_overrides,
            request.inherited_variable_overrides,
            request.forward_prefix,
            request.visibility_filter_kind,
            request.visibility_filter_names,
            request.configurable_names,
        )
    }

    fn configurable_names(&self, target_style_path: &str) -> BTreeSet<String> {
        self.configurable_names_by_path
            .get(target_style_path)
            .cloned()
            .unwrap_or_default()
    }
}

fn style_path_equivalence_key(path_or_uri: &str) -> Option<PathBuf> {
    let path = resolver_style_path(path_or_uri);
    Some(Path::new(&path).components().collect())
}

fn resolver_style_path(path_or_uri: &str) -> String {
    omena_resolver::file_uri::file_uri_to_path(path_or_uri).map_or_else(
        || path_or_uri.to_owned(),
        |p| p.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Clone, Copy)]
struct QuerySassModuleGraphConfigurationResolver<'a> {
    source_by_path: &'a BTreeMap<String, String>,
    available_style_paths: &'a BTreeSet<&'a str>,
    package_manifests: &'a [OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &'a [OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &'a [OmenaResolverTsconfigPathMappingV0],
    sass_load_paths: Option<&'a [String]>,
    configurable_names_memo: &'a RefCell<BTreeMap<String, BTreeSet<String>>>,
}

impl omena_semantic::SassModuleGraphConfigurationResolverV0
    for QuerySassModuleGraphConfigurationResolver<'_>
{
    fn use_variable_overrides(
        &self,
        request: omena_semantic::SassModuleUseConfigurationRequestV0<'_>,
    ) -> BTreeMap<String, String> {
        let Some(style_source) = self.source_by_path.get(request.from_style_path) else {
            return BTreeMap::new();
        };
        omena_semantic::derive_sass_module_rule_variable_overrides_at_ordinal(
            style_source,
            "@use",
            request.rule_ordinal,
        )
    }

    fn forward_effective_variable_overrides(
        &self,
        request: omena_semantic::SassModuleForwardConfigurationRequestV0<'_>,
    ) -> BTreeMap<String, String> {
        let Some(style_source) = self.source_by_path.get(request.from_style_path) else {
            return BTreeMap::new();
        };
        omena_semantic::derive_sass_module_forward_effective_variable_overrides_at_ordinal(
            style_source,
            request.rule_ordinal,
            request.inherited_variable_overrides,
            request.forward_prefix,
            request.visibility_filter_kind,
            request.visibility_filter_names,
            request.configurable_names,
        )
    }

    fn configurable_names(&self, target_style_path: &str) -> BTreeSet<String> {
        memoized_configurable_names(target_style_path, self)
    }
}

fn sass_module_graph_edge_facts_for_query(
    edges: &[OmenaQuerySassModuleEdgeResolutionV0],
) -> Vec<omena_semantic::SassModuleGraphEdgeFactV0> {
    edges
        .iter()
        .map(|edge| omena_semantic::SassModuleGraphEdgeFactV0 {
            from_style_path: edge.from_style_path.clone(),
            edge_kind: edge.edge_kind,
            source: edge.source.clone(),
            rule_ordinal: edge.rule_ordinal,
            namespace_kind: edge.namespace_kind,
            namespace: edge.namespace.clone(),
            forward_prefix: edge.forward_prefix.clone(),
            visibility_filter_kind: edge.visibility_filter_kind,
            visibility_filter_names: edge.visibility_filter_names.clone(),
            resolved_style_path: edge.resolved_style_path.clone(),
            status: edge.status,
            configuration_signature: edge.configuration_signature.clone(),
            configuration_variable_count: edge.configuration_variable_count,
            invalid_configuration_variable_names: edge.invalid_configuration_variable_names.clone(),
            module_instance_identity_key: edge.module_instance_identity_key.clone(),
        })
        .collect()
}

// Test-only counter of ACTUAL configurable-name derivations (memo misses that run the parse +
// disk-resolution work). With the L1 memo this is O(distinct modules); without it the same
// derivation runs per enumerated closure path = O(paths) (super-polynomial). The end-to-end
// growth gate (tests) asserts this stays ~linear, catching a regression of the L1 memo that the
// output-only equivalence oracle cannot see. Compiled out of non-test builds (zero overhead).
#[cfg(test)]
thread_local! {
    static CONFIGURABLE_NAMES_DERIVATIONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_configurable_names_derivation_count() {
    CONFIGURABLE_NAMES_DERIVATIONS.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn configurable_names_derivation_count() -> u64 {
    CONFIGURABLE_NAMES_DERIVATIONS.with(|count| count.get())
}

#[cfg(test)]
pub(crate) fn with_rawallpaths_closure<R>(body: impl FnOnce() -> R) -> R {
    omena_semantic::with_sass_module_rawallpaths_closure_for_test(body)
}

fn memoized_configurable_names(
    target_style_path: &str,
    context: &QuerySassModuleGraphConfigurationResolver<'_>,
) -> BTreeSet<String> {
    {
        let cache = context.configurable_names_memo.borrow();
        if let Some(cached) = cache.get(target_style_path) {
            return cached.clone();
        }
    }
    let computed = context
        .source_by_path
        .get(target_style_path)
        .map(|target_source| {
            #[cfg(test)]
            CONFIGURABLE_NAMES_DERIVATIONS.with(|count| count.set(count.get() + 1));
            transform::derive_static_scss_module_configurable_variable_names_for_resolution(
                target_style_path,
                target_source,
                context.available_style_paths,
                context.source_by_path,
                context.package_manifests,
                context.bundler_path_mappings,
                context.tsconfig_path_mappings,
                context.sass_load_paths,
            )
        })
        .unwrap_or_default();
    context
        .configurable_names_memo
        .borrow_mut()
        .insert(target_style_path.to_string(), computed.clone());
    computed
}

fn summarize_css_modules_cross_file_resolution(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    summarize_css_modules_cross_file_resolution_with_resolution_inputs(
        style_fact_entries,
        package_manifests,
        &OmenaQueryStyleResolutionInputsV0::default(),
    )
}

fn summarize_css_modules_cross_file_resolution_with_resolution_inputs(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );
    summarize_css_modules_cross_file_resolution_with_resolution_inputs_and_identity_index(
        style_fact_entries,
        package_manifests,
        resolution_inputs,
        &resolver_identity_index,
    )
}

fn summarize_css_modules_cross_file_resolution_with_resolution_inputs_and_identity_index(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: &OmenaResolverStyleModuleConfirmationIdentityIndexV0,
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let semantic_facts = css_modules_cross_file_style_facts_for_query(style_fact_entries);
    let style_import_edges = style_import_reachability_edges_for_query(
        style_fact_entries,
        package_manifests,
        resolution_inputs,
        resolver_identity_index,
    );
    summarize_css_modules_cross_file_resolution_from_semantic_inputs(
        semantic_facts.as_slice(),
        style_import_edges.as_slice(),
        package_manifests,
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn summarize_css_modules_cross_file_resolution_from_module_interfaces_and_import_edges(
    module_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    edges: Vec<OmenaQueryCssModulesImportEdgeResolutionV0>,
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let semantic_facts = module_interfaces
        .iter()
        .map(|projection| projection.css_modules_style_facts.clone())
        .collect::<Vec<_>>();
    summarize_css_modules_cross_file_resolution_from_semantic_facts_and_import_edges(
        semantic_facts,
        package_manifests,
        edges,
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn summarize_css_modules_cross_file_resolution_from_module_interfaces_and_pre_resolved_import_edges(
    module_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    edges: Vec<OmenaQueryCssModulesImportEdgeResolutionV0>,
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let mut semantic_facts = module_interfaces
        .iter()
        .map(|projection| projection.css_modules_style_facts.clone())
        .collect::<Vec<_>>();
    let resolved_sources = edges
        .iter()
        .filter_map(|edge| {
            edge.resolved_style_path.as_ref().map(|resolved| {
                (
                    (
                        edge.from_style_path.as_str(),
                        edge.import_kind,
                        edge.source.as_str(),
                    ),
                    resolved.as_str(),
                )
            })
        })
        .collect::<BTreeMap<_, _>>();
    for facts in &mut semantic_facts {
        for edge in &mut facts.css_module_composes_edges {
            let Some(source) = edge.import_source.as_deref() else {
                continue;
            };
            if let Some(resolved) =
                resolved_sources.get(&(facts.style_path.as_str(), "composes", source))
            {
                edge.import_source = Some((*resolved).to_string());
            }
        }
        for edge in &mut facts.css_module_value_import_edges {
            if let Some(resolved) = resolved_sources.get(&(
                facts.style_path.as_str(),
                "value",
                edge.import_source.as_str(),
            )) {
                edge.import_source = (*resolved).to_string();
            }
        }
        for edge in &mut facts.icss_import_edges {
            if let Some(resolved) = resolved_sources.get(&(
                facts.style_path.as_str(),
                "icss",
                edge.import_source.as_str(),
            )) {
                edge.import_source = (*resolved).to_string();
            }
        }
    }
    summarize_css_modules_cross_file_resolution_from_semantic_facts_and_import_edges(
        semantic_facts,
        package_manifests,
        edges,
    )
}

fn summarize_css_modules_cross_file_resolution_from_semantic_facts_and_import_edges(
    semantic_facts: Vec<omena_semantic::CssModulesCrossFileStyleFactsV0>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    edges: Vec<OmenaQueryCssModulesImportEdgeResolutionV0>,
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let semantic_package_manifests = semantic_package_manifests_for_query(package_manifests);
    let closure_summary = omena_semantic::summarize_css_modules_cross_file_closure(
        semantic_facts.as_slice(),
        semantic_package_manifests.as_slice(),
    );
    let composes_closure_edges = closure_summary
        .composes_closure_edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesComposesClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            owner_selector_name: edge.owner_selector_name,
            target_style_path: edge.target_style_path,
            target_selector_name: edge.target_selector_name,
            depth: edge.depth,
            path: edge.path,
        })
        .collect::<Vec<_>>();
    let value_closure_edges = closure_summary
        .value_closure_edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesValueClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            value_name: edge.value_name,
            target_style_path: edge.target_style_path,
            target_value_name: edge.target_value_name,
            depth: edge.depth,
            path: edge.path,
        })
        .collect::<Vec<_>>();
    let icss_closure_edges = closure_summary
        .icss_closure_edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesIcssClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            name: edge.name,
            target_style_path: edge.target_style_path,
            target_name: edge.target_name,
            depth: edge.depth,
            path: edge.path,
        })
        .collect::<Vec<_>>();
    let cycles = closure_summary
        .cycles
        .into_iter()
        .map(|cycle| OmenaQueryCssModulesCycleV0 {
            kind: cycle.kind,
            path: cycle.path,
        })
        .collect::<Vec<_>>();

    css_modules_cross_file_resolution_from_query_parts(
        semantic_facts.len(),
        edges,
        OmenaQueryCssModulesClosurePartsV0 {
            composes_closure_edge_count: closure_summary.composes_closure_edge_count,
            value_closure_edge_count: closure_summary.value_closure_edge_count,
            icss_closure_edge_count: closure_summary.icss_closure_edge_count,
            composes_cycle_count: closure_summary.composes_cycle_count,
            value_cycle_count: closure_summary.value_cycle_count,
            icss_cycle_count: closure_summary.icss_cycle_count,
            composes_closure_edges,
            value_closure_edges,
            icss_closure_edges,
            cycles,
        },
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn summarize_css_modules_import_edge_resolutions_for_module_interface(
    origin: &OmenaQueryModuleInterfaceProjectionV0,
    target_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    available_style_paths: &BTreeSet<&str>,
    style_import_edges: &[omena_semantic::StyleImportReachabilityEdgeFactV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> Vec<OmenaQueryCssModulesImportEdgeResolutionV0> {
    let mut facts_by_path = target_interfaces
        .iter()
        .map(|projection| {
            (
                projection.style_path.as_str(),
                &projection.css_modules_style_facts,
            )
        })
        .collect::<BTreeMap<_, _>>();
    facts_by_path.insert(origin.style_path.as_str(), &origin.css_modules_style_facts);
    let reachable =
        css_modules_import_reachability_for_origin(origin.style_path.as_str(), style_import_edges);
    let mut edges = Vec::new();

    for edge in &origin.css_modules_style_facts.css_module_composes_edges {
        if edge.kind == "global" {
            continue;
        }
        let Some(source) = edge.import_source.as_deref() else {
            continue;
        };
        edges.push(resolve_css_modules_import_edge_for_query(
            origin.style_path.as_str(),
            "composes",
            source,
            edge.target_names.as_slice(),
            available_style_paths,
            &facts_by_path,
            &reachable,
            package_manifests,
            resolution_inputs,
            resolver_identity_index,
            |target| target.class_selector_names.as_slice(),
        ));
    }

    for edge in &origin.css_modules_style_facts.css_module_value_import_edges {
        edges.push(resolve_css_modules_import_edge_for_query(
            origin.style_path.as_str(),
            "value",
            edge.import_source.as_str(),
            std::slice::from_ref(&edge.remote_name),
            available_style_paths,
            &facts_by_path,
            &reachable,
            package_manifests,
            resolution_inputs,
            resolver_identity_index,
            |target| target.css_module_value_definition_names.as_slice(),
        ));
    }

    for edge in &origin.css_modules_style_facts.icss_import_edges {
        edges.push(resolve_css_modules_import_edge_for_query(
            origin.style_path.as_str(),
            "icss",
            edge.import_source.as_str(),
            std::slice::from_ref(&edge.remote_name),
            available_style_paths,
            &facts_by_path,
            &reachable,
            package_manifests,
            resolution_inputs,
            resolver_identity_index,
            |target| target.icss_export_names.as_slice(),
        ));
    }

    edges.sort_by_key(|edge| {
        (
            edge.from_style_path.clone(),
            edge.import_kind,
            edge.source.clone(),
        )
    });
    edges
}

fn summarize_css_modules_cross_file_resolution_from_semantic_inputs(
    semantic_facts: &[omena_semantic::CssModulesCrossFileStyleFactsV0],
    style_import_edges: &[omena_semantic::StyleImportReachabilityEdgeFactV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let semantic_package_manifests = semantic_package_manifests_for_query(package_manifests);
    let semantic_resolution = omena_semantic::summarize_css_modules_cross_file_resolution(
        semantic_facts,
        style_import_edges,
        semantic_package_manifests.as_slice(),
    );
    let composes_closure_edges = semantic_resolution
        .composes_closure_edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesComposesClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            owner_selector_name: edge.owner_selector_name,
            target_style_path: edge.target_style_path,
            target_selector_name: edge.target_selector_name,
            depth: edge.depth,
            path: edge.path,
        })
        .collect::<Vec<_>>();
    let value_closure_edges = semantic_resolution
        .value_closure_edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesValueClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            value_name: edge.value_name,
            target_style_path: edge.target_style_path,
            target_value_name: edge.target_value_name,
            depth: edge.depth,
            path: edge.path,
        })
        .collect::<Vec<_>>();
    let icss_closure_edges = semantic_resolution
        .icss_closure_edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesIcssClosureEdgeV0 {
            from_style_path: edge.from_style_path,
            name: edge.name,
            target_style_path: edge.target_style_path,
            target_name: edge.target_name,
            depth: edge.depth,
            path: edge.path,
        })
        .collect::<Vec<_>>();
    let edges = semantic_resolution
        .edges
        .into_iter()
        .map(|edge| OmenaQueryCssModulesImportEdgeResolutionV0 {
            from_style_path: edge.from_style_path,
            import_kind: edge.import_kind,
            source: edge.source,
            resolved_style_path: edge.resolved_style_path,
            status: edge.status,
            import_graph_distance: edge.import_graph_distance,
            import_graph_order: edge.import_graph_order,
            imported_names: edge.imported_names,
            exported_names: edge.exported_names,
            matched_names: edge.matched_names,
        })
        .collect::<Vec<_>>();
    let cycles = semantic_resolution
        .cycles
        .into_iter()
        .map(|cycle| OmenaQueryCssModulesCycleV0 {
            kind: cycle.kind,
            path: cycle.path,
        })
        .collect::<Vec<_>>();

    OmenaQueryCssModulesCrossFileResolutionV0 {
        schema_version: "0",
        product: "omena-query.css-modules-cross-file-resolution",
        status: "semanticLayerOwnedResolutionAdapter",
        resolution_scope: "batchImportGraph",
        style_count: semantic_resolution.style_count,
        import_edge_count: semantic_resolution.import_edge_count,
        resolved_import_edge_count: semantic_resolution.resolved_import_edge_count,
        unresolved_import_edge_count: semantic_resolution.unresolved_import_edge_count,
        matched_name_count: semantic_resolution.matched_name_count,
        edges,
        composes_closure_edge_count: composes_closure_edges.len(),
        value_closure_edge_count: value_closure_edges.len(),
        icss_closure_edge_count: icss_closure_edges.len(),
        composes_cycle_count: semantic_resolution.composes_cycle_count,
        value_cycle_count: semantic_resolution.value_cycle_count,
        icss_cycle_count: semantic_resolution.icss_cycle_count,
        composes_closure_edges,
        value_closure_edges,
        icss_closure_edges,
        cycles,
        capabilities: OmenaQueryCssModulesCrossFileResolutionCapabilitiesV0 {
            semantic_layer_owned: semantic_resolution.capabilities.semantic_layer_owned,
            import_source_resolution_ready: semantic_resolution
                .capabilities
                .import_source_resolution_ready,
            cross_file_resolution_ready: true,
            composes_closure_ready: semantic_resolution.capabilities.transitive_closure_ready,
            composes_name_match_ready: semantic_resolution.capabilities.composes_name_match_ready,
            value_name_match_ready: semantic_resolution.capabilities.value_name_match_ready,
            icss_name_match_ready: semantic_resolution.capabilities.icss_name_match_ready,
            transitive_closure_ready: semantic_resolution.capabilities.transitive_closure_ready,
            value_graph_closure_ready: semantic_resolution.capabilities.value_graph_closure_ready,
            icss_export_import_closure_ready: semantic_resolution
                .capabilities
                .icss_export_import_closure_ready,
            cycle_detection_ready: semantic_resolution.capabilities.cycle_detection_ready,
        },
        next_priorities: vec![],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
struct OmenaQueryCssModulesClosurePartsV0 {
    composes_closure_edge_count: usize,
    value_closure_edge_count: usize,
    icss_closure_edge_count: usize,
    composes_cycle_count: usize,
    value_cycle_count: usize,
    icss_cycle_count: usize,
    composes_closure_edges: Vec<OmenaQueryCssModulesComposesClosureEdgeV0>,
    value_closure_edges: Vec<OmenaQueryCssModulesValueClosureEdgeV0>,
    icss_closure_edges: Vec<OmenaQueryCssModulesIcssClosureEdgeV0>,
    cycles: Vec<OmenaQueryCssModulesCycleV0>,
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn css_modules_cross_file_resolution_from_query_parts(
    style_count: usize,
    edges: Vec<OmenaQueryCssModulesImportEdgeResolutionV0>,
    closure: OmenaQueryCssModulesClosurePartsV0,
) -> OmenaQueryCssModulesCrossFileResolutionV0 {
    let resolved_import_edge_count = edges
        .iter()
        .filter(|edge| edge.resolved_style_path.is_some())
        .count();
    let matched_name_count = edges
        .iter()
        .map(|edge| edge.matched_names.len())
        .sum::<usize>();

    OmenaQueryCssModulesCrossFileResolutionV0 {
        schema_version: "0",
        product: "omena-query.css-modules-cross-file-resolution",
        status: "semanticLayerOwnedResolutionAdapter",
        resolution_scope: "batchImportGraph",
        style_count,
        import_edge_count: edges.len(),
        resolved_import_edge_count,
        unresolved_import_edge_count: edges.len() - resolved_import_edge_count,
        matched_name_count,
        edges,
        composes_closure_edge_count: closure.composes_closure_edge_count,
        value_closure_edge_count: closure.value_closure_edge_count,
        icss_closure_edge_count: closure.icss_closure_edge_count,
        composes_cycle_count: closure.composes_cycle_count,
        value_cycle_count: closure.value_cycle_count,
        icss_cycle_count: closure.icss_cycle_count,
        composes_closure_edges: closure.composes_closure_edges,
        value_closure_edges: closure.value_closure_edges,
        icss_closure_edges: closure.icss_closure_edges,
        cycles: closure.cycles,
        capabilities: OmenaQueryCssModulesCrossFileResolutionCapabilitiesV0 {
            semantic_layer_owned: true,
            import_source_resolution_ready: true,
            cross_file_resolution_ready: true,
            composes_closure_ready: true,
            composes_name_match_ready: true,
            value_name_match_ready: true,
            icss_name_match_ready: true,
            transitive_closure_ready: true,
            value_graph_closure_ready: true,
            icss_export_import_closure_ready: true,
            cycle_detection_ready: true,
        },
        next_priorities: vec![],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
struct CssModulesImportReachabilityForQuery {
    distance: usize,
    order: usize,
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn css_modules_import_reachability_for_origin(
    origin_style_path: &str,
    style_import_edges: &[omena_semantic::StyleImportReachabilityEdgeFactV0],
) -> BTreeMap<String, CssModulesImportReachabilityForQuery> {
    omena_semantic::summarize_style_import_reachability(origin_style_path, style_import_edges)
        .reachable_style_paths
        .into_iter()
        .map(|fact| {
            (
                fact.style_path,
                CssModulesImportReachabilityForQuery {
                    distance: fact.distance,
                    order: fact.order,
                },
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn resolve_css_modules_import_edge_for_query(
    from_style_path: &str,
    import_kind: &'static str,
    source: &str,
    imported_names: &[String],
    available_style_paths: &BTreeSet<&str>,
    facts_by_path: &BTreeMap<&str, &omena_semantic::CssModulesCrossFileStyleFactsV0>,
    reachable: &BTreeMap<String, CssModulesImportReachabilityForQuery>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    exported_names_for_kind: fn(&omena_semantic::CssModulesCrossFileStyleFactsV0) -> &[String],
) -> OmenaQueryCssModulesImportEdgeResolutionV0 {
    let resolved_style_path = resolve_style_module_source_with_resolution_inputs_and_identity_index(
        from_style_path,
        source,
        available_style_paths,
        package_manifests,
        resolution_inputs,
        resolver_identity_index,
    );
    let reachability = resolved_style_path
        .as_ref()
        .and_then(|style_path| reachable.get(style_path));
    let exported_names = resolved_style_path
        .as_deref()
        .and_then(|style_path| facts_by_path.get(style_path))
        .map(|facts| exported_names_for_kind(facts).to_vec())
        .unwrap_or_default();
    let imported_names = sorted_unique_query_strings(imported_names);
    let matched_names =
        sorted_query_name_intersection(imported_names.as_slice(), exported_names.as_slice());
    let status = if resolved_style_path.is_none() {
        "unresolvedSource"
    } else if imported_names.is_empty() {
        "resolvedSource"
    } else if matched_names.is_empty() {
        "resolvedSourceNoNameMatch"
    } else {
        "resolved"
    };

    OmenaQueryCssModulesImportEdgeResolutionV0 {
        from_style_path: from_style_path.to_string(),
        import_kind,
        source: source.to_string(),
        resolved_style_path,
        status,
        import_graph_distance: reachability.map(|reachability| reachability.distance),
        import_graph_order: reachability.map(|reachability| reachability.order),
        imported_names,
        exported_names,
        matched_names,
    }
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn sorted_unique_query_strings(values: &[String]) -> Vec<String> {
    values
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn sorted_query_name_intersection(left: &[String], right: &[String]) -> Vec<String> {
    let right = right.iter().map(String::as_str).collect::<BTreeSet<_>>();
    left.iter()
        .filter(|name| right.contains(name.as_str()))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn css_modules_cross_file_style_facts_for_query(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
) -> Vec<omena_semantic::CssModulesCrossFileStyleFactsV0> {
    style_fact_entries
        .iter()
        .map(css_modules_cross_file_style_fact_for_query)
        .collect()
}

fn css_modules_cross_file_style_fact_for_query(
    entry: &OmenaQueryStyleFactEntry,
) -> omena_semantic::CssModulesCrossFileStyleFactsV0 {
    omena_semantic::CssModulesCrossFileStyleFactsV0 {
        style_path: entry.style_path.clone(),
        class_selector_names: entry.facts.class_selector_names.clone(),
        css_module_value_definition_names: entry.facts.css_module_value_definition_names.clone(),
        css_module_value_import_edges: entry
            .facts
            .css_module_value_import_edges
            .iter()
            .map(|edge| omena_semantic::CssModulesValueImportEdgeFactV0 {
                remote_name: edge.remote_name.clone(),
                local_name: edge.local_name.clone(),
                import_source: edge.import_source.clone(),
            })
            .collect(),
        css_module_value_definition_edges: entry
            .facts
            .css_module_value_definition_edges
            .iter()
            .map(|edge| omena_semantic::CssModulesValueDefinitionEdgeFactV0 {
                definition_name: edge.definition_name.clone(),
                reference_names: edge.reference_names.clone(),
            })
            .collect(),
        css_module_composes_edges: entry
            .facts
            .css_module_composes_edges
            .iter()
            .map(|edge| omena_semantic::CssModulesComposesEdgeFactV0 {
                kind: edge.kind,
                owner_selector_names: edge.owner_selector_names.clone(),
                target_names: edge.target_names.clone(),
                import_source: edge.import_source.clone(),
            })
            .collect(),
        icss_export_names: entry.facts.icss_export_names.clone(),
        icss_import_edges: entry
            .facts
            .icss_import_edges
            .iter()
            .map(|edge| omena_semantic::CssModulesIcssImportEdgeFactV0 {
                local_name: edge.local_name.clone(),
                remote_name: edge.remote_name.clone(),
                import_source: edge.import_source.clone(),
            })
            .collect(),
        icss_export_edges: entry
            .facts
            .icss_export_edges
            .iter()
            .map(|edge| omena_semantic::CssModulesIcssExportEdgeFactV0 {
                export_name: edge.export_name.clone(),
                reference_names: edge.reference_names.clone(),
            })
            .collect(),
    }
}

fn semantic_package_manifests_for_query(
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Vec<OmenaResolverStylePackageManifestV0> {
    package_manifests
        .iter()
        .map(|manifest| OmenaResolverStylePackageManifestV0 {
            package_json_path: manifest.package_json_path.clone(),
            package_json_source: manifest.package_json_source.clone(),
        })
        .collect()
}

fn style_import_reachability_edges_for_query(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: &OmenaResolverStyleModuleConfirmationIdentityIndexV0,
) -> Vec<omena_semantic::StyleImportReachabilityEdgeFactV0> {
    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let mut edges = Vec::new();
    for entry in style_fact_entries {
        let targets = collect_style_module_dependency_sources_from_facts(&entry.facts)
            .into_iter()
            .filter_map(|source| {
                resolve_style_module_source_with_resolution_inputs_and_identity_index(
                    entry.style_path.as_str(),
                    &source,
                    &available_style_paths,
                    package_manifests,
                    resolution_inputs,
                    Some(resolver_identity_index),
                )
            })
            .collect::<BTreeSet<_>>();
        for target in targets {
            edges.push(omena_semantic::StyleImportReachabilityEdgeFactV0 {
                from_style_path: entry.style_path.clone(),
                target_style_path: target,
            });
        }
    }
    edges
}

/// Composition order and multiplicity belong to emission. Usage and
/// references walk the same resolved, canonical class declarations.
struct CompositionUsage {
    paths: BTreeMap<omena_parser::ModuleIdV0, String>,
    selected: BTreeMap<(String, String), Option<String>>,
    graph: omena_semantic::SemanticGraphV0,
    incomplete: BTreeSet<String>,
}

type UsageKey = (
    omena_parser::ModuleIdV0,
    omena_syntax::ident::CanonicalClassKeyV0,
);
fn usage_key(graph: &omena_semantic::SemanticGraphV0, path: &str, name: &str) -> Option<UsageKey> {
    Some((
        graph.module_for_path(path)?.clone(),
        canonical_class_key(name),
    ))
}

impl CompositionUsage {
    fn composed_paths(&self, roots: BTreeSet<String>) -> BTreeSet<String> {
        let mut paths = self.graph.composed_modules(roots);
        let original = paths
            .iter()
            .filter_map(|path| self.paths.get(self.graph.module_for_path(path)?).cloned())
            .collect::<Vec<_>>();
        paths.extend(original);
        paths
    }
    fn propagate(&self, used: &mut BTreeMap<String, BTreeSet<String>>) {
        self.propagate_observing(used, None);
    }
    fn propagate_observing(
        &self,
        used: &mut BTreeMap<String, BTreeSet<String>>,
        mut observer: Option<&mut usage_proof::Capture>,
    ) {
        let roots = used.iter().flat_map(|(path, names)| {
            names
                .iter()
                .filter_map(move |name| usage_key(&self.graph, path, name))
        });
        for (module, name) in
            self.graph
                .composed_classes_observing(roots, |from, owner, to, target| {
                    if let Some(trace) = observer.as_deref_mut() {
                        trace.activate(from, owner, to, target);
                    }
                })
        {
            if let Some(path) = self.paths.get(module)
                && path != module.as_str()
            {
                used.entry(path.clone())
                    .or_default()
                    .insert(name.to_owned());
            }
            used.entry(module.as_str().to_owned())
                .or_default()
                .insert(name.to_owned());
        }
    }
    fn upstream(&self, target: &str) -> (BTreeSet<UsageKey>, bool) {
        let Some(module) = self.graph.module_for_path(target) else {
            return (BTreeSet::new(), false);
        };
        let (roots, acyclic) = self.graph.composing_roots(module);
        (roots, self.incomplete.is_empty() && acyclic)
    }
}

#[derive(Clone, Copy)]
pub(in crate::style) struct OmenaQueryStylePathResolutionInputsV0<'a> {
    pub(in crate::style) bundler_path_mappings: &'a [OmenaResolverBundlerPathAliasMappingV0],
    pub(in crate::style) tsconfig_path_mappings: &'a [OmenaResolverTsconfigPathMappingV0],
    pub(in crate::style) disk_style_path_identities:
        &'a [OmenaResolverStyleModuleDiskCandidateIdentityV0],
}

impl<'a> OmenaQueryStylePathResolutionInputsV0<'a> {
    pub(in crate::style) fn from_resolution_inputs(
        resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
    ) -> Self {
        Self {
            bundler_path_mappings: resolution_inputs.bundler_path_mappings.as_slice(),
            tsconfig_path_mappings: resolution_inputs.tsconfig_path_mappings.as_slice(),
            disk_style_path_identities: resolution_inputs.disk_style_path_identities.as_slice(),
        }
    }
}

fn filter_import_reachable_design_token_workspace_declarations(
    target_style_path: &str,
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    workspace_declarations: &[DesignTokenWorkspaceDeclarationFactV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    path_resolution_inputs: OmenaQueryStylePathResolutionInputsV0<'_>,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> Vec<DesignTokenWorkspaceDeclarationFactV0> {
    let reachable_style_paths = collect_omena_query_import_reachable_style_path_metadata(
        target_style_path,
        style_fact_entries,
        package_manifests,
        path_resolution_inputs,
        resolver_identity_index,
    );
    workspace_declarations
        .iter()
        .filter_map(|declaration| {
            if declaration.file_path == target_style_path {
                return Some(declaration.clone());
            }
            let reachability = reachable_style_paths.get(declaration.file_path.as_str())?;
            let mut declaration = declaration.clone();
            declaration.import_graph_distance = Some(reachability.distance);
            declaration.import_graph_order = Some(reachability.order);
            Some(declaration)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ImportReachability {
    distance: usize,
    order: usize,
}

fn collect_omena_query_import_reachable_style_path_metadata(
    target_style_path: &str,
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    path_resolution_inputs: OmenaQueryStylePathResolutionInputsV0<'_>,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> BTreeMap<String, ImportReachability> {
    let available_style_paths = style_fact_entries
        .iter()
        .map(|entry| entry.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let mut edges = Vec::new();
    for entry in style_fact_entries {
        let targets = collect_style_module_dependency_sources_from_facts(&entry.facts)
            .into_iter()
            .filter_map(|source| {
                resolve_style_module_source_with_path_mappings_and_identity_index(
                    entry.style_path.as_str(),
                    &source,
                    &available_style_paths,
                    package_manifests,
                    path_resolution_inputs.bundler_path_mappings,
                    path_resolution_inputs.tsconfig_path_mappings,
                    path_resolution_inputs.disk_style_path_identities,
                    resolver_identity_index,
                )
            })
            .collect::<BTreeSet<_>>();
        for target in targets {
            edges.push(omena_semantic::StyleImportReachabilityEdgeFactV0 {
                from_style_path: entry.style_path.clone(),
                target_style_path: target,
            });
        }
    }

    omena_semantic::summarize_style_import_reachability(target_style_path, edges.as_slice())
        .reachable_style_paths
        .into_iter()
        .map(|fact| {
            (
                fact.style_path,
                ImportReachability {
                    distance: fact.distance,
                    order: fact.order,
                },
            )
        })
        .collect()
}

fn collect_style_module_dependency_sources_from_facts(
    facts: &OmenaQueryOmenaParserStyleFactsV0,
) -> Vec<String> {
    let mut sources = facts
        .sass_module_edges
        .iter()
        .map(|edge| edge.source.clone())
        .collect::<Vec<_>>();
    sources.extend(
        facts
            .css_module_value_import_edges
            .iter()
            .map(|edge| edge.import_source.clone()),
    );
    sources.extend(
        facts
            .css_module_composes_edges
            .iter()
            .filter_map(|edge| edge.import_source.clone()),
    );
    sources.extend(
        facts
            .icss_import_edges
            .iter()
            .map(|edge| edge.import_source.clone()),
    );
    sources.sort();
    sources.dedup();
    sources
}

fn resolve_style_module_source_with_resolution_inputs_and_identity_index(
    from_style_path: &str,
    source: &str,
    available_style_paths: &BTreeSet<&str>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> Option<String> {
    resolve_style_module_source_with_path_mappings_and_identity_index(
        from_style_path,
        source,
        available_style_paths,
        package_manifests,
        resolution_inputs.bundler_path_mappings.as_slice(),
        resolution_inputs.tsconfig_path_mappings.as_slice(),
        resolution_inputs.disk_style_path_identities.as_slice(),
        identity_index,
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_style_module_source_with_path_mappings_and_identity_index(
    from_style_path: &str,
    source: &str,
    available_style_paths: &BTreeSet<&str>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    disk_style_path_identities: &[OmenaResolverStyleModuleDiskCandidateIdentityV0],
    identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> Option<String> {
    style_module_resolution(
        from_style_path,
        source,
        available_style_paths,
        package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        disk_style_path_identities,
        identity_index,
    )
    .resolved_style_path
}

#[allow(clippy::too_many_arguments)]
fn style_module_resolution(
    from_style_path: &str,
    source: &str,
    available_style_paths: &BTreeSet<&str>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundler_path_mappings: &[OmenaResolverBundlerPathAliasMappingV0],
    tsconfig_path_mappings: &[OmenaResolverTsconfigPathMappingV0],
    disk_style_path_identities: &[OmenaResolverStyleModuleDiskCandidateIdentityV0],
    identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> omena_resolver::OmenaResolverStyleModuleResolutionV0 {
    let load_path_roots = collect_load_path_roots(available_style_paths);
    let load_path_root_refs = load_path_roots
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let resolver_package_manifests = crate::source::resolver_manifests(package_manifests);
    summarize_omena_resolver_style_module_resolution_with_confirmation_inputs(
        from_style_path,
        source,
        available_style_paths,
        disk_style_path_identities,
        &resolver_package_manifests,
        bundler_path_mappings,
        tsconfig_path_mappings,
        load_path_root_refs.as_slice(),
        OmenaResolverStyleModuleConfirmationOptionsV0 {
            allow_disk_confirmation: true,
            identity_index,
            ..OmenaResolverStyleModuleConfirmationOptionsV0::default()
        },
    )
}

fn collect_style_selector_hover_candidates_from_omena_parser_facts(
    source: &str,
    line_index: &OmenaLineIndexV0,
    definition_facts: &[ParsedSelectorFact],
    seen: &mut BTreeSet<(usize, usize, String)>,
    candidates: &mut Vec<OmenaQueryStyleHoverCandidateV0>,
) {
    for fact in definition_facts {
        if fact.kind != ParsedSelectorFactKind::Class {
            continue;
        }
        let start: u32 = fact.range.start().into();
        let end: u32 = fact.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if seen.insert((byte_span.start, byte_span.end, fact.name.clone())) {
            candidates.push(OmenaQueryStyleHoverCandidateV0 {
                kind: "selector",
                name: AuthoredPropertyTextV0::new(fact.name.clone()),
                selector_key: Some(ClassNameV0::new(&fact.name).canonical_key()),
                property_key: None,
                range: parser_range_for_byte_span_with_line_index(source, line_index, byte_span),
                source: "omenaParserSelectorFacts",
                namespace: None,
            });
        }
    }
}

fn collect_custom_property_hover_candidates_from_omena_parser_facts(
    source: &str,
    line_index: &OmenaLineIndexV0,
    variable_facts: &[ParsedVariableFact],
    seen: &mut BTreeSet<(usize, usize, String)>,
    candidates: &mut Vec<OmenaQueryStyleHoverCandidateV0>,
) {
    for fact in variable_facts {
        let kind = match fact.kind {
            ParsedVariableFactKind::CustomPropertyDeclaration => "customPropertyDeclaration",
            ParsedVariableFactKind::CustomPropertyReference => "customPropertyReference",
            _ => continue,
        };
        let start: u32 = fact.range.start().into();
        let end: u32 = fact.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        let Some(property_key) = fact.property_key.clone() else {
            continue;
        };
        let Some(name) = fact.name.as_custom_property().cloned() else {
            continue;
        };
        if seen.insert((
            byte_span.start,
            byte_span.end,
            property_key.as_str().to_string(),
        )) {
            candidates.push(OmenaQueryStyleHoverCandidateV0 {
                kind,
                name,
                selector_key: None,
                property_key: Some(property_key),
                range: parser_range_for_byte_span_with_line_index(source, line_index, byte_span),
                source: "omenaParserVariableFacts",
                namespace: None,
            });
        }
    }
}

fn collect_sass_symbol_hover_candidates_from_omena_parser_facts(
    source: &str,
    line_index: &OmenaLineIndexV0,
    symbol_facts: &[omena_parser::ParsedSassSymbolFact],
    seen: &mut BTreeSet<(usize, usize, String)>,
    candidates: &mut Vec<OmenaQueryStyleHoverCandidateV0>,
) {
    for fact in symbol_facts {
        let kind = match fact.kind {
            ParsedSassSymbolFactKind::VariableDeclaration
            | ParsedSassSymbolFactKind::MixinDeclaration
            | ParsedSassSymbolFactKind::FunctionDeclaration => {
                sass_symbol_declaration_candidate_kind(fact.symbol_kind)
            }
            ParsedSassSymbolFactKind::VariableReference
            | ParsedSassSymbolFactKind::MixinInclude
            | ParsedSassSymbolFactKind::FunctionCall => {
                sass_symbol_reference_candidate_kind(fact.symbol_kind, fact.role)
            }
        };
        let start: u32 = fact.range.start().into();
        let end: u32 = fact.range.end().into();
        let byte_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        if seen.insert((
            byte_span.start,
            byte_span.end,
            format!(
                "{}:{}:{}",
                fact.symbol_kind,
                fact.namespace.as_deref().unwrap_or_default(),
                fact.name
            ),
        )) {
            candidates.push(OmenaQueryStyleHoverCandidateV0 {
                kind,
                name: AuthoredPropertyTextV0::new(fact.name.clone()),
                selector_key: None,
                property_key: None,
                range: parser_range_for_byte_span_with_line_index(source, line_index, byte_span),
                source: "omenaParserSassSymbolFacts",
                namespace: fact.namespace.clone(),
            });
        }
    }
}

fn collect_sass_partial_evaluator_selector_candidates_from_omena_parser_facts(
    source: &str,
    line_index: &OmenaLineIndexV0,
    includes: &[ParsedSassIncludeFact],
    seen: &mut BTreeSet<(usize, usize, String)>,
    candidates: &mut Vec<OmenaQueryStyleHoverCandidateV0>,
) {
    for include in includes {
        let start: u32 = include.range.start().into();
        let end: u32 = include.range.end().into();
        let range_span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        for selector_name in infer_sass_include_generated_selector_names(&include.params) {
            if seen.insert((range_span.start, range_span.end, selector_name.clone())) {
                candidates.push(OmenaQueryStyleHoverCandidateV0 {
                    kind: "selector",
                    name: AuthoredPropertyTextV0::new(selector_name.clone()),
                    selector_key: Some(ClassNameV0::new(selector_name).canonical_key()),
                    property_key: None,
                    range: parser_range_for_byte_span_with_line_index(
                        source, line_index, range_span,
                    ),
                    source: "sassPartialEvaluatorGeneratedSelectors",
                    namespace: None,
                });
            }
        }
    }
}

fn infer_sass_include_generated_selector_names(params: &str) -> Vec<String> {
    let Some(prefix) = sass_named_argument_string_value(params, "prefix") else {
        return Vec::new();
    };
    if prefix.is_empty() || !prefix.chars().all(is_css_name_continue) {
        return Vec::new();
    }
    let mut selectors = sass_first_map_string_keys(params)
        .into_iter()
        .filter(|key| !key.is_empty() && key.chars().all(is_css_name_continue))
        .map(|key| format!("{prefix}-{key}"))
        .collect::<Vec<_>>();
    selectors.sort();
    selectors.dedup();
    selectors
}

fn sass_named_argument_string_value(params: &str, name: &str) -> Option<String> {
    let needle = format!("${name}");
    let mut cursor = 0usize;
    while let Some(relative_match) = params[cursor..].find(needle.as_str()) {
        let name_start = cursor + relative_match;
        let name_end = name_start + needle.len();
        if !sass_identifier_boundary(params, name_start, name_end) {
            cursor = name_end;
            continue;
        }
        let colon_offset = skip_ascii_whitespace(params, name_end);
        if params.as_bytes().get(colon_offset) != Some(&b':') {
            cursor = name_end;
            continue;
        }
        let value_start = skip_ascii_whitespace(params, colon_offset + 1);
        return sass_string_literal_value(params, value_start).map(|(value, _)| value);
    }
    None
}

fn sass_first_map_string_keys(params: &str) -> Vec<String> {
    let mut cursor = 0usize;
    while cursor < params.len() {
        let Some(open_relative) = params[cursor..].find('(') else {
            break;
        };
        let open = cursor + open_relative;
        let Some(close) = matching_style_block_end(params, open, b'(', b')') else {
            break;
        };
        let keys = sass_map_string_keys(params, open + 1, close);
        if !keys.is_empty() {
            return keys;
        }
        cursor = open + 1;
    }
    Vec::new()
}

fn sass_map_string_keys(params: &str, start: usize, end: usize) -> Vec<String> {
    split_top_level_style_segments(params, start, end, b',')
        .into_iter()
        .filter_map(|(entry_start, entry_end)| {
            let key_start = skip_ascii_whitespace(params, entry_start);
            let (key, key_end) = sass_string_literal_value(params, key_start)?;
            let colon_offset = skip_ascii_whitespace(params, key_end);
            (colon_offset < entry_end && params.as_bytes().get(colon_offset) == Some(&b':'))
                .then_some(key)
        })
        .collect()
}

fn sass_string_literal_value(source: &str, quote_offset: usize) -> Option<(String, usize)> {
    let quote = source.as_bytes().get(quote_offset).copied()?;
    if !matches!(quote, b'\'' | b'"') {
        return None;
    }
    let literal_end = skip_style_string_literal(source, quote_offset, source.len())?;
    let value_end = literal_end.saturating_sub(1);
    source
        .get(quote_offset + 1..value_end)
        .map(|value| (value.to_string(), literal_end))
}

fn sass_identifier_boundary(source: &str, start: usize, end: usize) -> bool {
    let before = source
        .get(..start)
        .and_then(|prefix| prefix.chars().next_back())
        .is_none_or(|ch| !is_ascii_word_continue(ch) && ch != '$');
    let after = source
        .get(end..)
        .and_then(|suffix| suffix.chars().next())
        .is_none_or(|ch| !is_ascii_word_continue(ch));
    before && after
}

fn sass_symbol_declaration_candidate_kind(symbol_kind: &str) -> &'static str {
    match symbol_kind {
        "variable" => "sassVariableDeclaration",
        "mixin" => "sassMixinDeclaration",
        "function" => "sassFunctionDeclaration",
        _ => "sassSymbolDeclaration",
    }
}

fn is_sass_symbol_candidate_kind(kind: &str) -> bool {
    sass_symbol_kind_from_candidate_kind(kind).is_some()
}

fn is_sass_symbol_declaration_kind(kind: &str) -> bool {
    matches!(
        kind,
        "sassVariableDeclaration"
            | "sassMixinDeclaration"
            | "sassFunctionDeclaration"
            | "sassSymbolDeclaration"
    )
}

fn sass_symbol_kind_from_candidate_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "sassVariableDeclaration" | "sassVariableReference" => Some("variable"),
        "sassMixinDeclaration" | "sassMixinInclude" | "sassMixinReference" => Some("mixin"),
        "sassFunctionDeclaration" | "sassFunctionCall" | "sassFunctionReference" => {
            Some("function")
        }
        "sassSymbolDeclaration" | "sassSymbolReference" => Some("symbol"),
        _ => None,
    }
}

fn sass_symbol_reference_candidate_kind(symbol_kind: &str, role: &str) -> &'static str {
    match (symbol_kind, role) {
        ("variable", _) => "sassVariableReference",
        ("mixin", "include") => "sassMixinInclude",
        ("function", "call") => "sassFunctionCall",
        ("mixin", _) => "sassMixinReference",
        ("function", _) => "sassFunctionReference",
        _ => "sassSymbolReference",
    }
}

fn sass_variable_declaration_at_position(
    document: &omena_parser::ParsedStyleDocumentV0,
    position: ParserPositionV0,
) -> Option<String> {
    let offset = byte_offset_for_parser_position(document.text(), position)?;
    document
        .facts()
        .variables
        .iter()
        .find(|fact| {
            fact.kind == omena_parser::ParsedVariableFactKind::ScssDeclaration
                && (usize::from(fact.range.start())..=usize::from(fact.range.end()))
                    .contains(&offset)
        })
        .and_then(|fact| fact.value_repr.as_deref())
        .map(str::to_owned)
}

fn sass_callable_definition_render_parts(
    source: &str,
    position: ParserPositionV0,
) -> Option<(String, String)> {
    let line_start = byte_offset_for_parser_position(
        source,
        ParserPositionV0 {
            line: position.line,
            character: 0,
        },
    )?;
    let open_brace = source[line_start..].find('{')? + line_start;
    let close_brace = matching_style_block_end(source, open_brace, b'{', b'}')?;
    let signature = source[line_start..open_brace].trim().to_string();
    let body = source[open_brace + 1..close_brace].trim();
    if signature.is_empty() || body.is_empty() {
        return None;
    }
    Some((
        signature,
        trim_hover_snippet(dedent_hover_body(body).as_str()),
    ))
}

/// A block body is extracted mid-source, so `trim` strips the FIRST line's
/// indentation while continuation lines keep the source's: the hover then
/// renders line one flush left and everything after it indented. Re-align
/// by removing the continuation lines' common leading whitespace; relative
/// indentation (nested rules) survives.
fn dedent_hover_body(body: &str) -> String {
    fn leading_whitespace_bytes(line: &str) -> usize {
        line.len() - line.trim_start().len()
    }
    let common = body
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(leading_whitespace_bytes)
        .min()
        .unwrap_or(0);
    if common == 0 {
        return body.to_string();
    }
    let mut lines = body.lines();
    let mut dedented = lines.next().unwrap_or_default().to_string();
    for line in lines {
        dedented.push('\n');
        let mut stripped = 0usize;
        for (offset, character) in line.char_indices() {
            if stripped >= common || !character.is_whitespace() {
                dedented.push_str(&line[offset..]);
                break;
            }
            stripped += character.len_utf8();
        }
    }
    dedented
}

fn rule_snippet_around_position(source: &str, position: ParserPositionV0) -> Option<String> {
    let line_start = byte_offset_for_parser_position(
        source,
        ParserPositionV0 {
            line: position.line,
            character: 0,
        },
    )?;
    let open_brace = source[line_start..].find('{')? + line_start;
    let mut depth = 0usize;
    let mut cursor = open_brace;
    while cursor < source.len() {
        match source.as_bytes().get(cursor).copied()? {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let snippet = source[line_start..=cursor].trim();
                    return Some(trim_hover_snippet(snippet));
                }
            }
            _ => {}
        }
        cursor = advance_style_scan_cursor(source, cursor, source.len());
    }
    None
}

fn line_snippet_at_position(source: &str, position: ParserPositionV0) -> Option<String> {
    let line_start = byte_offset_for_parser_position(
        source,
        ParserPositionV0 {
            line: position.line,
            character: 0,
        },
    )?;
    let line_end = source[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(source.len());
    Some(source[line_start..line_end].trim().to_string())
}

fn style_completion_context_at_position(
    source: &str,
    position: ParserPositionV0,
) -> Option<(&'static str, Option<String>)> {
    let cursor = byte_offset_for_parser_position(source, position)?;
    let line_start = byte_offset_for_parser_position(
        source,
        ParserPositionV0 {
            line: position.line,
            character: 0,
        },
    )?;
    let line_prefix = source.get(line_start..cursor)?;
    if let Some(var_start) = line_prefix.rfind("var(") {
        let var_prefix = &line_prefix[var_start + "var(".len()..];
        if !var_prefix.contains(')') {
            let prefix = var_prefix
                .rsplit(|ch: char| ch == ',' || ch.is_ascii_whitespace())
                .next()
                .unwrap_or_default();
            let prefix = (!prefix.is_empty()).then(|| prefix.to_string());
            return Some(("styleCustomPropertyReference", prefix));
        }
    }
    if let Some(prefix) = sass_variable_completion_prefix(line_prefix) {
        return Some(("sassVariableReference", Some(prefix)));
    }
    if let Some(prefix) = sass_mixin_completion_prefix(line_prefix) {
        return Some(("sassMixinReference", prefix));
    }
    if let Some(prefix) = sass_member_completion_prefix(line_prefix) {
        return Some(("sassMemberReference", Some(prefix)));
    }

    Some(("styleDocument", None))
}

fn sass_variable_completion_prefix(line_prefix: &str) -> Option<String> {
    let token = sass_completion_trailing_token(line_prefix)?;
    let dollar_offset = token.rfind('$')?;
    let suffix = token.get(dollar_offset + 1..)?;
    if !suffix.chars().all(is_sass_completion_identifier_continue) {
        return None;
    }
    let prefix = token.get(..)?;
    (!prefix.is_empty()).then(|| prefix.to_string())
}

fn sass_mixin_completion_prefix(line_prefix: &str) -> Option<Option<String>> {
    let include_offset = line_prefix.rfind("@include")?;
    let after_include = line_prefix.get(include_offset + "@include".len()..)?;
    if after_include.contains(';') || after_include.contains('{') || after_include.contains('}') {
        return None;
    }
    let token = sass_completion_trailing_token(after_include.trim_start())?;
    if token.contains('$') || !token.chars().all(is_sass_completion_member_continue) {
        return None;
    }
    Some((!token.is_empty()).then(|| token.to_string()))
}

fn sass_member_completion_prefix(line_prefix: &str) -> Option<String> {
    let token = sass_completion_trailing_token(line_prefix)?;
    if token.starts_with('.') || token.contains('$') || !token.contains('.') {
        return None;
    }
    if !token.chars().all(is_sass_completion_member_continue) {
        return None;
    }
    let (namespace, _) = token.split_once('.')?;
    (!namespace.is_empty()).then(|| token.to_string())
}

fn sass_completion_trailing_token(text: &str) -> Option<&str> {
    text.rsplit(|ch: char| {
        ch.is_ascii_whitespace()
            || matches!(ch, ':' | ';' | '{' | '}' | '(' | ')' | ',' | '[' | ']')
    })
    .next()
    .filter(|token| !token.is_empty())
}

fn is_sass_completion_identifier_continue(ch: char) -> bool {
    is_ascii_word_continue(ch)
}

fn is_sass_completion_member_continue(ch: char) -> bool {
    is_ascii_word_continue(ch) || ch == '.' || ch == '$'
}

fn trim_hover_snippet(snippet: &str) -> String {
    const MAX_SNIPPET_LEN: usize = 1200;
    if snippet.len() <= MAX_SNIPPET_LEN {
        return snippet.to_string();
    }
    let end = char_boundary_floor(snippet, MAX_SNIPPET_LEN);
    format!("{}...", snippet[..end].trim_end())
}

pub(crate) fn parser_range_for_byte_span(source: &str, span: ParserByteSpanV0) -> ParserRangeV0 {
    let line_index = omena_query_line_index(source);
    parser_range_for_byte_span_with_line_index(source, &line_index, span)
}

pub(crate) fn parser_range_for_byte_span_with_line_index(
    source: &str,
    line_index: &OmenaLineIndexV0,
    span: ParserByteSpanV0,
) -> ParserRangeV0 {
    ParserRangeV0 {
        start: parser_position_for_byte_offset_with_line_index(source, line_index, span.start),
        end: parser_position_for_byte_offset_with_line_index(source, line_index, span.end),
    }
}

fn push_omena_query_ready_surface(ready_surfaces: &mut Vec<&'static str>, surface: &'static str) {
    if !ready_surfaces.contains(&surface) {
        ready_surfaces.push(surface);
    }
}

fn end_of_source_range(source: &str) -> ParserRangeV0 {
    let position = parser_position_for_byte_offset(source, source.len());
    ParserRangeV0 {
        start: position,
        end: position,
    }
}

fn end_of_source_range_with_line_index(
    source: &str,
    line_index: &OmenaLineIndexV0,
) -> ParserRangeV0 {
    let position =
        parser_position_for_byte_offset_with_line_index(source, line_index, source.len());
    ParserRangeV0 {
        start: position,
        end: position,
    }
}

fn parser_position_for_byte_offset(source: &str, offset: usize) -> ParserPositionV0 {
    let line_index = omena_query_line_index(source);
    parser_position_for_byte_offset_with_line_index(source, &line_index, offset)
}

fn parser_position_for_byte_offset_with_line_index(
    source: &str,
    line_index: &OmenaLineIndexV0,
    offset: usize,
) -> ParserPositionV0 {
    let (line, character) = line_index.position_for_byte_offset(source, offset);
    #[cfg(test)]
    LINE_INDEX_SOURCE_SCAN_STEPS.with(|steps| {
        steps.set(steps.get().saturating_add(character));
    });
    ParserPositionV0 { line, character }
}

fn byte_offset_for_parser_position(source: &str, position: ParserPositionV0) -> Option<usize> {
    let line_index = omena_query_line_index(source);
    byte_offset_for_parser_position_with_line_index(source, &line_index, position)
}

fn byte_offset_for_parser_position_with_line_index(
    source: &str,
    line_index: &OmenaLineIndexV0,
    position: ParserPositionV0,
) -> Option<usize> {
    let offset = line_index.byte_offset_for_position(source, position.line, position.character);
    #[cfg(test)]
    LINE_INDEX_SOURCE_SCAN_STEPS.with(|steps| {
        steps.set(steps.get().saturating_add(position.character));
    });
    offset
}

pub(crate) fn omena_query_line_index(source: &str) -> OmenaLineIndexV0 {
    #[cfg(test)]
    LINE_INDEX_BUILD_COUNT.with(|count| {
        count.set(count.get().saturating_add(1));
    });
    OmenaLineIndexV0::new(source)
}

#[cfg(test)]
mod line_index_measurement_tests {
    use std::hint::black_box;

    use super::*;

    fn fixed_width_hover_source(total_slots: usize, active_slots: usize) -> String {
        (0..total_slots)
            .map(|index| {
                let segment = if index < active_slots {
                    format!(".c{index:04}{{color:red}}")
                } else {
                    format!("/* slot {index:04} off */")
                };
                format!("{segment:<22}\n")
            })
            .collect()
    }

    #[test]
    fn hover_candidate_line_index_source_scan_steps_do_not_scale_with_candidate_count()
    -> Result<(), String> {
        let mut observed_steps = Vec::new();
        for active_slots in [1usize, 16, 64] {
            let source = fixed_width_hover_source(64, active_slots);
            LINE_INDEX_SOURCE_SCAN_STEPS.set(0);
            LINE_INDEX_BUILD_COUNT.set(0);
            let summary =
                summarize_omena_query_style_hover_candidates("fixture.module.css", &source)
                    .ok_or_else(|| "CSS hover facts must be available".to_string())?;
            assert_eq!(summary.candidates.len(), active_slots);
            assert_eq!(LINE_INDEX_BUILD_COUNT.get(), 1);
            observed_steps.push(LINE_INDEX_SOURCE_SCAN_STEPS.get());
        }
        assert_eq!(observed_steps, vec![7, 112, 448]);
        Ok(())
    }

    #[test]
    fn missing_selector_diagnostics_share_one_target_line_index() {
        let target_style_source = ".root {\n  color: red;\n}\n";
        let candidates = (0..1_500)
            .map(
                |index| OmenaQuerySourceMissingSelectorDiagnosticCandidateV0 {
                    target_style_uri: "file:///workspace/App.module.css".to_string(),
                    target_style_source: target_style_source.to_string(),
                    selector_name: format!("missing-{index}"),
                    source_reference_range: ParserRangeV0 {
                        start: ParserPositionV0 {
                            line: index,
                            character: 0,
                        },
                        end: ParserPositionV0 {
                            line: index,
                            character: 1,
                        },
                    },
                },
            )
            .collect::<Vec<_>>();
        let mut expected = vec![summarize_omena_query_missing_selector_diagnostic(
            candidates[0].target_style_uri.as_str(),
            candidates[0].target_style_source.as_str(),
            candidates[0].selector_name.as_str(),
            candidates[0].source_reference_range,
        )];
        apply_omena_query_checker_product_gate_to_source_diagnostics(&mut expected);

        LINE_INDEX_BUILD_COUNT.set(0);
        let diagnostics = summarize_omena_query_source_diagnostics_for_file(
            "file:///workspace/App.tsx",
            candidates.as_slice(),
        );
        assert_eq!(diagnostics.diagnostic_count, candidates.len());
        assert_eq!(diagnostics.diagnostics[0], expected[0]);
        assert_eq!(LINE_INDEX_BUILD_COUNT.get(), 1);
    }

    #[test]
    fn selector_branch_scope_reuses_a_caller_supplied_line_index() {
        let source = ".target { color: red; }\n";
        LINE_INDEX_BUILD_COUNT.set(0);
        let line_index = omena_query_line_index(source);
        for _ in 0..1_500 {
            let branch_scope = selector_hover_branch_scope_at_position(
                source,
                Some(&line_index),
                "target",
                ParserPositionV0 {
                    line: 0,
                    character: 1,
                },
            );
            assert!(branch_scope.is_some());
        }
        assert_eq!(LINE_INDEX_BUILD_COUNT.get(), 1);
    }

    #[test]
    #[ignore = "wall-clock evidence is collected explicitly in release mode"]
    fn reports_the_large_hover_candidate_line_index_measurement() -> Result<(), String> {
        let source = fixed_width_hover_source(4_609, 4_609);
        assert!((105_900..=106_100).contains(&source.len()));
        LINE_INDEX_SOURCE_SCAN_STEPS.set(0);
        LINE_INDEX_BUILD_COUNT.set(0);
        let started = std::time::Instant::now();
        let summary = summarize_omena_query_style_hover_candidates("large.module.css", &source)
            .ok_or_else(|| "CSS hover facts must be available".to_string())?;
        let elapsed = started.elapsed();
        let source_scan_steps = LINE_INDEX_SOURCE_SCAN_STEPS.get();
        assert_eq!(summary.candidates.len(), 4_609);
        assert_eq!(LINE_INDEX_BUILD_COUNT.get(), 1);
        assert_eq!(source_scan_steps, summary.candidates.len() * 7);
        println!(
            "{{\"sourceBytes\":{},\"candidateCount\":{},\"lineIndexBuildCount\":{},\"lineIndexSourceScanSteps\":{},\"elapsedMicros\":{}}}",
            source.len(),
            summary.candidates.len(),
            LINE_INDEX_BUILD_COUNT.get(),
            source_scan_steps,
            elapsed.as_micros()
        );
        Ok(())
    }

    #[test]
    #[ignore = "wall-clock pickup comparison is collected explicitly in release mode"]
    fn reports_pickup_scanner_and_shared_index_pass_measurement() -> Result<(), String> {
        let source = fixed_width_hover_source(4_609, 4_609);
        assert_eq!(source.len(), 106_007);

        let shared = summarize_omena_query_style_hover_candidates("large.module.css", &source)
            .ok_or_else(|| "CSS hover facts must be available".to_string())?;
        let pickup =
            summarize_selector_hover_candidates_with_pickup_scanner("large.module.css", &source)?;
        assert_eq!(pickup, shared);

        let mut shared_samples = Vec::new();
        let mut pickup_samples = Vec::new();
        for _ in 0..3 {
            let started = std::time::Instant::now();
            black_box(summarize_omena_query_style_hover_candidates(
                "large.module.css",
                black_box(&source),
            ));
            shared_samples.push(started.elapsed().as_micros());

            let started = std::time::Instant::now();
            black_box(summarize_selector_hover_candidates_with_pickup_scanner(
                "large.module.css",
                black_box(&source),
            )?);
            pickup_samples.push(started.elapsed().as_micros());
        }
        shared_samples.sort_unstable();
        pickup_samples.sort_unstable();
        let shared_p50 = shared_samples[shared_samples.len() / 2];
        let pickup_p50 = pickup_samples[pickup_samples.len() / 2];
        assert!(
            pickup_p50 > shared_p50.saturating_mul(10),
            "the pickup scanner comparison must retain a decisive signal"
        );
        println!(
            "{{\"sourceBytes\":{},\"candidateCount\":{},\"pickupRecipe\":\"fresh offset-bounded char scan for both endpoints of every selector candidate\",\"pickupSamplesMicros\":{:?},\"pickupP50Micros\":{},\"sharedPassSamplesMicros\":{:?},\"sharedPassP50Micros\":{},\"speedupMilli\":{}}}",
            source.len(),
            shared.candidates.len(),
            pickup_samples,
            pickup_p50,
            shared_samples,
            shared_p50,
            pickup_p50.saturating_mul(1_000) / shared_p50.max(1)
        );
        Ok(())
    }

    fn summarize_selector_hover_candidates_with_pickup_scanner(
        style_path: &str,
        style_source: &str,
    ) -> Result<OmenaQueryStyleHoverCandidatesV0, String> {
        let dialect = omena_parser_dialect_for_style_path(style_path);
        let facts = collect_omena_query_omena_parser_style_facts_raw(style_source, dialect);
        if !facts.variables.is_empty()
            || !facts.sass_symbols.is_empty()
            || !facts.sass_includes.is_empty()
        {
            return Err("pickup comparison fixture must contain selector facts only".to_string());
        }
        let mut seen = BTreeSet::new();
        let mut candidates = Vec::new();
        for fact in facts.selectors {
            if fact.kind != ParsedSelectorFactKind::Class {
                continue;
            }
            let byte_span = ParserByteSpanV0 {
                start: u32::from(fact.range.start()) as usize,
                end: u32::from(fact.range.end()) as usize,
            };
            if seen.insert((byte_span.start, byte_span.end, fact.name.clone())) {
                candidates.push(OmenaQueryStyleHoverCandidateV0 {
                    kind: "selector",
                    name: AuthoredPropertyTextV0::new(fact.name.clone()),
                    selector_key: Some(ClassNameV0::new(&fact.name).canonical_key()),
                    property_key: None,
                    range: pickup_parser_range_for_byte_span(style_source, byte_span),
                    source: "omenaParserSelectorFacts",
                    namespace: None,
                });
            }
        }
        candidates.sort();
        Ok(OmenaQueryStyleHoverCandidatesV0 {
            schema_version: "0",
            product: "omena-query.style-hover-candidates",
            language: omena_parser_style_dialect_label(dialect),
            candidates,
        })
    }

    fn pickup_parser_range_for_byte_span(source: &str, span: ParserByteSpanV0) -> ParserRangeV0 {
        ParserRangeV0 {
            start: pickup_parser_position_for_byte_offset(source, span.start),
            end: pickup_parser_position_for_byte_offset(source, span.end),
        }
    }

    fn pickup_parser_position_for_byte_offset(source: &str, offset: usize) -> ParserPositionV0 {
        let clamped_offset = offset.min(source.len());
        let mut line = 0usize;
        let mut character = 0usize;
        for (byte_index, ch) in source.char_indices() {
            if byte_index >= clamped_offset {
                break;
            }
            if ch == '\n' {
                line += 1;
                character = 0;
            } else {
                character += ch.len_utf16();
            }
        }
        ParserPositionV0 { line, character }
    }
}

fn skip_ascii_whitespace(source: &str, mut offset: usize) -> usize {
    while source
        .as_bytes()
        .get(offset)
        .is_some_and(u8::is_ascii_whitespace)
    {
        offset += 1;
    }
    offset
}

fn matching_style_block_end(
    source: &str,
    open_offset: usize,
    open: u8,
    close: u8,
) -> Option<usize> {
    if source.as_bytes().get(open_offset) != Some(&open) {
        return None;
    }
    let mut cursor = advance_style_scan_cursor(source, open_offset, source.len());
    let mut depth = 1usize;
    while cursor < source.len() {
        match source.as_bytes().get(cursor).copied()? {
            b'\'' | b'"' | b'`' => {
                cursor = skip_style_string_literal(source, cursor, source.len())?;
            }
            byte if byte == open => {
                depth += 1;
                cursor = advance_style_scan_cursor(source, cursor, source.len());
            }
            byte if byte == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(cursor);
                }
                cursor = advance_style_scan_cursor(source, cursor, source.len());
            }
            _ => cursor = advance_style_scan_cursor(source, cursor, source.len()),
        }
    }
    None
}

fn split_top_level_style_segments(
    source: &str,
    start: usize,
    end: usize,
    delimiter: u8,
) -> Vec<(usize, usize)> {
    let mut segments = Vec::new();
    let end = char_boundary_floor(source, end);
    let mut segment_start = char_boundary_ceil(source, start).min(end);
    let mut cursor = segment_start;
    let mut depth = 0usize;
    while cursor < end {
        match source.as_bytes().get(cursor).copied() {
            Some(b'\'' | b'"' | b'`') => {
                cursor = skip_style_string_literal(source, cursor, end).unwrap_or(end);
            }
            Some(b'(' | b'[' | b'{') => {
                depth += 1;
                cursor = advance_style_scan_cursor(source, cursor, end);
            }
            Some(b')' | b']' | b'}') => {
                depth = depth.saturating_sub(1);
                cursor = advance_style_scan_cursor(source, cursor, end);
            }
            Some(byte) if byte == delimiter && depth == 0 => {
                segments.push((segment_start, cursor));
                cursor = advance_style_scan_cursor(source, cursor, end);
                segment_start = cursor;
            }
            Some(_) => cursor = advance_style_scan_cursor(source, cursor, end),
            None => break,
        }
    }
    if segment_start <= end {
        segments.push((segment_start, end));
    }
    segments
}

fn skip_style_string_literal(source: &str, quote_offset: usize, limit: usize) -> Option<usize> {
    let quote = source.as_bytes().get(quote_offset).copied()?;
    let limit = char_boundary_floor(source, limit);
    let mut cursor = quote_offset + 1;
    while cursor < limit {
        let byte = source.as_bytes().get(cursor).copied()?;
        if byte == b'\\' {
            cursor = advance_style_escaped_char(source, cursor, limit);
            continue;
        }
        if byte == quote {
            return Some(cursor + 1);
        }
        cursor = advance_style_scan_cursor(source, cursor, limit);
    }
    None
}

fn advance_style_escaped_char(source: &str, slash_offset: usize, limit: usize) -> usize {
    let after_slash = advance_style_scan_cursor(source, slash_offset, limit);
    advance_style_scan_cursor(source, after_slash, limit)
}

fn advance_style_scan_cursor(source: &str, cursor: usize, limit: usize) -> usize {
    let cursor = char_boundary_ceil(source, cursor);
    let limit = char_boundary_floor(source, limit);
    if cursor >= limit {
        return limit;
    }
    char_boundary_ceil(source, cursor + 1).min(limit)
}

fn char_boundary_floor(source: &str, index: usize) -> usize {
    let mut index = index.min(source.len());
    while index > 0 && !source.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn char_boundary_ceil(source: &str, index: usize) -> usize {
    let mut index = index.min(source.len());
    while index < source.len() && !source.is_char_boundary(index) {
        index += 1;
    }
    index
}

fn is_sass_builtin_module_source(source: &str) -> bool {
    source.starts_with("sass:")
}

fn format_query_sass_symbol_label(symbol_kind: &str, name: &str) -> String {
    match symbol_kind {
        "variable" => format!("Sass variable '${name}'"),
        "mixin" => format!("Sass mixin '@mixin {name}'"),
        "function" => format!("Sass function '{name}()'"),
        _ => format!("Sass symbol '{name}'"),
    }
}

#[cfg(test)]
mod runtime_index_tests {
    use super::*;

    #[test]
    fn semantic_runtime_index_from_query_facts_matches_source_parser() {
        let style_path = "/workspace/src/App.module.scss";
        let style_source = r#"
@keyframes fade { to { opacity: 1; } }
.card {
  --brand: red;
  color: var(--brand);
  animation: fade 1s;
}
"#;
        let facts = summarize_omena_query_omena_parser_style_facts(
            style_source,
            omena_parser_dialect_for_style_path(style_path),
        );

        assert_eq!(
            semantic_runtime_index_from_query_style_facts(style_path, &facts),
            omena_semantic::summarize_style_runtime_index_facts_from_source(
                style_path,
                style_source,
            ),
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub use transform::synthetic_usage_fixture;
