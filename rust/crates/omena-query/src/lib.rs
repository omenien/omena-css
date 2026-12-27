#![cfg_attr(not(feature = "transform-catalog-trace"), allow(dead_code))]

//! Query facade over Omena parsing, resolution, semantic, and transform authorities.

use std::collections::{BTreeMap, BTreeSet};

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility diagnostic code owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub const OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0: &str =
    omena_query_checker_orchestrator::MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0;

#[deprecated(
    since = "0.4.0",
    note = "compatibility provenance owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(dead_code)]
pub const OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_PROVENANCE_V0: [&str; 2] = [
    "omena-query-checker-orchestrator.rg-flow-gate",
    "omena-checker.rg-flow-rules",
];

#[deprecated(
    since = "0.4.0",
    note = "compatibility diagnostic message owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(dead_code)]
pub const OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_MESSAGE_V0: &str = "RG-flow opt-in deep-analysis hint found a relevant coupling operator; review custom-property fixed-point sensitivity. This is not a default product decision mechanism.";

#[deprecated(
    since = "0.4.0",
    note = "compatibility diagnostic message owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(dead_code)]
pub const OMENA_QUERY_CASCADE_SECTION_AGGREGATION_COMPATIBILITY_MESSAGE_V0: &str = "Cascade custom-property ranking forms a reference cycle, so the categorical cosheaf-colimit witness for the cascade-ranking primitive is not functorial: the ranking primitive plays conflicting categorical roles in this stylesheet.";

pub use omena_cascade::{
    CascadeRankedSetLossCaptureV0 as OmenaQueryCascadeRankedSetLossCaptureV0,
    capture_cascade_ranked_set_losses as capture_omena_query_cascade_ranked_set_losses,
};
#[allow(unused_imports)]
pub(crate) use omena_query_core::{GuardedTokenLanguageV0, GuardedTokenMapV0};
pub use omena_resolver::{SassDirectiveV0, file_uri};
pub use omena_semantic::{
    fold_sass_symbol_name, sass_forward_original_name, sass_member_reference_allowed,
};

mod build_snapshot;
pub use build_snapshot::{
    OmenaQueryBuildSnapshotContentDigestV0, OmenaQueryBuildSnapshotContentInputV0,
    OmenaQueryBuildSnapshotIdentityInputV0, OmenaQueryBuildSnapshotIdentityV0,
    build_omena_query_target_from_inputs_v0, compute_omena_query_build_snapshot_identity_v0,
};

mod explain;
pub use explain::{
    OmenaQueryExplainAvailabilityV0, OmenaQueryExplainFactReferenceV0,
    OmenaQueryExplainFactValueV0, OmenaQueryExplainInputV0, OmenaQueryExplainResponseV0,
    OmenaQueryExplainSymbolKindV0, explain_omena_query,
    explain_omena_query_tree_shake_for_style_source, explain_omena_query_tree_shake_unavailable,
};
#[allow(unused_imports)]
pub(crate) use explain::{
    OmenaQueryExplainCapabilityV0, OmenaQueryExplainFactV0, OmenaQueryExplainSourceSpanV0,
    OmenaQueryExplainTargetV0,
};
#[allow(unused_imports)]
pub use explain::{
    OmenaQueryModuleTreeShakeExplanationV0, explain_omena_query_tree_shake_for_module,
};

mod sass_unsupported;
pub use sass_unsupported::summarize_omena_query_sass_unsupported_ledger_view_v0;

mod workspace_engine;
#[allow(unused_imports)]
pub(crate) use sass_unsupported::{
    OmenaQuerySassUnsupportedCountV0, OmenaQuerySassUnsupportedLedgerRecordV0,
    OmenaQuerySassUnsupportedLedgerViewV0,
};
pub use workspace_engine::OmenaWorkspaceEngineV0;

pub use omena_bridge::config_chain;
use omena_bridge::{
    DesignTokenExternalDeclarationCandidateScopeV0, DesignTokenWorkspaceDeclarationFactV0,
    StyleSemanticGraphSummaryV0,
    collect_omena_bridge_design_token_workspace_declarations_from_source,
    summarize_omena_bridge_style_semantic_graph_from_source,
    summarize_omena_bridge_style_semantic_graph_from_source_with_scoped_workspace_declarations,
};
pub use omena_bridge::{
    OmenaBridgeExternalSifCacheContextV0 as OmenaQueryExternalSifCacheContextV0,
    OmenaBridgeExternalSifStorageV0 as OmenaQueryExternalSifStorageV0,
    generate_omena_bridge_sif_for_resolved_style_path_with_cache_context_and_storage,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.6.0",
    note = "unused query-facade re-export; import from the owning crate; removal requires a separately reviewed pre-1.0 semver decision"
)]
pub use omena_bridge::{
    SourceBindingDeclFactV0 as OmenaQuerySourceBindingDeclFactV0,
    SourceBindingScopeFactV0 as OmenaQuerySourceBindingScopeFactV0,
    SourceBindingStyleImportFactV0 as OmenaQuerySourceBindingStyleImportFactV0,
    SourceClassExpressionNodeFactV0 as OmenaQuerySourceClassExpressionNodeFactV0,
    SourceClassUtilityBindingFactV0 as OmenaQuerySourceClassUtilityBindingFactV0,
    SourceClassnamesBindUtilityBindingFactV0 as OmenaQuerySourceClassnamesBindUtilityBindingFactV0,
    SourceDeclaresStyleImportFactV0 as OmenaQuerySourceDeclaresStyleImportFactV0,
    SourceDeclaresUtilityBindingFactV0 as OmenaQuerySourceDeclaresUtilityBindingFactV0,
    SourceExpressionTargetsModuleFactV0 as OmenaQuerySourceExpressionTargetsModuleFactV0,
    SourceFlowBindingRefV0 as OmenaQuerySourceFlowBindingRefV0,
    SourceGuardedClassTokenFactV0 as OmenaQuerySourceGuardedClassTokenFactV0,
    SourceLanguageParserBoundarySummaryV0 as OmenaQuerySourceLanguageParserBoundarySummaryV0,
    SourceLanguageParserDescriptorV0 as OmenaQuerySourceLanguageParserDescriptorV0,
    SourceModuleSpecifierFactV0 as OmenaQuerySourceModuleSpecifierFactV0,
    SourceScopeContainsDeclFactV0 as OmenaQuerySourceScopeContainsDeclFactV0,
    SourceScopeParentFactV0 as OmenaQuerySourceScopeParentFactV0,
    SourceStyleAccessUsesStyleImportFactV0 as OmenaQuerySourceStyleAccessUsesStyleImportFactV0,
    SourceStyleImportResolvesModuleFactV0 as OmenaQuerySourceStyleImportResolvesModuleFactV0,
    SourceSymbolRefUsesDeclFactV0 as OmenaQuerySourceSymbolRefUsesDeclFactV0,
    SourceUtilityUsesStyleImportFactV0 as OmenaQuerySourceUtilityUsesStyleImportFactV0,
    StyleIntelligenceClassUniverseV0 as OmenaQueryStyleIntelligenceClassUniverseV0,
    StyleIntelligenceCompletionV0 as OmenaQueryStyleIntelligenceCompletionV0,
    StyleIntelligenceProviderMetadataV0 as OmenaQueryStyleIntelligenceProviderMetadataV0,
    StyleIntelligenceSourceContextV0 as OmenaQueryStyleIntelligenceSourceContextV0,
    UtilityClassIntelligenceReportV0 as OmenaQueryUtilityClassIntelligenceReportV0,
    UtilityClassLintSignalV0 as OmenaQueryUtilityClassLintSignalV0,
    UtilityClassMembershipKindV0 as OmenaQueryUtilityClassMembershipKindV0,
    UtilityConfigKindV0 as OmenaQueryUtilityConfigKindV0,
    built_in_style_intelligence_provider as built_in_omena_query_style_intelligence_provider,
    built_in_style_intelligence_providers as built_in_omena_query_style_intelligence_providers,
    classify_omena_bridge_utility_class as classify_omena_query_utility_class,
    summarize_omena_bridge_source_language_parser_boundary_v0 as summarize_omena_query_source_language_parser_boundary_v0,
    summarize_omena_bridge_utility_class_intelligence_for_config as summarize_omena_query_utility_class_intelligence_for_config,
};
pub use omena_bridge::{
    SourceBindingIndexV0 as OmenaQuerySourceBindingIndexV0,
    SourceClassValuePatternMatcherV0 as OmenaQuerySourceClassValuePatternMatcherV0,
    SourceClassValuePatternV0 as OmenaQuerySourceClassValuePatternV0,
    SourceClassValueUniverseAxisV0 as OmenaQuerySourceClassValueUniverseAxisV0,
    SourceClassValueUniverseEntryV0 as OmenaQuerySourceClassValueUniverseEntryV0,
    SourceClassValueUnresolvedV0 as OmenaQuerySourceClassValueUnresolvedV0,
    SourceControlFlowGraphCaptureV0 as OmenaQuerySourceControlFlowGraphCaptureV0,
    SourceDocumentAnalysisV0 as OmenaQuerySourceDocumentAnalysisV0,
    SourceDomainClassReferenceFactV0 as OmenaQuerySourceDomainClassReferenceFactV0,
    SourceElementFactV0 as OmenaQuerySourceElementFactV0,
    SourceElementIdentityFactV0 as OmenaQuerySourceElementIdentityFactV0,
    SourceElementParentFactV0 as OmenaQuerySourceElementParentFactV0,
    SourceImportDeclarationSummaryV0 as OmenaQuerySourceImportDeclarationSummaryV0,
    SourceImportDeclarationV0 as OmenaQuerySourceImportDeclarationV0,
    SourceImportedStyleBindingV0 as OmenaQuerySourceImportedStyleBindingV0,
    SourceInlineStyleDeclarationFactV0 as OmenaQuerySourceInlineStyleDeclarationFactV0,
    SourceModuleAccessV0 as OmenaQuerySourceModuleAccessV0,
    SourceModuleNamespaceV0 as OmenaQuerySourceModuleNamespaceV0,
    SourceModuleRequestFormV0 as OmenaQuerySourceModuleRequestFormV0,
    SourceModuleRequestKindV0 as OmenaQuerySourceModuleRequestKindV0,
    SourceModuleRequestV0 as OmenaQuerySourceModuleRequestV0,
    SourceModuleRequestsV0 as OmenaQuerySourceModuleRequestsV0,
    SourceReadSetV0 as OmenaQuerySourceReadSetV0,
    SourceSelectorReferenceFactV0 as OmenaQuerySourceSelectorReferenceFactV0,
    SourceSelectorReferenceMatchKindV0 as OmenaQuerySourceSelectorReferenceMatchKindV0,
    SourceSelectorReferenceSurfaceV0 as OmenaQuerySourceSelectorReferenceSurfaceV0,
    SourceStyleImportResolutionV0 as OmenaQuerySourceStyleImportResolutionV0,
    SourceStylePropertyAccessFactV0 as OmenaQuerySourceStylePropertyAccessFactV0,
    SourceSyntaxIndexV0 as OmenaQuerySourceSyntaxIndexV0,
    SourceSyntaxIndexWithTypeFactAttemptsV0 as OmenaQuerySourceSyntaxIndexWithTypeFactAttemptsV0,
    SourceTypeFactExpressionShapeV0 as OmenaQuerySourceTypeFactExpressionShapeV0,
    SourceTypeFactLexicalAttemptV0 as OmenaQuerySourceTypeFactLexicalAttemptV0,
    SourceTypeFactLexicalDispositionV0 as OmenaQuerySourceTypeFactLexicalDispositionV0,
    SourceTypeFactProviderUnavailableFactV0 as OmenaQuerySourceTypeFactProviderUnavailableFactV0,
    SourceTypeFactTargetSkippedFactV0 as OmenaQuerySourceTypeFactTargetSkippedFactV0,
    SourceTypeFactTargetV0 as OmenaQuerySourceTypeFactTargetV0,
    StyleIntelligenceGraphBindingV0 as OmenaQueryStyleIntelligenceGraphBindingV0,
    StyleIntelligenceHoverV0 as OmenaQueryStyleIntelligenceHoverV0,
    StyleIntelligenceSnapshotV0 as OmenaQueryStyleIntelligenceSnapshotV0,
    analyze_omena_bridge_source_with_resolver as analyze_omena_query_source_with_resolver,
    append_omena_bridge_utility_class_intelligence as append_omena_query_utility_class_intelligence,
    load_omena_bridge_workspace_utility_class_intelligence as load_omena_query_workspace_utility_class_intelligence,
    style_disk_identity,
    style_intelligence_completions_at_offset as omena_query_style_intelligence_completions_at_offset,
    style_intelligence_hover_at_offset as omena_query_style_intelligence_hover_at_offset,
    summarize_omena_bridge_source_module_requests as summarize_omena_query_source_module_requests,
};
#[allow(unused_imports)]
pub(crate) use omena_bridge::{
    SourceClassAttributeSiteFactV0 as OmenaQuerySourceClassAttributeSiteFactV0,
    SourceFlowBlockGraphSnapshotV0 as OmenaQuerySourceFlowBlockGraphSnapshotV0,
    SourceFlowBlockSnapshotV0 as OmenaQuerySourceFlowBlockSnapshotV0,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.6.0",
    note = "unused query-facade re-export; import from the owning crate; removal requires a separately reviewed pre-1.0 semver decision"
)]
pub use omena_bridge::{
    generate_omena_bridge_sif_for_resolved_style_path,
    generate_omena_bridge_sif_for_resolved_style_path_with_cache_context,
};
pub type OmenaQuerySourceTypeFactControlFlowGraphV0 =
    omena_bridge::OmenaBridgeSourceTypeFactControlFlowGraphV0;
#[allow(deprecated)]
#[deprecated(
    since = "0.6.0",
    note = "unused query-facade re-export; import from the owning crate; removal requires a separately reviewed pre-1.0 semver decision"
)]
pub use omena_cross_file_summary::{
    BatchHypergraphConnectivityOracle, HypergraphClosureMode, HypergraphClosurePath,
    HypergraphMonotoneFactPropagationSummaryEdgeV0, OmenaCrossFileGraphDeltaEdgeV0,
    OmenaCrossFileGraphDeltaV0, OmenaCrossFileLinearProvenanceV0, OmenaCrossFileSummaryNodeRoleV0,
    OmenaCrossFileSummaryRawEdgeKindV0, OmenaQueryUnifiedCrossFileHypergraphV0,
    OmenaQueryUnifiedCrossFileMonotoneFactPropagationHypergraphV0,
    OmenaUnifiedHypergraphConnectivityOracle, collect_directed_graph_cycles,
    collect_directed_graph_cycles_with_work_cap, collect_directed_graph_sccs,
    collect_hypergraph_transitive_closure_paths,
    collect_hypergraph_transitive_closure_paths_with_mode, collect_reachable_node_ids,
    collect_reachable_node_ids_bitset, parse_cross_file_summary_node_role_v0,
    parse_cross_file_summary_raw_edge_kind_v0, reverse_dependency_closure_v0,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility re-export owned by omena-query maintainers; use HypergraphMonotoneFactPropagationSummaryEdgeV0 and tabulate_hypergraph_monotone_fact_propagation_summary_edges; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub use omena_cross_file_summary::{
    HypergraphIFDSSummaryEdgeV0, tabulate_hypergraph_ifds_summary_edges,
};
#[allow(unused_imports)]
pub(crate) use omena_cross_file_summary::{
    OmenaCrossFileSummaryViewReportV0, OmenaQueryCrossFileSccEvidenceV0,
    OmenaQueryCrossFileSummaryCapabilitiesV0, OmenaQueryCrossFileSummaryEdgeKindCountV0,
    OmenaQueryCrossFileSummaryEdgeV0, OmenaQueryUnifiedCrossFileSccReportV0,
    summarize_omena_query_unified_cross_file_scc_report,
};
pub use omena_cross_file_summary::{
    OmenaQueryCrossFileSummaryV0, ReverseDependencyIndexV0, UnifiedHypergraphEdgeKindV0,
    UnifiedHypergraphHyperedgeV0, apply_reverse_dependency_delta_v0,
    diagnostics_read_set_for_target_v0, recompute_cross_file_summary_raw_edge_kind_counts_v0,
    reverse_dependency_index_from_edges_v0, summarize_cross_file_graph_delta_v0,
    summarize_cross_file_summary_view_v0, summarize_omena_query_unified_cross_file_hypergraph,
    summarize_omena_query_unified_cross_file_monotone_fact_propagation_hypergraph,
    tabulate_hypergraph_monotone_fact_propagation_summary_edges,
};
#[allow(unused_imports)]
pub(crate) use omena_parser::{
    ModuleIdV0 as OmenaQueryModuleIdV0, OpenWorldSnapshotV0 as OmenaQueryOpenWorldSnapshotV0,
};
pub use omena_parser::{
    ParseTreeNodeV0 as OmenaQueryParseTreeNodeV0, ParserByteSpanV0, ParserPositionV0,
    ParserRangeV0, StyleDialect as OmenaParserStyleDialect, StyleLanguage,
};
use omena_parser::{
    ParsedSassModuleEdgeFactKind, ParsedSassSymbolFactKind, ParsedSelectorFactKind,
    ParsedVariableFactKind,
};

pub fn parse_style_document_typed_v0(
    source: &str,
    dialect: OmenaParserStyleDialect,
) -> OmenaQueryParseTreeNodeV0 {
    omena_cst_typed::parse_style_document_typed_v0(source, dialect)
}

pub fn syntax_node_id_for_omena_query_style_source(
    style_source: &str,
    dialect: OmenaParserStyleDialect,
) -> String {
    let parsed = omena_parser::parse(style_source, dialect);
    omena_parser::syntax_node_id(&parsed.syntax())
        .as_str()
        .to_string()
}
pub use omena_query_checker_orchestrator::query_product_diagnostic_checker_rule_code_name_v0 as omena_query_checker_rule_code_name_for_diagnostic_v0;
use omena_query_checker_orchestrator::{
    CATEGORICAL_FEATURE_GATE_V0, CATEGORICAL_LAYER_MARKER_V0, CATEGORICAL_SCHEMA_VERSION_V0,
    DesignSystemEdgeKindCountV0, DesignSystemProjectSummaryInputV0,
    build_omena_query_checker_design_system_model_from_project_summary_v0,
    compare_omena_query_checker_design_system_models_for_invariant_v0,
};
#[allow(unused_imports)]
pub(crate) use omena_query_checker_orchestrator::{
    DesignSystemInvariantSummaryV0 as OmenaQueryCategoricalDesignSystemInvariantSummaryV0,
    DesignSystemModelV0 as OmenaQueryCategoricalDesignSystemModelV0,
};
pub use omena_query_core::EngineInputV2 as OmenaQueryEngineInputV2;
#[allow(unused_imports)]
pub(crate) use omena_query_core::{
    AbstractClassValueV0, AbstractPropertyValueCandidateV0, AbstractValueDomainSummaryV0,
    CascadeContextV0, CascadeDimensionalRefinementBridgeV0, CascadeValueFamilyMemberV0,
    ExternalStringTypeFactsV0, IncrementalEditDistancePriorityInputV0, LinearProvenancePathV0,
    LinearProvenanceV0, NaturalCountProvenanceSemiringV0, OMENA_QUERY_CURRENT_SCHEMA_VERSION,
    OMENA_QUERY_CURRENT_SCHEMA_VERSION_LABEL, OmenaAbstractValueCoverageDirectionV0,
    OmenaAbstractValuePrecisionBasisV0, OmenaAbstractValuePrecisionWitnessV0,
    OmenaQueryAnalysisResultV0, OmenaSalsaDatabaseV0, PolynomialProvenanceV0,
    ProvenanceSemiringLawReportV0, ReducedClassValueProductIterationV0, ReducedClassValueProductV0,
    RefinementPropertyPredicateV0, SelectorProjectionCertaintyV0, abstract_class_value_from_facts,
    abstract_class_value_kind, analysis_precision_from_class_value,
    analysis_precision_from_class_value_with_witness, canonicalize_css_value,
    closed_world_precision_witness_from_class_value,
    derive_context_indexed_cascade_restriction_maps_v0, fact_precision_from_class_value,
    fact_precision_from_class_value_with_witness, iterate_reduced_class_value_product_constraints,
    join_abstract_class_values, narrow_abstract_property_value_for_cascade_branch,
    prefix_suffix_class_value, split_top_level_value_arguments,
    summarize_cascade_dimensional_refinement_bridge_v0,
    summarize_context_indexed_cascade_value_family_v0,
    summarize_omena_query_core_abstract_value_domain, summarize_omena_query_fragment_bundle,
    summarize_polynomial_provenance_from_linear_v0, verify_provenance_semiring_laws_on_fixtures,
};
pub use omena_query_core::{
    AbstractPropertyValueNarrowingV0, AbstractPropertyValueV0, AnalysisPrecisionV1,
    ClassExpressionInputV2, ContextPrecisionV1, EngineInputV2, EngineInputWireV2, FactPrecision,
    FlowPrecisionV1, IncrementalGraphInputV0, IncrementalNodeInputV0, IncrementalRevisionV0,
    OmenaIncrementalDatabaseV0, OmenaQueryAnalysisPrecisionV0,
    OmenaQueryExpressionDomainFlowRuntimeV0, OmenaQueryExpressionDomainIncrementalFlowAnalysisV0,
    OmenaQueryExpressionDomainSelectorProjectionV0, OmenaWorkspaceInputCommitmentV0,
    OmenaWorkspaceSnapshotBindingV0, OmenaWorkspaceSnapshotIdV0, PositionV2,
    ProviderCompletenessV1, RangeV2, RevisionIdentityV1, SourceAnalysisInputV2, SourceDocumentV2,
    StringTypeFactsV2, StyleAnalysisInputV2, StyleDocumentV2, StyleSelectorV2, TypeFactEntryV2,
    ValueDomainPrecisionV1, WorldAssumptionV1, snapshot_from_graph_input,
    summarize_omena_query_expression_domain_call_site_flow_analysis,
    summarize_omena_query_expression_domain_control_flow_analysis,
    summarize_omena_query_expression_domain_flow_analysis,
    summarize_omena_query_expression_domain_incremental_flow_analysis,
    summarize_omena_query_expression_domain_incremental_flow_analysis_result,
    summarize_omena_query_expression_domain_provenance_explanations,
    summarize_omena_query_expression_domain_reduced_product_iteration,
    summarize_omena_query_expression_domain_selector_projection,
    summarize_omena_query_expression_domain_selector_projection_with_precision,
    summarize_omena_query_expression_semantics_canonical_producer_signal,
    summarize_omena_query_expression_semantics_query_fragments,
    summarize_omena_query_selector_usage_canonical_producer_signal,
    summarize_omena_query_selector_usage_query_fragments,
    summarize_omena_query_source_resolution_canonical_producer_signal,
    summarize_omena_query_source_resolution_query_fragments,
    summarize_omena_query_source_resolution_runtime,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.6.0",
    note = "unused query-facade re-export; import from the owning crate; removal requires a separately reviewed pre-1.0 semver decision"
)]
pub use omena_query_core::{
    ClassValueFlowAnalysisV0, ClassValueFlowIncrementalAnalysisV0,
    ExpressionDomainCallSiteFlowAnalysisV0, ExpressionDomainControlFlowAnalysisV0,
    ExpressionDomainFlowAnalysisV0, ExpressionDomainProvenanceExplanationsV0,
    ExpressionDomainReducedProductIterationV0, ExpressionSemanticsCanonicalProducerSignalV0,
    ExpressionSemanticsQueryFragmentsV0, IncrementalInvalidationPriorityPlanV0,
    Lin01ProvenanceSemiringV0, OmenaQueryExpressionDomainIncrementalFlowAnalysisEntryV0,
    OmenaQueryExpressionDomainSelectorPrecisionV0,
    OmenaQueryExpressionDomainSelectorProjectionEntryV0, OmenaQueryFragmentBundleV0,
    OmenaResolverSourceResolutionRuntimeIndexV0, PolynomialProvenanceProjectionV0,
    PolynomialProvenanceTermV0, PolynomialProvenanceVariableV0,
    SelectorUsageCanonicalProducerSignalV0, SelectorUsageQueryFragmentsV0,
    SourceResolutionCanonicalProducerSignalV0, SourceResolutionQueryFragmentsV0,
    narrow_abstract_property_value_for_pseudo_state, split_top_level_whitespace_value_components,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use the context-indexed cascade value family adapters; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub use omena_query_core::{derive_cascade_restriction_maps_v0, summarize_cascade_value_family_v0};
#[allow(unused_imports)]
pub(crate) use omena_query_transform_runner::{
    CustomPropertyLeastFixedPointSummaryV0 as OmenaQueryCustomPropertyLeastFixedPointSummaryV0,
    EmissionCycleClassV0 as OmenaQueryEmissionCycleClassV0,
    EmissionCycleDialectV0 as OmenaQueryEmissionCycleDialectV0, TransformPrintArtifactV0,
    TransformStrictPolicyEventV0 as OmenaQueryTransformStrictPolicyEventV0,
    TransformStrictPolicySummaryV0 as OmenaQueryTransformStrictPolicySummaryV0,
};
use omena_query_transform_runner::{
    EggRewriteSourceWitnessV0, LinkedEmissionModuleRegionV0, LinkedEmissionOrderEntryRegionV0,
    TransformBundleAssetUrlRewriteSummaryV0, TransformBundleSourceSummaryV0, TransformEggPlanV0,
    TransformExecutionContextV0, TransformExecutionPolicyV0, TransformExecutionSummaryV0,
    TransformPassExecutionOutcomeV0, TransformPassKind, TransformPassPlanV0,
    TransformSourceMapSegmentV0, TransformStrictPolicyEventV0, TransformStrictPolicyReasonV0,
    TransformTargetPlanV0, all_transform_pass_kinds, execute_egg_rewrite_witnesses_for_css_source,
    execute_transform_passes_on_source_with_dialect_and_context,
    execute_transform_passes_on_source_with_dialect_context_and_policy,
    execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_precision_and_policy,
    plan_egg_rewrite_passes_for_source, plan_target_transforms, plan_target_transforms_from_query,
    print_transform_execution_artifact_with_dialect_and_source,
    serialize_transform_source_map_v3_with_source_contents,
    summarize_static_css_custom_property_fixed_point_from_source, transform_source_map_point,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.6.0",
    note = "unused query-facade re-export; import from the owning crate; removal requires a separately reviewed pre-1.0 semver decision"
)]
pub use omena_query_transform_runner::{
    ExternalCssCstCoverageV0 as OmenaQueryExternalCssCstCoverageV0,
    ExternalCssSemanticEntryV0 as OmenaQueryExternalCssSemanticEntryV0,
    MinifyPassClassificationV0 as OmenaQueryMinifyPassClassificationV0,
    MinifyPassProfileClassV0 as OmenaQueryMinifyPassProfileClassV0, OmenaPlugin,
    PluginAnalysisV0 as OmenaQueryPluginAnalysisV0,
    PluginChangeSummaryV0 as OmenaQueryPluginChangeSummaryV0,
    PluginIrNodeV0 as OmenaQueryPluginIrNodeV0, PluginKindV0 as OmenaQueryPluginKindV0,
    PluginMetadataV0 as OmenaQueryPluginMetadataV0, PluginOutcomeV0 as OmenaQueryPluginOutcomeV0,
    PluginOutcomeValidationErrorV0 as OmenaQueryPluginOutcomeValidationErrorV0,
    PluginTransformContextV0 as OmenaQueryPluginTransformContextV0,
    PluginTransformIrV0 as OmenaQueryPluginTransformIrV0,
    PluginWorkspaceSnapshotV0 as OmenaQueryPluginWorkspaceSnapshotV0,
    TransformCascadeEnvironmentDeclarationV0 as OmenaQueryTransformCascadeEnvironmentDeclarationV0,
    TransformCascadeEnvironmentV0 as OmenaQueryTransformCascadeEnvironmentV0,
    TransformCssModuleComposesResolutionV0 as OmenaQueryTransformCssModuleComposesResolutionV0,
    TransformCssModuleValueResolutionV0 as OmenaQueryTransformCssModuleValueResolutionV0,
    TransformExecutionPolicyV0 as OmenaQueryTransformExecutionPolicyV0,
    TransformImportInlineV0 as OmenaQueryTransformImportInlineV0,
    TransformModuleEvaluationNativeReplacementV0 as OmenaQueryTransformModuleEvaluationNativeReplacementV0,
    TransformPassExecutionOutcomeV0 as OmenaQueryTransformPassExecutionOutcomeV0,
    TransformSourceMapCompositionV0 as OmenaQueryTransformSourceMapCompositionV0,
    TransformVendorPrefixPolicyV0 as OmenaQueryTransformVendorPrefixPolicyV0,
    built_in_omena_plugins as built_in_omena_query_plugins,
    default_minify_build_profiles as default_omena_query_minify_build_profiles,
    default_minify_pass_classifications as default_omena_query_minify_pass_classifications,
    execute_built_in_omena_plugin as execute_built_in_omena_query_plugin,
    external_css_semantic_diff_is_total_v0 as omena_query_external_css_semantic_diff_is_total_v0,
};
pub use omena_query_transform_runner::{
    ExternalCssSemanticChangeClassificationV0 as OmenaQueryExternalCssSemanticChangeClassificationV0,
    ExternalCssSemanticChangeKindV0 as OmenaQueryExternalCssSemanticChangeKindV0,
    ExternalCssSemanticChangeV0 as OmenaQueryExternalCssSemanticChangeV0,
    ExternalCssSemanticDiffV0 as OmenaQueryExternalCssSemanticDiffV0,
    PrettyFormatOptionsV0 as OmenaQueryPrettyFormatOptionsV0,
    RollbackReceiptV0 as OmenaQueryRollbackReceiptV0, RollbackScopeV0 as OmenaQueryRollbackScopeV0,
    StyleDialect as OmenaQueryTransformStyleDialect,
    TargetFeatureSupportV0 as OmenaQueryTargetFeatureSupportV0,
    TargetTransformOptionsV0 as OmenaQueryTargetTransformOptionsV0,
    TransformBuildProfileV0 as OmenaQueryTransformBuildProfileV0,
    TransformBundleAssetUrlRewriteSummaryV0 as OmenaQueryTransformBundleAssetUrlRewriteSummaryV0,
    TransformBundleEdgeKind,
    TransformBundleSourceSummaryV0 as OmenaQueryTransformBundleSourceSummaryV0,
    TransformClassNameRewriteV0 as OmenaQueryTransformClassNameRewriteV0,
    TransformDecision as OmenaQueryTransformDecisionV0,
    TransformDesignTokenRouteV0 as OmenaQueryTransformDesignTokenRouteV0,
    TransformExecutionContextV0 as OmenaQueryTransformExecutionContextV0,
    TransformExecutionSummaryV0 as OmenaQueryTransformExecutionSummaryV0,
    TransformModuleCssModuleContextV0 as OmenaQueryTransformModuleCssModuleContextV0,
    TransformModuleEvaluationNativeEditV0 as OmenaQueryTransformModuleEvaluationNativeEditV0,
    TransformModuleEvaluationOracleV0 as OmenaQueryTransformModuleEvaluationOracleV0,
    TransformModuleEvaluationV0 as OmenaQueryTransformModuleEvaluationV0,
    TransformPrintMode as OmenaQueryTransformPrintMode,
    TransformPrintOptionsV0 as OmenaQueryTransformPrintOptionsV0,
    TransformSemanticPreservationDecisionV0 as OmenaQueryTransformSemanticPreservationDecisionV0,
    TransformSourceMapV3V0 as OmenaQueryTransformSourceMapV3V0,
    TransformStrictPolicyReasonV0 as OmenaQueryTransformStrictPolicyReasonV0,
    TransformTargetQueryPlanV0 as OmenaQueryTransformTargetQueryPlanV0,
    closed_world_minify_build_profile as closed_world_omena_query_minify_build_profile,
    compare_external_css_semantic_changes_v0 as compare_omena_query_external_css_semantic_changes_v0,
    compare_transform_css_semantics_v0 as compare_omena_query_transform_css_semantics_v0,
    compose_transform_source_map_v3_with_upstream_map as compose_omena_query_transform_source_map_v3_with_upstream_map,
    conservative_target_options as conservative_omena_query_target_options,
    default_print_options as default_omena_query_transform_print_options,
    external_css_adoption_boundary_is_complete_v0 as omena_query_external_css_adoption_boundary_is_complete_v0,
    modern_feature_support as modern_omena_query_target_feature_support,
    print_transform_cst_source_with_dialect_and_pretty_options as print_omena_query_transform_source_with_pretty_options,
    rewrite_omena_transform_bundle_asset_urls_in_source,
    safe_minify_build_profile as safe_omena_query_minify_build_profile,
    semantic_minify_build_profile as semantic_omena_query_minify_build_profile,
    strict_verification_build_profile as strict_omena_query_verification_build_profile,
    summarize_omena_transform_bundle_from_source,
};
#[cfg(feature = "transform-catalog-trace")]
#[allow(unused_imports)]
pub(crate) use omena_query_transform_runner::{
    ReorderabilityCertificateV0 as OmenaQueryTransformCatalogReorderabilityCertificateV0,
    TransformCatalogDifferentialCommutativityWitnessV0 as OmenaQueryTransformCatalogDifferentialCommutativityWitnessV0,
    TransformCatalogModelTraceV0 as OmenaQueryTransformCatalogModelTraceV0,
    TransformCatalogTransformPassParallelPlanV0 as OmenaQueryTransformCatalogTransformPassParallelPlanV0,
};
#[cfg(feature = "transform-catalog-trace")]
use omena_query_transform_runner::{
    evaluate_transform_catalog_reorderability_with_differential_corpus,
    execute_transform_passes_on_source_with_transform_catalog_trace_and_dialect,
    plan_transform_passes_parallel_transform_catalog_layers,
};
use omena_resolver::{
    OmenaResolverBoundaryStateKindV0, OmenaResolverBoundaryStateV0, OmenaResolverBoundaryTopV0,
    OmenaResolverBundlerPathAliasMappingV0, OmenaResolverCanonicalUrlV0,
    OmenaResolverStyleModuleConfirmationOptionsV0, OmenaResolverStylePackageManifestV0,
    OmenaResolverTsconfigPathMappingV0, omena_resolver_boundary_state_for_unresolved_reference_v0,
    summarize_omena_resolver_style_module_resolution_with_confirmation_inputs,
};
pub use omena_resolver::{
    OmenaResolverStyleModuleConfirmationIdentityIndexV0,
    OmenaResolverStyleModuleDiskCandidateIdentityV0,
    build_omena_resolver_style_module_confirmation_identity_index,
    invalidate_omena_resolver_style_identity_cache,
    summarize_omena_resolver_style_resolution_policy_v0 as summarize_omena_query_style_resolution_policy_v0,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.6.0",
    note = "unused query-facade re-export; import from the owning crate; removal requires a separately reviewed pre-1.0 semver decision"
)]
pub use omena_resolver::{
    OmenaResolverStyleResolutionPolicyStepV0 as OmenaQueryStyleResolutionPolicyStepV0,
    OmenaResolverStyleResolutionPolicyV0 as OmenaQueryStyleResolutionPolicyV0,
    omena_resolver_style_identity_generation,
};
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub use style::{
    inspect_custom_bindings_v0,
    summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings as inspect_usage_diagnostics,
    take_usage_support_ns,
};
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub mod source_flow_experiment {
    pub use crate::source::{
        OmenaQueryClassSiteTypeFactInputV0,
        resolve_omena_query_class_site_values_for_source_with_type_facts,
    };
    pub use omena_bridge::{inspect_source_lowering_v0, resolve_source_flow_with_budget_v0};
}
#[cfg(feature = "test-support")]
pub use omena_resolver::{
    omena_resolver_style_identity_index_build_count_for_test,
    omena_resolver_style_identity_index_build_work_count_for_test,
    reset_omena_resolver_style_identity_cache_for_test,
};
#[allow(unused_imports)]
pub(crate) use omena_scss_eval::{
    OmenaScssEvalCallReturnIrSummaryV0 as OmenaQueryScssEvalCallReturnIrSummaryV0,
    OmenaScssEvalControlFlowIrSummaryV0 as OmenaQueryScssEvalControlFlowIrSummaryV0,
    OmenaScssEvalControlFlowPruneReachabilityV0 as OmenaQueryScssEvalControlFlowPruneReachabilityV0,
    OmenaScssEvalControlFlowValueAnalysisV0 as OmenaQueryScssEvalControlFlowValueAnalysisV0,
    OmenaScssEvalNativeCssFunctionCallEvaluationSurfaceV0 as OmenaQueryScssEvalNativeCssFunctionCallEvaluationSurfaceV0,
    OmenaScssEvalNativeCssFunctionSurfaceV0 as OmenaQueryScssEvalNativeCssFunctionSurfaceV0,
    OmenaScssEvalNativeCssIfFunctionDecisionSurfaceV0 as OmenaQueryScssEvalNativeCssIfFunctionDecisionSurfaceV0,
    OmenaScssEvalNativeCssStaticEditPlanV0 as OmenaQueryScssEvalNativeCssStaticEditPlanV0,
};
use omena_semantic::StyleContextIndexV0;
use serde::{Deserialize, Serialize};

macro_rules! omena_query_evidence_graph_provenance {
    ($($label:expr),* $(,)?) => {
        crate::types::project_omena_query_provenance_from_evidence_graph(&[$($label),*])
    };
}

mod boundary;
mod bundler_host;
mod sdk_diagnostics;
mod sdk_error;
mod sdk_workflow_contract_idl_generated;
mod sdk_workspace;
mod source;
mod source_provider_snapshot;
mod style;
pub use style::{
    OmenaQuerySelectorRenameLimitsV0, OmenaQuerySelectorRenameReviewV0,
    project_omena_query_module_references, style_diagnostic_strictness_label,
};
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
mod types;
mod workspace_session;
mod workspace_snapshot;
pub use source_provider_snapshot::{
    OmenaWorkspaceProviderResolvedTypeV0, OmenaWorkspaceProviderResultV0,
    OmenaWorkspaceProviderSpanResultV0, OmenaWorkspaceProviderUnavailableV0,
    OmenaWorkspaceSourceProviderInputsV0, replay_omena_workspace_source_provider_v0,
    source_provider_snapshot_digest_v0,
};
pub use workspace_snapshot::{
    OmenaWorkspaceSnapshotInputsV0, OmenaWorkspaceSnapshotPublisherV0,
    OmenaWorkspaceSnapshotReadViewV0, OmenaWorkspaceSnapshotReaderV0,
    OmenaWorkspaceSnapshotSettingsV0, reconstruct_omena_workspace_snapshot_sources_v0,
    select_omena_workspace_snapshot_external_sifs_v0,
};

#[allow(unused_imports)]
pub(crate) use bundler_host::OMENA_BUNDLER_HOST_PROTOCOL_VERSION_V0;
pub use bundler_host::{
    current_omena_bundler_host_capabilities_v0, project_omena_bundler_host_module_v0,
    project_omena_bundler_host_source_requests_v0, resolve_omena_bundler_host_module_v0,
};
pub use sdk_diagnostics::{
    execute_omena_sdk_diagnostics_debug_workflow, execute_omena_sdk_diagnostics_workflow,
};
pub use sdk_error::OmenaError;
#[allow(unused_imports)]
pub(crate) use sdk_error::OmenaErrorEvidenceBindingErrorV0;
pub use sdk_error::omena_error_from_boundary_encoding;
#[allow(unused_imports)]
pub(crate) use sdk_workflow_contract_idl_generated::{
    OmenaBundlerHostCapabilitiesV0, OmenaBundlerHostComposesEdgeV0, OmenaBundlerHostDiagnosticV0,
    OmenaBundlerHostResolveModuleResponseV0, OmenaErrorEvidenceReferenceV0, OmenaErrorV0,
    OmenaSdkBuildResponseV0, OmenaSdkBuildVerificationEventV0, OmenaSdkBuildVerificationSummaryV0,
    OmenaSdkDiagnosticsDebugReportV0, OmenaSdkDiagnosticsResponseV0, OmenaSdkDiagnosticsSummaryV0,
    OmenaSdkExplainResponseV0, OmenaSdkQueryResponseV0,
};
pub use sdk_workflow_contract_idl_generated::{
    OmenaBundlerHostDecisionV0, OmenaBundlerHostDependencyV0,
    OmenaBundlerHostDiagnosticSourceAnchorV0, OmenaBundlerHostEntryQueryV0,
    OmenaBundlerHostExportKindV0, OmenaBundlerHostInputPlanV0, OmenaBundlerHostModuleInputsV0,
    OmenaBundlerHostNamedExportV0, OmenaBundlerHostPlanRequestV0,
    OmenaBundlerHostProjectModuleRequestV0, OmenaBundlerHostResolveModuleRequestV0,
    OmenaBundlerHostSourceRequestInputV0, OmenaBundlerHostSourceRequestsV0, OmenaBundlerHostViewV0,
    OmenaCliResponseEnvelopeV0, OmenaErrorClassV0, OmenaErrorContextV0, OmenaErrorRecoverabilityV0,
    OmenaErrorSeverityV0, OmenaSdkBuildRequestV0, OmenaSdkDiagnosticsRequestV0,
    OmenaSdkErrorEnvelopeV0, OmenaSdkExplainRequestV0, OmenaSdkQueryRequestV0,
    OmenaSdkSnapshotRequestV0, OmenaSdkSourceDiagnosticsRequestV0,
    OmenaWorkspaceSessionHandshakeRequestV0, OmenaWorkspaceSessionHandshakeResponseV0,
    OmenaWorkspaceSessionLimitsV0, OmenaWorkspaceSessionOperationV0,
    OmenaWorkspaceSessionRequestV0, OmenaWorkspaceSessionResponseV0,
};
pub use sdk_workflow_contract_idl_generated::{
    OmenaSdkBuildVerificationProfileV0, OmenaSdkBuildVerificationReasonV0,
    OmenaSdkExplainPositionV0, OmenaSdkResponsePartitionV0, OmenaSdkSnapshotResponseV0,
    OmenaWorkspaceBoundHandshakeV1, OmenaWorkspaceBoundRequestV1, OmenaWorkspaceBoundResponseV1,
    OmenaWorkspaceSnapshotSourceV0, OmenaWorkspaceSnapshotTransferV0,
};
pub use sdk_workspace::OmenaSdkWorkspaceV0;
pub use workspace_session::{
    OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0, negotiate_omena_workspace_session_v0,
    omena_workspace_session_failure_v0, omena_workspace_session_success_v0,
};

#[allow(unused_imports)]
pub use boundary::{OmenaQueryCanonicalFormInput, summarize_omena_query_canonical_form};
#[allow(unused_imports)]
pub(crate) use boundary::{
    OmenaQueryNativeCssEvaluatorSummaryV0, OmenaQueryScssEvaluatorControlFlowOracleCorpusSummaryV0,
    OmenaQueryScssEvaluatorControlFlowSummaryV0, OmenaQueryStaticLifExportsSummaryV0,
    OmenaQueryStaticStylesheetEvaluatorOracleCorpusSummaryV0,
    OmenaQueryStaticStylesheetEvaluatorSummaryV0, check_omena_query_schema_version,
    summarize_omena_query_native_css_evaluator_from_source,
    summarize_omena_query_schema_version_policy,
    summarize_omena_query_scss_evaluator_control_flow_from_source,
    summarize_omena_query_static_lif_exports_from_source,
    summarize_omena_query_static_stylesheet_evaluator_from_source,
};
pub use boundary::{
    summarize_omena_query_boundary, summarize_omena_query_design_system_minimum_description,
    summarize_omena_query_evaluation_runtime,
    summarize_omena_query_native_css_evaluator_from_engine_input,
    summarize_omena_query_sass_module_conformance_v0,
    summarize_omena_query_scss_evaluator_control_flow_from_engine_input,
    summarize_omena_query_scss_evaluator_control_flow_oracle_corpus,
    summarize_omena_query_selected_query_adapter_capabilities,
    summarize_omena_query_static_lif_exports_from_engine_input,
    summarize_omena_query_static_stylesheet_evaluator_from_engine_input,
    summarize_omena_query_static_stylesheet_evaluator_oracle_corpus,
};
/// Compatibility aliases for the superseded trace name.
/// Owner: `omena-query` maintainers. Removal condition: not before 1.0, after
/// downstream migration and zero audited non-compatibility uses.
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use the OmenaQueryTransformCatalog* surface; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub use omena_query_transform_runner::{
    LawvereDifferentialCommutativityWitnessV0 as OmenaQueryLawvereDifferentialCommutativityWitnessV0,
    LawvereModelTraceV0 as OmenaQueryLawvereModelTraceV0,
    ReorderabilityCertificateV0 as OmenaQueryLawvereReorderabilityCertificateV0,
    TransformPassParallelPlanV0 as OmenaQueryLawvereTransformPassParallelPlanV0,
};
#[allow(unused_imports)]
pub(crate) use source::{
    OmenaQueryBridgeExternalSifResolutionV0, OmenaQueryBundlerPathAliasMappingV0,
    OmenaQueryCanonicalClassTokenV0, OmenaQueryClassSitePlaneV0,
    OmenaQueryClassSiteTokenProvenanceV0, OmenaQueryClassSiteTypeFactInputV0,
    OmenaQueryClassSiteUnknownCauseV0, OmenaQueryClassSiteValueV0,
    OmenaQuerySourcePrecisionReferenceV0, resolve_omena_query_class_site_values_for_source,
    resolve_omena_query_class_site_values_for_source_with_type_facts,
    resolve_omena_query_style_uri_for_specifier,
};
pub use source::{
    OmenaQueryBridgeExternalSifTrustedResolutionV1, OmenaQueryExternalSifImportOriginV0,
    OmenaQueryExternalSifResolutionEdgeV0, OmenaQueryExternalSifTrustSourceV1,
    OmenaQueryExternalSifTrustV1, OmenaQueryStyleModuleDiskCandidateIdentityV0,
    OmenaQueryStyleResolutionInputsV0, OmenaQueryTsconfigPathMappingV0, SourceStyleResolutionV0,
    SourceStyleViewV0, analyze_omena_query_source_document, analyze_source_in_view,
    canonicalize_omena_query_source_selector_references,
    collect_omena_query_vue_style_module_bindings, load_omena_query_resolution_observing_config,
    load_omena_query_workspace_style_resolution_inputs, resolve_local_style_diagnostic_inputs,
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage_and_trust,
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_trust,
    resolve_omena_query_bridge_external_sifs_for_style_sources,
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_cache_storage_and_trust,
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_trust,
    resolve_omena_query_class_site_value_for_source,
    resolve_omena_query_source_precision_for_source,
    resolve_omena_query_style_uri_for_specifier_with_resolution_inputs, source_reads_are_current,
    summarize_omena_query_source_binding_index_for_source_language,
    summarize_omena_query_source_control_flow_graph_for_source_language,
    summarize_omena_query_source_import_declarations_for_source_language,
    summarize_omena_query_source_syntax_index_for_source_language,
    summarize_omena_query_source_syntax_index_for_source_language_with_type_fact_attempts,
    summarize_omena_query_source_type_fact_control_flow_graph_for_source_language,
};
#[allow(unused_imports)]
pub use source::{
    build_omena_query_guarded_token_map_for_site,
    resolve_omena_query_bridge_external_sifs_for_seed_pairs,
    resolve_omena_query_bridge_external_sifs_for_seed_pairs_with_cache_storage,
    resolve_omena_query_bridge_external_sifs_for_style_sources_with_cache_storage,
    resolve_omena_query_style_uri_for_specifier_with_package_manifests,
    summarize_omena_query_source_binding_index, summarize_omena_query_source_import_declarations,
    summarize_omena_query_source_syntax_index,
    summarize_omena_query_source_syntax_index_with_type_fact_attempts,
};
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
pub use style::execute_omena_query_transform_passes_from_source_with_lawvere_trace;
#[cfg(feature = "transform-catalog-trace")]
pub use style::execute_omena_query_transform_passes_from_source_with_transform_catalog_trace;
#[cfg(feature = "salsa-memo")]
#[allow(unused_imports)]
pub use style::resolve_committed_workspace_style_diagnostics_from_view_with_identity_index;
#[cfg(feature = "salsa-memo")]
#[allow(unused_imports)]
pub(crate) use style::{
    CommittedStyleGraphDataV0, OmenaQueryCommittedStyleSemanticGraphV0,
    OmenaQueryCommittedWaveSubstrateV0, OmenaQueryStyleDiagnosticsWithSelectorV0,
    OmenaQueryStyleFileInputV0, OmenaQueryStyleParallelResolveSyncV0,
    OmenaQueryStyleRevisionSelectorV0, OmenaQueryStyleWorkspaceInputV0,
    OmenaQueryStyleWorkspaceTransactionErrorV0,
    memo_css_modules_cross_file_resolution_from_module_interfaces,
    memo_module_interface_projection,
    memo_sass_module_cross_file_resolution_from_module_interfaces,
    memo_sass_module_cross_file_resolution_with_external_sifs_from_module_interfaces,
    memo_sass_module_cross_file_resolution_without_manifests_from_module_interfaces,
    memo_sass_module_cross_file_resolution_without_path_mappings_from_module_interfaces,
    resolve_committed_workspace_style_diagnostics_from_view_with_external_mode,
    resolve_committed_workspace_style_diagnostics_from_view_with_external_mode_and_suppression_mode,
};
#[allow(unused_imports)]
pub(crate) use style::{
    OMENA_QUERY_FRAGILE_GUARDED_WINNER_THRESHOLD_V0, OmenaQueryCascadeSectionOutcomeV0,
    OmenaQueryCssModuleClassExportV0, OmenaQueryCssModuleClassReferenceV0,
    OmenaQueryCssModuleExportUsageStatusV0, OmenaQueryCssModuleExportUsageV0,
    OmenaQueryCssModuleIcssExportV0, OmenaQueryCssModuleInterfaceV0,
    OmenaQueryCssModulesExportUsageReportV0, OmenaQueryCssModulesUnusedExportDiagnosticV0,
    OmenaQueryCssModulesUnusedExportSkipReasonCountV0,
    OmenaQueryCssModulesUnusedExportSkipReasonV0, OmenaQueryDynamicClassValueInputV0,
    OmenaQueryDynamicClassnameCallSiteV0, OmenaQueryModuleInterfaceProjectionV0,
    OmenaQuerySassModuleRuleConfigurationSurfaceV0,
    attach_omena_query_consumer_build_source_map_v3,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options_and_resolution_inputs,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_options_additional_passes_and_resolution_inputs,
    read_omena_query_cascade_at_position_from_graph, resolve_omena_query_selector_rename_edits,
    run_omena_query_bundle_with_semantic_inputs,
    run_omena_query_bundle_with_semantic_inputs_and_options,
    summarize_omena_query_cascade_aware_style_diagnostics_with_deep_analysis,
    summarize_omena_query_consumer_build_source_map_v3_with_resolution_inputs,
    summarize_omena_query_css_modules_local_composes_style_diagnostics,
    summarize_omena_query_fragile_guarded_winner_v0,
    summarize_omena_query_missing_custom_property_diagnostics,
    summarize_omena_query_missing_extend_target_diagnostics,
    summarize_omena_query_missing_keyframes_diagnostics,
    summarize_omena_query_missing_sass_symbol_diagnostics,
    summarize_omena_query_missing_selector_diagnostic, summarize_omena_query_refs_for_class,
    summarize_omena_query_refs_for_workspace_class_with_resolution_inputs,
    summarize_omena_query_rename_plan,
    summarize_omena_query_rename_plan_for_workspace_class_with_resolution_inputs,
    summarize_omena_query_sass_import_deprecation_hints,
    summarize_omena_query_source_selector_reference_cross_file_summary,
    summarize_omena_query_source_selector_reference_cross_file_summary_with_resolution_inputs,
    summarize_omena_query_style_completion_candidate_documentation_for_workspace_file,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_suppression_mode,
    summarize_omena_query_style_hover_render_parts,
    summarize_omena_query_style_hover_render_parts_for_workspace_file,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_with_substrate,
    summarize_omena_query_style_inline_code_actions_with_resolution_inputs,
    summarize_omena_query_style_insights, validate_omena_query_closed_world_decision_parity,
};
pub use style::{
    OmenaQueryBundlePlanInputV0, OmenaQueryCssModuleExportSourceSpanV0,
    OmenaQueryCssModulesInterfaceBundleV0, OmenaQueryCssModulesInterfaceSummaryViewV0,
    OmenaQueryDynamicClassnameMTierInputV0, OmenaQueryExternalModuleModeV0,
    OmenaQueryModuleInterfaceChangeProjectionV0, OmenaQueryStyleCascadeNarrowingSubstrateV0,
    OmenaQueryStyleDiagnosticsRequestV0, OmenaQueryStyleRepairV0, OmenaQueryTargetCheckV0,
    OmenaQueryTargetConsumerBuildInputsV0, OmenaWorkspaceMonikerInput,
    attach_omena_query_consumer_build_bundle_summary,
    attach_omena_query_consumer_build_source_map_v3_with_sources,
    attach_omena_query_consumer_build_source_map_v3_with_sources_and_resolution_inputs,
    check_omena_query_style_target,
    collect_omena_query_style_cascade_narrowing_substrate_with_external_sifs,
    derive_omena_query_module_reachability_from_engine_input,
    execute_omena_query_consumer_build_style_source,
    execute_omena_query_consumer_build_style_source_for_target_query,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_additional_passes_and_build_options,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes,
    execute_omena_query_consumer_build_style_source_for_target_query_with_options,
    execute_omena_query_consumer_build_style_source_with_context,
    execute_omena_query_consumer_build_style_source_with_context_and_options,
    execute_omena_query_consumer_build_style_source_with_engine_input_context,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_build_inputs,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_sources_with_context,
    execute_omena_query_consumer_build_style_sources_with_context_and_options,
    execute_omena_query_consumer_build_style_sources_with_context_and_resolution_inputs,
    execute_omena_query_consumer_build_style_sources_with_context_resolution_inputs_and_options,
    execute_omena_query_transform_passes_from_source,
    execute_omena_query_transform_passes_from_source_with_context,
    is_omena_query_sass_symbol_candidate_kind, is_omena_query_sass_symbol_declaration_kind,
    is_omena_query_sass_symbol_reference_kind, is_sass_member_identifier,
    list_omena_query_transform_pass_summaries, occurrences_for_monikers,
    omena_query_sass_symbol_kind_from_candidate_kind, omena_workspace_moniker,
    read_omena_query_cascade_at_position,
    read_omena_query_cascade_at_position_with_categorical_evidence,
    read_omena_query_style_context_index, render_omena_query_css_module_typescript_declaration,
    render_omena_query_css_modules_interface_json, resolve_omena_query_sass_forward_sources,
    resolve_omena_query_sass_module_use_sources_for_candidate,
    resolve_omena_query_sass_symbol_declarations,
    resolve_omena_query_source_candidate_selector_names,
    resolve_omena_query_source_provider_candidates,
    resolve_omena_query_style_selector_definitions_for_source_candidate,
    run_omena_query_bundle_for_style_sources_with_context,
    run_omena_query_bundle_with_evidence_for_style_sources_with_context,
    run_omena_query_bundle_with_execution_scope_evidence_and_options,
    run_omena_query_bundle_with_execution_scope_for_style_sources_with_context_and_options,
    run_omena_query_bundle_with_module_reachability_and_execution_scope_evidence_and_options,
    summarize_omena_query_analyzed_graph, summarize_omena_query_build_decision_coverage_refusal,
    summarize_omena_query_build_preflight_refusals,
    summarize_omena_query_bundle_code_split_source_map_v3,
    summarize_omena_query_bundle_code_split_workspace_plan, summarize_omena_query_bundle_evidence,
    summarize_omena_query_cascade_section_outcomes_from_source,
    summarize_omena_query_closed_world_outcome_for_style_source,
    summarize_omena_query_consumer_check_style_source,
    summarize_omena_query_css_modules_export_usage,
    summarize_omena_query_css_modules_interface_bundle_with_module_identity_root,
    summarize_omena_query_css_modules_interface_summary_view,
    summarize_omena_query_custom_property_occurrence_index,
    summarize_omena_query_dynamic_classname_m_tier_diagnostics_with_context_depth,
    summarize_omena_query_global_class_fallthrough_diagnostic,
    summarize_omena_query_m4_axis_c_readiness,
    summarize_omena_query_module_interface_change_projection,
    summarize_omena_query_omena_parser_css_modules_intermediate,
    summarize_omena_query_omena_parser_lex, summarize_omena_query_omena_parser_style_facts,
    summarize_omena_query_refs_for_class_from_occurrence_index,
    summarize_omena_query_refs_for_workspace_class,
    summarize_omena_query_rename_plan_for_workspace_class,
    summarize_omena_query_rename_plan_from_occurrence_index,
    summarize_omena_query_sass_module_cross_file_resolution_for_workspace,
    summarize_omena_query_sass_module_cross_file_resolution_with_inputs,
    summarize_omena_query_sass_module_resolution_identity_diagnostics_for_workspace,
    summarize_omena_query_sass_module_source_edges, summarize_omena_query_sass_module_sources,
    summarize_omena_query_source_baseline_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions,
    summarize_omena_query_source_completion_at_position,
    summarize_omena_query_source_completion_for_workspace_file,
    summarize_omena_query_source_diagnostics_for_file,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_identity_index,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions,
    summarize_omena_query_style_completion_at_position,
    summarize_omena_query_style_completion_candidate_documentation,
    summarize_omena_query_style_completion_candidate_documentation_for_workspace_file_with_substrate,
    summarize_omena_query_style_completion_for_workspace_file_with_substrate,
    summarize_omena_query_style_diagnostics, summarize_omena_query_style_diagnostics_for_file,
    summarize_omena_query_style_diagnostics_for_file_with_deep_analysis,
    summarize_omena_query_style_diagnostics_for_file_with_local_composes_and_deep_analysis,
    summarize_omena_query_style_diagnostics_for_workspace_file,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs,
    summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_complete_source_corpus,
    summarize_omena_query_style_document, summarize_omena_query_style_extract_code_actions,
    summarize_omena_query_style_hover_candidates,
    summarize_omena_query_style_hover_render_parts_for_hover_position,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position_with_substrate,
    summarize_omena_query_style_inline_code_actions,
    summarize_omena_query_style_insight_code_actions,
    summarize_omena_query_style_refactor_code_actions_with_resolution_inputs,
    summarize_omena_query_style_semantic_graph_from_source,
    summarize_omena_query_target_unresolved_sass_import_diagnostics_for_workspace_paths,
    summarize_omena_query_transform_context_from_engine_input,
    summarize_omena_query_transform_context_from_sources,
    summarize_omena_query_transform_context_from_sources_with_resolution_inputs,
    summarize_omena_query_transform_plan_from_source_with_context,
    summarize_omena_query_transform_plan_from_target_query,
    summarize_omena_query_transform_plan_from_target_query_with_context,
    summarize_omena_query_unresolved_source_resources,
    summarize_omena_query_workspace_cross_file_summary,
    summarize_omena_query_workspace_cross_file_summary_with_resolution_inputs,
    summarize_omena_query_workspace_occurrence_index_from_occurrences,
};
#[cfg(not(feature = "transform-catalog-trace"))]
#[allow(unused_imports)]
pub(crate) use style::{
    OmenaQueryCascadeOriginStylesheetV0, OmenaQueryRegisteredCustomPropertyComputedValueV0,
    collect_omena_query_style_cascade_narrowing_substrate,
    execute_omena_query_consumer_build_style_sources,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_options,
    omena_query_sass_symbol_target_matches, read_omena_query_cascade_at_position_analysis_result,
    run_omena_query_bundle, run_omena_query_bundle_with_module_css_module_contexts_and_options,
    run_omena_query_bundle_with_module_css_module_contexts_for_style_sources_with_context_and_options,
    run_omena_query_bundle_with_module_reachability_and_options,
    run_omena_query_bundle_with_token_ownership_census_and_options,
    summarize_html_standard_user_agent_sample_v0,
    summarize_omena_query_cascade_aware_style_diagnostics,
    summarize_omena_query_cascade_origin_stylesheet_v0,
    summarize_omena_query_categorical_design_system_cross_project_summary,
    summarize_omena_query_consumer_build_source_map_v3,
    summarize_omena_query_css_modules_interface_bundle,
    summarize_omena_query_css_modules_resolution_style_diagnostics,
    summarize_omena_query_custom_property_annotations, summarize_omena_query_fast_facts,
    summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace,
    summarize_omena_query_module_interface_projection,
    summarize_omena_query_registered_custom_property_computed_value_v0,
    summarize_omena_query_source_completion_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_source_diagnostics_for_workspace_file,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_context_depth,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_context_depth,
    summarize_omena_query_source_selector_occurrence_index,
    summarize_omena_query_style_completion_for_workspace_file,
    summarize_omena_query_style_completion_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_style_diagnostics_for_file_with_local_composes,
    summarize_omena_query_style_edit_distance,
    summarize_omena_query_style_edit_distance_cascade_margin_bridge,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position,
    summarize_omena_query_style_refactor_code_actions,
    summarize_omena_query_style_semantic_graph_batch_from_sources,
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests,
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_resolution_inputs,
    summarize_omena_query_transform_plan_from_source,
    summarize_omena_query_unused_selector_style_diagnostics,
    summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings,
    summarize_omena_query_workspace_occurrence_index_from_source_occurrences,
};
#[cfg(feature = "transform-catalog-trace")]
#[allow(unused_imports)]
pub use style::{
    OmenaQueryCascadeOriginStylesheetV0, OmenaQueryRegisteredCustomPropertyComputedValueV0,
    collect_omena_query_style_cascade_narrowing_substrate,
    execute_omena_query_consumer_build_style_sources,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_options,
    omena_query_sass_symbol_target_matches, read_omena_query_cascade_at_position_analysis_result,
    run_omena_query_bundle, run_omena_query_bundle_with_module_css_module_contexts_and_options,
    run_omena_query_bundle_with_module_css_module_contexts_for_style_sources_with_context_and_options,
    run_omena_query_bundle_with_module_reachability_and_options,
    run_omena_query_bundle_with_token_ownership_census_and_options,
    summarize_html_standard_user_agent_sample_v0,
    summarize_omena_query_cascade_aware_style_diagnostics,
    summarize_omena_query_cascade_origin_stylesheet_v0,
    summarize_omena_query_categorical_design_system_cross_project_summary,
    summarize_omena_query_consumer_build_source_map_v3,
    summarize_omena_query_css_modules_interface_bundle,
    summarize_omena_query_css_modules_resolution_style_diagnostics,
    summarize_omena_query_custom_property_annotations, summarize_omena_query_fast_facts,
    summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace,
    summarize_omena_query_module_interface_projection,
    summarize_omena_query_registered_custom_property_computed_value_v0,
    summarize_omena_query_source_completion_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_source_diagnostics_for_workspace_file,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_context_depth,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_context_depth,
    summarize_omena_query_source_selector_occurrence_index,
    summarize_omena_query_style_completion_for_workspace_file,
    summarize_omena_query_style_completion_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_style_diagnostics_for_file_with_local_composes,
    summarize_omena_query_style_edit_distance,
    summarize_omena_query_style_edit_distance_cascade_margin_bridge,
    summarize_omena_query_style_hover_render_parts_for_workspace_file_hover_position,
    summarize_omena_query_style_refactor_code_actions,
    summarize_omena_query_style_semantic_graph_batch_from_sources,
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_package_manifests,
    summarize_omena_query_style_semantic_graph_batch_from_sources_with_resolution_inputs,
    summarize_omena_query_transform_plan_from_source,
    summarize_omena_query_unused_selector_style_diagnostics,
    summarize_omena_query_unused_selector_style_diagnostics_with_path_mappings,
    summarize_omena_query_workspace_occurrence_index_from_source_occurrences,
};
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use OmenaQueryCascadeSectionOutcomeV0 and summarize_omena_query_cascade_section_outcomes_from_source; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(unused_imports)]
pub use style::{
    OmenaQueryCascadeSiteOutcomeV0, summarize_omena_query_cascade_site_outcomes_from_source,
};
#[cfg(feature = "salsa-memo")]
pub use style::{
    OmenaQueryStyleMemoDatabaseV0, OmenaQueryStyleMemoHostV0,
    prepare_committed_workspace_wave_substrate,
    resolve_committed_workspace_style_diagnostics_from_view,
    resolve_committed_workspace_style_diagnostics_from_view_with_identity_index_and_wave_substrate,
};
#[cfg(feature = "salsa-memo")]
pub use style::{
    OmenaQueryStyleWorkspaceTransactionCommitV0, OmenaQueryStyleWorkspaceTransactionV0,
};
#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
pub use style::{
    read_committed_style_semantic_graph_compute_count_for_test,
    read_unused_selector_shared_walk_count_for_test,
    reset_committed_style_semantic_graph_compute_count_for_test,
    reset_unused_selector_shared_walk_count_for_test,
};
#[cfg(all(feature = "salsa-memo", any(test, feature = "test-support")))]
#[allow(unused_imports)]
pub use style::{
    read_css_modules_cross_file_resolution_compute_count_for_test,
    read_css_modules_import_edge_resolution_probe_for_test,
    read_sass_module_edge_resolution_probe_for_test,
    reset_css_modules_cross_file_resolution_compute_count_for_test,
    reset_css_modules_import_edge_resolution_probe_for_test,
    reset_sass_module_edge_resolution_probe_for_test,
};
#[cfg(all(feature = "salsa-memo", feature = "test-support"))]
#[allow(unused_imports)]
pub use style::{
    read_module_interface_projection_probe_for_test,
    reset_module_interface_projection_probe_for_test,
};
#[cfg(any(test, feature = "test-support"))]
pub use style::{
    read_sass_module_resolution_direct_recompute_count_for_test,
    read_workspace_cross_file_summary_direct_recompute_count_for_test,
    reset_sass_module_resolution_direct_recompute_count_for_test,
    reset_workspace_cross_file_summary_direct_recompute_count_for_test,
};
#[cfg(any(test, feature = "test-support"))]
#[allow(unused_imports)]
pub use style::{
    read_sass_module_resolution_internal_compute_count_for_test,
    read_workspace_cross_file_summary_internal_compute_count_for_test,
    reset_sass_module_resolution_internal_compute_count_for_test,
    reset_workspace_cross_file_summary_internal_compute_count_for_test,
};
#[cfg(all(feature = "salsa-memo", feature = "test-support"))]
pub use style::{read_style_fact_entry_probe_for_test, reset_style_fact_entry_probe_for_test};
#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
pub use types::OmenaQueryLawvereTransformExecuteSummaryV0;
#[cfg(feature = "transform-catalog-trace")]
pub use types::OmenaQueryTransformCatalogTransformExecuteSummaryV0;
pub use types::{
    AnalyzedGraphV0, OmenaExternalSassMemberV0, OmenaQueryBuildAdmissionRequirementsV0,
    OmenaQueryBuildVerificationProfileV0, OmenaQueryBundleArtifactV0,
    OmenaQueryBundleEmissionPathV0, OmenaQueryBundleEvidenceManifestV0,
    OmenaQueryBundleExecutionScopeEvidenceV0, OmenaQueryBundleResultV0,
    OmenaQueryBundleWithEvidenceV0, OmenaQueryCascadeAtPositionV0, OmenaQueryClosedWorldOutcomeV0,
    OmenaQueryCodeActionPlanV0, OmenaQueryCodeActionV0, OmenaQueryCompletionAtPositionV0,
    OmenaQueryCompletionCandidateV0, OmenaQueryCompletionItemV0, OmenaQueryConsumerBuildOptionsV0,
    OmenaQueryConsumerBuildSummaryV0, OmenaQueryConsumerCheckSummaryV0,
    OmenaQueryDiagnosticSuppressionModeV0, OmenaQueryDiagnosticSuppressionReasonV0,
    OmenaQueryEngineInputModuleReachabilityV0, OmenaQueryExecutionEvidenceScopeV0,
    OmenaQueryExternalSifInputV0, OmenaQueryGuardedMathV0, OmenaQueryMathArmV0,
    OmenaQueryModuleReachabilityAttributionReportV0, OmenaQueryReferenceLocationV0,
    OmenaQuerySassModuleConformanceReportV0, OmenaQuerySassModuleConformanceRowV0,
    OmenaQuerySassModuleCrossFileResolutionCapabilitiesV0, OmenaQuerySassModuleCycleV0,
    OmenaQuerySassModuleEdgeResolutionV0, OmenaQuerySassModuleGraphClosureEdgeV0,
    OmenaQuerySourceDiagnosticV0, OmenaQuerySourceDiagnosticsForFileV0,
    OmenaQuerySourceDocumentInputV0, OmenaQuerySourceMissingSelectorDiagnosticCandidateV0,
    OmenaQuerySourceSelectorCandidateV0, OmenaQuerySourceSelectorOccurrenceIndexV0,
    OmenaQuerySourceSelectorOccurrenceV0, OmenaQuerySourceSelectorReferenceCandidateV0,
    OmenaQueryStyleContextIndexV0, OmenaQueryStyleDiagnosticV0,
    OmenaQueryStyleDiagnosticsForFileV0, OmenaQueryStyleDocumentSummaryV0,
    OmenaQueryStyleHoverCandidateV0, OmenaQueryStyleHoverCandidatesV0,
    OmenaQueryStyleHoverRenderPartsV0, OmenaQueryStylePackageManifestV0,
    OmenaQueryStyleSelectorDefinitionV0, OmenaQueryStyleSemanticGraphBatchOutputV0,
    OmenaQueryStyleSourceInputV0, OmenaQueryTransformContextFromEngineInputSummaryV0,
    OmenaQueryTransformExecuteSummaryV0, OmenaQueryTransformPassSummaryV0,
    OmenaQueryWorkspaceTextEditV0, OmenaSassBindingRangesV0, OmenaStyleDependencySiteV0,
    OmenaWorkspaceOccurrenceFamilyV0, OmenaWorkspaceOccurrenceIndexV0,
    OmenaWorkspaceOccurrenceKindV0, OmenaWorkspaceOccurrenceRoleV0,
    OmenaWorkspaceOccurrenceSurfaceV0, OmenaWorkspaceOccurrenceV0,
};
#[allow(unused_imports)]
pub(crate) use types::{
    BundleEmissionExecutionV0, BundleExecutionSummaryV0, BundleModuleExecutionV0,
    DesignSystemMinimumDescriptionV0, FastFactsV0, ModelClassV0, OmenaQueryBoundarySummaryV0,
    OmenaQueryBundleCodeSplitWorkspacePlanOutputV0, OmenaQueryBundleCodeSplitWorkspacePlanV0,
    OmenaQueryBundleCompositeExecutionByteFactsV0, OmenaQueryBundleEvidenceGateV0,
    OmenaQueryBundleExecutionScopeResultV0, OmenaQueryBundleModuleExecutionByteFactsV0,
    OmenaQueryBundleReachabilityEvidenceV0, OmenaQueryCascadeConfidenceV0,
    OmenaQueryCascadeInsightV0, OmenaQueryCascadeLayerTopologyIncompleteV0,
    OmenaQueryCascadeNarrowingEvidenceV0, OmenaQueryClosedWorldBlockerV0,
    OmenaQueryClosedWorldDecisionParityV0, OmenaQueryCreateCustomPropertyActionV0,
    OmenaQueryCreateSelectorActionV0, OmenaQueryCssModuleComposesEdgeFactV0,
    OmenaQueryCssModuleValueDefinitionEdgeFactV0, OmenaQueryCssModuleValueImportEdgeFactV0,
    OmenaQueryCssModulesComposesClosureEdgeV0,
    OmenaQueryCssModulesCrossFileResolutionCapabilitiesV0,
    OmenaQueryCssModulesCrossFileResolutionV0, OmenaQueryCssModulesCycleV0,
    OmenaQueryCssModulesIcssClosureEdgeV0, OmenaQueryCssModulesImportEdgeResolutionV0,
    OmenaQueryCssModulesValueClosureEdgeV0, OmenaQueryCustomPropertyOccurrenceIndexV0,
    OmenaQueryCustomPropertyOccurrenceV0, OmenaQueryDiagnosticSuppressionSummaryV0,
    OmenaQueryEvaluationRuntimeSummaryV0, OmenaQueryExecutionFieldScopeV0,
    OmenaQueryFragileGuardedWinnerDiagnosticV0, OmenaQueryIcssExportEdgeFactV0,
    OmenaQueryIcssImportEdgeFactV0, OmenaQueryInlineStyleRuntimeOverrideV0, OmenaQueryInsightV0,
    OmenaQueryLinearProvenanceV0, OmenaQueryLinkedSourceMapDispositionV0,
    OmenaQueryLinkedSourceMapGranularityV0, OmenaQueryM4AxisCReadinessSummaryV0,
    OmenaQueryM4AxisCSummaryHashSamplesV0, OmenaQueryModuleReachabilityAttributionKindV0,
    OmenaQueryModuleReachabilityAttributionV0, OmenaQueryOmenaParserStyleFactsV0,
    OmenaQueryPolynomialProvenanceV0, OmenaQueryRefsForClassV0, OmenaQueryRenamePlanV0,
    OmenaQueryRuntimeStateDriverSummaryV0, OmenaQueryRuntimeStateScenarioEvidenceV0,
    OmenaQueryRuntimeStateScenarioV0, OmenaQueryRuntimeStateStaticBoundaryV0,
    OmenaQuerySassModuleCrossFileResolutionV0, OmenaQuerySassModuleEdgeFactV0,
    OmenaQuerySassModuleSourceEdgeV0, OmenaQuerySassModuleSourcesV0, OmenaQuerySassModuleUseEdgeV0,
    OmenaQuerySassSymbolFactV0, OmenaQuerySassSymbolResolutionCapabilitiesV0,
    OmenaQuerySassSymbolResolutionEdgeV0, OmenaQuerySassSymbolResolutionV0,
    OmenaQuerySchemaVersionCheckV0, OmenaQuerySchemaVersionPolicyV0,
    OmenaQuerySemanticReachabilitySourceV0, OmenaQueryShorthandCombinableV0,
    OmenaQuerySourceProviderCandidateResolutionV0, OmenaQuerySourceSelectorReferenceEditTargetV0,
    OmenaQueryStaticConditionPruningEvidenceV0, OmenaQueryStyleCompletionConsumerDecisionV0,
    OmenaQueryStyleInsightsV0, OmenaQueryStyleSemanticGraphBatchEntryV0,
    OmenaQuerySymlinkChainLinkV0, OmenaQueryTransformContextFromSourcesSummaryV0,
    OmenaQueryTransformPlanSummaryV0, SassNamespaceBitsV0, SelectedQueryAdapterCapabilitiesV0,
    SelectedQueryBackendCapabilityV0, SelectedQueryRunnerCommandV0, SourcePinV0,
    summarize_omena_query_linear_provenance, summarize_omena_query_linear_provenance_semiring_laws,
    summarize_omena_query_linear_provenance_with_support_count,
    summarize_omena_query_polynomial_provenance,
};
#[allow(unused_imports)]
pub use types::{
    CanonicalFormV0, OmenaQueryBundleTokenOwnershipResultV0,
    OmenaQueryCategoricalDesignSystemCrossProjectSummaryV0,
    OmenaQueryCustomPropertyAnnotationSummaryV0, OmenaQueryCustomPropertyAnnotationV0,
    OmenaQueryModuleAttributedBundleResultV0, StyleEditDistanceCascadeMarginBridgeV0,
    StyleEditDistanceSummaryV0, fact_precision_from_evidence_analysis_precision,
    round_trip_omena_query_linear_provenance_labels,
};
pub(crate) use types::{
    OMENA_QUERY_TSGO_PROVIDER_UNAVAILABLE_PROVENANCE,
    apply_omena_query_checker_product_gate_to_source_diagnostics,
    apply_omena_query_checker_product_gate_to_style_diagnostics, source_diagnostic_precision,
};

#[cfg(test)]
#[path = "precision_probes.rs"]
mod precision_probe_tests;

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub use style::synthetic_usage_fixture;
