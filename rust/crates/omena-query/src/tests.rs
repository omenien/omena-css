#[cfg(feature = "transform-catalog-trace")]
use super::execute_omena_query_transform_passes_from_source_with_transform_catalog_trace;

pub(crate) fn rendered_authored(property: &omena_syntax::ident::AuthoredPropertyTextV0) -> String {
    let mut text = String::new();
    let _ = omena_syntax::ident::render_authored(property, &mut text);
    text
}

fn authored_custom_matches(
    property: &omena_syntax::ident::AuthoredPropertyTextV0,
    expected: &str,
) -> bool {
    property.to_custom_key()
        == omena_syntax::ident::AuthoredPropertyTextV0::new(expected).to_custom_key()
}

#[cfg(feature = "transform-catalog-trace")]
#[deprecated(
    since = "0.4.0",
    note = "legacy query transform wire fixture owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
const COMPATIBILITY_TRANSFORM_EXECUTION_EXPECTED_WIRE_V0: &str = r#"{"product":"omena-query.transform-execute-lawvere-trace","productScope":"explicitOptInLawvereTraceProductLane","readySurfaces":["queryTransformExecutionHandoff","lawvereModelTrace","lawvereParallelPlanTrace","lawvereDifferentialReorderabilityCertificate"],"traceFeatureGate":"lawvere-saturation","traceTheoryVersion":"lawvere-css-transform-catalog-v0","traceClusterFeatureGate":"lawvere-saturation","traceClusterTheoryVersion":"lawvere-css-transform-catalog-v0","planFeatureGate":"lawvere-saturation","planClusterFeatureGate":"lawvere-saturation","planClusterTheoryVersion":"lawvere-css-transform-catalog-v0","certificateFeatureGate":"lawvere-saturation","certificateTheoryVersion":"lawvere-css-transform-catalog-v0","witnessFeatureGate":"lawvere-saturation","witnessTheoryVersion":"lawvere-css-transform-catalog-v0"}"#;

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "legacy query transform wire fixture adapter owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn compatibility_transform_execution_serialized_projection_v0(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
) -> Result<String, serde_json::Error> {
    let summary = super::execute_omena_query_transform_passes_from_source_with_lawvere_trace(
        style_path,
        style_source,
        requested_pass_ids,
    );
    let trace = &summary.lawvere_trace;
    serde_json::to_string(&serde_json::json!({
        "product": summary.product,
        "productScope": summary.product_scope,
        "readySurfaces": summary.ready_surfaces,
        "traceFeatureGate": trace.feature_gate,
        "traceTheoryVersion": trace.theory_version,
        "traceClusterFeatureGate": trace.rank_clusters[0].feature_gate,
        "traceClusterTheoryVersion": trace.rank_clusters[0].theory_version,
        "planFeatureGate": summary.parallel_plan.feature_gate,
        "planClusterFeatureGate": summary.parallel_plan.rank_clusters[0].feature_gate,
        "planClusterTheoryVersion": summary.parallel_plan.rank_clusters[0].theory_version,
        "certificateFeatureGate": summary.reorderability_certificates[0].feature_gate,
        "certificateTheoryVersion": summary.reorderability_certificates[0].theory_version,
        "witnessFeatureGate": summary.differential_witnesses[0].feature_gate,
        "witnessTheoryVersion": summary.differential_witnesses[0].theory_version,
    }))
}

use std::collections::BTreeSet;

use super::{
    EngineInputV2, IncrementalGraphInputV0, IncrementalNodeInputV0, IncrementalRevisionV0,
    OmenaIncrementalDatabaseV0, OmenaQueryAnalysisResultV0, OmenaQueryCanonicalFormInput,
    OmenaQueryExpressionDomainFlowRuntimeV0, OmenaQueryStylePackageManifestV0, ParserPositionV0,
    SelectorProjectionCertaintyV0, StyleAnalysisInputV2, StyleDocumentV2,
    attach_omena_query_consumer_build_bundle_summary,
    attach_omena_query_consumer_build_source_map_v3,
    attach_omena_query_consumer_build_source_map_v3_with_sources,
    execute_omena_query_consumer_build_style_source,
    execute_omena_query_consumer_build_style_source_with_context_and_options,
    execute_omena_query_consumer_build_style_source_with_engine_input_context,
    execute_omena_query_consumer_build_style_sources,
    execute_omena_query_consumer_build_style_sources_with_context,
    execute_omena_query_consumer_build_style_sources_with_context_and_resolution_inputs,
    execute_omena_query_transform_passes_from_source, list_omena_query_transform_pass_summaries,
    snapshot_from_graph_input, summarize_omena_query_analyzed_graph,
    summarize_omena_query_boundary, summarize_omena_query_canonical_form,
    summarize_omena_query_custom_property_annotations,
    summarize_omena_query_custom_property_occurrence_index,
    summarize_omena_query_design_system_minimum_description,
    summarize_omena_query_expression_domain_call_site_flow_analysis,
    summarize_omena_query_expression_domain_control_flow_analysis,
    summarize_omena_query_expression_domain_flow_analysis,
    summarize_omena_query_expression_domain_incremental_flow_analysis,
    summarize_omena_query_expression_domain_incremental_flow_analysis_result,
    summarize_omena_query_expression_domain_provenance_explanations,
    summarize_omena_query_expression_domain_reduced_product_iteration,
    summarize_omena_query_expression_domain_selector_projection_with_precision,
    summarize_omena_query_expression_semantics_query_fragments, summarize_omena_query_fast_facts,
    summarize_omena_query_fragment_bundle,
    summarize_omena_query_omena_parser_css_modules_intermediate,
    summarize_omena_query_omena_parser_lex, summarize_omena_query_omena_parser_style_facts,
    summarize_omena_query_sass_module_source_edges,
    summarize_omena_query_selector_usage_query_fragments,
    summarize_omena_query_source_resolution_query_fragments, summarize_omena_query_style_document,
    summarize_omena_query_style_edit_distance,
    summarize_omena_query_style_edit_distance_cascade_margin_bridge,
    summarize_omena_query_transform_context_from_engine_input,
    summarize_omena_query_transform_context_from_sources,
    summarize_omena_query_transform_context_from_sources_with_resolution_inputs,
    summarize_omena_query_transform_plan_from_source,
    summarize_omena_query_transform_plan_from_target_query,
};
use crate::{
    ModelClassV0, OmenaQueryBuildAdmissionRequirementsV0, OmenaQueryBuildVerificationProfileV0,
    OmenaQueryConsumerBuildOptionsV0, OmenaQueryStyleResolutionInputsV0,
    OmenaQueryStyleSourceInputV0, OmenaQueryTargetFeatureSupportV0,
    OmenaQueryTargetTransformOptionsV0, OmenaQueryTransformClassNameRewriteV0,
    OmenaQueryTransformDesignTokenRouteV0, OmenaQueryTransformExecutionContextV0,
    OmenaQueryTransformPrintMode, OmenaQueryTransformPrintOptionsV0,
    OmenaQueryTransformStrictPolicyReasonV0, OmenaQueryTsconfigPathMappingV0,
    collect_omena_query_style_cascade_narrowing_substrate,
    default_omena_query_transform_print_options, modern_omena_query_target_feature_support,
    read_sass_module_resolution_direct_recompute_count_for_test,
    reset_sass_module_resolution_direct_recompute_count_for_test,
    summarize_omena_query_build_decision_coverage_refusal,
    summarize_omena_query_build_preflight_refusals,
    summarize_omena_query_sass_module_cross_file_resolution_for_workspace,
    summarize_omena_query_style_completion_candidate_documentation_for_workspace_file,
    summarize_omena_query_style_completion_candidate_documentation_for_workspace_file_with_substrate,
    summarize_omena_query_style_completion_for_workspace_file_with_substrate,
    summarize_omena_query_style_hover_render_parts_for_workspace_file,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position_with_substrate,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_with_substrate,
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests,
};

#[test]
fn cascade_section_outcome_identity_uses_standard_property_keys() {
    let outcome = |property: &str| super::OmenaQueryCascadeSectionOutcomeV0 {
        schema_version: "0",
        product: "test",
        selector: ".button".to_string(),
        property: omena_syntax::ident::AuthoredPropertyTextV0::new(property),
        winning_value: "red".to_string(),
    };

    assert_eq!(outcome("COLOR"), outcome(r"C\4f LOR"));
    assert_ne!(outcome("color"), outcome("background"));
}

#[test]
#[allow(deprecated)]
fn cascade_site_outcome_identity_uses_standard_property_keys() {
    let outcome = |property: &str| super::OmenaQueryCascadeSiteOutcomeV0 {
        schema_version: "0",
        product: "test",
        selector: ".button".to_string(),
        property: omena_syntax::ident::AuthoredPropertyTextV0::new(property),
        winning_value: "red".to_string(),
    };

    assert_eq!(outcome("COLOR"), outcome(r"C\4f LOR"));
    assert_ne!(outcome("color"), outcome("background"));
}

#[test]
fn style_document_summary_identity_uses_custom_property_keys() -> Result<(), String> {
    let mut plain = summarize_omena_query_style_document(
        "fixture.css",
        ":root { --foo: red; color: var(--foo); }",
    )
    .ok_or_else(|| "fixture must summarize".to_string())?;
    plain.custom_property_decl_names =
        vec![omena_syntax::ident::AuthoredPropertyTextV0::new("--foo")];
    plain.custom_property_ref_names = plain.custom_property_decl_names.clone();
    let mut escaped = plain.clone();
    escaped.custom_property_decl_names = vec![omena_syntax::ident::AuthoredPropertyTextV0::new(
        r"--f\6f o",
    )];
    escaped.custom_property_ref_names = escaped.custom_property_decl_names.clone();
    assert_eq!(plain, escaped);

    escaped.custom_property_decl_names =
        vec![omena_syntax::ident::AuthoredPropertyTextV0::new("--FOO")];
    escaped.custom_property_ref_names = escaped.custom_property_decl_names.clone();
    assert_ne!(plain, escaped);
    Ok(())
}

#[test]
fn query_parser_style_facts_identity_uses_custom_property_keys() {
    let mut plain = summarize_omena_query_omena_parser_style_facts(
        ":root { --foo: red; color: var(--foo); }",
        omena_parser::StyleDialect::Css,
    );
    let names = vec![omena_syntax::ident::AuthoredPropertyTextV0::new("--foo")];
    plain.custom_property_names = names.clone();
    plain.custom_property_decl_names = names.clone();
    plain.custom_property_ref_names = names;
    let mut escaped = plain.clone();
    let escaped_names = vec![omena_syntax::ident::AuthoredPropertyTextV0::new(
        r"--f\6f o",
    )];
    escaped.custom_property_names = escaped_names.clone();
    escaped.custom_property_decl_names = escaped_names.clone();
    escaped.custom_property_ref_names = escaped_names;
    assert_eq!(plain, escaped);

    let different_names = vec![omena_syntax::ident::AuthoredPropertyTextV0::new("--FOO")];
    escaped.custom_property_names = different_names.clone();
    escaped.custom_property_decl_names = different_names.clone();
    escaped.custom_property_ref_names = different_names;
    assert_ne!(plain, escaped);
}

#[test]
fn runtime_state_scenario_evidence_identity_uses_sealed_property_keys() {
    let evidence = |property: &str| super::OmenaQueryRuntimeStateScenarioEvidenceV0 {
        schema_version: "0",
        product: "test",
        selector: ".button".to_string(),
        selector_class_names: vec!["button".to_string()],
        property_name: omena_syntax::ident::AuthoredPropertyTextV0::new(property),
        scenario_join_kind: "test",
        confidence_tier: "test",
        confidence_tier_within_modeled_environment: "test",
        static_boundary: super::OmenaQueryRuntimeStateStaticBoundaryV0 {
            boundary_kind: "test",
            static_value_assuming_no_runtime_override: true,
            tracks_dom_mutation: false,
            tracks_class_list_mutation: false,
        },
        driver_summaries: Vec::new(),
        scenarios: Vec::new(),
        static_condition_pruning: Vec::new(),
        inline_style_overrides: Vec::new(),
        cascade_layer_topology_incomplete: None,
        guarded_winner_authority: None,
        fragile_guarded_winner_diagnostics: Vec::new(),
    };

    assert_eq!(evidence("COLOR"), evidence(r"C\4f LOR"));
    assert_ne!(evidence("--foo"), evidence("--FOO"));
}

fn property_identity_test_range() -> omena_parser::ParserRangeV0 {
    omena_parser::ParserRangeV0 {
        start: omena_parser::ParserPositionV0 {
            line: 0,
            character: 0,
        },
        end: omena_parser::ParserPositionV0 {
            line: 0,
            character: 1,
        },
    }
}

#[test]
fn inline_style_runtime_override_identity_uses_sealed_property_keys() {
    let override_value = |property: &str| super::OmenaQueryInlineStyleRuntimeOverrideV0 {
        source_path: "App.tsx".to_string(),
        range: property_identity_test_range(),
        property_name: omena_syntax::ident::AuthoredPropertyTextV0::new(property),
        value: Some("red".to_string()),
        cascade_tier: "inline",
        important: false,
        static_value: true,
    };

    assert_eq!(override_value("COLOR"), override_value(r"C\4f LOR"));
    assert_ne!(override_value("--foo"), override_value("--FOO"));
}

#[test]
fn cascade_insight_identity_uses_sealed_property_keys() {
    let insight = |property: &str| super::OmenaQueryCascadeInsightV0 {
        relationship: "overrides",
        selector: ".button".to_string(),
        property: omena_syntax::ident::AuthoredPropertyTextV0::new(property),
        related_selector: Some(".base".to_string()),
        related_property: Some(omena_syntax::ident::AuthoredPropertyTextV0::new(property)),
        source_order: 1,
        related_source_order: Some(0),
    };

    assert_eq!(insight("COLOR"), insight(r"C\4f LOR"));
    assert_ne!(insight("--foo"), insight("--FOO"));
}

#[test]
fn cascade_at_position_identity_uses_sealed_property_keys() {
    let cascade = |property: &str| super::OmenaQueryCascadeAtPositionV0 {
        schema_version: "0",
        product: "test",
        style_path: "fixture.css".to_string(),
        query_position: omena_parser::ParserPositionV0 {
            line: 0,
            character: 0,
        },
        status: "resolved",
        cascade_engine: "test",
        reference_name: Some("--token".to_string()),
        reference_range: Some(property_identity_test_range()),
        winner_declaration_source_order: Some(0),
        winner_declaration_file_path: Some("fixture.css".to_string()),
        winner_declaration_range: Some(property_identity_test_range()),
        winner_context_kind: Some("root"),
        winner_declaration_layer_rank: Some(0),
        winner_declaration_layer_name: None,
        candidate_declaration_count: 1,
        shadowed_declaration_source_orders: Vec::new(),
        referenced_declaration_property: Some(omena_syntax::ident::AuthoredPropertyTextV0::new(
            property,
        )),
        referenced_declaration_value: Some("red".to_string()),
        referenced_declaration_computed_value_status: Some("resolved"),
        referenced_declaration_computed_value: Some("red".to_string()),
        referenced_declaration_invalid_at_computed_value_time: false,
        referenced_declaration_computed_value_indeterminate: false,
        referenced_declaration_computed_value_indeterminate_reason: None,
        referenced_declaration_computed_value_derivation_steps: Vec::new(),
        custom_property_fixed_point_iteration_count: 0,
        custom_property_fixed_point_guaranteed_invalid_count: 0,
        reference_custom_property_fixed_point_status: None,
        reference_custom_property_fixed_point_value: None,
        guarded_math: None,
        refinement_evidence: None,
        categorical_evidence: None,
    };

    assert_eq!(cascade("COLOR"), cascade(r"C\4f LOR"));
    assert_ne!(cascade("--foo"), cascade("--FOO"));
}

#[test]
fn create_custom_property_action_identity_uses_custom_property_keys() {
    let action = |property: &str| super::OmenaQueryCreateCustomPropertyActionV0 {
        uri: "file:///fixture.css".to_string(),
        range: property_identity_test_range(),
        new_text: ":root {}".to_string(),
        property_name: omena_syntax::ident::AuthoredPropertyTextV0::new(property),
        property_key: omena_syntax::ident::AuthoredPropertyTextV0::new(property).to_custom_key(),
    };

    assert_eq!(action("--foo"), action(r"--f\6f o"));
    assert_ne!(action("--foo"), action("--FOO"));
}

#[test]
fn custom_property_occurrence_identity_and_order_use_custom_property_keys() {
    let occurrence = |name: &str| super::OmenaQueryCustomPropertyOccurrenceV0 {
        uri: "file:///fixture.css".to_string(),
        name: omena_syntax::ident::AuthoredPropertyTextV0::new(name),
        range: property_identity_test_range(),
        byte_span: omena_parser::ParserByteSpanV0 { start: 0, end: 1 },
        kind: "declaration",
        has_fallback: false,
        source: "parser",
        property_key: omena_syntax::ident::AuthoredPropertyTextV0::new(name).to_custom_key(),
    };

    let plain = occurrence("--foo");
    let escaped = occurrence(r"--f\6f o");
    assert_eq!(plain, escaped);
    assert_eq!(plain.cmp(&escaped), std::cmp::Ordering::Equal);
    assert_ne!(plain, occurrence("--FOO"));

    let mut occurrences = vec![escaped, plain];
    occurrences.sort();
    occurrences.dedup();
    assert_eq!(occurrences.len(), 1);
}

#[test]
fn strict_consumer_build_surfaces_typed_refusal_while_default_remains_descriptive() {
    let source = ".a { color: red; } .a { background: blue; }";
    let requested_pass_ids = vec!["rule-merging".to_string()];
    let context = OmenaQueryTransformExecutionContextV0::default();
    let strict = execute_omena_query_consumer_build_style_source_with_context_and_options(
        "fixture.css",
        source,
        &requested_pass_ids,
        &context,
        &OmenaQueryConsumerBuildOptionsV0 {
            verification_profile: OmenaQueryBuildVerificationProfileV0::Strict,
            ..OmenaQueryConsumerBuildOptionsV0::default()
        },
    );
    let descriptive =
        execute_omena_query_consumer_build_style_source("fixture.css", source, &requested_pass_ids);

    assert_eq!(strict.execution.output_css, source);
    assert_eq!(strict.execution.strict_policy.refused_count, 1);
    assert_eq!(strict.execution.strict_policy.rolled_back_count, 0);
    assert_eq!(descriptive.execution.strict_policy.refused_count, 0);
    assert_eq!(descriptive.execution.strict_policy.rolled_back_count, 0);
    assert_ne!(descriptive.execution.output_css, source);
}

#[test]
fn strict_consumer_build_reports_unknown_pass_before_execution() {
    let summary = execute_omena_query_consumer_build_style_source_with_context_and_options(
        "fixture.css",
        ".a { color: red; }",
        &["not-a-transform-pass".to_string()],
        &OmenaQueryTransformExecutionContextV0::default(),
        &OmenaQueryConsumerBuildOptionsV0 {
            verification_profile: OmenaQueryBuildVerificationProfileV0::Strict,
            ..OmenaQueryConsumerBuildOptionsV0::default()
        },
    );

    assert_eq!(summary.unknown_pass_ids, vec!["not-a-transform-pass"]);
    assert_eq!(summary.execution.strict_policy.refused_count, 1);
    assert_eq!(
        summary.execution.strict_policy.refusal_reasons[0].pass_id,
        "not-a-transform-pass"
    );
    assert!(summary.execution.decisions.is_empty());
}

#[test]
fn shared_build_admission_reports_preflight_and_coverage_failures() -> Result<(), String> {
    let requirements = OmenaQueryBuildAdmissionRequirementsV0::strict();
    let refusals = summarize_omena_query_build_preflight_refusals(
        &[
            "not-a-transform-pass".to_string(),
            "tree-shake-class".to_string(),
        ],
        false,
        requirements,
    );

    assert_eq!(refusals.len(), 2);
    assert_eq!(
        refusals[0].reasons,
        vec![OmenaQueryTransformStrictPolicyReasonV0::UnknownPass]
    );
    assert_eq!(
        refusals[1].reasons,
        vec![OmenaQueryTransformStrictPolicyReasonV0::ClosedWorldEvidenceUnavailable]
    );
    let coverage = summarize_omena_query_build_decision_coverage_refusal(false, requirements)
        .ok_or_else(|| "incomplete strict execution did not produce a typed refusal".to_string())?;
    assert_eq!(
        coverage.reasons,
        vec![OmenaQueryTransformStrictPolicyReasonV0::DecisionCoverageIncomplete]
    );
    assert!(
        summarize_omena_query_build_preflight_refusals(
            &["not-a-transform-pass".to_string()],
            false,
            OmenaQueryBuildAdmissionRequirementsV0::default(),
        )
        .is_empty()
    );
    Ok(())
}
#[cfg(feature = "salsa-memo")]
use crate::{
    read_committed_style_semantic_graph_compute_count_for_test,
    reset_committed_style_semantic_graph_compute_count_for_test,
};
use omena_cascade::{
    CascadeKey, CascadeLevel, CascadeMarginV0, LayerOrdinal, Specificity, normalized_layer_rank,
};
use omena_evidence_graph::EvidenceAnalysisPrecisionV0;

#[test]
fn custom_property_occurrence_index_preserves_exact_ranges_and_fallback_precision()
-> Result<(), String> {
    let source = concat!(
        "@property --brand { syntax: \"<color>\"; inherits: true; initial-value: red; }\n",
        ":root { --brand: red; }\n",
        ".plain { color: var(--brand); }\n",
        ".fallback { color: var(--brand, blue); }\n",
    );
    let index =
        summarize_omena_query_custom_property_occurrence_index(&[OmenaQueryStyleSourceInputV0 {
            style_path: "tokens.css".to_string(),
            style_source: source.to_string(),
        }]);

    assert_eq!(index.occurrence_count, 4);
    assert_eq!(
        index
            .occurrences
            .iter()
            .filter(|occurrence| occurrence.kind == "customPropertyDeclaration")
            .count(),
        2
    );
    assert_eq!(
        index
            .occurrences
            .iter()
            .filter(|occurrence| occurrence.kind == "customPropertyReference")
            .count(),
        2
    );
    let fallback = index
        .occurrences
        .iter()
        .find(|occurrence| occurrence.has_fallback)
        .ok_or_else(|| "fallback occurrence is missing".to_string())?;
    assert!(authored_custom_matches(&fallback.name, "--brand"));
    assert_eq!(fallback.property_key.as_str(), "--brand");
    assert_eq!(
        source.get(fallback.byte_span.start..fallback.byte_span.end),
        Some("--brand")
    );
    Ok(())
}

#[test]
fn evidence_precision_reuses_the_query_precision_view() {
    let precision = EvidenceAnalysisPrecisionV0::new(
        "omena-query.analysis-precision",
        crate::AnalysisPrecisionV1::from_axes_for_tests(
            crate::ValueDomainPrecisionV1::ClassValueFlow,
            crate::FlowPrecisionV1::Fixture,
            crate::ContextPrecisionV1::Fixture,
            crate::ProviderCompletenessV1::from_unresolved_count(0),
            crate::WorldAssumptionV1::from_closed_world(true),
            crate::RevisionIdentityV1::Current,
        ),
    );

    assert_eq!(
        crate::fact_precision_from_evidence_analysis_precision(&precision),
        omena_query_core::FactPrecision::Heuristic
    );
}

#[test]
fn parse_style_document_typed_v0_returns_generic_parse_tree_contract() {
    let tree = crate::parse_style_document_typed_v0(
        ".card { color: red; }",
        crate::OmenaParserStyleDialect::Css,
    );

    assert_eq!(tree.kind, "Root");
    assert!(tree.children.iter().any(|child| child.kind == "Stylesheet"));
    assert!(serde_json::to_string(&tree).is_ok());
}

fn cascade_narrowing_substrate_corpus() -> Vec<OmenaQueryStyleSourceInputV0> {
    vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "@layer base { .card { color: red; } }\n.card { padding: 4px; }"
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/theme.scss".to_string(),
            style_source: r#"@forward "./tokens";"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: "@use \"./theme\";\n.card { color: blue; }\n@media (min-width: 600px) { .card { color: green; } }"
                .to_string(),
        },
    ]
}

mod cascade_queries;
mod class_site_values;
mod consumer_reachability;
mod consumer_surfaces;
mod cross_file_summary;
mod dynamic_classname;
mod expression_domain;
mod precision_floor_manifest;
mod provider_queries;
mod runtime_contracts;
mod sass_closure_config_golden;
mod sass_closure_worklist_differential;
mod scss_evaluator;
mod source_surfaces;
mod style_diagnostics;
mod style_semantic_graph;
mod stylesheet_evaluation;
mod support;
mod transform_facade;

use support::{
    backend, reduced_product_iteration_input, reduced_product_projection_input, sample_input,
    style_selector,
};

#[test]
fn summarizes_query_boundary_over_producer_fragments() {
    let input = sample_input();
    let summary = summarize_omena_query_boundary(&input);

    assert_eq!(summary.schema_version, "0");
    assert_eq!(summary.product, "omena-query.boundary");
    assert_eq!(summary.query_engine_name, "omena-query");
    assert_eq!(
        summary.schema_version_policy.product,
        "omena-query.schema-version-policy"
    );
    assert_eq!(summary.schema_version_policy.current_version, "0");
    assert_eq!(summary.schema_version_policy.current_version_label, "V0");
    assert_eq!(summary.schema_version_policy.accepted_versions, vec!["0"]);
    assert_eq!(
        summary.schema_version_policy.missing_version_policy,
        "rejectMissingSchemaVersionOnExternalInputs"
    );
    assert_eq!(summary.input_version, "2");
    assert_eq!(
        summary.abstract_value_domain.product,
        "omena-abstract-value.domain"
    );
    assert_eq!(
        summary.selected_query_adapter_capabilities.product,
        "omena-query.selected-query-adapter-capabilities"
    );
    assert_eq!(summary.expression_semantics_query_count, 2);
    assert_eq!(summary.source_resolution_query_count, 2);
    assert_eq!(summary.selector_usage_query_count, 2);
    assert_eq!(summary.total_query_count, 6);
    assert!(
        summary
            .ready_surfaces
            .contains(&"abstractValueProjectionContract")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"abstractValueReducedProductAlgebra")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"polynomialProvenanceDiagnostics")
    );
    let style_completion_decisions = summary
        .style_completion_consumer_decisions
        .iter()
        .map(|decision| (decision.consumer, decision.surface, decision.decision))
        .collect::<BTreeSet<_>>();
    assert_eq!(style_completion_decisions.len(), 5);
    assert!(style_completion_decisions.contains(&(
        "omena-lsp-server",
        "textDocument/completion",
        "adoptWorkspaceVisibleSassSymbols",
    )));
    assert!(style_completion_decisions.contains(&(
        "server/lsp-server",
        "style-completion-query",
        "staySingleFilePayload",
    )));
    assert!(style_completion_decisions.contains(&(
        "omena-napi",
        "read_style_completion_at_position_summary",
        "staySingleFileApi",
    )));
    assert!(style_completion_decisions.contains(&(
        "omena-wasm",
        "read_style_completion_at_position_summary",
        "staySingleFileApi",
    )));
    assert!(style_completion_decisions.contains(&(
        "omena-cli",
        "omena style-completion",
        "staySingleFileCommand",
    )));
    assert!(
        summary
            .abstract_value_domain
            .reduced_product_operations
            .contains(&"matchesString")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"sourceResolutionResolverBoundary")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-resolver.boundary")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-resolver.source-resolution-runtime-index")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-abstract-value.polynomial-provenance")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"engine-input-producers.expression-domain-flow-analysis")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"engine-input-producers.expression-domain-control-flow-analysis")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"engine-input-producers.expression-domain-call-site-flow-analysis")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"engine-input-producers.expression-domain-provenance-explanations")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"engine-input-producers.expression-domain-reduced-product-iteration")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query.expression-domain-incremental-flow-analysis")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query.expression-domain-selector-projection")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-parser.style-facts")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query-checker-orchestrator.cascade-gate")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query-transform-runner.boundary")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-transform-bundle.source")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-transform-passes.plan")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-transform-egg.execution")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query.consumer-check-style-source")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query.consumer-build-style-source")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query.static-stylesheet-evaluator")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-scss-eval.oracle")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-scss-eval.static-value-resolution")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-query.native-css-evaluator")
    );
    assert!(
        summary
            .delegated_fragment_products
            .contains(&"omena-scss-eval.native-css-if-function-decisions")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"expressionDomainFlowAnalysisBoundary")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"expressionDomainControlFlowAnalysisBoundary")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"expressionDomainSalsaRuntime")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"expressionDomainSelectorProjection")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"transformEggExecutionWitnesses")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"sourceResolutionRuntimeIndex")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"omenaParserStyleFactExtraction")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"queryCheckerOrchestratorBoundary")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"queryTransformRunnerBoundary")
    );
    assert!(summary.ready_surfaces.contains(&"transformPlanFacade"));
    assert!(
        summary
            .ready_surfaces
            .contains(&"transformExecutionRuntime")
    );
    assert!(summary.ready_surfaces.contains(&"consumerCheckFacade"));
    assert!(summary.ready_surfaces.contains(&"consumerBuildFacade"));
    assert!(
        summary
            .ready_surfaces
            .contains(&"consumerTransformPassListFacade")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"staticStylesheetEvaluatorOracle")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"scssEvaluatorControlFlowOracleCorpus")
    );
    assert!(summary.ready_surfaces.contains(&"nativeCssEvaluatorOracle"));
    assert!(summary.ready_surfaces.contains(&"readCascadeAtPosition"));
    assert!(
        summary
            .ready_surfaces
            .contains(&"selectedQueryBackendAdapter")
    );
    assert!(summary.ready_surfaces.contains(&"queryEvaluationRuntime"));
    assert!(
        summary
            .ready_surfaces
            .contains(&"omenaParserStyleDocumentSummary")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"omenaParserPublicContractTypes")
    );
    assert!(summary.ready_surfaces.contains(&"fastFactsV0"));
    assert!(summary.ready_surfaces.contains(&"analyzedGraphV0"));
    assert!(
        summary
            .ready_surfaces
            .contains(&"customPropertyAnnotations")
    );
    assert!(summary.next_decoupling_targets.is_empty());
    assert!(
        summary
            .cme_coupled_surfaces
            .contains(&"producerQueryFragments")
    );
}

#[test]
fn summarizes_sass_module_conformance_as_bounded_ledger() {
    let report = crate::summarize_omena_query_sass_module_conformance_v0();
    assert_eq!(report.product, "omena-query.sass-module-conformance");
    assert_eq!(report.claim_level, "boundedStaticAnalysisCoverageLedger");
    assert!(!report.theorem_claimed);
    assert!(report.modeled_count >= 6);
    assert_eq!(report.gap_count, 0);
    assert_eq!(report.policy_count, 2);
    assert!(report.decided_out_count >= 2);
    assert!(
        report
            .ready_surfaces
            .contains(&"noSassRuntimeEquivalenceClaim")
    );

    let rows = report
        .rows
        .iter()
        .map(|row| (row.key, row.status, row.category))
        .collect::<BTreeSet<_>>();
    assert!(rows.contains(&("deprecatedSassImportPolicy", "policy", "policy")));
    assert!(rows.contains(&("aliasExtractionFallbackPolicy", "policy", "policy")));
    assert!(rows.contains(&("importContextInterop", "modeled", "import")));
    assert!(rows.contains(&("loadPathRelativeIdentityCoherence", "modeled", "identity")));
    assert!(rows.contains(&(
        "importContextMixinFunctionExecution",
        "decidedOut",
        "runtime"
    )));
    assert!(report.rows.iter().all(|row| {
        !row.normative_anchor.is_empty()
            && !row.implementation.is_empty()
            && !row.witness.is_empty()
            && !row.decision.is_empty()
    }));
}

#[test]
fn summarizes_design_system_minimum_description_in_bits() {
    let summary = summarize_omena_query_design_system_minimum_description(
        "file:///workspace/tokens.module.css",
        "len42-sum100",
        3,
        5,
        // 4 distinct value symbols observed 4/4/4/4 times: uniform, max entropy.
        &[4, 4, 4, 4],
    );

    assert_eq!(summary.schema_version, "0");
    assert_eq!(
        summary.product,
        "omena-query.design-system-minimum-description"
    );
    assert_eq!(summary.unit, "bit");
    assert_eq!(summary.layer_marker, "mdl-bits");
    assert_eq!(summary.feature_gate, "mdl");
    assert_eq!(
        summary.model_bits + summary.residual_bits,
        summary.total_bits
    );
    assert_eq!(summary.semiring_instance, "tropical");
    // 4-symbol alphabet -> log2(4)=2 bits/rule * 3 rules = 6 model bits.
    assert_eq!(summary.model_bits, 6.0);
    // Uniform 4-way distribution -> H=2 bits * 5 observations = 10 residual bits.
    assert_eq!(summary.residual_bits, 10.0);
    assert_eq!(summary.model_class, ModelClassV0::TwoPartMultinomial);
}

#[test]
fn mdl_total_bits_is_not_the_count_sum_and_tracks_distribution_entropy() {
    // Two inputs with IDENTICAL rule_count + observation_count but different value
    // distributions. If MDL were the degenerate `rule_count + observation_count`
    // sum, both would equal 12 and these assertions would fail. The real entropy/
    // log code length distinguishes them.
    let uniform = summarize_omena_query_design_system_minimum_description(
        "file:///workspace/uniform.module.css",
        "hash",
        8,
        4,
        // Maximum-entropy 4-way uniform value distribution.
        &[3, 3, 3, 3],
    );
    let peaked = summarize_omena_query_design_system_minimum_description(
        "file:///workspace/peaked.module.css",
        "hash",
        8,
        4,
        // Same alphabet size + same totals, but one dominant symbol: low entropy.
        &[9, 1, 1, 1],
    );

    // Same alphabet size => same model_bits; only residual entropy differs.
    assert_eq!(uniform.model_bits, peaked.model_bits);
    // Degenerate count-sum would be 8 + 4 = 12 for both. The real code is not.
    assert_ne!(uniform.total_bits, 12.0);
    assert_ne!(peaked.total_bits, 12.0);
    // The more-compressible (peaked) distribution costs strictly fewer bits.
    assert!(peaked.total_bits < uniform.total_bits);
}

#[test]
fn summarizes_mdl_canonical_form_as_strict_superset_contract() {
    let form = summarize_omena_query_canonical_form(OmenaQueryCanonicalFormInput {
        pass_id: "selector-is-where-compression",
        before: ".a:is(.b){}".into(),
        canonical_after: ".a.b{}".into(),
        fallback_after: ".a.b{}".into(),
        mdl_bits: 3.0,
        ast_size_bits: 5.0,
        iteration_count: 2,
        eclass_count: 4,
        enode_count: 8,
    });

    assert_eq!(form.schema_version, "0");
    assert_eq!(form.product, "omena-query.canonical-form");
    assert_eq!(form.layer_marker, "mdl-bits");
    assert_eq!(form.feature_gate, "mdl");
    assert_eq!(form.unit, "bit");
    assert!(form.canonical_matches_fallback);
    assert_eq!(form.bits_saved_vs_fallback, 2.0);
}

#[test]
fn exposes_omena_parser_style_fact_surface() {
    let summary = summarize_omena_query_omena_parser_style_facts(
        "@use \"tokens\"; @value primary: #fff; @value accent: primary; @value secondary as localSecondary from \"./tokens.module.scss\"; :export { primary: #fff; forwarded: imported; } :import(\"./tokens.css\") { imported: primary; } @keyframes fade { to { opacity: 1; } } $gap: 1rem; %surface { color: red; } .card#main { composes: base utility from \"./base.module.scss\"; --space: $gap; animation: 1s ease-in fade; }",
        omena_parser::StyleDialect::Scss,
    );

    assert_eq!(summary.schema_version, "0");
    assert_eq!(summary.product, "omena-query.omena-parser-style-facts");
    assert_eq!(summary.dialect, "scss");
    assert_eq!(summary.class_selector_names, vec!["card"]);
    assert_eq!(summary.id_selector_names, vec!["main"]);
    assert_eq!(summary.placeholder_selector_names, vec!["surface"]);
    assert_eq!(summary.keyframe_names, vec!["fade"]);
    assert_eq!(summary.animation_reference_names, vec!["fade"]);
    assert_eq!(
        summary.css_module_value_definition_names,
        vec!["accent", "localSecondary", "primary"]
    );
    assert_eq!(
        summary.css_module_value_reference_names,
        vec!["primary", "secondary"]
    );
    assert_eq!(
        summary.css_module_value_import_sources,
        vec!["./tokens.module.scss"]
    );
    assert_eq!(summary.css_module_value_import_edges.len(), 1);
    assert_eq!(
        summary.css_module_value_import_edges[0].remote_name,
        "secondary"
    );
    assert_eq!(
        summary.css_module_value_import_edges[0].local_name,
        "localSecondary"
    );
    assert_eq!(
        summary.css_module_value_import_edges[0].import_source,
        "./tokens.module.scss"
    );
    assert_eq!(summary.css_module_value_definition_edges.len(), 1);
    assert_eq!(
        summary.css_module_value_definition_edges[0].definition_name,
        "accent"
    );
    assert_eq!(
        summary.css_module_value_definition_edges[0].reference_names,
        vec!["primary"]
    );
    assert_eq!(
        summary.css_module_composes_target_names,
        vec!["base", "utility"]
    );
    assert_eq!(
        summary.css_module_composes_import_sources,
        vec!["./base.module.scss"]
    );
    assert_eq!(summary.css_module_composes_edges.len(), 1);
    assert_eq!(summary.css_module_composes_edges[0].kind, "external");
    assert_eq!(
        summary.css_module_composes_edges[0].owner_selector_names,
        vec!["card"]
    );
    assert_eq!(
        summary.css_module_composes_edges[0].target_names,
        vec!["base", "utility"]
    );
    assert_eq!(
        summary.css_module_composes_edges[0]
            .import_source
            .as_deref(),
        Some("./base.module.scss")
    );
    assert_eq!(summary.icss_export_names, vec!["forwarded", "primary"]);
    assert_eq!(summary.icss_import_local_names, vec!["imported"]);
    assert_eq!(summary.icss_import_remote_names, vec!["primary"]);
    assert_eq!(summary.icss_import_sources, vec!["./tokens.css"]);
    assert_eq!(summary.icss_import_edges.len(), 1);
    assert_eq!(summary.icss_import_edges[0].local_name, "imported");
    assert_eq!(summary.icss_import_edges[0].remote_name, "primary");
    assert_eq!(summary.icss_import_edges[0].import_source, "./tokens.css");
    assert_eq!(summary.icss_export_edges.len(), 1);
    assert_eq!(summary.icss_export_edges[0].export_name, "forwarded");
    assert_eq!(
        summary.icss_export_edges[0].reference_names,
        vec!["imported"]
    );
    assert!(summary.variable_names.contains(&"$gap".to_string()));
    assert!(
        summary
            .custom_property_names
            .iter()
            .any(|name| authored_custom_matches(name, "--space"))
    );
    assert_eq!(
        summary.at_rule_names,
        vec!["@use", "@value", "@value", "@value", "@keyframes"]
    );
    assert_eq!(summary.parser_error_count, 0);
}

#[test]
fn exposes_fast_facts_analyzed_graph_and_custom_property_annotations() {
    let source = r#"
      @use "tokens";
      :root { --surface: #fff; }
      .card { color: var(--surface); }
      .card:hover { color: var(--accent); }
    "#;

    let fast_facts = summarize_omena_query_fast_facts("Card.module.scss", source);
    assert_eq!(fast_facts.schema_version, "0");
    assert_eq!(fast_facts.product, "omena-query.fast-facts");
    assert_eq!(fast_facts.tier, "fastFactsV0");
    assert_eq!(fast_facts.language, "scss");
    assert_eq!(fast_facts.selector_count, 2);
    assert_eq!(fast_facts.custom_property_count, 3);
    assert_eq!(fast_facts.module_edge_count, 1);

    let graph = summarize_omena_query_analyzed_graph("Card.module.scss", source);
    assert_eq!(graph.product, "omena-query.analyzed-graph");
    assert_eq!(graph.tier, "analyzedGraphV0");
    assert_eq!(graph.fast_facts.selector_count, fast_facts.selector_count);
    assert!(graph.graph_kinds.contains(&"customPropertyFacts"));
    assert!(graph.node_count >= fast_facts.selector_count);

    let annotations = summarize_omena_query_custom_property_annotations("Card.module.scss", source);
    assert_eq!(
        annotations.product,
        "omena-query.custom-property-annotations"
    );
    assert_eq!(annotations.annotation_count, 2);
    assert!(annotations.annotations.iter().any(|annotation| {
        rendered_authored(&annotation.name) == "--surface"
            && annotation.declaration_count == 1
            && annotation.reference_count == 1
            && annotation.annotation_kind == "declarationAndReference"
            && annotation.participates_in_fixed_point
    }));
    assert!(annotations.annotations.iter().any(|annotation| {
        rendered_authored(&annotation.name) == "--accent"
            && annotation.declaration_count == 0
            && annotation.reference_count == 1
            && annotation.annotation_kind == "reference"
            && !annotation.participates_in_fixed_point
    }));
}

#[test]
fn custom_property_annotations_join_escape_identity_without_folding_case() {
    let annotations = summarize_omena_query_custom_property_annotations(
        "Card.module.css",
        r#"
          :root { --foo: red; --FOO: blue; }
          .card { color: var(--f\6f o); background: var(--FOO); }
        "#,
    );

    assert_eq!(annotations.annotation_count, 2);
    assert!(annotations.annotations.iter().any(|annotation| {
        rendered_authored(&annotation.name) == "--foo"
            && annotation.declaration_count == 1
            && annotation.reference_count == 1
    }));
    assert!(annotations.annotations.iter().any(|annotation| {
        rendered_authored(&annotation.name) == "--FOO"
            && annotation.declaration_count == 1
            && annotation.reference_count == 1
    }));
}

#[test]
fn analyzed_graph_collects_style_facts_once_and_embeds_identical_fast_facts() {
    let source = r#"
      @use "tokens";
      :root { --surface: #fff; }
      .card { color: var(--surface); }
      .card:hover { color: var(--accent); }
    "#;

    crate::style::style_facts_collect_probe::reset();
    let graph = summarize_omena_query_analyzed_graph("Card.module.scss", source);
    assert_eq!(crate::style::style_facts_collect_probe::count(), 1);

    crate::style::style_facts_collect_probe::reset();
    let fast_facts = summarize_omena_query_fast_facts("Card.module.scss", source);
    assert_eq!(crate::style::style_facts_collect_probe::count(), 1);
    assert_eq!(graph.fast_facts, fast_facts);
}

#[test]
fn style_edit_distance_collects_style_facts_once_per_side() {
    let left = ".card { color: red; }";
    let right = ".card { color: blue; }\n.badge { color: green; }";

    crate::style::style_facts_collect_probe::reset();
    let distance = summarize_omena_query_style_edit_distance(
        "Left.module.css",
        left,
        "Right.module.css",
        right,
    );
    assert_eq!(crate::style::style_facts_collect_probe::count(), 2);
    assert_eq!(
        distance.left_fast_facts,
        summarize_omena_query_fast_facts("Left.module.css", left)
    );
    assert_eq!(
        distance.right_fast_facts,
        summarize_omena_query_fast_facts("Right.module.css", right)
    );
}

#[test]
fn cascade_narrowing_substrate_matches_fresh_workspace_narrowing_paths() {
    let sources = cascade_narrowing_substrate_corpus();
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let substrate =
        collect_omena_query_style_cascade_narrowing_substrate(&sources, &[], &resolution_inputs);

    // (target, hover position) cases: module-graph aggregation in the importing file
    // (plain + inside the @media branch) and the single-file fallback in the leaf file.
    let cases = [
        (
            "/tmp/App.module.scss",
            ParserPositionV0 {
                line: 1,
                character: 1,
            },
        ),
        (
            "/tmp/App.module.scss",
            ParserPositionV0 {
                line: 2,
                character: 30,
            },
        ),
        (
            "/tmp/tokens.scss",
            ParserPositionV0 {
                line: 1,
                character: 1,
            },
        ),
    ];
    for (target, position) in cases {
        let fresh =
            summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position(
                target,
                sources.as_slice(),
                &[],
                &resolution_inputs,
                "selector",
                "card",
                position,
            );
        let reused =
            summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position_with_substrate(
                target,
                sources.as_slice(),
                &substrate,
                "selector",
                "card",
                position,
            );
        assert_eq!(fresh, reused, "hover-position parts diverged for {target}");
        assert!(
            fresh
                .as_ref()
                .is_some_and(|parts| !parts.property_value_narrowings.is_empty()),
            "case must exercise non-empty narrowings for {target}"
        );

        let fresh_plain = summarize_omena_query_style_hover_render_parts_for_workspace_file(
            target,
            sources.as_slice(),
            &[],
            &resolution_inputs,
            "selector",
            "card",
            position,
        );
        let reused_plain =
            summarize_omena_query_style_hover_render_parts_for_workspace_file_with_substrate(
                target,
                sources.as_slice(),
                &substrate,
                "selector",
                "card",
                position,
            );
        assert_eq!(
            fresh_plain, reused_plain,
            "plain parts diverged for {target}"
        );

        let fresh_docs =
            summarize_omena_query_style_completion_candidate_documentation_for_workspace_file(
                target,
                sources.as_slice(),
                &[],
                &resolution_inputs,
                "selector",
                "card",
                position,
            );
        let reused_docs =
            summarize_omena_query_style_completion_candidate_documentation_for_workspace_file_with_substrate(
                target,
                sources.as_slice(),
                &substrate,
                "selector",
                "card",
                position,
            );
        assert_eq!(
            fresh_docs, reused_docs,
            "completion docs diverged for {target}"
        );
        assert!(
            fresh_docs.is_some(),
            "case must exercise non-empty documentation for {target}"
        );
    }
}

#[test]
fn cascade_narrowing_substrate_direct_api_uses_expected_execution_path() {
    let sources = cascade_narrowing_substrate_corpus();
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();

    #[cfg(feature = "salsa-memo")]
    reset_committed_style_semantic_graph_compute_count_for_test();
    let first =
        collect_omena_query_style_cascade_narrowing_substrate(&sources, &[], &resolution_inputs);
    let second =
        collect_omena_query_style_cascade_narrowing_substrate(&sources, &[], &resolution_inputs);

    assert_eq!(first, second);
    #[cfg(feature = "salsa-memo")]
    assert_eq!(
        read_committed_style_semantic_graph_compute_count_for_test(),
        2,
        "feature-enabled cascade substrate should read committed graph selectors",
    );
}

#[test]
fn cascade_narrowing_substrate_prunes_statically_false_supports_branch_keys()
-> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/theme.scss".to_string(),
            style_source: ".card { color: red; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: "@use \"./theme\";\n.card { color: blue; }\n@supports (display: grid) { .card { color: green; } }\n@supports not (display: grid) { .card { color: orange; } }\n@supports font-tech(unknown-thing) { .card { color: teal; } }"
                .to_string(),
        },
    ];
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let substrate =
        collect_omena_query_style_cascade_narrowing_substrate(&sources, &[], &resolution_inputs);
    let position = ParserPositionV0 {
        line: 1,
        character: 1,
    };

    let fresh = summarize_omena_query_style_hover_render_parts_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &resolution_inputs,
        "selector",
        "card",
        position,
    )
    .ok_or("fresh hover parts")?;
    let reused = summarize_omena_query_style_hover_render_parts_for_workspace_file_with_substrate(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &substrate,
        "selector",
        "card",
        position,
    )
    .ok_or("substrate hover parts")?;

    assert_eq!(fresh, reused);
    let contexts = fresh
        .property_value_narrowings
        .iter()
        .map(|narrowing| narrowing.requested_condition_context.clone())
        .collect::<Vec<_>>();
    assert!(
        !contexts.contains(&vec!["@supports not (display: grid)".to_string()]),
        "statically false @supports branch must not produce a module-graph narrowing: {contexts:?}",
    );
    assert!(contexts.contains(&Vec::<String>::new()));
    assert!(contexts.contains(&vec!["@supports (display: grid)".to_string()]));
    assert!(contexts.contains(&vec!["@supports font-tech(unknown-thing)".to_string()]));
    Ok(())
}

#[test]
fn cascade_narrowing_substrate_candidates_run_zero_recollections() {
    let sources = cascade_narrowing_substrate_corpus();
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();

    crate::style::cascade_declarations_collect_probe::reset();
    let substrate =
        collect_omena_query_style_cascade_narrowing_substrate(&sources, &[], &resolution_inputs);
    assert_eq!(
        crate::style::cascade_declarations_collect_probe::count(),
        sources.len(),
        "substrate build collects each file exactly once"
    );

    crate::style::cascade_declarations_collect_probe::reset();
    crate::style::style_facts_collect_probe::reset();
    for _ in 0..12 {
        summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position_with_substrate(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &substrate,
            "selector",
            "card",
            ParserPositionV0 { line: 1, character: 1 },
        );
        summarize_omena_query_style_completion_candidate_documentation_for_workspace_file_with_substrate(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &substrate,
            "selector",
            "card",
            ParserPositionV0 { line: 1, character: 1 },
        );
    }
    assert_eq!(
        crate::style::cascade_declarations_collect_probe::count(),
        0,
        "substrate-backed narrowing must not re-collect cascade declarations"
    );
    assert_eq!(
        crate::style::style_facts_collect_probe::count(),
        0,
        "substrate-backed narrowing must not re-collect style facts"
    );
}

#[test]
fn style_completion_uses_visible_sass_symbol_set_for_workspace_file() {
    let app_source = "@use \"./tokens\" as t;\n.button { border-radius: t.$ }\n@import \"./forward\";\n.card { padding: $token- }";
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_tokens.scss".to_string(),
            style_source: "$radius-small: 2px; $secret: 4px; @mixin tone { color: red; }"
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_forward.scss".to_string(),
            style_source: "@forward \"./tokens\" as token-* hide $token-secret;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: app_source.to_string(),
        },
    ];
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let substrate =
        collect_omena_query_style_cascade_narrowing_substrate(&sources, &[], &resolution_inputs);
    let visible = crate::style::collect_omena_query_visible_sass_symbol_keys_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        &resolution_inputs,
    );
    assert!(visible.contains(&(
        "variable",
        Some("t".to_string()),
        "radius-small".to_string()
    )));
    assert!(visible.contains(&("variable", None, "token-radius-small".to_string())));
    assert!(!visible.contains(&("variable", None, "token-secret".to_string())));

    let namespace_completion =
        summarize_omena_query_style_completion_for_workspace_file_with_substrate(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            &resolution_inputs,
            &substrate,
            ParserPositionV0 {
                line: 1,
                character: 28,
            },
        );
    let namespace_labels = namespace_completion
        .items
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert!(namespace_labels.contains(&"t.$radius-small"));
    assert!(!namespace_labels.contains(&"$radius-small"));

    let import_completion =
        summarize_omena_query_style_completion_for_workspace_file_with_substrate(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            &resolution_inputs,
            &substrate,
            ParserPositionV0 {
                line: 3,
                character: 24,
            },
        );
    let import_labels = import_completion
        .items
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert!(import_labels.contains(&"$token-radius-small"));
    assert!(!import_labels.contains(&"$token-secret"));
    assert!(
        import_completion
            .items
            .iter()
            .all(|item| { !item.item_kind.starts_with("sass") || item.documentation.is_none() })
    );
}

#[test]
fn style_completion_uses_package_alias_forward_chain_with_file_uris() {
    let app_source = r##"@use "#theme" as tokens;
.button { color: tokens.$ }
"##;
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "file:///workspace/node_modules/@design/tokens/dist/_tokens.scss"
                .to_string(),
            style_source: "$brand: green;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "file:///workspace/node_modules/@design/tokens/dist/index.scss".to_string(),
            style_source: r#"@forward "./tokens";"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "file:///workspace/src/App.module.scss".to_string(),
            style_source: app_source.to_string(),
        },
    ];
    let package_manifests = vec![
        OmenaQueryStylePackageManifestV0 {
            package_json_path: "/workspace/package.json".to_string(),
            package_json_source: r##"{"imports":{"#theme":"@design/tokens/theme"}}"##.to_string(),
        },
        OmenaQueryStylePackageManifestV0 {
            package_json_path: "/workspace/node_modules/@design/tokens/package.json".to_string(),
            package_json_source: r#"{"exports":{"./theme":{"style":"./dist/index.scss"}}}"#
                .to_string(),
        },
    ];
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let substrate = collect_omena_query_style_cascade_narrowing_substrate(
        &sources,
        package_manifests.as_slice(),
        &resolution_inputs,
    );
    let completion = summarize_omena_query_style_completion_for_workspace_file_with_substrate(
        "file:///workspace/src/App.module.scss",
        sources.as_slice(),
        package_manifests.as_slice(),
        &[],
        &resolution_inputs,
        &substrate,
        ParserPositionV0 {
            line: 1,
            character: 25,
        },
    );
    let labels = completion
        .items
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"tokens.$brand"), "{labels:?}");
}

#[test]
fn exposes_style_edit_distance_and_cascade_margin_bridge_witness() {
    let baseline = r#"
      .card { color: red; }
    "#;
    let changed = r#"
      @use "tokens";
      .card { color: red; }
      .cardPrimary { color: blue; }
    "#;

    let distance = summarize_omena_query_style_edit_distance(
        "Card.module.scss",
        baseline,
        "Card.module.scss",
        changed,
    );
    assert_eq!(distance.schema_version, "0");
    assert_eq!(distance.product, "omena-query.style-edit-distance");
    assert_eq!(distance.tier, "fastFactsAnalyzedGraphEditDistanceV0");
    assert_eq!(
        distance.metric_kind,
        "absoluteCountDeltaOverFastFactsAndAnalyzedGraph"
    );
    assert_eq!(distance.claim_level, "researchStagedMetricSubstrate");
    assert!(!distance.public_safety_claim_ready);
    assert_eq!(distance.selector_delta, 1);
    assert_eq!(distance.module_edge_delta, 1);
    assert!(distance.total_distance >= 2);

    let winner_key = CascadeKey::new(
        CascadeLevel::AuthorNormal,
        normalized_layer_rank(false, LayerOrdinal::new(0)),
        1,
        Specificity::new(0, 1, 0),
        2,
    );
    let challenger_key = CascadeKey::new(
        CascadeLevel::AuthorNormal,
        normalized_layer_rank(false, LayerOrdinal::new(0)),
        1,
        Specificity::new(0, 1, 0),
        1,
    );
    let margin = CascadeMarginV0 {
        schema_version: "0",
        product: "omena-cascade.margin",
        margin_kind: "lexicographicCascadeKeyDelta",
        winner_declaration_id: "later".to_string(),
        challenger_declaration_id: Some("earlier".to_string()),
        dominant_axis: "sourceOrder",
        signed_distance: 1,
        winner_key,
        challenger_key: Some(challenger_key),
        calibration_stage: "schemaOnlyUncalibrated",
        public_safety_claim_ready: false,
    };

    let bridge =
        summarize_omena_query_style_edit_distance_cascade_margin_bridge(&distance, &margin);
    assert_eq!(
        bridge.product,
        "omena-query.style-edit-distance-cascade-margin-bridge"
    );
    assert_eq!(bridge.bridge_kind, "checkedEmpiricalLipschitzWitness");
    assert_eq!(bridge.claim_level, "fixtureWitnessOnly");
    assert!(!bridge.theorem_claimed);
    assert_eq!(bridge.lipschitz_constant_name, "K_A");
    assert_eq!(bridge.lipschitz_constant, Some(1));
    assert_eq!(bridge.cascade_margin_abs_distance, 1);
    assert!(bridge.checked);
    assert!(!bridge.public_safety_claim_ready);
    assert_eq!(
        bridge.incremental_priority_input.product,
        "omena-incremental.edit-distance-priority-input"
    );
    assert_eq!(
        bridge.incremental_priority_input.feature_gate,
        "incremental-edit-distance-priority-v0"
    );
    assert_eq!(
        bridge.incremental_priority_input.claim_level,
        "fixtureWitnessMetricInput"
    );
    assert!(!bridge.incremental_priority_input.theorem_claimed);
    assert_eq!(
        bridge.incremental_priority_input.node_id,
        "Card.module.scss"
    );
    assert_eq!(
        bridge.incremental_priority_input.edit_distance_total,
        distance.total_distance
    );

    let previous = IncrementalGraphInputV0 {
        revision: IncrementalRevisionV0 { value: 1 },
        nodes: vec![IncrementalNodeInputV0 {
            id: "Card.module.scss".to_string(),
            digest: "card:v1".to_string(),
            dependency_ids: Vec::new(),
        }],
    };
    let previous_snapshot = snapshot_from_graph_input(&previous);
    let next = IncrementalGraphInputV0 {
        revision: IncrementalRevisionV0 { value: 2 },
        nodes: vec![IncrementalNodeInputV0 {
            id: "Card.module.scss".to_string(),
            digest: "card:v2".to_string(),
            dependency_ids: Vec::new(),
        }],
    };
    let mut incremental_database = OmenaIncrementalDatabaseV0::default();
    incremental_database.restore_snapshot(&previous_snapshot);
    let plan = incremental_database
        .plan_and_upsert_graph_input_with_priority_inputs(
            &next,
            std::slice::from_ref(&bridge.incremental_priority_input),
        )
        .incremental_plan;
    assert_eq!(
        plan.invalidation_priority_plan.product,
        "omena-incremental.invalidation-priority-plan"
    );
    assert_eq!(plan.invalidation_priority_plan.metric_consumed_count, 1);
    assert_eq!(
        plan.invalidation_priority_plan.prioritized_dirty_node_ids,
        vec!["Card.module.scss".to_string()]
    );
    assert_eq!(
        plan.invalidation_priority_plan.entries[0].priority_kind,
        "editDistanceCascadeMarginWeighted"
    );
}

#[test]
fn exposes_omena_parser_css_modules_intermediate_surface() -> Result<(), serde_json::Error> {
    let summary = summarize_omena_query_omena_parser_css_modules_intermediate(
        "@value primary: #fff; .card { color: primary; }",
        omena_parser::StyleDialect::Css,
    );
    let summary = serde_json::to_value(summary)?;

    assert_eq!(summary["schemaVersion"], "0");
    assert_eq!(summary["language"], "css");
    assert_eq!(summary["selectors"]["names"], serde_json::json!(["card"]));
    assert_eq!(
        summary["values"]["declNames"],
        serde_json::json!(["primary"])
    );
    assert_eq!(
        summary["values"]["selectorsWithRefsNames"],
        serde_json::json!(["card"])
    );
    Ok(())
}

#[test]
fn exposes_omena_parser_lex_surface() {
    let summary = summarize_omena_query_omena_parser_lex(
        ".card { color: red; }",
        omena_parser::StyleDialect::Css,
    );

    assert_eq!(summary.schema_version, "0");
    assert_eq!(summary.product, "omena-parser.lex-result");
    assert_eq!(summary.dialect, "css");
    assert_eq!(summary.parser_error_count, 0);
    assert!(summary.tokens.len() >= 8);
    assert!(summary.tokens.iter().any(|token| token.text == "card"));
}

#[test]
fn style_document_summary_is_omena_parser_owned() {
    let summary = summarize_omena_query_style_document(
        "Component.module.scss",
        r#"
@use "./tokens" as tokens;
@forward "./theme";
.card { --brand: #fff; color: var(--brand); }
"#,
    );
    assert!(summary.is_some());
    let Some(summary) = summary else {
        return;
    };

    assert_eq!(summary.product, "omena-query.style-document-summary");
    assert_eq!(summary.language, "scss");
    assert_eq!(summary.selector_names, vec!["card"]);
    assert!(authored_custom_matches(
        &summary.custom_property_decl_names[0],
        "--brand"
    ));
    assert!(authored_custom_matches(
        &summary.custom_property_ref_names[0],
        "--brand"
    ));
    assert_eq!(summary.sass_module_use_sources, vec!["./tokens"]);
    assert_eq!(summary.sass_module_forward_sources, vec!["./theme"]);
    assert_eq!(summary.diagnostic_count, 0);
}

#[test]
fn reads_style_context_index_from_query_boundary() {
    let summary = super::read_omena_query_style_context_index(
        "Component.module.scss",
        r#"
@layer reset, components;
@layer components {
  @container card (min-width: 20rem) {
    @scope (.card) {
      .card { color: red; }
    }
  }
}
"#,
        &sample_input(),
    );
    assert!(summary.is_some());
    let Some(summary) = summary else {
        return;
    };

    assert_eq!(summary.product, "omena-query.style-context-index");
    assert_eq!(
        summary.context_index_source,
        "omena-semantic.style-context-index"
    );
    assert_eq!(summary.context_index.layer_index.named_layer_count, 2);
    assert_eq!(
        summary.context_index.container_index.named_container_count,
        1
    );
    assert_eq!(summary.context_index.scope_index.scopes.len(), 1);
    assert!(
        summary
            .context_index
            .container_index
            .selector_memberships
            .iter()
            .any(|membership| membership.selector_name == "card")
    );
}

#[test]
fn exposes_omena_parser_sass_symbol_fact_surface() {
    let summary = summarize_omena_query_omena_parser_style_facts(
        "@use \"./tokens\" as tokens; @forward \"./theme\" show tone; @import \"legacy\"; @mixin tone($color) { color: $color; } @function double($x) { @return $x * 2; } .card { @include tone(red); width: double(2px); }",
        omena_parser::StyleDialect::Scss,
    );

    assert_eq!(
        summary.sass_symbol_declaration_names,
        vec!["color", "double", "tone", "x"]
    );
    assert_eq!(
        summary.sass_symbol_reference_names,
        vec!["color", "double", "tone", "x"]
    );
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassMixinDeclaration" && fact.name == "tone" && fact.role == "declaration"
    }));
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassMixinInclude" && fact.name == "tone" && fact.role == "include"
    }));
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassFunctionDeclaration"
            && fact.name == "double"
            && fact.role == "declaration"
    }));
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassFunctionCall" && fact.name == "double" && fact.role == "call"
    }));
    assert_eq!(summary.sass_symbol_resolution.resolution_scope, "same-file");
    assert_eq!(summary.sass_symbol_resolution.declaration_count, 4);
    assert_eq!(summary.sass_symbol_resolution.reference_count, 4);
    assert_eq!(summary.sass_symbol_resolution.resolved_reference_count, 4);
    assert_eq!(summary.sass_symbol_resolution.unresolved_reference_count, 0);
    assert!(
        summary
            .sass_symbol_resolution
            .capabilities
            .same_file_lexical_resolution_ready
    );
    assert!(summary.sass_symbol_resolution.edges.iter().any(|edge| {
        edge.symbol_kind == "mixin"
            && edge.name == "tone"
            && edge.reference_kind == "sassMixinInclude"
            && edge.declaration_kind == Some("sassMixinDeclaration")
            && edge.status == "resolved"
    }));
    assert!(summary.sass_symbol_resolution.edges.iter().any(|edge| {
        edge.symbol_kind == "function"
            && edge.name == "double"
            && edge.reference_kind == "sassFunctionCall"
            && edge.declaration_kind == Some("sassFunctionDeclaration")
            && edge.status == "resolved"
    }));
    assert_eq!(summary.sass_module_use_sources, vec!["./tokens"]);
    assert_eq!(summary.sass_module_forward_sources, vec!["./theme"]);
    assert_eq!(summary.sass_module_import_sources, vec!["legacy"]);
    assert!(summary.sass_module_edges.iter().any(|edge| {
        edge.kind == "sassForward"
            && edge.source == "./theme"
            && edge.visibility_filter_kind == Some("show")
            && edge.visibility_filter_names == vec!["tone"]
    }));
    assert!(summary.sass_module_edges.iter().any(|edge| {
        edge.kind == "sassUse"
            && edge.source == "./tokens"
            && edge.namespace_kind == Some("alias")
            && edge.namespace.as_deref() == Some("tokens")
    }));
}

#[test]
fn sass_module_source_edges_preserve_ranges_and_media_qualification() -> Result<(), String> {
    let source = "@import \"./screen\" screen; @import \"./legacy\";";
    let edges =
        summarize_omena_query_sass_module_source_edges(source, omena_parser::StyleDialect::Scss);

    let media_edge = edges
        .iter()
        .find(|edge| edge.source == "./screen")
        .ok_or_else(|| "media-qualified import edge is missing".to_string())?;
    assert!(media_edge.media_qualified);
    assert!(source[media_edge.byte_span.start..media_edge.byte_span.end].contains("./screen"));

    let sass_edge = edges
        .iter()
        .find(|edge| edge.source == "./legacy")
        .ok_or_else(|| "Sass import edge is missing".to_string())?;
    assert!(!sass_edge.media_qualified);
    assert!(source[sass_edge.byte_span.start..sass_edge.byte_span.end].contains("./legacy"));
    Ok(())
}

#[test]
fn exposes_omena_parser_unresolved_sass_symbol_resolution() {
    let summary = summarize_omena_query_omena_parser_style_facts(
        ".card { color: $missing; @include absent; }",
        omena_parser::StyleDialect::Scss,
    );

    assert_eq!(summary.sass_symbol_resolution.declaration_count, 0);
    assert_eq!(summary.sass_symbol_resolution.reference_count, 2);
    assert_eq!(summary.sass_symbol_resolution.resolved_reference_count, 0);
    assert_eq!(summary.sass_symbol_resolution.unresolved_reference_count, 2);
    assert!(
        summary
            .sass_symbol_resolution
            .capabilities
            .unresolved_reference_reporting_ready
    );
}

#[test]
fn exposes_omena_parser_namespaced_sass_symbol_fact_surface() {
    let summary = summarize_omena_query_omena_parser_style_facts(
        r#"@use "./tokens" as tokens; .card { color: tokens.$brand; @include tokens.tone(red); width: tokens.double(2px); }"#,
        omena_parser::StyleDialect::Scss,
    );

    assert_eq!(
        summary.sass_symbol_reference_names,
        vec!["brand", "double", "tone"]
    );
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassVariableReference"
            && fact.name == "brand"
            && fact.role == "reference"
            && fact.namespace.as_deref() == Some("tokens")
    }));
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassMixinInclude"
            && fact.name == "tone"
            && fact.role == "include"
            && fact.namespace.as_deref() == Some("tokens")
    }));
    assert!(summary.sass_symbol_facts.iter().any(|fact| {
        fact.kind == "sassFunctionCall"
            && fact.name == "double"
            && fact.role == "call"
            && fact.namespace.as_deref() == Some("tokens")
    }));
    assert_eq!(summary.sass_symbol_resolution.declaration_count, 0);
    assert_eq!(summary.sass_symbol_resolution.reference_count, 3);
    assert_eq!(summary.sass_symbol_resolution.resolved_reference_count, 0);
    assert_eq!(summary.sass_symbol_resolution.unresolved_reference_count, 3);
    assert!(summary.sass_symbol_resolution.edges.iter().all(|edge| {
        edge.namespace.as_deref() == Some("tokens") && edge.status == "unresolved"
    }));
}

#[test]
fn bundles_expression_source_and_selector_query_fragments() {
    let input = sample_input();
    let bundle = summarize_omena_query_fragment_bundle(&input);

    assert_eq!(bundle.schema_version, "0");
    assert_eq!(bundle.product, "omena-query.fragment-bundle");
    assert_eq!(bundle.input_version, "2");
    assert_eq!(bundle.expression_semantics.fragments.len(), 2);
    assert_eq!(bundle.expression_semantics.fragments[0].query_id, "expr-1");
    assert_eq!(bundle.source_resolution.fragments.len(), 2);
    assert_eq!(bundle.source_resolution.fragments[1].query_id, "expr-2");
    assert_eq!(bundle.selector_usage.fragments.len(), 2);
    assert_eq!(bundle.selector_usage.fragments[0].query_id, "btn-active");

    let expression = summarize_omena_query_expression_semantics_query_fragments(&input);
    let source = summarize_omena_query_source_resolution_query_fragments(&input);
    let selector = summarize_omena_query_selector_usage_query_fragments(&input);

    assert_eq!(expression.schema_version, "0");
    assert_eq!(source.schema_version, "0");
    assert_eq!(selector.schema_version, "0");
    assert_eq!(expression.input_version, "2");
    assert_eq!(source.input_version, "2");
    assert_eq!(selector.input_version, "2");
    assert_eq!(
        expression.fragments.len(),
        bundle.expression_semantics.fragments.len()
    );
    assert_eq!(
        source.fragments.len(),
        bundle.source_resolution.fragments.len()
    );
    assert_eq!(
        selector.fragments.len(),
        bundle.selector_usage.fragments.len()
    );
}

#[test]
fn derives_transform_context_from_workspace_sources() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "Button.module.css",
        [
            (
                "Button.module.css",
                r#"@import "./tokens.css"; .button { composes: base; color: var(--brand); } .base { color: blue; }"#,
            ),
            ("tokens.css", r#":root { --brand: red; }"#),
        ],
        &[],
    );

    assert_eq!(summary.product, "omena-query.transform-context");
    assert_eq!(summary.target_style_path, "Button.module.css");
    assert_eq!(summary.style_count, 2);
    assert_eq!(summary.import_inline_count, 1);
    assert_eq!(summary.class_name_rewrite_count, 2);
    assert_eq!(summary.css_module_composes_resolution_count, 1);
    assert_eq!(summary.css_module_value_resolution_count, 0);
    assert_eq!(summary.design_token_route_count, 1);
    assert_eq!(summary.reachable_class_name_count, 0);
    assert_eq!(summary.reachable_keyframe_name_count, 0);
    assert_eq!(summary.reachable_value_name_count, 0);
    assert_eq!(summary.reachable_custom_property_name_count, 0);
    assert_eq!(summary.context.reachable_class_names, Vec::<String>::new());
    assert!(summary.context.reachable_custom_property_names.is_empty());
    assert_eq!(
        summary.context.import_inlines[0].import_source,
        "./tokens.css"
    );
    assert!(authored_custom_matches(
        &summary.context.design_token_routes[0].token_name,
        "--brand"
    ));
    assert_eq!(summary.context.design_token_routes[0].routed_value, "red");
    assert!(summary.ready_surfaces.contains(&"designTokenRouteProducer"));
    assert_eq!(
        summary.context.import_inlines[0].replacement_css,
        ":root { --brand: red; }"
    );
    assert_eq!(
        summary
            .context
            .class_name_rewrites
            .iter()
            .map(|rewrite| rewrite.original_name.as_str())
            .collect::<Vec<_>>(),
        vec!["button", "base"]
    );
    assert_eq!(
        summary.context.css_module_composes_resolutions[0].exported_class_names,
        vec!["base", "button"]
    );
    assert!(summary.ready_surfaces.contains(&"transformContextProducer"));
}

#[test]
fn derives_transform_context_with_transitive_design_token_routes() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "Button.module.css",
        [
            (
                "Button.module.css",
                r#"@import "./tokens.css"; .button { color: var(--alias); }"#,
            ),
            (
                "tokens.css",
                r#":root { --alias: var(--brand); --brand: red; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(summary.design_token_route_count, 2);
    assert_eq!(
        summary
            .context
            .design_token_routes
            .iter()
            .map(|route| (
                rendered_authored(&route.token_name),
                route.routed_value.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            ("--alias".to_string(), "var(--brand)"),
            ("--brand".to_string(), "red")
        ]
    );
}

#[test]
fn derives_transform_context_design_tokens_through_workspace_aliases() {
    let summary = summarize_omena_query_transform_context_from_sources_with_resolution_inputs(
        "/workspace/src/Button.module.css",
        [
            (
                "/workspace/src/Button.module.css",
                r#"@import "@styles/tokens.css"; .button { color: var(--brand); }"#,
            ),
            (
                "/workspace/src/styles/tokens.css",
                r#":root { --brand: red; }"#,
            ),
        ],
        &OmenaQueryStyleResolutionInputsV0 {
            tsconfig_path_mappings: vec![OmenaQueryTsconfigPathMappingV0 {
                base_path: "/workspace".to_string(),
                pattern: "@styles/*".to_string(),
                target_patterns: vec!["src/styles/*".to_string()],
            }],
            ..OmenaQueryStyleResolutionInputsV0::default()
        },
    );

    assert_eq!(summary.import_inline_count, 1, "{summary:?}");
    assert_eq!(summary.design_token_route_count, 1, "{summary:?}");
    assert!(authored_custom_matches(
        &summary.context.design_token_routes[0].token_name,
        "--brand"
    ));
    assert_eq!(summary.context.design_token_routes[0].routed_value, "red");
}

#[test]
fn derives_transform_context_with_transitive_import_inlines() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.css",
        [
            ("/tmp/base.css", ".base { color: red; }"),
            (
                "/tmp/tokens.css",
                r#"@import "./base.css"; .token { color: blue; }"#,
            ),
            (
                "/tmp/App.css",
                r#"@import "./tokens.css"; .app { color: green; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(summary.import_inline_count, 1);
    assert_eq!(
        summary.context.import_inlines[0].import_source,
        "./tokens.css"
    );
    assert_eq!(
        summary.context.import_inlines[0].replacement_css,
        ".base { color: red; } .token { color: blue; }"
    );
}

#[test]
fn derives_unique_class_rewrites_for_repeated_escaped_selectors() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "Escaped.module.css",
        [(
            "Escaped.module.css",
            r#".foo\:bar { color: red; } :local(.foo\:bar) { color: blue; } :global(.foo\:bar) .foo\:bar { color: green; } .hex\3A bar { color: purple; } .hex\:bar { color: cyan; }"#,
        )],
        &[],
    );

    assert_eq!(summary.class_name_rewrite_count, 3);
    let rewrites = &summary.context.class_name_rewrites;
    assert_eq!(
        rewrites
            .iter()
            .map(|rewrite| rewrite.original_name.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([r#"foo\:bar"#, r#"hex\3A bar"#, r#"hex\:bar"#])
    );
    assert_eq!(
        rewrites
            .iter()
            .map(|rewrite| rewrite.rewritten_name.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        3,
        "distinct raw spellings must retain distinct emitted tokens"
    );
    for rewrite in rewrites {
        let expected_suffix = if rewrite.original_name.starts_with("foo") {
            "_foo_bar"
        } else {
            "_hex_bar"
        };
        assert!(
            rewrite.rewritten_name.ends_with(expected_suffix),
            "{:?}",
            rewrite
        );
    }
}

#[test]
fn transform_context_hashes_only_final_stem_css_module_paths() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "Button.module.test.css",
        [(
            "Button.module.test.css",
            ".button { color: red; } .base { color: blue; }",
        )],
        &[],
    );
    let windows_summary = summarize_omena_query_transform_context_from_sources(
        r#"components\Card.MODULE.SCSS"#,
        [(r#"components\Card.MODULE.SCSS"#, ".card { color: red; }")],
        &[],
    );

    assert_eq!(summary.class_name_rewrite_count, 0);
    assert!(summary.context.class_name_rewrites.is_empty());
    assert_eq!(windows_summary.class_name_rewrite_count, 1);
    assert_eq!(
        windows_summary.context.class_name_rewrites[0].original_name,
        "card"
    );
}

#[test]
fn explicit_context_extends_query_derived_transform_context()
-> Result<(), Box<dyn std::error::Error>> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "Button.module.css".to_string(),
            style_source: r#"@import "./tokens.css"; .button { color: var(--brand); background: var(--external); }"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "tokens.css".to_string(),
            style_source: ":root { --brand: red; }".to_string(),
        },
    ];
    let context = OmenaQueryTransformExecutionContextV0 {
        design_token_routes: vec![OmenaQueryTransformDesignTokenRouteV0 {
            token_name: omena_syntax::ident::AuthoredPropertyTextV0::new("--external"),
            routed_value: "blue".to_string(),
        }],
        ..OmenaQueryTransformExecutionContextV0::default()
    };
    let summary = execute_omena_query_consumer_build_style_sources_with_context(
        "Button.module.css",
        &sources,
        &[
            "import-inline".to_string(),
            "design-token-routing".to_string(),
            "print-css".to_string(),
        ],
        &context,
        &[],
    )?;

    assert_eq!(summary.product, "omena-query.consumer-build-style-source");
    assert_eq!(summary.execution.design_token_routes.len(), 2);
    assert!(
        summary
            .execution
            .design_token_routes
            .iter()
            .any(
                |route| authored_custom_matches(&route.token_name, "--brand")
                    && route.routed_value == "red"
            )
    );
    assert!(
        summary
            .execution
            .design_token_routes
            .iter()
            .any(
                |route| authored_custom_matches(&route.token_name, "--external")
                    && route.routed_value == "blue"
            )
    );
    assert!(!summary.execution.output_css.contains("@import"));
    assert!(
        summary
            .execution
            .output_css
            .contains(":root { --brand: red; }")
    );
    assert!(summary.execution.output_css.contains("color: red"));
    assert!(summary.execution.output_css.contains("background: blue"));
    Ok(())
}

#[test]
fn explicit_class_rewrite_wins_over_escape_equivalent_derived_record()
-> Result<(), Box<dyn std::error::Error>> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "State.module.css".to_string(),
        style_source: r#".\E9 tat { color: red; }"#.to_string(),
    }];
    let context = OmenaQueryTransformExecutionContextV0 {
        class_name_rewrites: vec![OmenaQueryTransformClassNameRewriteV0 {
            original_name: "état".to_string(),
            rewritten_name: "_explicit".to_string(),
        }],
        ..OmenaQueryTransformExecutionContextV0::default()
    };

    let summary = execute_omena_query_consumer_build_style_sources_with_context(
        "State.module.css",
        &sources,
        &["css-modules-class-hashing".to_string()],
        &context,
        &[],
    )?;

    assert!(summary.execution.output_css.contains("._explicit"));
    assert!(!summary.execution.output_css.contains(".__tat_0"));
    Ok(())
}

#[test]
fn closed_world_bundle_projects_reachability_into_imported_styles()
-> Result<(), Box<dyn std::error::Error>> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "App.css".to_string(),
            style_source:
                r#"@import "./tokens.css"; .app { color: green; } .deadApp { color: red; }"#
                    .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "tokens.css".to_string(),
            style_source: ".token { color: blue; } .deadToken { color: gray; }".to_string(),
        },
    ];
    let context = OmenaQueryTransformExecutionContextV0 {
        reachable_class_names: vec!["app".to_string(), "token".to_string()],
        ..OmenaQueryTransformExecutionContextV0::default()
    };
    let summary = execute_omena_query_consumer_build_style_sources_with_context(
        "App.css",
        &sources,
        &["import-inline".to_string(), "tree-shake-class".to_string()],
        &context,
        &[],
    )?;

    assert!(summary.execution.output_css.contains(".app"));
    assert!(summary.execution.output_css.contains(".token"));
    assert!(summary.execution.output_css.contains(".deadApp"));
    assert!(summary.execution.output_css.contains(".deadToken"));
    let summary = crate::synthetic_usage_fixture::build(
        "App.css",
        &sources,
        &["import-inline".into(), "tree-shake-class".into()],
        &context,
        &[],
    )?;
    assert!(!summary.execution.output_css.contains(".deadApp"));
    assert!(!summary.execution.output_css.contains(".deadToken"));
    Ok(())
}

#[test]
fn consumer_build_style_sources_routes_transitive_design_token_aliases()
-> Result<(), Box<dyn std::error::Error>> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "Button.module.css".to_string(),
            style_source: r#"@import "./tokens.css"; .button { color: var(--alias); }"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "tokens.css".to_string(),
            style_source: ":root { --alias: var(--brand); --brand: red; }".to_string(),
        },
    ];
    let summary = execute_omena_query_consumer_build_style_sources(
        "Button.module.css",
        &sources,
        &[
            "import-inline".to_string(),
            "design-token-routing".to_string(),
            "print-css".to_string(),
        ],
        &[],
    )?;

    assert_eq!(summary.product, "omena-query.consumer-build-style-source");
    assert_eq!(summary.execution.design_token_routes.len(), 2);
    assert!(
        summary
            .execution
            .design_token_routes
            .iter()
            .any(
                |route| authored_custom_matches(&route.token_name, "--alias")
                    && route.routed_value == "var(--brand)"
            )
    );
    assert!(
        summary
            .execution
            .design_token_routes
            .iter()
            .any(
                |route| authored_custom_matches(&route.token_name, "--brand")
                    && route.routed_value == "red"
            )
    );
    assert!(!summary.execution.output_css.contains("@import"));
    assert!(
        summary
            .execution
            .output_css
            .contains(":root { --alias: red; --brand: red; }")
    );
    assert!(summary.execution.output_css.contains("color: red"));
    Ok(())
}

#[test]
fn derives_transform_context_with_static_stylesheet_module_evaluation() {
    let scss_summary = summarize_omena_query_transform_context_from_sources(
        "Button.module.scss",
        [(
            "Button.module.scss",
            "$brand: red; $accent: $brand; .button { color: $accent; }",
        )],
        &[],
    );
    let less_summary = summarize_omena_query_transform_context_from_sources(
        "Button.module.less",
        [(
            "Button.module.less",
            "@brand: red; @accent: @brand; .button { color: @accent; }",
        )],
        &[],
    );

    assert_eq!(
        scss_summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .button { color: red; }")
    );
    assert_eq!(
        scss_summary
            .context
            .scss_module_evaluation
            .as_ref()
            .and_then(|evaluation| evaluation.oracle.as_ref())
            .map(|oracle| (
                oracle.mode.as_str(),
                oracle.divergence_count,
                oracle.all_legacy_declaration_values_preserved,
                oracle.native_replacement_count,
                oracle.native_value_reference_count,
                oracle.native_resolved_value_count,
                oracle.native_raw_value_count,
                oracle.native_top_value_count,
            )),
        Some(("oracleOnly", 0, true, 1, 1, 1, 0, 0))
    );
    assert_eq!(
        less_summary
            .context
            .less_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .button { color: red; }")
    );
    assert_eq!(
        less_summary
            .context
            .less_module_evaluation
            .as_ref()
            .and_then(|evaluation| evaluation.oracle.as_ref())
            .map(|oracle| (
                oracle.mode.as_str(),
                oracle.divergence_count,
                oracle.all_legacy_declaration_values_preserved,
                oracle.native_replacement_count,
                oracle.native_value_reference_count,
                oracle.native_resolved_value_count,
                oracle.native_raw_value_count,
                oracle.native_top_value_count,
            )),
        Some(("oracleOnly", 0, true, 1, 1, 1, 0, 0))
    );
    assert!(
        scss_summary
            .ready_surfaces
            .contains(&"stylesheetModuleEvaluationProducer")
    );
    assert!(
        less_summary
            .ready_surfaces
            .contains(&"stylesheetModuleEvaluationProducer")
    );

    let declaration_only_summary = summarize_omena_query_transform_context_from_sources(
        "Tokens.module.scss",
        [(
            "Tokens.module.scss",
            "$unused: 1px; .button { color: red; }",
        )],
        &[],
    );
    assert_eq!(
        declaration_only_summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some(" .button { color: red; }")
    );

    let forward_reference_summary = summarize_omena_query_transform_context_from_sources(
        "Forward.module.scss",
        [(
            "Forward.module.scss",
            "$accent: $brand; $brand: red; .button { color: $accent; }",
        )],
        &[],
    );
    assert_eq!(
        forward_reference_summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("$accent: $brand; $brand: red; .button { color: $accent; }")
    );
    assert_eq!(
        forward_reference_summary
            .context
            .scss_module_evaluation
            .as_ref()
            .and_then(|evaluation| evaluation.oracle.as_ref())
            .map(|oracle| (
                oracle.mode.as_str(),
                oracle.divergence_count,
                oracle.all_legacy_declaration_values_preserved,
                oracle.native_replacement_count,
                oracle.native_value_reference_count,
                oracle.native_resolved_value_count,
                oracle.native_raw_value_count,
                oracle.native_top_value_count,
            )),
        Some(("oracleOnly", 0, true, 0, 1, 0, 0, 1))
    );
}

#[test]
fn derives_import_aware_static_stylesheet_module_evaluation() {
    let scss_summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            ("/tmp/tokens.scss", "$brand: red; .base { color: blue; }"),
            (
                "/tmp/App.module.scss",
                r#"@import "./tokens.scss"; .button { color: $brand; }"#,
            ),
        ],
        &[],
    );
    let less_summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.less",
        [
            ("/tmp/tokens.less", "@brand: red; .base { color: blue; }"),
            (
                "/tmp/App.module.less",
                r#"@import "./tokens.less"; .button { color: @brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(scss_summary.import_inline_count, 1);
    assert_eq!(less_summary.import_inline_count, 1);
    assert_eq!(
        scss_summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some(" .base { color: blue; } .button { color: red; }")
    );
    assert_eq!(
        less_summary
            .context
            .less_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some(" .base { color: blue; } .button { color: red; }")
    );
}

#[test]
fn derives_scss_use_aware_static_stylesheet_module_evaluation() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: red; $gap: 8px; .base { color: blue; }",
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./tokens" as tokens; .button { color: tokens.$brand; margin: tokens.$gap; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: blue; } .button { color: red; margin: 8px; }")
    );
}

#[test]
fn derives_scss_use_aware_static_stylesheet_module_evaluation_without_duplicate_css_side_effects() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            ("/tmp/tokens.scss", "$brand: red; .base { color: $brand; }"),
            (
                "/tmp/App.module.scss",
                r#"@use "./tokens" as a; @use "./tokens" as b; .button { color: a.$brand; border-color: b.$brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some(" .base { color: red; }  .button { color: red; border-color: red; }")
    );
}

#[test]
fn derives_wildcard_scss_use_aware_static_stylesheet_module_evaluation() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: red; $gap: 8px; .base { color: blue; }",
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./tokens" as *; .button { color: $brand; margin: $gap; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: blue; } .button { color: red; margin: 8px; }")
    );
}

#[test]
fn derives_forwarded_scss_use_aware_static_stylesheet_module_evaluation() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: red; $gap: 8px; .base { color: blue; }",
            ),
            ("/tmp/theme.scss", r#"@forward "./tokens" show $brand;"#),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; .button { color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: blue; } .button { color: red; }")
    );
}

#[test]
fn derives_forwarded_scss_module_evaluation_without_duplicate_css_side_effects() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            ("/tmp/tokens.scss", "$brand: red; .base { color: $brand; }"),
            (
                "/tmp/theme.scss",
                r#"@forward "./tokens"; @forward "./tokens";"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; .button { color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some(" .base { color: red; }  .button { color: red; }")
    );
}

#[test]
fn derives_configured_scss_use_aware_static_stylesheet_module_evaluation() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./tokens" as tokens with ($brand: red); .button { color: tokens.$brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: red; } .button { color: red; }")
    );
}

#[test]
fn sass_module_resolution_flags_non_default_configured_variables() -> Result<(), String> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue; .base { color: $brand; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source:
                r#"@use "./tokens" as tokens with ($brand: red); .button { color: tokens.$brand; }"#
                    .to_string(),
        },
    ];

    let resolution = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );
    let edge = resolution
        .edges
        .iter()
        .find(|edge| edge.from_style_path == "/tmp/App.module.scss")
        .ok_or_else(|| format!("App should have a resolved Sass module edge: {resolution:?}"))?;

    assert_eq!(
        edge.invalid_configuration_variable_names,
        vec!["brand".to_string()]
    );
    Ok(())
}

#[test]
fn sass_module_resolution_tracks_repeated_source_configuration_per_rule() -> Result<(), String> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue !default; .base { color: $brand; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./tokens" as redTokens with ($brand: red); @use "./tokens" as blueTokens with ($brand: blue);"#.to_string(),
        },
    ];

    let resolution = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );
    let signatures = resolution
        .edges
        .iter()
        .filter(|edge| edge.from_style_path == "/tmp/App.module.scss" && edge.source == "./tokens")
        .map(|edge| edge.configuration_signature.as_str())
        .collect::<Vec<_>>();
    let rule_ordinals = resolution
        .edges
        .iter()
        .filter(|edge| edge.from_style_path == "/tmp/App.module.scss" && edge.source == "./tokens")
        .map(|edge| edge.rule_ordinal)
        .collect::<Vec<_>>();

    assert!(
        signatures
            .iter()
            .any(|signature| signature.contains("brand=3:red")),
        "{resolution:?}"
    );
    assert!(
        signatures
            .iter()
            .any(|signature| signature.contains("brand=4:blue")),
        "{resolution:?}"
    );
    assert_eq!(rule_ordinals, vec![0, 1], "{resolution:?}");
    Ok(())
}

#[test]
fn sass_module_resolution_direct_api_uses_expected_execution_path() -> Result<(), String> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue !default; .base { color: $brand; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./tokens" as tokens; .button { color: tokens.$brand; }"#
                .to_string(),
        },
    ];

    reset_sass_module_resolution_direct_recompute_count_for_test();
    #[cfg(feature = "salsa-memo")]
    reset_committed_style_semantic_graph_compute_count_for_test();
    let first = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );
    let second = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );

    assert_eq!(first, second);
    #[cfg(not(feature = "salsa-memo"))]
    assert_eq!(
        read_sass_module_resolution_direct_recompute_count_for_test(),
        2,
        "the direct Sass module resolution API records one recompute per request",
    );
    #[cfg(feature = "salsa-memo")]
    {
        assert_eq!(
            read_sass_module_resolution_direct_recompute_count_for_test(),
            0,
            "feature-enabled Sass module resolution should read committed graph selectors",
        );
        assert_eq!(
            read_committed_style_semantic_graph_compute_count_for_test(),
            2,
            "each public direct request should commit one graph before lookup",
        );
    }
    Ok(())
}

#[test]
fn style_semantic_graph_batch_direct_api_uses_expected_execution_path() -> Result<(), String> {
    let sources = [
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/base.module.scss".to_string(),
            style_source: ".base { color: red; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/button.module.scss".to_string(),
            style_source: r#".button { composes: base from "./base.module.scss"; }"#.to_string(),
        },
    ];
    let input = EngineInputV2 {
        workspace: None,
        version: "2".to_string(),
        sources: Vec::new(),
        styles: Vec::new(),
        type_facts: Vec::new(),
    };

    #[cfg(feature = "salsa-memo")]
    reset_committed_style_semantic_graph_compute_count_for_test();
    let first =
        summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests(
            sources
                .iter()
                .map(|source| (source.style_path.as_str(), source.style_source.as_str())),
            &input,
            &[],
        );
    let second =
        summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests(
            sources
                .iter()
                .map(|source| (source.style_path.as_str(), source.style_source.as_str())),
            &input,
            &[],
        );

    assert_eq!(
        serde_json::to_value(&first)
            .map_err(|error| format!("serialize first semantic graph batch: {error}"))?,
        serde_json::to_value(&second)
            .map_err(|error| format!("serialize second semantic graph batch: {error}"))?,
    );
    #[cfg(feature = "salsa-memo")]
    assert_eq!(
        read_committed_style_semantic_graph_compute_count_for_test(),
        2,
        "feature-enabled semantic graph batch should read committed graph selectors",
    );
    Ok(())
}

#[test]
fn sass_module_resolution_tracks_repeated_forward_configuration_per_rule() -> Result<(), String> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue !default; .base { color: $brand; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/theme.scss".to_string(),
            style_source: r#"@forward "./tokens" with ($brand: red); @forward "./tokens" with ($brand: blue);"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./theme" as theme;"#.to_string(),
        },
    ];

    let resolution = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );
    let signatures = resolution
        .edges
        .iter()
        .filter(|edge| edge.from_style_path == "/tmp/theme.scss" && edge.source == "./tokens")
        .map(|edge| edge.configuration_signature.as_str())
        .collect::<Vec<_>>();
    let rule_ordinals = resolution
        .edges
        .iter()
        .filter(|edge| edge.from_style_path == "/tmp/theme.scss" && edge.source == "./tokens")
        .map(|edge| edge.rule_ordinal)
        .collect::<Vec<_>>();

    assert!(
        signatures
            .iter()
            .any(|signature| signature.contains("brand=3:red")),
        "{resolution:?}"
    );
    assert!(
        signatures
            .iter()
            .any(|signature| signature.contains("brand=4:blue")),
        "{resolution:?}"
    );
    assert_eq!(rule_ordinals, vec![0, 1], "{resolution:?}");
    Ok(())
}

#[test]
fn sass_module_graph_closure_preserves_parallel_forward_configurations() -> Result<(), String> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue !default; .base { color: $brand; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/theme.scss".to_string(),
            style_source: r#"@forward "./tokens" with ($brand: red); @forward "./tokens" with ($brand: blue);"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./theme" as theme;"#.to_string(),
        },
    ];

    let resolution = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );
    let signatures = resolution
        .graph_closure_edges
        .iter()
        .filter(|edge| {
            edge.from_style_path == "/tmp/App.module.scss"
                && edge.target_style_path == "/tmp/tokens.scss"
        })
        .map(|edge| edge.configuration_signature.as_str())
        .collect::<Vec<_>>();

    assert!(
        signatures
            .iter()
            .any(|signature| signature.contains("brand=3:red")),
        "{resolution:?}"
    );
    assert!(
        signatures
            .iter()
            .any(|signature| signature.contains("brand=4:blue")),
        "{resolution:?}"
    );
    Ok(())
}

#[test]
fn derives_configured_scss_forward_aware_static_stylesheet_module_evaluation() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/theme.scss",
                r#"@forward "./tokens" with ($brand: red);"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; .button { color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: red; } .button { color: red; }")
    );
}

#[test]
fn applies_scss_use_configuration_to_forwarded_module_instance() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            ("/tmp/theme.scss", r#"@forward "./tokens";"#),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme with ($brand: red); .button { color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: blue; }"));
    assert!(evaluated_css.contains(".button { color: red; }"));
}

#[test]
fn applies_scss_use_configuration_to_prefixed_forwarded_module_instance() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            ("/tmp/theme.scss", r#"@forward "./tokens" as token-*;"#),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme with ($token-brand: red); .button { color: theme.$token-brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: blue; }"));
    assert!(evaluated_css.contains(".button { color: red; }"));
}

#[test]
fn applies_forward_default_configuration_until_downstream_override() {
    let no_override_summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/theme.scss",
                r#"@forward "./tokens" with ($brand: red !default);"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; .button { color: theme.$brand; }"#,
            ),
        ],
        &[],
    );
    let override_summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/theme.scss",
                r#"@forward "./tokens" with ($brand: red !default);"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme with ($brand: green); .button { color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    let no_override_css = no_override_summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert!(no_override_css.contains(".base { color: red; }"));
    assert!(no_override_css.contains(".button { color: red; }"));

    let override_css = override_summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert!(override_css.contains(".base { color: green; }"));
    assert!(override_css.contains(".button { color: green; }"));
    assert!(!override_css.contains(".base { color: red; }"));
}

#[test]
fn sass_module_resolution_flags_downstream_configuration_after_non_default_forward()
-> Result<(), String> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue !default; .base { color: $brand; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/theme.scss".to_string(),
            style_source: r#"@forward "./tokens" with ($brand: red);"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./theme" as theme with ($brand: green);"#.to_string(),
        },
    ];

    let resolution = summarize_omena_query_sass_module_cross_file_resolution_for_workspace(
        sources.as_slice(),
        &[],
        &[],
        &[],
    );
    let edge = resolution
        .edges
        .iter()
        .find(|edge| edge.from_style_path == "/tmp/App.module.scss")
        .ok_or_else(|| format!("App should have a resolved Sass module edge: {resolution:?}"))?;

    assert_eq!(
        edge.invalid_configuration_variable_names,
        vec!["brand".to_string()]
    );
    Ok(())
}

#[test]
fn shares_configured_scss_module_instances_across_transitive_consumers() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/theme-a.scss",
                r#"@forward "./tokens" with ($brand: red);"#,
            ),
            (
                "/tmp/theme-b.scss",
                r#"@forward "./tokens" with ($brand: red);"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme-a" as a; @use "./theme-b" as b; .button { color: a.$brand; border-color: b.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(evaluated_css.contains(".button { color: red; border-color: red; }"));
}

#[test]
fn resolves_transform_context_style_references_through_tsconfig_aliases() {
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0 {
        package_manifests: vec![],
        tsconfig_path_mappings: vec![OmenaQueryTsconfigPathMappingV0 {
            base_path: "/workspace".to_string(),
            pattern: "@styles/*".to_string(),
            target_patterns: vec!["src/styles/*".to_string()],
        }],
        bundler_path_mappings: vec![],
        ..Default::default()
    };

    let scss_summary = summarize_omena_query_transform_context_from_sources_with_resolution_inputs(
        "/workspace/src/components/App.module.scss",
        [
            (
                "/workspace/src/styles/_tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/workspace/src/components/App.module.scss",
                r#"@use "@styles/tokens" as tokens with ($brand: red); .button { color: tokens.$brand; }"#,
            ),
        ],
        &resolution_inputs,
    );
    let evaluated_css = scss_summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert!(evaluated_css.contains(".base { color: red; }"));
    assert!(evaluated_css.contains(".button { color: red; }"));
    assert!(!evaluated_css.contains(".base { color: blue; }"));

    let value_summary = summarize_omena_query_transform_context_from_sources_with_resolution_inputs(
        "/workspace/src/components/Values.module.css",
        [
            (
                "/workspace/src/styles/tokens.module.css",
                "@value primary: #fff;",
            ),
            (
                "/workspace/src/components/Values.module.css",
                r#"@value primary as brand from "@styles/tokens.module.css"; .btn { color: brand; }"#,
            ),
        ],
        &resolution_inputs,
    );
    assert_eq!(
        value_summary
            .context
            .css_module_value_resolutions
            .iter()
            .map(|resolution| {
                (
                    resolution.local_name.as_str(),
                    resolution.resolved_value.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        vec![("brand", "#fff")]
    );

    let composes_summary =
        summarize_omena_query_transform_context_from_sources_with_resolution_inputs(
            "/workspace/src/components/Composes.module.scss",
            [
                (
                    "/workspace/src/styles/base.module.scss",
                    ".foundation { display: block; } .base { composes: foundation; color: red; }",
                ),
                (
                    "/workspace/src/components/Composes.module.scss",
                    r#".btn { composes: base from "@styles/base.module.scss"; color: blue; }"#,
                ),
            ],
            &resolution_inputs,
        );
    assert_eq!(composes_summary.css_module_composes_resolution_count, 1);
    assert_eq!(
        composes_summary.context.css_module_composes_resolutions[0].local_class_name,
        "btn"
    );
    assert_eq!(
        composes_summary.context.css_module_composes_resolutions[0].exported_class_names,
        vec!["base", "btn", "foundation"]
    );
}

#[test]
fn shares_preconfigured_scss_module_instance_with_unconfigured_transitive_forward() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            ("/tmp/theme.scss", r#"@forward "./tokens";"#),
            (
                "/tmp/App.module.scss",
                r#"@use "./tokens" as tokens with ($brand: red); @use "./theme" as theme; .button { color: tokens.$brand; border-color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: blue; }"));
    assert!(evaluated_css.contains(".button { color: red; border-color: red; }"));
}

#[test]
fn shares_scss_module_identity_across_relative_and_load_path_routes() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/pkg-root/components/App.module.scss",
        [
            (
                "/pkg-root/src/scss/design-system.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/pkg-root/components/App.module.scss",
                r#"@use "../src/scss/design-system.scss" as rel with ($brand: red); @use "src/scss/design-system.scss" as lp; .button { color: rel.$brand; border-color: lp.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: blue; }"));
    assert!(evaluated_css.contains(".button { color: red; border-color: red; }"));
}

#[test]
fn imports_scss_module_public_variables_from_used_imported_file() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/workspace/components/App.module.scss",
        [
            (
                "/workspace/theme/_tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/workspace/theme/_api.scss",
                r#"@use "./tokens" as tokens with ($brand: red); $brand: tokens.$brand; .api { color: $brand; }"#,
            ),
            (
                "/workspace/components/App.module.scss",
                r#"@import "../theme/api"; .button { color: $brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(evaluated_css.contains(".api { color: red; }"));
    assert!(evaluated_css.contains(".button { color: red; }"));
    assert!(!evaluated_css.contains("tokens.$brand"), "{evaluated_css}");
}

#[test]
fn preserves_unconfigured_scss_module_instance_before_later_configuration() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            ("/tmp/theme.scss", r#"@forward "./tokens";"#),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; @use "./tokens" as tokens with ($brand: red); .button { color: tokens.$brand; border-color: theme.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: blue; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: red; }"));
    assert!(evaluated_css.contains(r#"@use "./tokens" as tokens with ($brand: red)"#));
    assert!(evaluated_css.contains(".button { color: tokens.$brand; border-color: blue; }"));
}

#[test]
fn preserves_conflicting_scss_module_configuration_boundary() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/theme-red.scss",
                r#"@forward "./tokens" with ($brand: red);"#,
            ),
            (
                "/tmp/theme-blue.scss",
                r#"@forward "./tokens" with ($brand: blue);"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme-red" as redTheme; @use "./theme-blue" as blueTheme; .button { color: redTheme.$brand; border-color: blueTheme.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: blue; }"));
    assert!(evaluated_css.contains(r#"@use "./theme-blue" as blueTheme"#));
    assert!(evaluated_css.contains(".button { color: red; border-color: blueTheme.$brand; }"));
}

#[test]
fn preserves_conflicting_scss_module_configuration_for_repeated_source_use() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: blue !default; .base { color: $brand; }",
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./tokens" as redTokens with ($brand: red); @use "./tokens" as blueTokens with ($brand: blue); .button { color: redTokens.$brand; border-color: blueTokens.$brand; }"#,
            ),
        ],
        &[],
    );

    let evaluated_css = summary
        .context
        .scss_module_evaluation
        .as_ref()
        .map(|evaluation| evaluation.evaluated_css.as_str())
        .unwrap_or_default();
    assert_eq!(evaluated_css.matches(".base { color: red; }").count(), 1);
    assert!(!evaluated_css.contains(".base { color: blue; }"));
    assert!(
        evaluated_css.contains(r#"@use "./tokens" as blueTokens with ($brand: blue)"#),
        "{evaluated_css}"
    );
    assert!(evaluated_css.contains(".button { color: red; border-color: blueTokens.$brand; }"));
}

#[test]
fn derives_prefixed_scss_forward_aware_static_stylesheet_module_evaluation() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: red; $gap: 8px; .base { color: $brand; }",
            ),
            (
                "/tmp/theme.scss",
                r#"@forward "./tokens" as token-* show $token-brand;"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; .button { color: theme.$token-brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: red; } .button { color: red; }")
    );
}

#[test]
fn derives_prefixed_scss_forward_hide_filters_after_prefixing() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/tokens.scss",
                "$brand: red; $gap: 8px; .base { color: $brand; }",
            ),
            (
                "/tmp/theme.scss",
                r#"@forward "./tokens" as token-* hide $token-gap;"#,
            ),
            (
                "/tmp/App.module.scss",
                r#"@use "./theme" as theme; .button { color: theme.$token-brand; margin: theme.$token-gap; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(
        summary
            .context
            .scss_module_evaluation
            .as_ref()
            .map(|evaluation| evaluation.evaluated_css.as_str()),
        Some("  .base { color: red; } .button { color: red; margin: theme.$token-gap; }")
    );
}

#[test]
fn derives_transform_context_with_cross_file_value_resolutions() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.css",
        [
            (
                "/tmp/tokens.module.css",
                "@value primary: #fff; @value gap: 8px; @value alias: primary;",
            ),
            (
                "/tmp/App.module.css",
                r#"@value primary as brand, gap, alias from "./tokens.module.css"; .btn { color: brand; margin: gap; border-color: alias; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(summary.product, "omena-query.transform-context");
    assert_eq!(summary.css_module_value_resolution_count, 3);
    assert_eq!(
        summary
            .context
            .css_module_value_resolutions
            .iter()
            .map(|resolution| {
                (
                    resolution.local_name.as_str(),
                    resolution.resolved_value.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        vec![("alias", "#fff"), ("brand", "#fff"), ("gap", "8px")]
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"cssModuleValueResolutionProducer")
    );
}

#[test]
fn derives_transform_context_with_transitive_cross_file_value_resolutions() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.css",
        [
            ("/tmp/base.module.css", "@value primary: #fff;"),
            (
                "/tmp/tokens.module.css",
                r#"@value primary from "./base.module.css"; @value alias: primary;"#,
            ),
            (
                "/tmp/App.module.css",
                r#"@value alias as brand from "./tokens.module.css"; .btn { color: brand; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(summary.product, "omena-query.transform-context");
    assert_eq!(summary.css_module_value_resolution_count, 1);
    assert_eq!(
        summary
            .context
            .css_module_value_resolutions
            .iter()
            .map(|resolution| {
                (
                    resolution.local_name.as_str(),
                    resolution.resolved_value.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        vec![("brand", "#fff")]
    );
}

#[test]
fn consumer_build_resolves_cross_file_css_modules_values_through_query_context()
-> Result<(), Box<dyn std::error::Error>> {
    let summary = execute_omena_query_consumer_build_style_sources(
        "/tmp/App.module.css",
        &[
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/tokens.module.css".to_string(),
                style_source: "@value primary: #fff; @value gap: 8px;".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/App.module.css".to_string(),
                style_source: r#"@value primary as brand, gap from "./tokens.module.css"; .btn { color: brand; margin: gap; } @media (min-width: gap) { .btn { color: brand; } }"#.to_string(),
            },
        ],
        &["value-resolution".to_string(), "print-css".to_string()],
        &[],
    )?;

    assert_eq!(summary.product, "omena-query.consumer-build-style-source");
    assert_eq!(
        summary.execution.output_css,
        r#" .btn { color: #fff; margin: 8px; } @media (min-width: 8px) { .btn { color: #fff; } }"#
    );
    assert_eq!(summary.execution.mutation_count, 5);
    assert!(
        summary
            .ready_surfaces
            .contains(&"multiSourceTransformContextProducer")
    );
    Ok(())
}

#[test]
fn consumer_build_resolves_css_modules_values_through_canonical_value_lattice()
-> Result<(), Box<dyn std::error::Error>> {
    let summary = execute_omena_query_consumer_build_style_sources(
        "/tmp/App.module.css",
        &[
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/tokens.module.css".to_string(),
                style_source: "@value gap: 0px; @value ratio: 0%;".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/App.module.css".to_string(),
                style_source:
                    r#"@value gap, ratio from "./tokens.module.css"; .btn { margin: gap; padding: ratio; }"#
                        .to_string(),
            },
        ],
        &["value-resolution".to_string(), "print-css".to_string()],
        &[],
    )?;

    assert_eq!(
        summary.execution.output_css,
        r#" .btn { margin: 0; padding: 0%; }"#
    );
    Ok(())
}

// Fence for the NON-ZERO cross-file value canonicalization (#2 keep-and-fence, B). A
// cross-file-resolved @value is a TOUCHED region; canonicalizing it through the same sound
// allowlist normalizes the emitted bytes. Under [value-resolution, print-css] each resolved
// token is canonicalized independently (no shorthand-combining in the pass list), so
// `1.0px`->`1px` and `50.0%`->`50%` per token; a `var()` value stays byte-faithful.
#[test]
fn consumer_build_canonicalizes_nonzero_cross_file_values() -> Result<(), Box<dyn std::error::Error>>
{
    let summary = execute_omena_query_consumer_build_style_sources(
        "/tmp/App.module.css",
        &[
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/tokens.module.css".to_string(),
                style_source: "@value pad: 1.0px; @value frac: 50.0%;".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/App.module.css".to_string(),
                style_source:
                    r#"@value pad, frac from "./tokens.module.css"; .btn { padding: pad pad pad pad; width: frac; }"#
                        .to_string(),
            },
        ],
        &["value-resolution".to_string(), "print-css".to_string()],
        &[],
    )?;

    assert_eq!(
        summary.execution.output_css,
        r#" .btn { padding: 1px 1px 1px 1px; width: 50%; }"#
    );
    Ok(())
}

#[test]
fn consumer_build_resolves_css_modules_values_through_tsconfig_aliases()
-> Result<(), Box<dyn std::error::Error>> {
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0 {
        package_manifests: vec![],
        tsconfig_path_mappings: vec![OmenaQueryTsconfigPathMappingV0 {
            base_path: "/workspace".to_string(),
            pattern: "@styles/*".to_string(),
            target_patterns: vec!["src/styles/*".to_string()],
        }],
        bundler_path_mappings: vec![],
        ..Default::default()
    };
    let summary = execute_omena_query_consumer_build_style_sources_with_context_and_resolution_inputs(
        "/workspace/src/components/App.module.css",
        &[
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/src/styles/tokens.module.css".to_string(),
                style_source: "@value primary: #fff; @value gap: 8px;".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/src/components/App.module.css".to_string(),
                style_source: r#"@value primary as brand, gap from "@styles/tokens.module.css"; .btn { color: brand; margin: gap; }"#.to_string(),
            },
        ],
        &["value-resolution".to_string(), "print-css".to_string()],
        &OmenaQueryTransformExecutionContextV0::default(),
        &resolution_inputs,
    )?;

    assert_eq!(
        summary.execution.output_css,
        r#" .btn { color: #fff; margin: 8px; }"#
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"multiSourceTransformContextProducer")
    );
    Ok(())
}

#[test]
fn consumer_build_resolves_transitive_cross_file_css_modules_values_through_query_context()
-> Result<(), Box<dyn std::error::Error>> {
    let summary = execute_omena_query_consumer_build_style_sources(
        "/tmp/App.module.css",
        &[
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/base.module.css".to_string(),
                style_source: "@value primary: #fff;".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/tokens.module.css".to_string(),
                style_source: r#"@value primary from "./base.module.css"; @value alias: primary;"#
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/App.module.css".to_string(),
                style_source:
                    r#"@value alias as brand from "./tokens.module.css"; .btn { color: brand; }"#
                        .to_string(),
            },
        ],
        &["value-resolution".to_string(), "print-css".to_string()],
        &[],
    )?;

    assert_eq!(summary.product, "omena-query.consumer-build-style-source");
    assert_eq!(summary.execution.output_css, r#" .btn { color: #fff; }"#);
    assert_eq!(summary.execution.mutation_count, 2);
    assert!(
        summary
            .ready_surfaces
            .contains(&"multiSourceTransformContextProducer")
    );
    Ok(())
}

#[test]
fn derives_transform_context_with_cross_file_composes_closure() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/tmp/App.module.scss",
        [
            (
                "/tmp/base.module.scss",
                ".foundation { display: block; } .base { composes: foundation; color: red; }",
            ),
            (
                "/tmp/App.module.scss",
                r#".btn { composes: base from "./base.module.scss"; color: blue; }"#,
            ),
        ],
        &[],
    );

    assert_eq!(summary.css_module_composes_resolution_count, 1);
    assert_eq!(
        summary.context.css_module_composes_resolutions[0].local_class_name,
        "btn"
    );
    assert_eq!(
        summary.context.css_module_composes_resolutions[0].exported_class_names,
        vec!["base", "btn", "foundation"]
    );
}

#[test]
fn derives_transform_context_from_package_manifest_style_exports() {
    let summary = summarize_omena_query_transform_context_from_sources(
        "/fake/workspace/src/App.module.css",
        [
            (
                "/fake/workspace/src/App.module.css",
                r#"@import "@design/tokens/theme"; .button { color: var(--brand); }"#,
            ),
            (
                "/fake/workspace/node_modules/@design/tokens/dist/theme.css",
                ":root { --brand: package; }",
            ),
        ],
        &[OmenaQueryStylePackageManifestV0 {
            package_json_path: "/fake/workspace/node_modules/@design/tokens/package.json"
                .to_string(),
            package_json_source: r#"{"exports":{"./theme":{"style":"./dist/theme.css"}}}"#
                .to_string(),
        }],
    );

    assert_eq!(summary.import_inline_count, 1);
    assert_eq!(summary.design_token_route_count, 1);
    assert_eq!(
        summary.context.import_inlines[0].import_source,
        "@design/tokens/theme"
    );
    assert_eq!(
        summary.context.import_inlines[0].replacement_css,
        ":root { --brand: package; }"
    );
    assert!(authored_custom_matches(
        &summary.context.design_token_routes[0].token_name,
        "--brand"
    ));
    assert_eq!(
        summary.context.design_token_routes[0].routed_value,
        "package"
    );
}

#[test]
#[cfg(feature = "sif-attestation")]
fn bridge_resolution_refuses_unverified_recorded_verdict() -> Result<(), Box<dyn std::error::Error>>
{
    let root = std::env::temp_dir().join(format!(
        "omena-query-recorded-sif-verdict-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(root.as_path());
    std::fs::create_dir_all(root.as_path())?;
    let style = root.join("tokens.scss");
    let source = "$brand: #0af;\n";
    std::fs::write(style.as_path(), source)?;
    let canonical_style = std::fs::canonicalize(style.as_path())?;
    let canonical_url = format!("file://{}", canonical_style.display());
    let sif = omena_sif::generate_static_omena_sif_v1(omena_sif::OmenaSifStaticGeneratorInputV1 {
        canonical_url: canonical_url.as_str(),
        source,
        syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
    })?;
    let sif_hash = omena_sif::compute_omena_sif_artifact_hash_v1(&sif)?;
    let verdict = omena_sif::OmenaSifShardRecordedVerdictV1 {
        schema_version: omena_sif::OMENA_SIF_SHARD_RECORDED_VERDICT_SCHEMA_VERSION_V1.to_string(),
        product: omena_sif::OMENA_SIF_SHARD_RECORDED_VERDICT_PRODUCT_V1.to_string(),
        verification_owner: omena_sif::OMENA_SIF_SHARD_VERIFICATION_OWNER_V1.to_string(),
        canonical_url: canonical_url.clone(),
        sif_hash: sif_hash.clone(),
        trust_tier: omena_sif::OmenaSifTrustTierV1::T2,
        signature: omena_sif::OmenaSifShardSignatureV1 {
            algorithm_version: omena_sif::OMENA_SIF_SHARD_SIGNATURE_ALGORITHM_VERSION_V1
                .to_string(),
            reference: "fixture:keyless-attestation".to_string(),
            signed_payload_digest: sif_hash.clone(),
        },
    };
    let cache_root = root.join(".cache/omena");
    let verdict_dir = cache_root.join(omena_sif::OMENA_SIF_SHARD_VERDICT_DIR_V1);
    std::fs::create_dir_all(verdict_dir.as_path())?;
    let address = omena_sif::compute_omena_sif_shard_recorded_verdict_address_v1(
        canonical_url.as_str(),
        &sif_hash,
    )?;
    let verdict_file = address
        .as_str()
        .strip_prefix("blake3:")
        .ok_or_else(|| std::io::Error::other("verdict address"))?;
    std::fs::write(
        verdict_dir.join(format!("{verdict_file}.json")),
        omena_sif::write_omena_sif_shard_recorded_verdict_json_v1(&verdict)?,
    )?;
    let storage =
        omena_bridge::OmenaBridgeExternalSifStorageV0::from_workspace_cache_root(cache_root);
    let trusted =
        crate::resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage_and_trust(
            std::iter::once((canonical_url.clone(), canonical_url.clone())),
            &[],
            &crate::OmenaQueryStyleResolutionInputsV0::default(),
            &storage,
        );

    assert_eq!(trusted.resolution.external_sifs.len(), 1);
    assert_eq!(trusted.trust_records.len(), 1);
    assert_eq!(trusted.trust_records[0].canonical_url, canonical_url);
    assert_eq!(
        trusted.trust_records[0].trust_tier,
        omena_sif::OmenaSifTrustTierV1::T1
    );
    assert_eq!(
        trusted.trust_records[0].trust_source,
        crate::OmenaQueryExternalSifTrustSourceV1::UnsignedLegacy
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
#[cfg(feature = "sif-attestation")]
fn bridge_resolution_rechecks_the_published_subject_at_the_query_boundary()
-> Result<(), Box<dyn std::error::Error>> {
    const BUNDLE_SHA256: &str = "0c99e37ac1b1d3cbfd677416a74218c9a1ca8e28c3aac95c7614549f3b3b0ce1";
    const PUBLISHED_URL: &str = "pkg:omena-fixture/external-sif-trust.css";
    let root = std::env::temp_dir().join(format!(
        "omena-query-published-sif-subject-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(root.as_path());
    std::fs::create_dir_all(root.as_path())?;
    let style = root.join("CssOnly.module.css");
    let source = include_str!("../../../../examples/src/scenarios/08-css-only/CssOnly.module.css");
    std::fs::write(style.as_path(), source)?;
    let resolved_url = format!(
        "file://{}",
        std::fs::canonicalize(style.as_path())?.display()
    );
    let published_sif = omena_sif::read_omena_sif_json_v1(
        include_str!("../../omena-bridge/tests/fixtures/published-sif-attestation.sif.json")
            .trim_end(),
    )?;
    let regenerated =
        omena_sif::generate_static_omena_sif_v1(omena_sif::OmenaSifStaticGeneratorInputV1 {
            canonical_url: PUBLISHED_URL,
            source,
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Css,
        })?;
    assert_eq!(regenerated, published_sif);

    let cache_root = root.join("cache");
    let storage =
        omena_bridge::OmenaBridgeExternalSifStorageV0::from_workspace_cache_root(cache_root);
    let verdict_dir = storage
        .recorded_verdict_dir()
        .ok_or_else(|| std::io::Error::other("recorded verdict directory"))?;
    let bundle_reference = format!("bundles-v1/{BUNDLE_SHA256}.sigstore.json");
    let bundle_path = verdict_dir.join(bundle_reference.as_str());
    std::fs::create_dir_all(
        bundle_path
            .parent()
            .ok_or_else(|| std::io::Error::other("bundle parent"))?,
    )?;
    std::fs::write(
        bundle_path.as_path(),
        include_bytes!("../../omena-bridge/tests/fixtures/published-sif-attestation.sigstore.json"),
    )?;
    let sif_hash = omena_sif::compute_omena_sif_artifact_hash_v1(&published_sif)?;
    let verdict = omena_sif::OmenaSifShardRecordedVerdictV1 {
        schema_version: omena_sif::OMENA_SIF_SHARD_RECORDED_VERDICT_SCHEMA_VERSION_V1.to_string(),
        product: omena_sif::OMENA_SIF_SHARD_RECORDED_VERDICT_PRODUCT_V1.to_string(),
        verification_owner: omena_sif::OMENA_SIF_SHARD_VERIFICATION_OWNER_V1.to_string(),
        canonical_url: PUBLISHED_URL.to_string(),
        sif_hash: sif_hash.clone(),
        trust_tier: omena_sif::OmenaSifTrustTierV1::T3,
        signature: omena_sif::OmenaSifShardSignatureV1 {
            algorithm_version: omena_sif::OMENA_SIF_SHARD_SIGNATURE_ALGORITHM_VERSION_V1
                .to_string(),
            reference: bundle_reference,
            signed_payload_digest: sif_hash.clone(),
        },
    };
    let verdict_address =
        omena_sif::compute_omena_sif_shard_recorded_verdict_address_v1(PUBLISHED_URL, &sif_hash)?;
    let verdict_name = verdict_address
        .as_str()
        .strip_prefix("blake3:")
        .ok_or_else(|| std::io::Error::other("recorded verdict address"))?;
    std::fs::write(
        verdict_dir.join(format!("{verdict_name}.json")),
        omena_sif::write_omena_sif_shard_recorded_verdict_json_v1(&verdict)?,
    )?;

    let resolve = || {
        crate::resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage_and_trust(
            std::iter::once((PUBLISHED_URL.to_string(), resolved_url.clone())),
            &[],
            &crate::OmenaQueryStyleResolutionInputsV0::default(),
            &storage,
        )
    };
    let elevated = resolve();
    assert_eq!(elevated.resolution.external_sifs.len(), 1);
    assert_eq!(
        elevated.resolution.external_sifs[0].canonical_url,
        PUBLISHED_URL
    );
    assert_eq!(elevated.resolution.external_sifs[0].sif, published_sif);
    assert_eq!(elevated.trust_records.len(), 1);
    assert_eq!(
        elevated.trust_records[0].trust_tier,
        omena_sif::OmenaSifTrustTierV1::T3
    );
    assert_eq!(
        elevated.trust_records[0].trust_source,
        crate::OmenaQueryExternalSifTrustSourceV1::RecordedVerdict
    );

    let poisoned_source = format!("{source}\n/* substituted after publication */\n");
    std::fs::write(style.as_path(), poisoned_source.as_str())?;
    let poisoned_sif =
        omena_sif::generate_static_omena_sif_v1(omena_sif::OmenaSifStaticGeneratorInputV1 {
            canonical_url: PUBLISHED_URL,
            source: poisoned_source.as_str(),
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Css,
        })?;
    let poisoned_hash = omena_sif::compute_omena_sif_artifact_hash_v1(&poisoned_sif)?;
    let poisoned_verdict = omena_sif::OmenaSifShardRecordedVerdictV1 {
        canonical_url: PUBLISHED_URL.to_string(),
        sif_hash: poisoned_hash.clone(),
        signature: omena_sif::OmenaSifShardSignatureV1 {
            algorithm_version: omena_sif::OMENA_SIF_SHARD_SIGNATURE_ALGORITHM_VERSION_V1
                .to_string(),
            reference: verdict.signature.reference.clone(),
            signed_payload_digest: poisoned_hash.clone(),
        },
        ..verdict.clone()
    };
    let poisoned_verdict_address = omena_sif::compute_omena_sif_shard_recorded_verdict_address_v1(
        PUBLISHED_URL,
        &poisoned_hash,
    )?;
    let poisoned_verdict_name = poisoned_verdict_address
        .as_str()
        .strip_prefix("blake3:")
        .ok_or_else(|| std::io::Error::other("poisoned recorded verdict address"))?;
    std::fs::write(
        verdict_dir.join(format!("{poisoned_verdict_name}.json")),
        omena_sif::write_omena_sif_shard_recorded_verdict_json_v1(&poisoned_verdict)?,
    )?;
    let substituted = resolve();
    assert_eq!(substituted.resolution.external_sifs[0].sif, poisoned_sif);
    assert_eq!(
        substituted.trust_records[0].trust_tier,
        omena_sif::OmenaSifTrustTierV1::T1
    );
    assert_eq!(
        substituted.trust_records[0].trust_source,
        crate::OmenaQueryExternalSifTrustSourceV1::UnsignedLegacy
    );

    std::fs::write(style.as_path(), source)?;
    std::fs::write(bundle_path, b"{}")?;
    let downgraded = resolve();
    assert_eq!(downgraded.resolution.external_sifs.len(), 1);
    assert_eq!(
        downgraded.resolution.external_sifs[0].canonical_url,
        PUBLISHED_URL
    );
    assert_eq!(downgraded.resolution.external_sifs[0].sif, published_sif);
    assert_eq!(downgraded.trust_records.len(), 1);
    assert_eq!(
        downgraded.trust_records[0].trust_tier,
        omena_sif::OmenaSifTrustTierV1::T1
    );
    assert_eq!(
        downgraded.trust_records[0].trust_source,
        crate::OmenaQueryExternalSifTrustSourceV1::UnsignedLegacy
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
