use super::automaton::{
    accepted_strings_with_output_bound_for_test, automaton_class_value_from_values,
    concatenation_preflight_provenance_before_materialization_for_test, finite_language_values,
};
use super::flow::{
    ClassValueFlowTestPolicyV0, analyze_class_value_flow_with_test_policy,
    class_value_flow_loop_header_ids_for_test, descending_narrow_class_value_for_test,
    widen_ascending_loop_header_value_for_test,
};
use super::{
    ABSTRACT_VALUE_CASCADE_FAMILY_CLAIM_LEVEL_V0, AbstractClassValueProvenanceNodeV0,
    AbstractClassValueProvenanceV0, AbstractClassValueV0, AbstractCssTypedComparisonOperatorV0,
    AbstractCssTypedScalarValueV0, AbstractCssTypedValueV0, AbstractCssValueV0,
    AbstractPropertyValueCandidateV0, AbstractPropertyValueV0, AbstractStringAutomatonTransitionV0,
    AbstractStringAutomatonV0, BoundedJoinFixpointNodeV0, CascadeContextV0,
    CascadeRestrictionMapV0, CascadeValueFamilyMemberV0, ClassBoundaryEffectV0,
    ClassValueControlFlowBlockV0, ClassValueControlFlowGraphV0,
    ClassValueFlowArtifactRefusalCauseV0, ClassValueFlowGraphV0, ClassValueFlowNodeV0,
    ClassValueFlowTransferV0, CompositeClassValueInputV0, DeclaredNumericTypeV0,
    ExternalStringTypeFactsV0, FactPrecision, KLimitedCallSiteFlowInputV0,
    Lin01ProvenanceSemiringV0, LinearProvenancePathV0, LinearProvenanceV0, MAX_FINITE_CLASS_VALUES,
    MAX_FLOW_ANALYSIS_ITERATIONS, MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY,
    MAX_STRING_AUTOMATON_MATERIALIZED_BYTES, MAX_STRING_AUTOMATON_STATES,
    NaturalCountProvenanceSemiringV0, OmenaAbstractValueCoverageDirectionV0,
    OmenaAbstractValuePrecisionBasisV0, OmenaAbstractValuePrecisionWitnessV0,
    OneCfaCallSiteFlowInputV0, ProvenanceSemiringV0, SecurityLabelProvenanceSemiringV0,
    SelectorProjectionCertaintyV0, TropicalProvenanceSemiringV0, ViterbiProvenanceSemiringV0,
    abstract_class_value_from_facts, abstract_class_value_is_subset,
    abstract_css_typed_value_from_text, abstract_css_value_from_text,
    abstract_css_values_canonically_equal, analyze_bounded_join_fixpoint,
    analyze_class_value_control_flow_graph, analyze_class_value_flow,
    analyze_class_value_flow_incremental, analyze_class_value_flow_incremental_batch_with_reuse,
    analyze_class_value_flow_incremental_with_artifact,
    analyze_class_value_flow_incremental_with_database,
    analyze_class_value_flow_incremental_with_reuse, analyze_k_limited_call_site_flows,
    analyze_one_cfa_call_site_flows, automaton_key, bottom_class_value,
    cascade_family_context_values, cascade_value_for_context, char_inclusion_class_value,
    class_value_flow_incremental_input, compare_abstract_css_values_with_typed_payloads,
    composite_class_value, concatenate_abstract_class_values,
    concatenate_reduced_class_value_products, context_indexed_cascade_refinement_morphism_v0,
    derive_context_indexed_cascade_restriction_maps_v0, derive_selector_projection_certainty,
    evaluate_cascade_stalk_v0, exact_class_value,
    external_string_type_facts_from_abstract_class_value, external_utf16_code_unit_length,
    external_utf16_code_unit_min_length_lower_bound, fact_precision_from_class_value,
    fact_precision_from_class_value_with_witness, finite_set_class_value, finite_values_from_facts,
    intersect_abstract_class_values, intersect_reduced_class_value_products,
    iterate_reduced_class_value_product_constraints, join_abstract_class_values,
    join_abstract_css_values, join_reduced_class_value_products,
    m4_alpha_provenance_semiring_law_reports_v0, narrow_abstract_property_value_for_cascade_branch,
    narrow_abstract_property_value_for_pseudo_state, prefix_class_value, prefix_suffix_class_value,
    project_abstract_value_selectors, reduce_class_value_product,
    reduced_abstract_class_value_from_facts, reduced_class_value_derivation_from_facts,
    reduced_class_value_product_is_subset, reduced_class_value_product_matches_string,
    reduced_value_domain_kind_from_facts, seal_class_value_flow_analysis_artifact_v0,
    selector_certainty_from_facts, selector_certainty_shape_kind_from_facts,
    selector_certainty_shape_label_from_facts, suffix_class_value,
    summarize_abstract_class_value_provenance_tree, summarize_cascade_restriction_cycles_v0,
    summarize_context_indexed_cascade_value_family_v0, summarize_omena_abstract_value_domain,
    summarize_omena_abstract_value_flow_analysis, summarize_polynomial_provenance_from_linear_v0,
    summarize_reduced_class_value_product, summarize_reduced_product_constraint_graph_v0,
    summarize_reduced_product_constraint_propagation_v0, top_class_value,
    value_certainty_from_facts, value_certainty_shape_kind_from_facts,
    value_certainty_shape_label_from_facts,
};

#[test]
fn cascade_value_family_identity_uses_standard_property_keys() {
    let family = |property_name: &str| super::CascadeValueFamilyV0 {
        schema_version: "0",
        product: "test",
        framing: "test",
        claim_level: "test",
        property_name: AuthoredPropertyTextV0::new(property_name),
        supported_readings: Vec::new(),
        context_value_count: 0,
        restriction_map_count: 0,
        property_consistent: true,
        dangling_restriction_count: 0,
        theorem_claimed: false,
        members: Vec::new(),
        restriction_maps: Vec::new(),
    };

    assert_eq!(family("COLOR"), family(r"C\4f LOR"));
}

#[test]
fn cascade_stalk_evaluation_identity_uses_standard_property_keys() {
    let evaluation = |property_name: &str| super::CascadeStalkEvaluationV0 {
        schema_version: "0",
        product: "test",
        claim_level: "test",
        property_name: AuthoredPropertyTextV0::new(property_name),
        requested_context_id: "root".to_string(),
        requested_context_exists: true,
        resolved_context_id: Some("root".to_string()),
        restriction_path: Vec::new(),
        used_restriction_map_count: 0,
        bounded_by_context_count: 1,
        bounded_resolution_ready: true,
        theorem_claimed: false,
        value: None,
        resolved: true,
        blocked_reason: None,
    };

    assert_eq!(evaluation("COLOR"), evaluation(r"C\4f LOR"));
}

#[test]
fn abstract_property_value_identity_uses_sealed_property_keys() {
    let standard = |property_name: &str| AbstractPropertyValueV0::Exact {
        property_name: AuthoredPropertyTextV0::new(property_name),
        value: "red".to_string(),
        pseudo_state: None,
    };
    let custom = |custom_property_name: &str| AbstractPropertyValueV0::CustomPropertyReference {
        property_name: AuthoredPropertyTextV0::new("color"),
        custom_property_name: AuthoredPropertyTextV0::new(custom_property_name),
        pseudo_state: None,
    };

    assert_eq!(standard("COLOR"), standard(r"C\4f LOR"));
    assert_eq!(custom(r"--f\6f o"), custom("--foo"));
    assert_ne!(custom("--foo"), custom("--FOO"));
}

#[test]
fn abstract_property_value_candidate_identity_uses_standard_property_keys() {
    let candidate = |property_name: &str| AbstractPropertyValueCandidateV0 {
        property_name: AuthoredPropertyTextV0::new(property_name),
        value: "red".to_string(),
        pseudo_state: None,
        condition_context: Vec::new(),
        layer_name: None,
        layer_order: None,
        source_order: None,
        important: false,
        same_selector_ordering: true,
    };

    assert_eq!(candidate("COLOR"), candidate(r"C\4f LOR"));
}

#[test]
fn abstract_property_value_narrowing_identity_uses_standard_property_keys() {
    let narrowing = |property_name: &str| super::AbstractPropertyValueNarrowingV0 {
        schema_version: "0",
        product: "test",
        stylesheet_scope: "test",
        property_name: AuthoredPropertyTextV0::new(property_name),
        requested_pseudo_state: None,
        requested_condition_context: Vec::new(),
        requested_layer_name: None,
        requested_layer_order: None,
        requested_layer_scope: "test",
        candidate_count: 0,
        matched_candidate_count: 0,
        display_value: None,
        display_values: Vec::new(),
        value: AbstractPropertyValueV0::Top {
            property_name: AuthoredPropertyTextV0::new(property_name),
        },
    };

    assert_eq!(narrowing("COLOR"), narrowing(r"C\4f LOR"));
}
use omena_incremental::OmenaIncrementalDatabaseV0;
use omena_syntax::ident::AuthoredPropertyTextV0;
use std::collections::BTreeMap;

fn authored_property(value: &str) -> AuthoredPropertyTextV0 {
    AuthoredPropertyTextV0::new(value)
}

#[test]
fn class_value_precision_view_preserves_domain_certainty() {
    assert_eq!(
        fact_precision_from_class_value(&exact_class_value("card")),
        FactPrecision::Exact
    );
    assert_eq!(
        fact_precision_from_class_value(&finite_set_class_value(["card", "panel"])),
        FactPrecision::Heuristic
    );
    assert_eq!(
        fact_precision_from_class_value(&prefix_class_value("card-", None)),
        FactPrecision::Heuristic
    );
    assert_eq!(
        fact_precision_from_class_value(&top_class_value()),
        FactPrecision::Unknown
    );
    assert!(FactPrecision::Exact.satisfies(FactPrecision::Conservative));
    assert!(!FactPrecision::Heuristic.satisfies(FactPrecision::Conservative));
    assert_eq!(
        FactPrecision::Conservative.bounded_by(FactPrecision::Heuristic),
        FactPrecision::Heuristic
    );
    assert_eq!(
        FactPrecision::Conservative.bounded_by(FactPrecision::Exact),
        FactPrecision::Conservative
    );
}

#[test]
fn closed_set_witness_promotes_only_bound_finite_enumerations() {
    let value = finite_set_class_value(["card", "panel", "toolbar"]);
    let bound_witness = OmenaAbstractValuePrecisionWitnessV0 {
        direction: OmenaAbstractValueCoverageDirectionV0::SupersetOfProducible,
        basis: OmenaAbstractValuePrecisionBasisV0::ClosedSetEnumeration,
        authority_digest: Some("closed-world-content-digest".to_string()),
    };
    let unbound_witness = OmenaAbstractValuePrecisionWitnessV0 {
        authority_digest: None,
        ..bound_witness.clone()
    };

    assert_eq!(
        fact_precision_from_class_value(&value),
        FactPrecision::Heuristic
    );
    assert_eq!(
        fact_precision_from_class_value_with_witness(&value, Some(&bound_witness)),
        FactPrecision::Exact
    );
    assert_eq!(
        fact_precision_from_class_value_with_witness(&value, Some(&unbound_witness)),
        FactPrecision::Heuristic
    );
}

#[test]
fn summarizes_domain_boundary_contract() {
    let summary = summarize_omena_abstract_value_domain();

    assert_eq!(summary.schema_version, "0");
    assert_eq!(summary.product, "omena-abstract-value.domain");
    assert_eq!(summary.max_finite_class_values, MAX_FINITE_CLASS_VALUES);
    assert!(summary.domain_kinds.contains(&"exact"));
    assert!(summary.domain_kinds.contains(&"automaton"));
    assert!(summary.domain_kinds.contains(&"composite"));
    assert!(summary.reduced_product_structure_ready);
    assert_eq!(
        summary.reduced_product_axes,
        vec!["prefix", "suffix", "charInclusion", "lengthLowerBound"]
    );
    assert!(
        summary
            .reduced_product_operations
            .contains(&"matchesString")
    );
    assert!(
        summary
            .reduced_product_consumers
            .contains(&"semanticReachability")
    );
    assert!(
        summary
            .selector_projection_certainties
            .contains(&"inferred")
    );
    assert!(summary.provenance_tree_ready);
    assert!(summary.provenance_tree_scopes.contains(&"reducedProduct"));
    assert!(summary.provenance_tree_scopes.contains(&"flowResult"));
    assert!(summary.cascade_family_substrate_ready);
    assert_eq!(
        summary.cascade_family_framing,
        "framingNeutralCascadeFamily"
    );
    assert_eq!(
        summary.cascade_family_claim_level,
        ABSTRACT_VALUE_CASCADE_FAMILY_CLAIM_LEVEL_V0
    );

    let flow_summary = summarize_omena_abstract_value_flow_analysis();
    assert_eq!(flow_summary.schema_version, "0");
    assert_eq!(flow_summary.product, "omena-abstract-value.flow-analysis");
    assert_eq!(flow_summary.context_sensitivity, "perSuppliedGraph");
    assert_eq!(flow_summary.incremental_engine, "omena-incremental");
    assert!(flow_summary.analysis_scopes.contains(&"multiContextBatch"));
    assert!(flow_summary.analysis_scopes.contains(&"callSiteBatch"));
    assert!(
        flow_summary
            .analysis_scopes
            .contains(&"kLimitedCallSiteBatch")
    );
    assert!(flow_summary.analysis_scopes.contains(&"controlFlowGraph"));
    assert_eq!(
        flow_summary.reuse_policy,
        "prefer sealed snapshot-analysis artifacts with read-set digest verification; legacy separate-pair entry points retain deterministic fresh-equivalence verification"
    );
    assert!(flow_summary.transfer_kinds.contains(&"join"));
    assert!(flow_summary.transfer_kinds.contains(&"concatFacts"));
}

#[test]
fn summarizes_framing_neutral_cascade_value_family_substrate() {
    let members = vec![
        CascadeValueFamilyMemberV0 {
            context: CascadeContextV0 {
                id: "root".to_string(),
                parent_id: None,
                selectors: vec![".card".to_string()],
                conditions: Vec::new(),
                layers: vec!["components".to_string()],
            },
            value: AbstractPropertyValueV0::Exact {
                property_name: authored_property("color"),
                value: "black".to_string(),
                pseudo_state: None,
            },
        },
        CascadeValueFamilyMemberV0 {
            context: CascadeContextV0 {
                id: "hover".to_string(),
                parent_id: Some("root".to_string()),
                selectors: vec![".card:hover".to_string()],
                conditions: vec![":hover".to_string()],
                layers: vec!["components".to_string()],
            },
            value: AbstractPropertyValueV0::Exact {
                property_name: authored_property("color"),
                value: "white".to_string(),
                pseudo_state: Some("hover".to_string()),
            },
        },
    ];
    let restrictions = derive_context_indexed_cascade_restriction_maps_v0(members.as_slice());
    let family = summarize_context_indexed_cascade_value_family_v0(
        authored_property("color"),
        members,
        restrictions,
    );

    assert_eq!(family.product, "omena-abstract-value.cascade-value-family");
    assert_eq!(family.framing, "framingNeutralCascadeFamily");
    assert_eq!(
        family.claim_level,
        ABSTRACT_VALUE_CASCADE_FAMILY_CLAIM_LEVEL_V0
    );
    assert_eq!(
        family.supported_readings,
        vec!["restrictionMapCompatible", "aggregationCompatible"]
    );
    assert_eq!(family.context_value_count, 2);
    assert_eq!(family.restriction_map_count, 1);
    assert!(family.property_consistent);
    assert_eq!(family.dangling_restriction_count, 0);
    assert!(!family.theorem_claimed);
    assert_eq!(
        cascade_value_for_context(&family, "hover"),
        Some(&AbstractPropertyValueV0::Exact {
            property_name: authored_property("color"),
            value: "white".to_string(),
            pseudo_state: Some("hover".to_string()),
        })
    );
    assert_eq!(cascade_family_context_values(&family).len(), 2);
}

#[test]
fn evaluates_cascade_stalks_along_bounded_restriction_paths() {
    let members = vec![
        CascadeValueFamilyMemberV0 {
            context: CascadeContextV0 {
                id: "root".to_string(),
                parent_id: None,
                selectors: vec![".card".to_string()],
                conditions: Vec::new(),
                layers: vec!["components".to_string()],
            },
            value: AbstractPropertyValueV0::Exact {
                property_name: authored_property("color"),
                value: "red".to_string(),
                pseudo_state: None,
            },
        },
        CascadeValueFamilyMemberV0 {
            context: CascadeContextV0 {
                id: "narrow".to_string(),
                parent_id: Some("root".to_string()),
                selectors: vec![".card[data-state='loading']".to_string()],
                conditions: vec!["data-state=loading".to_string()],
                layers: vec!["components".to_string()],
            },
            value: AbstractPropertyValueV0::Bottom {
                property_name: authored_property("color"),
            },
        },
    ];
    let restrictions = derive_context_indexed_cascade_restriction_maps_v0(members.as_slice());
    let family = summarize_context_indexed_cascade_value_family_v0(
        authored_property("color"),
        members,
        restrictions,
    );
    let stalk = evaluate_cascade_stalk_v0(&family, "narrow");

    assert_eq!(
        stalk.product,
        "omena-abstract-value.cascade-stalk-evaluation"
    );
    assert_eq!(
        stalk.claim_level,
        "fixtureWitnessBoundedCascadeStalkEvaluation"
    );
    assert!(stalk.bounded_resolution_ready);
    assert!(stalk.resolved);
    assert!(!stalk.theorem_claimed);
    assert_eq!(stalk.resolved_context_id.as_deref(), Some("root"));
    assert_eq!(stalk.restriction_path, vec!["narrow", "root"]);
    assert_eq!(
        stalk.value,
        Some(AbstractPropertyValueV0::Exact {
            property_name: authored_property("color"),
            value: "red".to_string(),
            pseudo_state: None,
        })
    );
}

#[test]
fn detects_bounded_restriction_cycles_without_theorem_claims() {
    let members = vec![
        CascadeValueFamilyMemberV0 {
            context: CascadeContextV0 {
                id: "a".to_string(),
                parent_id: Some("b".to_string()),
                selectors: vec![".a".to_string()],
                conditions: Vec::new(),
                layers: Vec::new(),
            },
            value: AbstractPropertyValueV0::Exact {
                property_name: authored_property("color"),
                value: "red".to_string(),
                pseudo_state: None,
            },
        },
        CascadeValueFamilyMemberV0 {
            context: CascadeContextV0 {
                id: "b".to_string(),
                parent_id: Some("a".to_string()),
                selectors: vec![".b".to_string()],
                conditions: Vec::new(),
                layers: Vec::new(),
            },
            value: AbstractPropertyValueV0::Exact {
                property_name: authored_property("color"),
                value: "blue".to_string(),
                pseudo_state: None,
            },
        },
    ];
    let restrictions = vec![
        CascadeRestrictionMapV0 {
            parent_context_id: "a".to_string(),
            child_context_id: "b".to_string(),
            morphism: context_indexed_cascade_refinement_morphism_v0(),
        },
        CascadeRestrictionMapV0 {
            parent_context_id: "b".to_string(),
            child_context_id: "a".to_string(),
            morphism: context_indexed_cascade_refinement_morphism_v0(),
        },
    ];
    let family = summarize_context_indexed_cascade_value_family_v0(
        authored_property("color"),
        members,
        restrictions,
    );
    let cycles = summarize_cascade_restriction_cycles_v0(&family);

    assert_eq!(
        cycles.claim_level,
        "fixtureWitnessBoundedRestrictionCycleDetection"
    );
    assert_eq!(
        cycles.cycle_detection_model,
        "boundedRestrictionCycleWitnessNotCohomologyTheorem"
    );
    assert_eq!(cycles.cycle_count, 1);
    assert_eq!(cycles.cycles[0].path, vec!["a", "b", "a"]);
    assert!(!cycles.theorem_claimed);
}

#[test]
fn normalizes_finite_sets_to_bottom_exact_or_sorted_unique_values() {
    assert_eq!(
        finite_set_class_value(Vec::<String>::new()),
        AbstractClassValueV0::Bottom
    );
    assert_eq!(
        finite_set_class_value(["button"]),
        exact_class_value("button")
    );
    assert_eq!(
        finite_set_class_value(["card", "button", "card"]),
        AbstractClassValueV0::FiniteSet {
            values: vec!["button".to_string(), "card".to_string()]
        }
    );
}

#[test]
fn maps_external_string_facts_to_stable_value_certainty_labels() {
    let exact = external_facts("exact").with_values(["button"]);
    assert_eq!(
        abstract_class_value_from_facts(&exact),
        exact_class_value("button")
    );
    assert_eq!(value_certainty_from_facts(&exact), Some("exact"));
    assert_eq!(value_certainty_shape_kind_from_facts(&exact), "exact");
    assert_eq!(value_certainty_shape_label_from_facts(&exact), "exact");
    assert_eq!(
        finite_values_from_facts(&exact),
        Some(vec!["button".to_string()])
    );

    let finite = external_facts("finiteSet").with_values(["card", "button", "card"]);
    assert_eq!(value_certainty_from_facts(&finite), Some("inferred"));
    assert_eq!(
        value_certainty_shape_kind_from_facts(&finite),
        "boundedFinite"
    );
    assert_eq!(
        value_certainty_shape_label_from_facts(&finite),
        "bounded finite (2)"
    );
    assert_eq!(selector_certainty_from_facts(&finite, 1, 3), "inferred");
    assert_eq!(
        selector_certainty_shape_label_from_facts(&finite, 1, 3),
        "bounded selector set (1)"
    );
}

#[test]
fn maps_constrained_external_string_facts_to_stable_shape_labels() {
    let edge = external_facts("constrained")
        .with_constraint_kind("prefixSuffix")
        .with_prefix("btn-")
        .with_suffix("-active")
        .with_min_len(11);

    assert_eq!(
        abstract_class_value_from_facts(&edge),
        AbstractClassValueV0::PrefixSuffix {
            prefix: "btn-".to_string(),
            suffix: "-active".to_string(),
            min_length: 11,
            provenance: None,
        }
    );
    assert_eq!(value_certainty_from_facts(&edge), Some("inferred"));
    assert_eq!(value_certainty_shape_kind_from_facts(&edge), "constrained");
    assert_eq!(
        value_certainty_shape_label_from_facts(&edge),
        "constrained prefix `btn-` + suffix `-active`"
    );
    assert_eq!(selector_certainty_from_facts(&edge, 1, 3), "inferred");
    assert_eq!(selector_certainty_from_facts(&edge, 3, 3), "inferred");
    assert_eq!(
        selector_certainty_from_facts(&external_facts("top"), 3, 3),
        "possible"
    );
    assert_eq!(
        selector_certainty_shape_kind_from_facts(&edge, 1, 3),
        "constrained"
    );
    assert_eq!(
        selector_certainty_shape_label_from_facts(&edge, 1, 3),
        "constrained edge selector set (1)"
    );
}

#[test]
fn external_length_bounds_measure_utf16_code_units_for_finite_values() {
    assert_eq!(external_utf16_code_unit_length("카드-활성"), 5);
    assert_eq!(external_utf16_code_unit_length("😀"), 2);

    let minimum = external_facts("finiteSet")
        .with_values(["카드-활성", "카드-x-활성", "카드-1234-활성"])
        .with_min_len(10);
    assert_eq!(
        abstract_class_value_from_facts(&minimum),
        exact_class_value("카드-1234-활성")
    );

    let maximum = external_facts("finiteSet")
        .with_values(["카드-활성", "카드-x-활성", "카드-1234-활성"])
        .with_max_len(5);
    assert_eq!(
        abstract_class_value_from_facts(&maximum),
        exact_class_value("카드-활성")
    );

    let below_minimum = external_facts("exact")
        .with_values(["카드-활성"])
        .with_min_len(6);
    assert_eq!(
        abstract_class_value_from_facts(&below_minimum),
        bottom_class_value()
    );

    let above_maximum = external_facts("exact")
        .with_values(["카드-활성"])
        .with_max_len(4);
    assert_eq!(
        abstract_class_value_from_facts(&above_maximum),
        bottom_class_value()
    );
}

#[test]
fn external_length_lowering_keeps_byte_domain_sound_and_exports_a_utf16_lower_bound() {
    let inbound = external_facts("constrained")
        .with_constraint_kind("prefixSuffix")
        .with_prefix("카드-")
        .with_suffix("-활성")
        .with_min_len(10)
        .with_max_len(12);
    assert_eq!(
        abstract_class_value_from_facts(&inbound),
        AbstractClassValueV0::PrefixSuffix {
            prefix: "카드-".to_string(),
            suffix: "-활성".to_string(),
            // The internal domain remains byte based. The external minimum is
            // projected soundly and then clamped to the 13-byte affix shape;
            // its max axis is intentionally retained only at concrete edges.
            min_length: 13,
            provenance: None,
        }
    );

    let shape = prefix_suffix_class_value("카드-", "-활성", None, None);
    assert_eq!(
        external_utf16_code_unit_min_length_lower_bound(&shape),
        Some(5)
    );
    let exported = external_string_type_facts_from_abstract_class_value(&shape);
    assert_eq!(exported.min_len, Some(5));
    assert_eq!(exported.max_len, None);

    let ascii_overlap = prefix_suffix_class_value("ab-", "-cd", None, None);
    assert_eq!(
        external_utf16_code_unit_min_length_lower_bound(&ascii_overlap),
        Some(5),
        "the default edge language admits its shared-hyphen witness `ab-cd`"
    );

    let high_byte_bound = prefix_suffix_class_value("카드-", "-활성", Some(30), None);
    assert_eq!(
        external_utf16_code_unit_min_length_lower_bound(&high_byte_bound),
        Some(11),
        "the 17 bytes beyond the five-unit/13-byte affix witness require at least six more UTF-16 units"
    );

    let ascii_explicit_minimum = prefix_suffix_class_value("btn-", "-chip", Some(9), None);
    assert_eq!(
        external_utf16_code_unit_min_length_lower_bound(&ascii_explicit_minimum),
        Some(9),
        "one byte beyond the eight-byte overlap witness must retain the explicit nine-unit lower bound"
    );

    let composite = composite_class_value(CompositeClassValueInputV0 {
        prefix: Some("ab-".to_string()),
        suffix: Some("-cd".to_string()),
        min_length: None,
        must_chars: "😀".to_string(),
        may_chars: "😀".to_string(),
        may_include_other_chars: true,
        provenance: None,
    });
    assert_eq!(
        external_utf16_code_unit_min_length_lower_bound(&composite),
        Some(8),
        "a missing required scalar breaks the affix overlap and contributes its UTF-16 width"
    );
}

#[test]
fn narrows_property_values_to_single_stylesheet_pseudo_state() {
    let candidates = vec![
        property_candidate("color", "black", None),
        property_candidate("color", "white", Some("hover")),
        property_candidate("background", "var(--surface)", Some("hover")),
    ];

    let narrowed =
        narrow_abstract_property_value_for_pseudo_state("color", Some("hover"), &candidates);

    assert_eq!(narrowed.schema_version, "0");
    assert_eq!(
        narrowed.product,
        "omena-abstract-value.property-value-narrowing"
    );
    assert_eq!(narrowed.stylesheet_scope, "singleStylesheet");
    assert_eq!(narrowed.candidate_count, 3);
    assert_eq!(narrowed.matched_candidate_count, 2);
    assert_eq!(
        narrowed.value,
        AbstractPropertyValueV0::FiniteSet {
            property_name: authored_property("color"),
            values: vec!["#000".to_string(), "#fff".to_string()],
            pseudo_states: vec!["hover".to_string()],
        }
    );
}

#[test]
fn narrows_property_values_to_custom_property_reference_annotation_target() {
    let candidates = vec![property_candidate(
        "background",
        "var(--surface)",
        Some("focus"),
    )];

    let narrowed =
        narrow_abstract_property_value_for_pseudo_state("background", Some("focus"), &candidates);

    assert_eq!(
        narrowed.value,
        AbstractPropertyValueV0::CustomPropertyReference {
            property_name: authored_property("background"),
            custom_property_name: authored_property("--surface"),
            pseudo_state: Some("focus".to_string()),
        }
    );
}

#[test]
fn abstracts_css_values_through_the_region_local_value_lattice() {
    assert_eq!(
        abstract_css_value_from_text("0px"),
        AbstractCssValueV0::Exact {
            typed: abstract_css_typed_value_from_text("0").map(Box::new),
            value: "0".to_string(),
        }
    );
    assert!(abstract_css_values_canonically_equal("0px", "0"));
    assert!(!abstract_css_values_canonically_equal("0%", "0"));
    assert_eq!(
        abstract_css_value_from_text("50%"),
        AbstractCssValueV0::Exact {
            typed: abstract_css_typed_value_from_text("50%").map(Box::new),
            value: "50%".to_string(),
        }
    );
    assert_eq!(
        abstract_css_value_from_text("#ff0000"),
        AbstractCssValueV0::Exact {
            typed: abstract_css_typed_value_from_text("red").map(Box::new),
            value: "red".to_string(),
        }
    );
    assert_eq!(
        abstract_css_value_from_text("true"),
        AbstractCssValueV0::Exact {
            typed: abstract_css_typed_value_from_text("true").map(Box::new),
            value: "true".to_string(),
        }
    );
    assert!(abstract_css_values_canonically_equal(
        "color-mix(in srgb, red 50%, blue 50%)",
        "purple"
    ));
    assert_eq!(
        abstract_css_value_from_text("var(--gap)"),
        AbstractCssValueV0::Raw {
            value: "var(--gap)".to_string(),
        }
    );
    assert_eq!(
        join_abstract_css_values(
            &abstract_css_value_from_text("0px"),
            &abstract_css_value_from_text("0")
        ),
        AbstractCssValueV0::Exact {
            typed: abstract_css_typed_value_from_text("0").map(Box::new),
            value: "0".to_string(),
        }
    );
}

#[test]
fn serializes_untyped_css_values_with_the_legacy_json_shape() -> Result<(), serde_json::Error> {
    let value = AbstractCssValueV0::Exact {
        value: "mystery".to_string(),
        typed: None,
    };

    assert_eq!(
        serde_json::to_string(&value)?,
        r#"{"kind":"exact","value":"mystery"}"#
    );
    assert_eq!(
        serde_json::from_str::<AbstractCssValueV0>(r#"{"kind":"exact","value":"mystery"}"#)?,
        value
    );
    Ok(())
}

#[test]
fn serializes_typed_css_values_with_the_legacy_json_shape() -> Result<(), serde_json::Error> {
    let value = abstract_css_value_from_text("50%");

    assert!(matches!(
        value,
        AbstractCssValueV0::Exact { typed: Some(_), .. }
    ));
    assert_eq!(
        serde_json::to_string(&value)?,
        r#"{"kind":"exact","value":"50%"}"#
    );
    assert_eq!(
        serde_json::from_str::<AbstractCssValueV0>(
            r#"{"kind":"exact","value":"50%","typed":{"kind":"exact","value":{"kind":"dimension","numericType":"percentage","number":"50","unit":"%","serialized":"50%"}}}"#
        )?,
        value
    );
    Ok(())
}

#[test]
fn mints_typed_css_payloads_without_changing_the_string_value() -> Result<(), String> {
    let value = abstract_css_value_from_text("50%");

    let AbstractCssValueV0::Exact {
        value,
        typed: Some(typed),
    } = value
    else {
        return Err("expected a typed percentage payload".to_string());
    };
    let AbstractCssTypedValueV0::Exact {
        value:
            AbstractCssTypedScalarValueV0::Dimension {
                numeric_type,
                number,
                unit,
                serialized,
            },
    } = *typed
    else {
        return Err("expected a typed percentage dimension".to_string());
    };
    assert_eq!(value, "50%");
    assert_eq!(numeric_type, DeclaredNumericTypeV0::Percentage);
    assert_eq!(number, "50");
    assert_eq!(unit, "%");
    assert_eq!(serialized, "50%");
    Ok(())
}

#[test]
fn typed_css_join_is_advisory_and_preserves_the_string_verdict() -> Result<(), String> {
    let joined = join_abstract_css_values(
        &abstract_css_value_from_text("25%"),
        &abstract_css_value_from_text("50%"),
    );

    let AbstractCssValueV0::FiniteSet {
        values,
        typed: Some(typed),
    } = joined
    else {
        return Err("expected a finite string set with typed advisory payload".to_string());
    };
    let AbstractCssTypedValueV0::FiniteSet {
        values: typed_values,
    } = *typed
    else {
        return Err("expected finite typed advisory payload".to_string());
    };
    assert_eq!(values, vec!["25%".to_string(), "50%".to_string()]);
    assert_eq!(typed_values.len(), 2);
    assert!(typed_values.iter().all(|value| matches!(
        value,
        AbstractCssTypedScalarValueV0::Dimension {
            numeric_type: DeclaredNumericTypeV0::Percentage,
            ..
        }
    )));
    Ok(())
}

#[test]
fn typed_css_comparison_is_advisory_over_dimension_payloads() {
    assert_eq!(
        compare_abstract_css_values_with_typed_payloads(
            &abstract_css_value_from_text("1in"),
            AbstractCssTypedComparisonOperatorV0::Equal,
            &abstract_css_value_from_text("96px"),
        ),
        Some(true)
    );
    assert_eq!(
        compare_abstract_css_values_with_typed_payloads(
            &abstract_css_value_from_text("2px"),
            AbstractCssTypedComparisonOperatorV0::GreaterThan,
            &abstract_css_value_from_text("1px"),
        ),
        Some(true)
    );
    assert_eq!(
        compare_abstract_css_values_with_typed_payloads(
            &abstract_css_value_from_text("1em"),
            AbstractCssTypedComparisonOperatorV0::Equal,
            &abstract_css_value_from_text("16px"),
        ),
        None
    );
}

#[test]
fn narrows_property_values_with_canonical_css_value_equality() {
    let candidates = vec![
        property_candidate("margin-top", "0px", None),
        property_candidate("margin-top", "0", None),
        property_candidate("margin-top", "0%", None),
    ];

    let narrowed = narrow_abstract_property_value_for_pseudo_state("margin-top", None, &candidates);

    assert_eq!(
        narrowed.value,
        AbstractPropertyValueV0::FiniteSet {
            property_name: authored_property("margin-top"),
            values: vec!["0".to_string(), "0%".to_string()],
            pseudo_states: Vec::new(),
        }
    );
}

#[test]
fn narrows_property_values_to_requested_cascade_branch() {
    let media_context = vec!["@media (min-width: 40rem)".to_string()];
    let candidates = vec![
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "red".to_string(),
            pseudo_state: None,
            condition_context: media_context.clone(),
            layer_name: Some("components".to_string()),
            layer_order: Some(0),
            source_order: Some(0),
            important: false,
            same_selector_ordering: true,
        },
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "blue".to_string(),
            pseudo_state: None,
            condition_context: media_context.clone(),
            layer_name: Some("theme".to_string()),
            layer_order: Some(1),
            source_order: Some(1),
            important: false,
            same_selector_ordering: true,
        },
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "green".to_string(),
            pseudo_state: None,
            condition_context: Vec::new(),
            layer_name: Some("components".to_string()),
            layer_order: Some(0),
            source_order: Some(2),
            important: false,
            same_selector_ordering: true,
        },
    ];

    let narrowed = narrow_abstract_property_value_for_cascade_branch(
        "color",
        None,
        media_context.as_slice(),
        Some("theme"),
        Some(1),
        true,
        candidates.as_slice(),
    );

    assert_eq!(narrowed.requested_condition_context, media_context);
    assert_eq!(narrowed.requested_layer_name.as_deref(), Some("theme"));
    assert_eq!(narrowed.requested_layer_order, Some(1));
    assert_eq!(narrowed.requested_layer_scope, "exactLayer");
    assert_eq!(narrowed.candidate_count, 3);
    assert_eq!(narrowed.matched_candidate_count, 1);
    assert_eq!(
        narrowed.value,
        AbstractPropertyValueV0::Exact {
            property_name: authored_property("color"),
            value: "#00f".to_string(),
            pseudo_state: None,
        }
    );
    assert_eq!(narrowed.display_value.as_deref(), Some("blue"));
    assert!(narrowed.display_values.is_empty());
}

#[test]
fn narrows_same_selector_property_values_to_latest_source_order() {
    let candidates = vec![
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "red".to_string(),
            pseudo_state: None,
            condition_context: Vec::new(),
            layer_name: None,
            layer_order: None,
            source_order: Some(0),
            important: false,
            same_selector_ordering: true,
        },
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "blue".to_string(),
            pseudo_state: None,
            condition_context: Vec::new(),
            layer_name: None,
            layer_order: None,
            source_order: Some(1),
            important: false,
            same_selector_ordering: true,
        },
    ];

    let narrowed = narrow_abstract_property_value_for_cascade_branch(
        "color",
        None,
        &[],
        None,
        None,
        true,
        candidates.as_slice(),
    );

    assert_eq!(
        narrowed.value,
        AbstractPropertyValueV0::Exact {
            property_name: authored_property("color"),
            value: "#00f".to_string(),
            pseudo_state: None,
        }
    );
    assert_eq!(narrowed.display_value.as_deref(), Some("blue"));
    assert!(narrowed.display_values.is_empty());
}

#[test]
fn keeps_property_value_set_when_selector_ordering_is_unknown() {
    let candidates = vec![
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "red".to_string(),
            pseudo_state: None,
            condition_context: Vec::new(),
            layer_name: None,
            layer_order: None,
            source_order: Some(0),
            important: false,
            same_selector_ordering: false,
        },
        AbstractPropertyValueCandidateV0 {
            property_name: authored_property("color"),
            value: "blue".to_string(),
            pseudo_state: None,
            condition_context: Vec::new(),
            layer_name: None,
            layer_order: None,
            source_order: Some(1),
            important: false,
            same_selector_ordering: false,
        },
    ];

    let narrowed = narrow_abstract_property_value_for_cascade_branch(
        "color",
        None,
        &[],
        None,
        None,
        true,
        candidates.as_slice(),
    );

    assert_eq!(
        narrowed.value,
        AbstractPropertyValueV0::FiniteSet {
            property_name: authored_property("color"),
            values: vec!["#00f".to_string(), "red".to_string()],
            pseudo_states: Vec::new(),
        }
    );
    assert_eq!(narrowed.display_value, None);
    assert_eq!(narrowed.display_values, vec!["blue", "red"]);
}

#[test]
fn uses_string_automaton_above_the_finite_set_boundary() {
    let values = string_automaton_fixture_values();
    let value = finite_set_class_value(values.clone());

    let Some((automaton, provenance)) = automaton_parts(&value) else {
        assert!(
            matches!(value, AbstractClassValueV0::Automaton { .. }),
            "expected automaton, got {value:#?}"
        );
        return;
    };
    assert_eq!(
        provenance,
        Some(AbstractClassValueProvenanceV0::FiniteSetWideningAutomaton)
    );
    assert!(automaton.state_count <= MAX_STRING_AUTOMATON_STATES);
    assert_eq!(
        fact_precision_from_class_value(&value),
        FactPrecision::Conservative
    );

    let selectors = values
        .iter()
        .cloned()
        .chain(["item-cab".to_string()])
        .collect::<Vec<_>>();
    let projection = project_abstract_value_selectors(&value, &selectors);
    assert_eq!(projection.selector_names, values);
    assert!(!projection.selector_names.contains(&"item-cab".to_string()));
}

#[test]
fn derives_preconstruction_automaton_cost_walls_from_existing_domain_budgets() {
    assert_eq!(
        MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY,
        MAX_STRING_AUTOMATON_STATES * MAX_FINITE_CLASS_VALUES
    );
    assert_eq!(
        MAX_STRING_AUTOMATON_MATERIALIZED_BYTES,
        MAX_STRING_AUTOMATON_STATES * MAX_STRING_AUTOMATON_STATES
    );
}

#[test]
fn preserves_large_exact_and_finite_values_that_do_not_need_an_automaton() {
    let long = "x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES + 1);
    assert_eq!(
        automaton_class_value_from_values(std::slice::from_ref(&long), None),
        exact_class_value(long.clone())
    );
    assert_eq!(
        finite_language_values(&exact_class_value(long.clone())),
        Some(vec![long.clone()]),
        "generic finite-language consumers retain the legacy long exact value"
    );

    let values = vec![long.clone(), format!("{long}y")];
    assert_eq!(
        automaton_class_value_from_values(&values, None),
        AbstractClassValueV0::FiniteSet { values }
    );

    let exact = exact_class_value(long.clone());
    assert_eq!(
        concatenate_abstract_class_values(&exact, &prefix_class_value("--", None)),
        prefix_class_value(format!("{long}--"), None),
        "a non-finite right operand must reach the existing exact-prefix fallback"
    );
    assert_eq!(
        concatenate_abstract_class_values(&exact, &suffix_class_value("--", None)),
        prefix_suffix_class_value(long.clone(), "--", Some(long.len() + 2), None),
        "a non-finite right operand must reach the existing exact-suffix fallback"
    );
}

#[test]
fn bounds_duplicate_heavy_automaton_inputs_before_normalization() {
    let mut observed_public_candidates = 0_usize;
    let public_duplicates = (0..MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY + 100).map(|_| {
        observed_public_candidates += 1;
        "d"
    });
    assert_eq!(
        finite_set_class_value(public_duplicates),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
        }
    );
    assert_eq!(
        observed_public_candidates,
        MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY + 1,
        "the public iterator must stop at the first cardinality falsifier"
    );

    let duplicates = vec!["d".to_string(); MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY + 1];
    assert_eq!(
        automaton_class_value_from_values(&duplicates, None),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
        }
    );

    let repeated_large =
        vec!["x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES); MAX_FINITE_CLASS_VALUES + 1];
    assert_eq!(
        automaton_class_value_from_values(&repeated_large, None),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );

    let mut observed_byte_candidates = 0_usize;
    let public_byte_overflow = (0..MAX_FINITE_CLASS_VALUES + 2).map(|index| {
        observed_byte_candidates += 1;
        assert!(
            index <= MAX_FINITE_CLASS_VALUES,
            "the public iterator requested the sentinel after crossing its byte wall"
        );
        if index == MAX_FINITE_CLASS_VALUES {
            "x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES)
        } else {
            "x".to_string()
        }
    });
    assert_eq!(
        finite_set_class_value(public_byte_overflow),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );
    assert_eq!(observed_byte_candidates, MAX_FINITE_CLASS_VALUES + 1);
}

#[test]
fn rejects_compressible_automaton_languages_before_building_them() {
    let cardinality_overflow = cartesian_symbol_values(19, 27);
    assert_eq!(
        cardinality_overflow.len(),
        MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY + 1
    );
    assert_eq!(
        automaton_class_value_from_values(&cardinality_overflow, None),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
        }
    );

    let byte_overflow = (0..256)
        .map(|index| format!("{index:08b}xxxxxxxxx"))
        .collect::<Vec<_>>();
    assert_eq!(byte_overflow.iter().map(String::len).sum::<usize>(), 4_352);
    assert!(byte_overflow.len() < MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY);
    assert_eq!(
        automaton_class_value_from_values(&byte_overflow, None),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );
}

#[test]
fn keeps_products_immediately_inside_each_preconstruction_wall() {
    let left = finite_set_class_value(symbol_values(0x100, 7));
    let right = finite_set_class_value(symbol_values(0x200, 73));
    assert_eq!(7 * 73, MAX_STRING_AUTOMATON_LANGUAGE_CARDINALITY - 1);
    let cardinality_edge = concatenate_abstract_class_values(&left, &right);
    assert!(
        automaton_parts(&cardinality_edge)
            .is_some_and(|(automaton, _)| automaton.state_count <= MAX_STRING_AUTOMATON_STATES),
        "expected the just-inside cardinality product to remain exact: {cardinality_edge:#?}"
    );

    let left_text = "x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES - 2);
    let byte_edge = concatenate_abstract_class_values(
        &exact_class_value(left_text.clone()),
        &exact_class_value("y"),
    );
    assert_eq!(
        byte_edge,
        exact_class_value(format!("{left_text}y")),
        "the product one byte inside the wall must retain its exact value"
    );
}

#[test]
fn rejects_cartesian_products_before_materializing_any_string() {
    let left = symbol_values(0x100, 8);
    let right = symbol_values(0x200, 65);
    assert_eq!(
        concatenation_preflight_provenance_before_materialization_for_test(&left, &right),
        Some((
            Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
            false,
        ))
    );
    assert_eq!(
        concatenate_abstract_class_values(
            &finite_set_class_value(left),
            &finite_set_class_value(right),
        ),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
        }
    );

    let at_wall = "x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES);
    assert_eq!(
        concatenate_abstract_class_values(&exact_class_value(at_wall), &exact_class_value("y")),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );
    let oversized_operand = "x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES + 1);
    assert_eq!(
        concatenate_abstract_class_values(
            &exact_class_value(oversized_operand),
            &exact_class_value(""),
        ),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        },
        "the strict automaton-operation path refuses an oversized operand before cloning it"
    );
}

#[test]
fn accepted_language_enumeration_obeys_its_output_bound() {
    let automaton = binary_language_automaton(2, "a", "b");
    assert_eq!(
        accepted_strings_with_output_bound_for_test(&automaton, 4),
        Some(vec![
            "aa".to_string(),
            "ab".to_string(),
            "ba".to_string(),
            "bb".to_string(),
        ])
    );
    assert_eq!(
        accepted_strings_with_output_bound_for_test(&automaton, 3),
        None
    );
}

#[test]
fn propagates_accepted_language_cost_overflow_as_typed_top() {
    let cardinality_overflow = AbstractClassValueV0::Automaton {
        automaton: Box::new(two_layer_wide_language_automaton(23)),
        provenance: None,
        precision_witness: None,
    };
    assert_eq!(
        concatenate_abstract_class_values(&cardinality_overflow, &exact_class_value("")),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
        }
    );

    let byte_overflow = AbstractClassValueV0::Automaton {
        automaton: Box::new(binary_language_automaton(9, "😀", "😁")),
        provenance: None,
        precision_witness: None,
    };
    assert_eq!(
        concatenate_abstract_class_values(&byte_overflow, &exact_class_value("")),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );
}

#[test]
fn bounds_public_automaton_structure_before_validation_and_enumeration() {
    let transition_count_overflow = AbstractClassValueV0::Automaton {
        automaton: Box::new(AbstractStringAutomatonV0 {
            state_count: 1,
            start_state: 0,
            accept_states: vec![0],
            transitions: (0..MAX_STRING_AUTOMATON_MATERIALIZED_BYTES + 1)
                .map(|_| AbstractStringAutomatonTransitionV0 {
                    from: 0,
                    symbol: "a".to_string(),
                    to: 0,
                })
                .collect(),
        }),
        provenance: None,
        precision_witness: None,
    };
    assert_eq!(
        concatenate_abstract_class_values(&transition_count_overflow, &exact_class_value("")),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );

    let symbol_bytes_overflow = AbstractClassValueV0::Automaton {
        automaton: Box::new(AbstractStringAutomatonV0 {
            state_count: 2,
            start_state: 0,
            accept_states: vec![1],
            transitions: vec![AbstractStringAutomatonTransitionV0 {
                from: 0,
                symbol: "x".repeat(MAX_STRING_AUTOMATON_MATERIALIZED_BYTES + 1),
                to: 1,
            }],
        }),
        provenance: None,
        precision_witness: None,
    };
    assert_eq!(
        concatenate_abstract_class_values(&symbol_bytes_overflow, &exact_class_value("")),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit),
        }
    );

    let accept_state_overflow = AbstractClassValueV0::Automaton {
        automaton: Box::new(AbstractStringAutomatonV0 {
            state_count: 1,
            start_state: 0,
            accept_states: vec![0; MAX_STRING_AUTOMATON_STATES + 1],
            transitions: Vec::new(),
        }),
        provenance: None,
        precision_witness: None,
    };
    assert_eq!(
        concatenate_abstract_class_values(&accept_state_overflow, &exact_class_value("")),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::ConcatenationUnrepresentable),
        },
        "more accept entries than declared states is malformed, not a state-limit widening"
    );
}

#[test]
fn finite_set_loop_hits_the_preconstruction_wall_and_converges() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("finite-set-product-loop".to_string()),
        nodes: vec![
            flow_assign_node("seed", external_facts("finiteSet").with_values(["a", "b"])),
            ClassValueFlowNodeV0 {
                id: "loop".to_string(),
                predecessors: vec!["seed".to_string(), "loop".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("finiteSet").with_values(["x", "y"]),
                ),
            },
        ],
    };

    let analysis = analyze_class_value_flow(&graph);
    assert!(analysis.converged);
    assert!(analysis.iteration_count < MAX_FLOW_ANALYSIS_ITERATIONS);
    assert_eq!(
        flow_value(&analysis, "loop"),
        Some(&AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit),
        })
    );
}

#[test]
fn iterative_rpo_crosses_a_66_node_reverse_dag_without_class_widening() {
    let graph = reverse_propagation_flow_graph(66);
    let full = analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);

    assert!(full.analysis.converged);
    assert_eq!(full.analysis.iteration_count, 2);
    assert_eq!(full.loop_header_count, 0);
    assert_eq!(full.old_seeded_header_count, 0);
    assert_eq!(full.widened_header_count, 0);
    assert!(!full.narrowing_attempted);
    assert_eq!(full.narrowing_round_count, 0);
    assert!(full.narrowing_stable);
    assert!(!full.narrowing_reverted);
    assert!(full.post_fixpoint);
    assert!(
        full.analysis
            .nodes
            .iter()
            .all(|node| node.value == exact_class_value("z"))
    );
    assert_eq!(
        full.analysis
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        (0..66)
            .map(|index| format!("n{index:02}"))
            .collect::<Vec<_>>()
    );

    let cause_b_only =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::CauseBOnly);
    assert!(!cause_b_only.analysis.converged);
    assert_eq!(
        cause_b_only.analysis.iteration_count,
        MAX_FLOW_ANALYSIS_ITERATIONS
    );
    assert_eq!(cause_b_only.widened_header_count, 0);
    assert!(cause_b_only.analysis.nodes.iter().all(|node| {
        node.value
            == AbstractClassValueV0::Top {
                provenance: Some(AbstractClassValueProvenanceV0::FlowIterationLimit),
            }
    }));
}

#[test]
fn generic_join_solver_uses_the_same_iterative_rpo_full_rounds() {
    let nodes = (0..66)
        .map(|index| BoundedJoinFixpointNodeV0 {
            id: format!("n{index:02}"),
            predecessor_ids: if index + 1 < 66 {
                vec![format!("n{:02}", index + 1)]
            } else {
                Vec::new()
            },
            transfer: (index + 1 == 66).then_some(1_u8),
        })
        .collect::<Vec<_>>();

    let analysis = analyze_bounded_join_fixpoint(
        &nodes,
        MAX_FLOW_ANALYSIS_ITERATIONS,
        0_u8,
        u8::MAX,
        |left, right| (*left).max(*right),
        |incoming, transfer| (*transfer).unwrap_or(*incoming),
    );

    assert!(analysis.converged);
    assert_eq!(analysis.iteration_count, 2);
    assert!(analysis.nodes.iter().all(|node| node.output_value == 1));
    assert_eq!(
        analysis
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn rpo_schedule_is_id_deterministic_and_preserves_caller_output_order() {
    let graph = reverse_propagation_flow_graph(66);
    let mut permuted = graph.clone();
    permuted.nodes.reverse();

    let original =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);
    let reordered =
        analyze_class_value_flow_with_test_policy(&permuted, ClassValueFlowTestPolicyV0::Full);

    assert_eq!(
        original.analysis.iteration_count,
        reordered.analysis.iteration_count
    );
    assert_eq!(
        flow_values_by_id(&original.analysis),
        flow_values_by_id(&reordered.analysis)
    );
    assert_eq!(
        reordered
            .analysis
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        permuted
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn loop_header_prefix_widening_closes_the_product_shaped_ascending_chain() {
    let graph = product_shaped_growing_loop_graph();
    let full = analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);

    assert!(full.analysis.converged);
    assert_eq!(full.analysis.iteration_count, 12);
    assert_eq!(full.loop_header_count, 1);
    assert_eq!(full.old_seeded_header_count, 1);
    assert_eq!(full.widened_header_count, 1);
    assert!(full.narrowing_attempted);
    assert_eq!(full.narrowing_round_count, 1);
    assert!(full.narrowing_stable);
    assert!(!full.narrowing_reverted);
    assert!(full.post_fixpoint);
    assert_eq!(
        flow_value(&full.analysis, "loop-header"),
        Some(&prefix_class_value("z", None))
    );
    assert!(
        full.analysis
            .nodes
            .iter()
            .all(|node| !matches!(node.value, AbstractClassValueV0::Top { .. }))
    );

    let cause_a_only =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::CauseAOnly);
    assert!(!cause_a_only.analysis.converged);
    assert_eq!(
        cause_a_only.analysis.iteration_count,
        MAX_FLOW_ANALYSIS_ITERATIONS
    );
    assert_eq!(cause_a_only.old_seeded_header_count, 0);
    assert_eq!(cause_a_only.widened_header_count, 0);
    assert!(!cause_a_only.narrowing_attempted);
    assert!(cause_a_only.analysis.nodes.iter().all(|node| {
        node.value
            == AbstractClassValueV0::Top {
                provenance: Some(AbstractClassValueProvenanceV0::FlowIterationLimit),
            }
    }));
}

#[test]
fn loop_header_widening_obeys_char_growth_budget_and_requires_an_lcp_ascent() {
    let previous = exact_class_value("z");
    let inside_budget = finite_set_class_value((1..=9).map(|length| "z".repeat(length)));
    assert_eq!(
        widen_ascending_loop_header_value_for_test(&previous, &inside_budget),
        None
    );

    let unicode_inside_budget = finite_set_class_value((1..=6).map(|length| "é".repeat(length)));
    assert_eq!(
        widen_ascending_loop_header_value_for_test(&exact_class_value("é"), &unicode_inside_budget,),
        None,
        "the growth budget counts characters, not UTF-8 bytes"
    );

    let outside_budget = finite_set_class_value((1..=10).map(|length| "z".repeat(length)));
    assert_eq!(
        widen_ascending_loop_header_value_for_test(&previous, &outside_budget),
        Some(prefix_class_value("z", None))
    );

    let no_common_prefix = finite_set_class_value(["z", "aaaaaaaaaa"]);
    assert_eq!(
        widen_ascending_loop_header_value_for_test(&previous, &no_common_prefix),
        None
    );
    assert_eq!(
        widen_ascending_loop_header_value_for_test(&previous, &previous),
        None,
        "equal values are not a strict ascent"
    );
}

#[test]
fn narrowing_accepts_only_strict_descents() {
    let widened = prefix_class_value("z", None);
    let descending = prefix_suffix_class_value("z", "z", Some(2), None);

    assert_eq!(
        descending_narrow_class_value_for_test(&widened, &descending),
        descending
    );
    assert_eq!(
        descending_narrow_class_value_for_test(&descending, &widened),
        descending,
        "an ascending candidate must not erase the narrowed value"
    );
}

#[test]
fn closed_join_scc_uses_a_deterministic_fallback_header_without_spurious_widening() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("closed-join-scc".to_string()),
        nodes: vec![
            ClassValueFlowNodeV0 {
                id: "b".to_string(),
                predecessors: vec!["a".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
            ClassValueFlowNodeV0 {
                id: "a".to_string(),
                predecessors: vec!["b".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };
    let outcome =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);
    let mut permuted = graph.clone();
    permuted.nodes.reverse();

    assert!(outcome.analysis.converged);
    assert_eq!(outcome.analysis.iteration_count, 1);
    assert_eq!(outcome.loop_header_count, 1);
    assert_eq!(outcome.old_seeded_header_count, 1);
    assert_eq!(outcome.widened_header_count, 0);
    assert!(outcome.post_fixpoint);
    assert_eq!(class_value_flow_loop_header_ids_for_test(&graph), ["a"]);
    assert_eq!(class_value_flow_loop_header_ids_for_test(&permuted), ["a"]);
}

#[test]
fn closed_non_join_scc_header_applies_its_transfer_before_inflationary_join() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("closed-non-join-scc".to_string()),
        nodes: vec![
            ClassValueFlowNodeV0 {
                id: "b".to_string(),
                predecessors: vec!["a".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::AssignFacts(
                    external_facts("exact").with_values(["z"]),
                ),
            },
            ClassValueFlowNodeV0 {
                id: "a".to_string(),
                predecessors: vec!["b".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("exact").with_values(["x"]),
                ),
            },
        ],
    };
    let outcome =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);

    assert!(outcome.analysis.converged);
    assert_eq!(outcome.loop_header_count, 1);
    assert_eq!(outcome.old_seeded_header_count, 0);
    assert_eq!(outcome.widened_header_count, 0);
    assert!(outcome.post_fixpoint);
    assert_eq!(class_value_flow_loop_header_ids_for_test(&graph), ["a"]);
    assert_eq!(
        flow_value(&outcome.analysis, "a"),
        Some(&exact_class_value("zx"))
    );
}

#[test]
fn external_non_join_scc_entry_converges_to_a_sound_prefix_without_old_seeding() {
    let graph = external_non_join_scc_entry_graph();
    let outcome =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);

    assert!(outcome.analysis.converged);
    assert_eq!(outcome.loop_header_count, 1);
    assert_eq!(outcome.old_seeded_header_count, 0);
    assert_eq!(outcome.widened_header_count, 1);
    assert!(outcome.narrowing_attempted);
    assert!(outcome.post_fixpoint);
    assert_eq!(
        class_value_flow_loop_header_ids_for_test(&graph),
        ["entry-concat"]
    );
    assert!(
        matches!(
            flow_value(&outcome.analysis, "entry-concat"),
            Some(AbstractClassValueV0::Prefix { .. })
        ),
        "{:#?}",
        outcome.analysis
    );
    assert!(
        outcome
            .analysis
            .nodes
            .iter()
            .all(|node| !matches!(node.value, AbstractClassValueV0::Top { .. }))
    );
    let every_branch_is_below_header =
        flow_value(&outcome.analysis, "entry-concat").is_some_and(|header_value| {
            ["seed", "internal-join"].into_iter().all(|predecessor_id| {
                flow_value(&outcome.analysis, predecessor_id).is_some_and(|predecessor_value| {
                    let branch_output = concatenate_abstract_class_values(
                        predecessor_value,
                        &exact_class_value("x"),
                    );
                    abstract_class_value_is_subset(&branch_output, header_value)
                })
            })
        });
    assert!(every_branch_is_below_header);
}

#[test]
fn predecessor_id_order_and_duplicates_do_not_change_flow_values_or_round_count() {
    let graph = external_non_join_scc_entry_graph();
    let mut permuted = graph.clone();
    permuted.nodes[1].predecessors = vec![
        "internal-join".to_string(),
        "seed".to_string(),
        "seed".to_string(),
    ];

    let original =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);
    let reordered =
        analyze_class_value_flow_with_test_policy(&permuted, ClassValueFlowTestPolicyV0::Full);

    assert_eq!(
        original.analysis.iteration_count,
        reordered.analysis.iteration_count
    );
    assert_eq!(
        flow_values_by_id(&original.analysis),
        flow_values_by_id(&reordered.analysis)
    );
    assert!(original.post_fixpoint);
    assert!(reordered.post_fixpoint);
}

#[test]
fn incremental_flow_digest_carries_structured_solver_context_and_ordinal()
-> Result<(), serde_json::Error> {
    let input = class_value_flow_incremental_input(&flow_exit_graph("z"), 7);

    for (output_ordinal, node) in input.nodes.iter().enumerate() {
        let payload = serde_json::from_str::<serde_json::Value>(&node.digest)?;
        assert_eq!(
            payload["solverRevision"],
            "iterativeRpoLoopHeaderPrefixWideningNarrowingV1"
        );
        assert_eq!(payload["contextKey"], serde_json::Value::Null);
        assert_eq!(payload["outputOrdinal"], output_ordinal);
        assert_eq!(payload["nodeId"], node.id);
    }
    Ok(())
}

#[test]
fn incremental_flow_invalidates_context_and_output_order_before_reuse() {
    let mut graph = flow_exit_graph("z");
    graph.context_key = Some("context-a".to_string());
    let first = analyze_class_value_flow_incremental(&graph, None, 1);

    let mut context_changed = graph.clone();
    context_changed.context_key = Some("context-b".to_string());
    let changed_context = analyze_class_value_flow_incremental_with_reuse(
        &context_changed,
        Some(&first.next_snapshot),
        Some(&first.analysis),
        2,
    );
    assert!(!changed_context.reused_previous_analysis);
    assert!(changed_context.incremental_plan.dirty_node_count > 0);
    assert_eq!(
        changed_context.analysis,
        analyze_class_value_flow(&context_changed)
    );

    let mut reordered = graph.clone();
    reordered.nodes.reverse();
    let changed_order = analyze_class_value_flow_incremental_with_reuse(
        &reordered,
        Some(&first.next_snapshot),
        Some(&first.analysis),
        2,
    );
    assert!(!changed_order.reused_previous_analysis);
    assert!(changed_order.incremental_plan.dirty_node_count > 0);
    assert_eq!(changed_order.analysis, analyze_class_value_flow(&reordered));
    assert_eq!(
        changed_order
            .analysis
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        ["exit", "value"]
    );
}

#[test]
fn incremental_flow_rejects_a_snapshot_analysis_pair_from_different_inputs() {
    let graph_a = flow_exit_graph("a");
    let graph_b = flow_exit_graph("b");
    let analysis_a = analyze_class_value_flow_incremental(&graph_a, None, 1);
    let analysis_b = analyze_class_value_flow_incremental(&graph_b, None, 1);

    let mixed = analyze_class_value_flow_incremental_with_reuse(
        &graph_b,
        Some(&analysis_b.next_snapshot),
        Some(&analysis_a.analysis),
        2,
    );

    assert_eq!(mixed.incremental_plan.dirty_node_count, 0);
    assert!(!mixed.reused_previous_analysis);
    assert_eq!(mixed.analysis, analyze_class_value_flow(&graph_b));
    assert_ne!(mixed.analysis, analysis_a.analysis);
}

#[test]
fn sealed_flow_artifact_refuses_a_mixed_snapshot_analysis_pair() -> Result<(), String> {
    let graph_a = flow_exit_graph("a");
    let graph_b = flow_exit_graph("b");
    let analysis_a = analyze_class_value_flow_incremental(&graph_a, None, 1);
    let analysis_b = analyze_class_value_flow_incremental(&graph_b, None, 1);

    let refusal = match seal_class_value_flow_analysis_artifact_v0(
        &graph_b,
        &analysis_b.next_snapshot,
        &analysis_a.analysis,
    ) {
        Err(refusal) => refusal,
        Ok(_) => return Err("a mixed snapshot/analysis pair must not be sealable".to_string()),
    };

    assert_eq!(
        refusal.cause,
        ClassValueFlowArtifactRefusalCauseV0::AnalysisDoesNotMatchGraph
    );
    Ok(())
}

#[test]
fn sealed_flow_artifact_reuses_by_digest_without_rebuilding_the_analysis() -> Result<(), String> {
    let graph = flow_exit_graph("stable");
    let first = analyze_class_value_flow_incremental_with_artifact(&graph, None, 1)
        .map_err(|refusal| format!("initial sealed analysis refused: {refusal:?}"))?;
    let second =
        analyze_class_value_flow_incremental_with_artifact(&graph, Some(&first.next_artifact), 2)
            .map_err(|refusal| format!("clean sealed analysis refused reuse: {refusal:?}"))?;

    assert_eq!(first.analysis_rebuild_count, 1);
    assert_eq!(first.read_set_digest_check_count, 0);
    assert!(second.reused_previous_analysis);
    assert_eq!(second.read_set_digest_check_count, 1);
    assert_eq!(second.read_set_digest_node_count, graph.nodes.len());
    assert_eq!(second.analysis_rebuild_count, 0);
    assert_eq!(second.dirty_node_count, 0);
    assert!(second.incremental_plan.is_none());
    assert_eq!(second.analysis, analyze_class_value_flow(&graph));
    assert_eq!(second.analysis, first.analysis);
    Ok(())
}

#[test]
fn sealed_flow_artifact_rebuilds_for_a_member_change_but_ignores_non_members() -> Result<(), String>
{
    let graph = flow_exit_graph("before");
    let first = analyze_class_value_flow_incremental_with_artifact(&graph, None, 1)
        .map_err(|refusal| format!("initial sealed analysis refused: {refusal:?}"))?;

    let unrelated = flow_exit_graph("unrelated");
    analyze_class_value_flow_incremental_with_artifact(&unrelated, None, 2)
        .map_err(|refusal| format!("unrelated analysis refused: {refusal:?}"))?;
    let unchanged =
        analyze_class_value_flow_incremental_with_artifact(&graph, Some(&first.next_artifact), 3)
            .map_err(|refusal| format!("non-member work invalidated the artifact: {refusal:?}"))?;
    assert!(unchanged.reused_previous_analysis);
    assert_eq!(unchanged.analysis_rebuild_count, 0);

    let changed_graph = flow_exit_graph("after");
    let changed = analyze_class_value_flow_incremental_with_artifact(
        &changed_graph,
        Some(&unchanged.next_artifact),
        4,
    )
    .map_err(|refusal| format!("member change refused instead of rebuilding: {refusal:?}"))?;
    assert!(!changed.reused_previous_analysis);
    assert!(changed.dirty_node_count > 0);
    assert!(changed.incremental_plan.is_some());
    assert_eq!(changed.analysis_rebuild_count, 1);
    assert_eq!(changed.analysis, analyze_class_value_flow(&changed_graph));
    Ok(())
}

#[test]
fn sealed_flow_artifact_detects_a_seeded_digest_drop() -> Result<(), String> {
    let graph = flow_exit_graph("stable");
    let first = analyze_class_value_flow_incremental_with_artifact(&graph, None, 1)
        .map_err(|refusal| format!("initial sealed analysis refused: {refusal:?}"))?;
    let mut tampered = first.next_artifact;
    tampered.read_set_digest.clear();

    let refusal =
        match analyze_class_value_flow_incremental_with_artifact(&graph, Some(&tampered), 2) {
            Err(refusal) => refusal,
            Ok(_) => return Err("a missing artifact digest must fail closed".to_string()),
        };

    assert_eq!(
        refusal.cause,
        ClassValueFlowArtifactRefusalCauseV0::ArtifactDigestMismatch
    );
    Ok(())
}

#[test]
fn incremental_empty_flow_never_reuses_a_different_context() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("empty-context-a".to_string()),
        nodes: Vec::new(),
    };
    let first = analyze_class_value_flow_incremental(&graph, None, 1);
    let unchanged = analyze_class_value_flow_incremental_with_reuse(
        &graph,
        Some(&first.next_snapshot),
        Some(&first.analysis),
        2,
    );
    assert!(unchanged.reused_previous_analysis);

    let changed_graph = ClassValueFlowGraphV0 {
        context_key: Some("empty-context-b".to_string()),
        nodes: Vec::new(),
    };
    let changed = analyze_class_value_flow_incremental_with_reuse(
        &changed_graph,
        Some(&first.next_snapshot),
        Some(&first.analysis),
        2,
    );

    assert_eq!(changed.incremental_plan.dirty_node_count, 0);
    assert!(!changed.reused_previous_analysis);
    assert_eq!(changed.analysis, analyze_class_value_flow(&changed_graph));
    assert_eq!(
        changed.analysis.context_key.as_deref(),
        Some("empty-context-b")
    );
}

#[test]
#[should_panic(expected = "flow graph node ids must be unique")]
fn duplicate_flow_node_ids_fail_closed_in_batch_analysis() {
    let graph = duplicate_node_id_flow_graph("a", "a");
    let _ = analyze_class_value_flow(&graph);
}

#[test]
#[should_panic(expected = "flow graph node ids must be unique")]
fn duplicate_flow_node_ids_fail_closed_before_incremental_reuse() {
    let graph = duplicate_node_id_flow_graph("a", "a");
    let _ = analyze_class_value_flow_incremental(&graph, None, 1);
}

#[test]
fn structured_incremental_digest_separates_delimiter_bearing_fact_boundaries() {
    for (label, before_facts, after_facts) in [
        (
            "finite-set element boundary",
            external_facts("finiteSet").with_values(["a,b", "c"]),
            external_facts("finiteSet").with_values(["a", "b,c"]),
        ),
        (
            "prefix and suffix field boundary",
            external_facts("constrained")
                .with_constraint_kind("prefixSuffix")
                .with_prefix("x;suffix=y")
                .with_suffix("z"),
            external_facts("constrained")
                .with_constraint_kind("prefixSuffix")
                .with_prefix("x")
                .with_suffix("y;suffix=z"),
        ),
    ] {
        let graph_from_facts = |facts| ClassValueFlowGraphV0 {
            context_key: Some("delimiter-bearing-facts".to_string()),
            nodes: vec![ClassValueFlowNodeV0 {
                id: "value".to_string(),
                predecessors: Vec::new(),
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::AssignFacts(facts),
            }],
        };
        let before_graph = graph_from_facts(before_facts);
        let after_graph = graph_from_facts(after_facts);
        let before_input = class_value_flow_incremental_input(&before_graph, 1);
        let after_input = class_value_flow_incremental_input(&after_graph, 2);
        assert_ne!(
            before_input.nodes.first().map(|node| node.digest.as_str()),
            after_input.nodes.first().map(|node| node.digest.as_str()),
            "{label}"
        );

        let first = analyze_class_value_flow_incremental(&before_graph, None, 1);
        let changed = analyze_class_value_flow_incremental_with_reuse(
            &after_graph,
            Some(&first.next_snapshot),
            Some(&first.analysis),
            2,
        );
        assert_eq!(changed.incremental_plan.changed_input_count, 1, "{label}");
        assert!(!changed.reused_previous_analysis, "{label}");
        assert_eq!(
            changed.analysis,
            analyze_class_value_flow(&after_graph),
            "{label}"
        );
    }

    let digest_for_values = |values| {
        let graph = ClassValueFlowGraphV0 {
            context_key: Some("canonical-finite-values".to_string()),
            nodes: vec![ClassValueFlowNodeV0 {
                id: "value".to_string(),
                predecessors: Vec::new(),
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::AssignFacts(
                    external_facts("finiteSet").with_values(values),
                ),
            }],
        };
        class_value_flow_incremental_input(&graph, 1)
            .nodes
            .into_iter()
            .next()
            .map(|node| node.digest)
    };
    assert_eq!(
        digest_for_values(vec!["c", "a,b", "c"]),
        digest_for_values(vec!["a,b", "c"])
    );
}

#[test]
fn boundary_effect_survives_analysis_and_invalidates_incremental_reuse() {
    let graph_with_effect = |boundary_effect| ClassValueFlowGraphV0 {
        context_key: Some("boundary-effect".to_string()),
        nodes: vec![ClassValueFlowNodeV0 {
            id: "value".to_string(),
            predecessors: Vec::new(),
            boundary_effect,
            transfer: ClassValueFlowTransferV0::AssignFacts(
                external_facts("exact").with_values(["btn-large"]),
            ),
        }],
    };
    let inside = graph_with_effect(ClassBoundaryEffectV0::ConcatInsideToken);
    let boundary = graph_with_effect(ClassBoundaryEffectV0::ConcatAtTokenBoundary);

    let inside_analysis = analyze_class_value_flow(&inside);
    assert_eq!(
        inside_analysis.nodes[0].boundary_effect,
        ClassBoundaryEffectV0::ConcatInsideToken
    );
    assert_ne!(
        class_value_flow_incremental_input(&inside, 1).nodes[0].digest,
        class_value_flow_incremental_input(&boundary, 2).nodes[0].digest
    );

    let first = analyze_class_value_flow_incremental(&inside, None, 1);
    let changed = analyze_class_value_flow_incremental_with_reuse(
        &boundary,
        Some(&first.next_snapshot),
        Some(&first.analysis),
        2,
    );
    assert_eq!(changed.incremental_plan.changed_input_count, 1);
    assert!(!changed.reused_previous_analysis);
    assert_eq!(
        changed.analysis.nodes[0].boundary_effect,
        ClassBoundaryEffectV0::ConcatAtTokenBoundary
    );
}

#[test]
fn exposes_distinct_human_reasons_for_preconstruction_cost_limits() {
    for (provenance, operation, reason) in [
        (
            AbstractClassValueProvenanceV0::AutomatonLanguageCardinalityLimit,
            "automatonLanguageCardinalityWidening",
            "the finite language exceeded the preconstruction cardinality limit",
        ),
        (
            AbstractClassValueProvenanceV0::AutomatonMaterializedByteLimit,
            "automatonMaterializedByteWidening",
            "the finite language exceeded the preconstruction materialized-byte limit",
        ),
    ] {
        let tree = summarize_abstract_class_value_provenance_tree(&AbstractClassValueV0::Top {
            provenance: Some(provenance),
        });
        assert_eq!(tree.root.operation, operation);
        assert_eq!(tree.root.reason, reason);
    }
}

#[test]
fn builds_char_inclusion_and_composite_values_with_normalized_chars() {
    assert_eq!(
        char_inclusion_class_value(
            "ba",
            "cad",
            Some(AbstractClassValueProvenanceV0::FiniteSetWideningChars),
            false,
        ),
        AbstractClassValueV0::CharInclusion {
            must_chars: "ab".to_string(),
            may_chars: "abcd".to_string(),
            may_include_other_chars: false,
            provenance: Some(AbstractClassValueProvenanceV0::FiniteSetWideningChars),
        }
    );

    assert_eq!(
        composite_class_value(CompositeClassValueInputV0 {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: None,
            must_chars: "z".to_string(),
            may_chars: "za".to_string(),
            may_include_other_chars: true,
            provenance: None,
        }),
        AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: Some("btn-z-active".len()),
            must_chars: "-abceintvz".to_string(),
            may_chars: "-abceintvz".to_string(),
            may_include_other_chars: true,
            provenance: None,
        }
    );
}

#[test]
fn preserves_common_finite_set_serialization() -> Result<(), serde_json::Error> {
    let value = finite_set_class_value(["button", "card", "button"]);
    let actual = serialize_class_value(&value);

    assert_serialized_json_matches_baseline(
        &actual,
        include_str!("../baselines/finite-class-value-common-case.json"),
    )?;
    Ok(())
}

#[test]
fn serializes_string_automata_deterministically() -> Result<(), serde_json::Error> {
    let values = string_automaton_fixture_values();
    let reversed = values.iter().cloned().rev().collect::<Vec<_>>();
    let left = finite_set_class_value(values);
    let right = finite_set_class_value(reversed);
    let left_serialized = serialize_class_value(&left);
    let right_serialized = serialize_class_value(&right);

    assert_eq!(left, right);
    let Some((automaton, _)) = automaton_parts(&left) else {
        assert!(
            matches!(left, AbstractClassValueV0::Automaton { .. }),
            "expected serialized automaton, got {left:#?}"
        );
        return Ok(());
    };
    assert!(automaton_key(automaton).starts_with("automaton:"));
    assert_eq!(left_serialized, right_serialized);
    assert_serialized_json_matches_baseline(
        &left_serialized,
        include_str!("../baselines/string-automaton-value.json"),
    )?;
    Ok(())
}

#[test]
fn falls_back_to_top_when_string_automaton_state_cap_is_exceeded() {
    let values = (0..90)
        .map(|index| format!("wide-{index:02}-{}", deterministic_suffix(index)))
        .collect::<Vec<_>>();

    assert_eq!(
        finite_set_class_value(values),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::AutomatonStateLimit),
        }
    );
}

#[test]
fn top_provenance_is_additive_to_the_legacy_json_shape() -> Result<(), serde_json::Error> {
    assert_eq!(
        serde_json::to_value(AbstractClassValueV0::Top { provenance: None })?,
        serde_json::json!({ "kind": "top" })
    );
    assert_eq!(
        serde_json::to_value(top_class_value())?,
        serde_json::json!({
            "kind": "top",
            "provenance": "unconstrainedInput"
        })
    );

    let tree = summarize_abstract_class_value_provenance_tree(&top_class_value());
    assert_eq!(tree.root.operation, "unconstrainedInput");
    assert_eq!(
        tree.root.result_provenance,
        Some(AbstractClassValueProvenanceV0::UnconstrainedInput)
    );
    Ok(())
}

#[test]
fn external_concat_loop_converges_to_a_sound_prefix() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("growing-loop".to_string()),
        nodes: vec![
            flow_assign_node("seed", external_facts("exact").with_values(["a"])),
            ClassValueFlowNodeV0 {
                id: "loop".to_string(),
                predecessors: vec!["seed".to_string(), "loop".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("exact").with_values(["x"]),
                ),
            },
        ],
    };

    let outcome =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);
    let analysis = outcome.analysis;

    assert!(analysis.converged);
    assert_eq!(outcome.widened_header_count, 1);
    assert!(outcome.post_fixpoint);
    assert_eq!(
        flow_value(&analysis, "loop"),
        Some(&prefix_class_value("ax", None))
    );
}

#[test]
fn preserves_flow_limit_for_a_growing_loop_without_an_lcp() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("growing-loop-without-common-prefix".to_string()),
        nodes: vec![
            flow_assign_node("seed", external_facts("finiteSet").with_values(["a", "b"])),
            ClassValueFlowNodeV0 {
                id: "loop".to_string(),
                predecessors: vec!["seed".to_string(), "loop".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("exact").with_values(["x"]),
                ),
            },
        ],
    };

    let outcome =
        analyze_class_value_flow_with_test_policy(&graph, ClassValueFlowTestPolicyV0::Full);
    let analysis = outcome.analysis;

    assert_eq!(outcome.widened_header_count, 0);
    assert!(!analysis.converged);
    assert_eq!(analysis.iteration_count, MAX_FLOW_ANALYSIS_ITERATIONS);
    assert!(analysis.nodes.iter().all(|node| {
        node.value
            == AbstractClassValueV0::Top {
                provenance: Some(AbstractClassValueProvenanceV0::FlowIterationLimit),
            }
    }));
}

#[test]
fn records_an_unrepresentable_join_reason() {
    let cyclic = AbstractClassValueV0::Automaton {
        automaton: Box::new(AbstractStringAutomatonV0 {
            state_count: 1,
            start_state: 0,
            accept_states: vec![0],
            transitions: vec![AbstractStringAutomatonTransitionV0 {
                from: 0,
                symbol: "x".to_string(),
                to: 0,
            }],
        }),
        provenance: None,
        precision_witness: None,
    };

    assert_eq!(
        join_abstract_class_values(&cyclic, &prefix_class_value("button-", None)),
        AbstractClassValueV0::Top {
            provenance: Some(AbstractClassValueProvenanceV0::JoinUnrepresentable),
        }
    );
}

#[test]
fn cyclic_automata_do_not_promote_from_fabricated_witnesses() {
    let cyclic = AbstractClassValueV0::Automaton {
        automaton: Box::new(AbstractStringAutomatonV0 {
            state_count: 1,
            start_state: 0,
            accept_states: vec![0],
            transitions: vec![AbstractStringAutomatonTransitionV0 {
                from: 0,
                symbol: "x".to_string(),
                to: 0,
            }],
        }),
        provenance: None,
        precision_witness: Some(OmenaAbstractValuePrecisionWitnessV0 {
            direction: OmenaAbstractValueCoverageDirectionV0::SupersetOfProducible,
            basis: OmenaAbstractValuePrecisionBasisV0::AcyclicExact,
            authority_digest: None,
        }),
    };

    assert_eq!(
        fact_precision_from_class_value(&cyclic),
        FactPrecision::Heuristic
    );
}

#[test]
fn superset_proof_basis_remains_dormant_without_producer_binding() {
    let mut value = finite_set_class_value(string_automaton_fixture_values());
    assert!(matches!(&value, AbstractClassValueV0::Automaton { .. }));
    if let AbstractClassValueV0::Automaton {
        precision_witness, ..
    } = &mut value
    {
        *precision_witness = Some(OmenaAbstractValuePrecisionWitnessV0 {
            direction: OmenaAbstractValueCoverageDirectionV0::SupersetOfProducible,
            basis: OmenaAbstractValuePrecisionBasisV0::SupersetProof,
            authority_digest: Some("fabricated-analysis-output".to_string()),
        });
    }

    assert_eq!(
        fact_precision_from_class_value(&value),
        FactPrecision::Heuristic
    );
}

#[test]
fn precision_witness_direction_is_required_at_the_wire_boundary() {
    let missing_direction = serde_json::from_value::<OmenaAbstractValuePrecisionWitnessV0>(
        serde_json::json!({ "basis": "acyclicExact" }),
    );
    assert!(missing_direction.is_err());
}

#[test]
fn intersects_finite_values_with_constrained_domains() {
    let finite = finite_set_class_value(["btn-primary", "card", "btn-secondary"]);
    let prefix = prefix_class_value("btn-", None);

    assert_eq!(
        intersect_abstract_class_values(&finite, &prefix),
        AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        }
    );

    assert_eq!(
        intersect_abstract_class_values(
            &exact_class_value("card"),
            &prefix_class_value("btn-", None),
        ),
        AbstractClassValueV0::Bottom
    );
}

#[test]
fn intersects_prefix_suffix_and_char_constraints_into_reduced_product() {
    let edge = intersect_abstract_class_values(
        &prefix_class_value("btn-", None),
        &suffix_class_value("-active", None),
    );

    assert_eq!(
        edge,
        AbstractClassValueV0::PrefixSuffix {
            prefix: "btn-".to_string(),
            suffix: "-active".to_string(),
            min_length: "btn-active".len(),
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        }
    );

    let reduced = intersect_abstract_class_values(
        &edge,
        &char_inclusion_class_value("ab", "-abceintv", None, false),
    );

    assert_eq!(
        reduced,
        AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: Some("btn-active".len()),
            must_chars: "-abceintv".to_string(),
            may_chars: "-abceintv".to_string(),
            may_include_other_chars: false,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        }
    );

    let reduced_with_extra_required_char = intersect_abstract_class_values(
        &edge,
        &char_inclusion_class_value("z", "-abceintvz", None, false),
    );

    assert_eq!(
        reduced_with_extra_required_char,
        AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: Some("btn-z-active".len()),
            must_chars: "-abceintvz".to_string(),
            may_chars: "-abceintvz".to_string(),
            may_include_other_chars: false,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        }
    );
}

#[test]
fn preserves_overlapping_prefix_suffix_reduced_product_targets() {
    let edge = intersect_abstract_class_values(
        &prefix_class_value("btn-primary", None),
        &suffix_class_value("primary", None),
    );

    assert_eq!(
        edge,
        AbstractClassValueV0::PrefixSuffix {
            prefix: "btn-primary".to_string(),
            suffix: "primary".to_string(),
            min_length: "btn-primary".len(),
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        }
    );

    let selectors = selector_universe(["btn-primary", "btn-secondary", "card-primary"]);
    assert_eq!(
        projected_names(&edge, &selectors),
        vec!["btn-primary".to_string()]
    );
}

#[test]
fn rejects_incompatible_reduced_product_constraints() {
    assert_eq!(
        intersect_abstract_class_values(
            &prefix_class_value("btn-", None),
            &prefix_class_value("card-", None),
        ),
        AbstractClassValueV0::Bottom
    );

    assert_eq!(
        intersect_abstract_class_values(
            &prefix_class_value("btn-", None),
            &char_inclusion_class_value("", "abc", None, false),
        ),
        AbstractClassValueV0::Bottom
    );
}

#[test]
fn treats_closed_empty_character_domain_as_bottom() {
    assert_eq!(
        char_inclusion_class_value("", "", None, false),
        AbstractClassValueV0::Bottom
    );
    assert_eq!(
        intersect_abstract_class_values(
            &prefix_class_value("btn-", None),
            &char_inclusion_class_value("", "", None, false),
        ),
        AbstractClassValueV0::Bottom
    );
}

#[test]
fn reduced_product_laws_hold_over_selector_projection() {
    let selectors = selector_universe([
        "btn-primary",
        "btn-secondary",
        "btn-active",
        "card",
        "card-active",
        "nav-active",
    ]);
    let finite = finite_set_class_value([
        "btn-primary",
        "btn-secondary",
        "card",
        "card-active",
        "missing",
    ]);
    let prefix = prefix_class_value("btn-", None);
    let suffix = suffix_class_value("-active", None);
    let chars = char_inclusion_class_value("ab", "-abceintv", None, false);
    let composite = composite_class_value(CompositeClassValueInputV0 {
        prefix: Some("btn-".to_string()),
        suffix: Some("-active".to_string()),
        min_length: Some("btn-active".len()),
        must_chars: "ab".to_string(),
        may_chars: "-abceintv".to_string(),
        may_include_other_chars: false,
        provenance: None,
    });

    for (left, right) in [
        (&finite, &prefix),
        (&prefix, &suffix),
        (&suffix, &chars),
        (&prefix, &composite),
    ] {
        assert_projection_equivalent(
            &intersect_abstract_class_values(left, right),
            &intersect_abstract_class_values(right, left),
            &selectors,
        );
    }

    for value in [&finite, &prefix, &suffix, &chars, &composite] {
        assert_projection_equivalent(
            &intersect_abstract_class_values(value, value),
            value,
            &selectors,
        );
    }

    assert_eq!(
        intersect_abstract_class_values(&top_class_value(), &finite),
        finite
    );
    assert_eq!(
        intersect_abstract_class_values(&finite, &top_class_value()),
        finite
    );
    assert_eq!(
        intersect_abstract_class_values(&bottom_class_value(), &finite),
        bottom_class_value()
    );
    assert_eq!(
        intersect_abstract_class_values(&finite, &bottom_class_value()),
        bottom_class_value()
    );
}

#[test]
fn exposes_reduced_product_subset_relation_for_composite_domains() {
    let composite = composite_class_value(CompositeClassValueInputV0 {
        prefix: Some("btn-".to_string()),
        suffix: Some("-active".to_string()),
        min_length: Some("btn-active".len()),
        must_chars: "ab".to_string(),
        may_chars: "-abceintv".to_string(),
        may_include_other_chars: false,
        provenance: None,
    });
    let prefix = prefix_class_value("btn-", None);
    let suffix = suffix_class_value("-active", None);
    let chars = char_inclusion_class_value("ab", "-abceintv", None, false);
    let looser_chars = char_inclusion_class_value("a", "-abceintvz", None, false);
    let incompatible_chars = char_inclusion_class_value("z", "-abceintvz", None, false);

    assert!(abstract_class_value_is_subset(&composite, &prefix));
    assert!(abstract_class_value_is_subset(&composite, &suffix));
    assert!(abstract_class_value_is_subset(&composite, &chars));
    assert!(abstract_class_value_is_subset(&composite, &looser_chars));
    assert!(!abstract_class_value_is_subset(
        &composite,
        &incompatible_chars
    ));
    assert!(!abstract_class_value_is_subset(&prefix, &composite));
}

#[test]
fn exposes_reduced_product_as_explicit_axes() {
    let composite = composite_class_value(CompositeClassValueInputV0 {
        prefix: Some("btn-".to_string()),
        suffix: Some("-active".to_string()),
        min_length: Some("btn-active".len()),
        must_chars: "ab".to_string(),
        may_chars: "-abceintv".to_string(),
        may_include_other_chars: false,
        provenance: None,
    });

    let product = summarize_reduced_class_value_product(&composite);

    assert!(product.is_some());
    assert_eq!(
        product.as_ref().map(|summary| summary.schema_version),
        Some("0")
    );
    assert_eq!(
        product.as_ref().map(|summary| summary.product),
        Some("omena-abstract-value.reduced-product")
    );
    assert_eq!(
        product.as_ref().map(|summary| summary.source_value_kind),
        Some("composite")
    );
    assert_eq!(
        product
            .as_ref()
            .and_then(|summary| summary.prefix.as_ref())
            .map(|axis| axis.prefix.as_str()),
        Some("btn-")
    );
    assert_eq!(
        product
            .as_ref()
            .and_then(|summary| summary.suffix.as_ref())
            .map(|axis| axis.suffix.as_str()),
        Some("-active")
    );
    assert_eq!(
        product
            .as_ref()
            .map(|summary| summary.char_inclusion.must_chars.as_str()),
        Some("-abceintv")
    );
    assert_eq!(
        product
            .as_ref()
            .and_then(|summary| summary.char_inclusion.allowed_chars.as_deref()),
        Some("-abceintv")
    );
    assert_eq!(
        product
            .as_ref()
            .map(|summary| summary.char_inclusion.may_include_other_chars),
        Some(false)
    );
    assert_eq!(
        product.as_ref().and_then(|summary| summary.min_length),
        Some("btn-active".len())
    );
    assert_eq!(
        product.as_ref().map(|summary| summary.lower_bound_length),
        Some("btn-active".len())
    );
}

#[test]
fn exposes_reduced_product_domain_algebra() -> Result<(), &'static str> {
    let prefix =
        reduce_class_value_product(&prefix_class_value("btn-", None)).ok_or("prefix product")?;
    let suffix =
        reduce_class_value_product(&suffix_class_value("-active", None)).ok_or("suffix product")?;
    let chars =
        reduce_class_value_product(&char_inclusion_class_value("ab", "-abceintv", None, false))
            .ok_or("char-inclusion product")?;

    let edge = intersect_reduced_class_value_products(&prefix, &suffix)
        .ok_or("prefix-suffix intersection")?;
    let constrained = intersect_reduced_class_value_products(&edge, &chars)
        .ok_or("reduced-product intersection")?;

    assert_eq!(constrained.prefix.as_deref(), Some("btn-"));
    assert_eq!(constrained.suffix.as_deref(), Some("-active"));
    assert_eq!(constrained.allowed_chars.as_deref(), Some("-abceintv"));
    assert!(reduced_class_value_product_matches_string(
        &constrained,
        "btn-active"
    ));
    assert!(!reduced_class_value_product_matches_string(
        &constrained,
        "btn-secondary"
    ));
    assert!(reduced_class_value_product_is_subset(&constrained, &prefix));

    let primary_prefix = reduce_class_value_product(&prefix_class_value("btn-primary-", None))
        .ok_or("primary prefix product")?;
    let secondary_prefix = reduce_class_value_product(&prefix_class_value("btn-secondary-", None))
        .ok_or("secondary prefix product")?;
    let joined = join_reduced_class_value_products(&primary_prefix, &secondary_prefix)
        .ok_or("reduced-product join")?;
    assert_eq!(joined.prefix.as_deref(), Some("btn-"));

    let concatenated = concatenate_reduced_class_value_products(&prefix, &suffix)
        .ok_or("reduced-product concatenation")?;
    assert_eq!(concatenated.prefix.as_deref(), Some("btn-"));
    assert_eq!(concatenated.suffix.as_deref(), Some("-active"));
    Ok(())
}

#[test]
fn iterates_reduced_product_constraints_with_monotone_witness() {
    let summary = iterate_reduced_class_value_product_constraints(&[
        prefix_class_value("btn-", None),
        suffix_class_value("-active", None),
        char_inclusion_class_value("a", "abcde-5intv", None, false),
    ]);

    assert_eq!(summary.schema_version, "0");
    assert_eq!(
        summary.product,
        "omena-abstract-value.reduced-product-iteration"
    );
    assert_eq!(summary.input_count, 3);
    assert_eq!(summary.applied_constraint_count, 3);
    assert_eq!(summary.iteration_count, 3);
    assert!(summary.converged);
    assert!(summary.monotone_witness_valid);
    assert_eq!(summary.result_kind, "composite");
    assert_eq!(
        summary.result_value,
        AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: Some("btn-active".len()),
            must_chars: "-abceintv".to_string(),
            may_chars: "-5abcdeintv".to_string(),
            may_include_other_chars: false,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        }
    );
    assert!(summary.final_product.is_some());
    assert!(
        summary
            .steps
            .iter()
            .all(|step| step.operation == "meetReducedProductConstraint")
    );
    assert!(summary.steps.iter().all(|step| step.monotone_with_previous));
}

#[test]
fn constraint_propagation_is_strict_superset_of_reduced_product_iteration() {
    let summary = summarize_reduced_product_constraint_propagation_v0(&[
        prefix_class_value("btn-", None),
        suffix_class_value("-active", None),
        char_inclusion_class_value("a", "abcde-5intv", None, false),
    ]);

    assert_eq!(summary.schema_version, "0");
    assert_eq!(
        summary.product,
        "omena-abstract-value.reduced-product-constraint-propagation"
    );
    assert_eq!(
        summary.algorithm_view,
        "reducedProductConstraintMessagePassing"
    );
    assert_eq!(
        summary.substrate,
        "omena-abstract-value.reduced-product-iteration"
    );
    assert_eq!(summary.input_count, 3);
    assert_eq!(summary.message_count, summary.source_iteration.steps.len());
    assert_eq!(
        summary.iteration_count,
        summary.source_iteration.iteration_count
    );
    assert!(summary.converged);
    assert!(summary.fixed_point_reached);
    assert!(summary.monotone_witness_valid);
    assert_eq!(summary.source_iteration.result_kind, "composite");
    assert!(
        summary
            .messages
            .iter()
            .all(|message| message.operation == "meetReducedProductConstraint")
    );
}

#[test]
fn constraint_graph_generalizes_reduced_product_axes() {
    let graph = summarize_reduced_product_constraint_graph_v0(&[
        prefix_class_value("btn-", None),
        suffix_class_value("-active", None),
        char_inclusion_class_value("abc", "abcdefghijklmnopqrstuvwxyz", None, false),
    ]);

    assert_eq!(
        graph.product,
        "omena-abstract-value.reduced-product-constraint-graph"
    );
    assert_eq!(graph.claim_level, "fixtureWitnessReducedProductDomainGraph");
    assert_eq!(
        graph.algorithm_view,
        "reducedProductDomainGraphMessagePassing"
    );
    assert_eq!(graph.variable_count, 4);
    assert!(graph.factor_count >= 3);
    assert_eq!(graph.edge_count, graph.factor_count * 2);
    assert!(graph.converged);
    assert!(graph.monotone_witness_valid);
    assert!(!graph.theorem_claimed);
    assert!(
        graph
            .variables
            .iter()
            .any(|variable| variable.variable_id == "Pr")
    );
    assert!(
        graph
            .variables
            .iter()
            .any(|variable| variable.variable_id == "Su")
    );
    assert!(
        graph
            .variables
            .iter()
            .any(|variable| variable.variable_id == "CI")
    );
    assert!(
        graph
            .factors
            .iter()
            .any(|factor| factor.operation == "meetReducedProductConstraint")
    );
}

#[test]
fn reduced_product_iteration_collapses_incompatible_axes_to_bottom() {
    let summary = iterate_reduced_class_value_product_constraints(&[
        prefix_class_value("btn-", None),
        prefix_class_value("card-", None),
    ]);

    assert_eq!(summary.result_kind, "bottom");
    assert_eq!(summary.result_value, bottom_class_value());
    assert_eq!(summary.applied_constraint_count, 2);
    assert_eq!(summary.iteration_count, 2);
    assert!(summary.converged);
    assert!(summary.monotone_witness_valid);
    assert!(summary.final_product.is_none());
    assert_eq!(
        summary.steps[1].reason,
        "incompatible reduced-product axes collapse to bottom"
    );
}

#[test]
fn reduced_product_projection_matches_intersected_projection_sets() {
    let selectors = selector_universe([
        "btn-primary",
        "btn-secondary",
        "btn-active",
        "card",
        "card-active",
        "nav-active",
    ]);
    let finite = finite_set_class_value([
        "btn-primary",
        "btn-secondary",
        "card",
        "card-active",
        "missing",
    ]);
    let prefix = prefix_class_value("btn-", None);
    let suffix = suffix_class_value("-active", None);
    let prefix_suffix = intersect_abstract_class_values(&prefix, &suffix);

    assert_eq!(
        projected_names(
            &intersect_abstract_class_values(&finite, &prefix),
            &selectors
        ),
        vec!["btn-primary".to_string(), "btn-secondary".to_string()]
    );
    assert_eq!(
        projected_names(
            &intersect_abstract_class_values(&finite, &prefix),
            &selectors
        ),
        intersect_projected_names(&finite, &prefix, &selectors)
    );
    assert_eq!(
        projected_names(
            &intersect_abstract_class_values(&finite, &prefix_suffix),
            &selectors,
        ),
        intersect_projected_names(&finite, &prefix_suffix, &selectors)
    );
}

#[test]
fn joins_abstract_values_for_branch_merges() {
    assert_eq!(
        join_abstract_class_values(
            &exact_class_value("btn-primary"),
            &exact_class_value("btn-secondary"),
        ),
        AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        }
    );

    assert_eq!(
        join_abstract_class_values(
            &prefix_class_value("btn-primary-", None),
            &prefix_class_value("btn-secondary-", None),
        ),
        prefix_class_value("btn-", Some(AbstractClassValueProvenanceV0::PrefixJoinLcp))
    );

    assert_eq!(
        join_abstract_class_values(
            &prefix_class_value("btn-", None),
            &exact_class_value("btn-primary"),
        ),
        prefix_class_value("btn-", None)
    );
}

#[test]
fn joins_large_finite_languages_through_string_automata() {
    let left = finite_set_class_value((0..5).map(|index| format!("choice-a-{index}")));
    let right = finite_set_class_value((0..5).map(|index| format!("choice-b-{index}")));
    let joined = join_abstract_class_values(&left, &right);

    let Some((automaton, provenance)) = automaton_parts(&joined) else {
        assert!(
            matches!(joined, AbstractClassValueV0::Automaton { .. }),
            "expected automaton join, got {joined:#?}"
        );
        return;
    };
    assert_eq!(
        provenance,
        Some(AbstractClassValueProvenanceV0::AutomatonJoin)
    );
    assert!(automaton.state_count <= MAX_STRING_AUTOMATON_STATES);

    let expected = (0..5)
        .map(|index| format!("choice-a-{index}"))
        .chain((0..5).map(|index| format!("choice-b-{index}")))
        .collect::<Vec<_>>();
    let selectors = expected
        .iter()
        .cloned()
        .chain(["choice-b-0a".to_string()])
        .collect::<Vec<_>>();
    assert_eq!(
        project_abstract_value_selectors(&joined, &selectors).selector_names,
        expected
    );
}

#[test]
fn joins_reduced_product_constraints_for_branch_merges() {
    let primary = prefix_suffix_class_value(
        "btn-primary-",
        "-active",
        Some("btn-primary--active".len()),
        None,
    );
    let secondary = prefix_suffix_class_value(
        "btn-secondary-",
        "-active",
        Some("btn-secondary--active".len()),
        None,
    );

    let joined = join_abstract_class_values(&primary, &secondary);

    assert_eq!(
        joined,
        AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: Some("btn-primary--active".len()),
            must_chars: "-abceinrtvy".to_string(),
            may_chars: "-abceinrtvy".to_string(),
            may_include_other_chars: true,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        }
    );
    assert_eq!(
        projected_names(
            &joined,
            &selector_universe([
                "btn--active",
                "btn-primary--active",
                "btn-secondary--active",
                "card-active",
            ]),
        ),
        vec![
            "btn-primary--active".to_string(),
            "btn-secondary--active".to_string(),
        ]
    );
}

#[test]
fn flow_join_preserves_reduced_product_branch_shape() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@variant-active".to_string()),
        nodes: vec![
            flow_assign_node(
                "primary",
                external_facts("constrained")
                    .with_constraint_kind("prefixSuffix")
                    .with_prefix("btn-primary-")
                    .with_suffix("-active")
                    .with_min_len("btn-primary--active".len()),
            ),
            flow_assign_node(
                "secondary",
                external_facts("constrained")
                    .with_constraint_kind("prefixSuffix")
                    .with_prefix("btn-secondary-")
                    .with_suffix("-active")
                    .with_min_len("btn-secondary--active".len()),
            ),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec!["primary".to_string(), "secondary".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };

    let analysis = analyze_class_value_flow(&graph);

    assert_eq!(
        flow_value(&analysis, "merge"),
        Some(&AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: Some("-active".to_string()),
            min_length: Some("btn-primary--active".len()),
            must_chars: "-abceinrtvy".to_string(),
            may_chars: "-abceinrtvy".to_string(),
            may_include_other_chars: true,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeJoin),
        })
    );
}

#[test]
fn concatenates_abstract_values_for_template_edges() {
    assert_eq!(
        concatenate_abstract_class_values(
            &exact_class_value("btn-"),
            &finite_set_class_value(["primary", "secondary"]),
        ),
        AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        }
    );

    assert_eq!(
        concatenate_abstract_class_values(
            &prefix_class_value("btn-", None),
            &suffix_class_value("-active", None),
        ),
        prefix_suffix_class_value("btn-", "-active", Some("btn--active".len()), None)
    );

    assert_eq!(
        concatenate_abstract_class_values(
            &finite_set_class_value(["card-primary", "card-secondary"]),
            &prefix_class_value("--", None),
        ),
        prefix_class_value("card-", None)
    );
}

#[test]
fn concatenates_finite_languages_through_string_automata() {
    let left = finite_set_class_value(["btn-a", "btn-b", "btn-c"]);
    let right = finite_set_class_value(["-x", "-y", "-z"]);
    let concatenated = concatenate_abstract_class_values(&left, &right);

    let Some((automaton, provenance)) = automaton_parts(&concatenated) else {
        assert!(
            matches!(concatenated, AbstractClassValueV0::Automaton { .. }),
            "expected automaton concat, got {concatenated:#?}"
        );
        return;
    };
    assert_eq!(
        provenance,
        Some(AbstractClassValueProvenanceV0::AutomatonConcat)
    );
    assert!(automaton.state_count <= MAX_STRING_AUTOMATON_STATES);

    let expected = ["btn-a", "btn-b", "btn-c"]
        .into_iter()
        .flat_map(|left| {
            ["-x", "-y", "-z"]
                .into_iter()
                .map(move |right| format!("{left}{right}"))
        })
        .collect::<Vec<_>>();
    let selectors = expected
        .iter()
        .cloned()
        .chain(["btn-a-w".to_string()])
        .collect::<Vec<_>>();
    assert_eq!(
        project_abstract_value_selectors(&concatenated, &selectors).selector_names,
        expected
    );
}

#[test]
fn concatenates_reduced_product_constraints_without_widening_to_top() {
    let left = composite_class_value(CompositeClassValueInputV0 {
        prefix: Some("btn-".to_string()),
        suffix: None,
        min_length: Some("btn-primary".len()),
        must_chars: "r".to_string(),
        may_chars: "btn-primary".to_string(),
        may_include_other_chars: true,
        provenance: None,
    });
    let right = char_inclusion_class_value("ae", "active", None, false);

    let concatenated = concatenate_abstract_class_values(&left, &right);

    assert_eq!(
        concatenated,
        AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: None,
            min_length: Some("btn-primary".len() + 2),
            must_chars: "-abenrt".to_string(),
            may_chars: "-abenrt".to_string(),
            may_include_other_chars: true,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeConcat),
        }
    );
    assert_eq!(
        projected_names(
            &concatenated,
            &selector_universe(["btn-primary-active", "btn-icon", "card-active"]),
        ),
        vec!["btn-primary-active".to_string()]
    );
}

#[test]
fn flow_concat_preserves_reduced_product_shape() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@composite-concat".to_string()),
        nodes: vec![
            ClassValueFlowNodeV0 {
                id: "base".to_string(),
                predecessors: Vec::new(),
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::AssignFacts(
                    external_facts("constrained")
                        .with_constraint_kind("composite")
                        .with_prefix("btn-")
                        .with_char_must("r")
                        .with_min_len("btn-primary".len()),
                ),
            },
            ClassValueFlowNodeV0 {
                id: "active".to_string(),
                predecessors: vec!["base".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("constrained")
                        .with_constraint_kind("charInclusion")
                        .with_char_must("ae")
                        .with_char_may("active"),
                ),
            },
        ],
    };

    let analysis = analyze_class_value_flow(&graph);

    assert_eq!(
        flow_value(&analysis, "active"),
        Some(&AbstractClassValueV0::Composite {
            prefix: Some("btn-".to_string()),
            suffix: None,
            min_length: Some("btn-primary".len() + 2),
            must_chars: "-abenrt".to_string(),
            may_chars: "-abceinrtv".to_string(),
            may_include_other_chars: false,
            provenance: Some(AbstractClassValueProvenanceV0::CompositeConcat),
        })
    );
}

#[test]
fn analyzes_flow_concat_facts_before_refinement() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@concat".to_string()),
        nodes: vec![
            flow_assign_node("base", external_facts("exact").with_values(["btn-"])),
            ClassValueFlowNodeV0 {
                id: "variant".to_string(),
                predecessors: vec!["base".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("finiteSet").with_values(["primary", "secondary", "icon"]),
                ),
            },
            ClassValueFlowNodeV0 {
                id: "btn-only".to_string(),
                predecessors: vec!["variant".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::RefineFacts(
                    external_facts("constrained")
                        .with_constraint_kind("suffix")
                        .with_suffix("primary"),
                ),
            },
        ],
    };

    let analysis = analyze_class_value_flow(&graph);

    assert_eq!(
        flow_value(&analysis, "variant"),
        Some(&AbstractClassValueV0::FiniteSet {
            values: vec![
                "btn-icon".to_string(),
                "btn-primary".to_string(),
                "btn-secondary".to_string(),
            ]
        })
    );
    assert_eq!(
        flow_value(&analysis, "btn-only"),
        Some(&AbstractClassValueV0::Exact {
            value: "btn-primary".to_string()
        })
    );
    assert_eq!(analysis.nodes[1].transfer_kind, "concatFacts");
}

#[test]
fn cfa_context_sensitivity_labels_match_supplied_inputs() {
    let flow_graph = flow_exit_graph("btn-primary");
    let flow_analysis = analyze_class_value_flow(&flow_graph);
    let control_flow_analysis =
        analyze_class_value_control_flow_graph(&ClassValueControlFlowGraphV0 {
            context_key: Some("Button.tsx:render@cfg".to_string()),
            entry_block_id: "entry".to_string(),
            blocks: vec![ClassValueControlFlowBlockV0 {
                id: "entry".to_string(),
                nodes: flow_graph.nodes.clone(),
                successor_block_ids: Vec::new(),
            }],
        });
    let one_cfa = analyze_one_cfa_call_site_flows(&[OneCfaCallSiteFlowInputV0 {
        callee_key: "classForVariant".to_string(),
        call_site_id: "Button.tsx:10:className".to_string(),
        graph: flow_graph.clone(),
        exit_node_id: "exit".to_string(),
    }]);
    let k_limited = analyze_k_limited_call_site_flows(
        &[KLimitedCallSiteFlowInputV0 {
            callee_key: "classForVariant".to_string(),
            call_site_stack: vec![
                "Route.tsx:render".to_string(),
                "Button.tsx:className".to_string(),
            ],
            graph: flow_graph,
            exit_node_id: "exit".to_string(),
        }],
        2,
    );

    for (site, actual, expected) in [
        (
            "summarize_omena_abstract_value_flow_analysis",
            summarize_omena_abstract_value_flow_analysis()
                .context_sensitivity
                .to_string(),
            "perSuppliedGraph",
        ),
        (
            "analyze_class_value_flow",
            flow_analysis.context_sensitivity.to_string(),
            "perSuppliedGraph",
        ),
        (
            "analyze_class_value_control_flow_graph",
            control_flow_analysis.context_sensitivity.to_string(),
            "perSuppliedGraph",
        ),
        (
            "analyze_one_cfa_call_site_flows",
            one_cfa.context_sensitivity.to_string(),
            "1-cfa",
        ),
        (
            "analyze_k_limited_call_site_flows",
            k_limited.context_sensitivity,
            "2-cfa",
        ),
    ] {
        assert_eq!(actual, expected, "{site} context-sensitivity wire value");
    }
}

#[test]
fn analyzes_one_cfa_class_value_flow_with_branch_merge_and_refinement() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@primary".to_string()),
        nodes: vec![
            flow_assign_node("then", external_facts("exact").with_values(["btn-primary"])),
            flow_assign_node(
                "else-if",
                external_facts("exact").with_values(["btn-secondary"]),
            ),
            flow_assign_node("else", external_facts("exact").with_values(["card"])),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec![
                    "then".to_string(),
                    "else-if".to_string(),
                    "else".to_string(),
                ],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
            ClassValueFlowNodeV0 {
                id: "btn-only".to_string(),
                predecessors: vec!["merge".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::RefineFacts(
                    external_facts("constrained")
                        .with_constraint_kind("prefix")
                        .with_prefix("btn-"),
                ),
            },
        ],
    };

    let analysis = analyze_class_value_flow(&graph);

    assert_eq!(analysis.schema_version, "0");
    assert_eq!(analysis.product, "omena-abstract-value.flow-analysis");
    assert_eq!(analysis.context_sensitivity, "perSuppliedGraph");
    assert_eq!(
        analysis.context_key.as_deref(),
        Some("Button.tsx:render@primary")
    );
    assert!(analysis.converged);

    assert_eq!(
        flow_value(&analysis, "merge"),
        Some(&AbstractClassValueV0::FiniteSet {
            values: vec![
                "btn-primary".to_string(),
                "btn-secondary".to_string(),
                "card".to_string(),
            ]
        })
    );
    assert_eq!(
        flow_value(&analysis, "btn-only"),
        Some(&AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        })
    );
}

#[test]
fn analyzes_one_cfa_call_site_flows_with_context_discrimination() {
    let primary_graph = ClassValueFlowGraphV0 {
        context_key: None,
        nodes: vec![
            flow_assign_node(
                "variant",
                external_facts("exact").with_values(["btn-primary"]),
            ),
            ClassValueFlowNodeV0 {
                id: "exit".to_string(),
                predecessors: vec!["variant".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::RefineFacts(
                    external_facts("constrained")
                        .with_constraint_kind("prefix")
                        .with_prefix("btn-"),
                ),
            },
        ],
    };
    let secondary_graph = ClassValueFlowGraphV0 {
        context_key: None,
        nodes: vec![
            flow_assign_node(
                "variant",
                external_facts("exact").with_values(["btn-secondary"]),
            ),
            ClassValueFlowNodeV0 {
                id: "exit".to_string(),
                predecessors: vec!["variant".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::RefineFacts(
                    external_facts("constrained")
                        .with_constraint_kind("prefix")
                        .with_prefix("btn-"),
                ),
            },
        ],
    };

    let analysis = analyze_one_cfa_call_site_flows(&[
        OneCfaCallSiteFlowInputV0 {
            callee_key: "classForVariant".to_string(),
            call_site_id: "Button.tsx:10:className".to_string(),
            graph: primary_graph,
            exit_node_id: "exit".to_string(),
        },
        OneCfaCallSiteFlowInputV0 {
            callee_key: "classForVariant".to_string(),
            call_site_id: "Card.tsx:22:className".to_string(),
            graph: secondary_graph,
            exit_node_id: "exit".to_string(),
        },
    ]);

    assert_eq!(analysis.schema_version, "0");
    assert_eq!(
        analysis.product,
        "omena-abstract-value.one-cfa-call-site-flow"
    );
    assert_eq!(analysis.context_sensitivity, "1-cfa");
    assert_eq!(analysis.call_site_count, 2);
    assert_eq!(analysis.callee_count, 1);
    assert_eq!(
        analysis.entries[0].context_key,
        "classForVariant@Button.tsx:10:className"
    );
    assert_eq!(
        analysis.entries[1].context_key,
        "classForVariant@Card.tsx:22:className"
    );
    assert_eq!(
        analysis.entries[0].exit_value,
        exact_class_value("btn-primary")
    );
    assert_eq!(
        analysis.entries[1].exit_value,
        exact_class_value("btn-secondary")
    );
    assert_eq!(
        analysis.callee_summaries[0].joined_exit_value,
        AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        }
    );
    assert_eq!(analysis.entries[0].derivation.steps.len(), 3);
    assert_eq!(
        analysis.entries[0].derivation.steps[0].operation,
        "contextFromCallSite"
    );
    assert_eq!(
        analysis.entries[0].derivation.steps[2].operation,
        "projectExitNode"
    );
    assert_eq!(analysis.entries[0].derivation.steps[2].result_kind, "exact");
}

#[test]
fn analyzes_k_cfa_limited_call_site_flows_with_context_stack_discrimination() {
    let analysis = analyze_k_limited_call_site_flows(
        &[
            KLimitedCallSiteFlowInputV0 {
                callee_key: "classForVariant".to_string(),
                call_site_stack: vec![
                    "RouteA.tsx:render".to_string(),
                    "Button.tsx:className".to_string(),
                ],
                graph: flow_exit_graph("btn-primary"),
                exit_node_id: "exit".to_string(),
            },
            KLimitedCallSiteFlowInputV0 {
                callee_key: "classForVariant".to_string(),
                call_site_stack: vec![
                    "RouteB.tsx:render".to_string(),
                    "Button.tsx:className".to_string(),
                ],
                graph: flow_exit_graph("btn-secondary"),
                exit_node_id: "exit".to_string(),
            },
        ],
        2,
    );

    assert_eq!(
        analysis.product,
        "omena-abstract-value.k-limited-call-site-flow"
    );
    assert_eq!(analysis.context_sensitivity, "2-cfa");
    assert_eq!(analysis.max_context_depth, 2);
    assert_eq!(
        analysis.entries[0].context_key,
        "classForVariant@RouteA.tsx:render > Button.tsx:className"
    );
    assert_eq!(
        analysis.entries[1].context_key,
        "classForVariant@RouteB.tsx:render > Button.tsx:className"
    );
    assert_eq!(
        analysis.callee_summaries[0].joined_exit_value,
        AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        }
    );
}

#[test]
fn k_limited_flow_joins_large_context_values_with_string_automata() {
    let inputs = string_automaton_fixture_values()
        .into_iter()
        .map(|value| KLimitedCallSiteFlowInputV0 {
            callee_key: "classForVariant".to_string(),
            call_site_stack: vec![
                "RouteA.tsx:render".to_string(),
                "Button.tsx:className".to_string(),
            ],
            graph: flow_exit_graph(&value),
            exit_node_id: "exit".to_string(),
        })
        .collect::<Vec<_>>();

    let analysis = analyze_k_limited_call_site_flows(&inputs, 2);
    let joined = &analysis.callee_summaries[0].joined_exit_value;
    let Some((automaton, _)) = automaton_parts(joined) else {
        assert!(
            matches!(joined, AbstractClassValueV0::Automaton { .. }),
            "expected automaton flow summary, got {joined:#?}"
        );
        return;
    };
    assert!(automaton.state_count <= MAX_STRING_AUTOMATON_STATES);

    let selectors = string_automaton_fixture_values()
        .into_iter()
        .chain(["item-cab".to_string()])
        .collect::<Vec<_>>();
    assert_eq!(
        project_abstract_value_selectors(joined, &selectors).selector_names,
        string_automaton_fixture_values()
    );
}

#[test]
fn distinguishes_zero_cfa_and_one_cfa_call_site_abstractions() {
    let inputs = [
        KLimitedCallSiteFlowInputV0 {
            callee_key: "classForVariant".to_string(),
            call_site_stack: vec![
                "RouteA.tsx:render".to_string(),
                "PrimaryButton.tsx:className".to_string(),
            ],
            graph: flow_exit_graph("btn-primary"),
            exit_node_id: "exit".to_string(),
        },
        KLimitedCallSiteFlowInputV0 {
            callee_key: "classForVariant".to_string(),
            call_site_stack: vec![
                "RouteB.tsx:render".to_string(),
                "SecondaryButton.tsx:className".to_string(),
            ],
            graph: flow_exit_graph("btn-secondary"),
            exit_node_id: "exit".to_string(),
        },
    ];

    let zero_cfa = analyze_k_limited_call_site_flows(&inputs, 0);
    let one_cfa = analyze_k_limited_call_site_flows(&inputs, 1);

    assert_eq!(zero_cfa.context_sensitivity, "0-cfa");
    assert_eq!(zero_cfa.max_context_depth, 0);
    assert_eq!(one_cfa.context_sensitivity, "1-cfa");
    assert_eq!(one_cfa.max_context_depth, 1);
    assert_eq!(zero_cfa.entries[0].context_key, "classForVariant@<root>");
    assert_eq!(zero_cfa.entries[1].context_key, "classForVariant@<root>");
    assert_eq!(
        zero_cfa.entries[0].exit_value,
        AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "btn-secondary".to_string()]
        }
    );
    assert_eq!(
        zero_cfa.entries[1].exit_value,
        zero_cfa.entries[0].exit_value
    );
    assert_eq!(
        one_cfa.entries[0].context_key,
        "classForVariant@PrimaryButton.tsx:className"
    );
    assert_eq!(
        one_cfa.entries[1].context_key,
        "classForVariant@SecondaryButton.tsx:className"
    );
    assert_eq!(
        one_cfa.entries[0].exit_value,
        exact_class_value("btn-primary")
    );
    assert_eq!(
        one_cfa.entries[1].exit_value,
        exact_class_value("btn-secondary")
    );
}

#[test]
fn analyzes_control_flow_graph_with_reachability_pruning() {
    let graph = ClassValueControlFlowGraphV0 {
        context_key: Some("Button.tsx:render@cfg".to_string()),
        entry_block_id: "entry".to_string(),
        blocks: vec![
            ClassValueControlFlowBlockV0 {
                id: "entry".to_string(),
                nodes: vec![flow_assign_node(
                    "base",
                    external_facts("exact").with_values(["btn-primary"]),
                )],
                successor_block_ids: vec!["merge".to_string()],
            },
            ClassValueControlFlowBlockV0 {
                id: "dead".to_string(),
                nodes: vec![flow_assign_node(
                    "ghost",
                    external_facts("exact").with_values(["card"]),
                )],
                successor_block_ids: vec!["merge".to_string()],
            },
            ClassValueControlFlowBlockV0 {
                id: "merge".to_string(),
                nodes: vec![ClassValueFlowNodeV0 {
                    id: "exit".to_string(),
                    predecessors: vec!["base".to_string(), "ghost".to_string()],
                    boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                    transfer: ClassValueFlowTransferV0::Join,
                }],
                successor_block_ids: Vec::new(),
            },
        ],
    };

    let analysis = analyze_class_value_control_flow_graph(&graph);

    assert_eq!(
        analysis.product,
        "omena-abstract-value.control-flow-analysis"
    );
    assert_eq!(analysis.block_count, 3);
    assert_eq!(analysis.edge_count, 2);
    assert_eq!(analysis.reachable_block_count, 2);
    assert_eq!(analysis.unreachable_block_ids, vec!["dead".to_string()]);
    assert!(analysis.branch_block_ids.is_empty());
    assert_eq!(analysis.join_block_ids, vec!["merge".to_string()]);
    assert_eq!(
        flow_value(&analysis.flow_analysis, "exit"),
        Some(&exact_class_value("btn-primary"))
    );
    assert_eq!(
        analysis
            .blocks
            .iter()
            .find(|block| block.block_id == "dead")
            .map(|block| (&block.reachable, &block.exit_value)),
        Some((&false, &bottom_class_value()))
    );
}

#[test]
fn analyzes_class_value_flow_on_incremental_plan() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@primary".to_string()),
        nodes: vec![
            flow_assign_node("then", external_facts("exact").with_values(["btn-primary"])),
            flow_assign_node("else", external_facts("exact").with_values(["card"])),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec!["then".to_string(), "else".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };

    let first = analyze_class_value_flow_incremental(&graph, None, 1);
    assert_eq!(
        first.product,
        "omena-abstract-value.incremental-flow-analysis"
    );
    assert!(!first.reused_previous_analysis);
    assert_eq!(first.incremental_plan.dirty_node_count, 3);
    assert_eq!(first.incremental_plan.new_node_count, 3);
    assert_eq!(
        flow_value(&first.analysis, "merge"),
        Some(&AbstractClassValueV0::FiniteSet {
            values: vec!["btn-primary".to_string(), "card".to_string()]
        })
    );

    let unchanged = analyze_class_value_flow_incremental(&graph, Some(&first.next_snapshot), 2);
    assert_eq!(unchanged.incremental_plan.dirty_node_count, 0);
    assert!(!unchanged.reused_previous_analysis);
    assert!(unchanged.analysis.converged);

    let changed_graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@primary".to_string()),
        nodes: vec![
            flow_assign_node(
                "then",
                external_facts("exact").with_values(["btn-secondary"]),
            ),
            flow_assign_node("else", external_facts("exact").with_values(["card"])),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec!["then".to_string(), "else".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };
    let changed =
        analyze_class_value_flow_incremental(&changed_graph, Some(&first.next_snapshot), 3);

    assert_eq!(changed.incremental_plan.changed_input_count, 1);
    assert_eq!(changed.incremental_plan.dependency_dirty_count, 1);
    assert_eq!(
        flow_value(&changed.analysis, "merge"),
        Some(&AbstractClassValueV0::FiniteSet {
            values: vec!["btn-secondary".to_string(), "card".to_string()]
        })
    );
}

#[test]
fn reuses_previous_class_value_flow_analysis_when_incremental_plan_is_clean() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@primary".to_string()),
        nodes: vec![
            flow_assign_node("then", external_facts("exact").with_values(["btn-primary"])),
            flow_assign_node("else", external_facts("exact").with_values(["card"])),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec!["then".to_string(), "else".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };
    let first = analyze_class_value_flow_incremental(&graph, None, 1);

    let reused = analyze_class_value_flow_incremental_with_reuse(
        &graph,
        Some(&first.next_snapshot),
        Some(&first.analysis),
        2,
    );

    assert_eq!(reused.incremental_plan.dirty_node_count, 0);
    assert!(reused.reused_previous_analysis);
    assert_eq!(reused.analysis, first.analysis);
}

#[test]
fn reuses_previous_class_value_flow_analysis_through_salsa_database() {
    let graph = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@primary".to_string()),
        nodes: vec![
            flow_assign_node("then", external_facts("exact").with_values(["btn-primary"])),
            flow_assign_node("else", external_facts("exact").with_values(["card"])),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec!["then".to_string(), "else".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };
    let mut incremental_database = OmenaIncrementalDatabaseV0::default();
    let first = analyze_class_value_flow_incremental_with_database(
        &graph,
        &mut incremental_database,
        None,
        1,
    );

    assert_eq!(
        first.next_snapshot.product,
        "omena-incremental.salsa-snapshot"
    );
    assert_eq!(first.incremental_plan.dirty_node_count, 3);
    assert!(!first.reused_previous_analysis);

    let reused = analyze_class_value_flow_incremental_with_database(
        &graph,
        &mut incremental_database,
        Some(&first.analysis),
        2,
    );

    assert_eq!(reused.incremental_plan.dirty_node_count, 0);
    assert!(reused.reused_previous_analysis);
    assert_eq!(reused.analysis, first.analysis);
}

#[test]
fn reuses_clean_contexts_in_incremental_flow_batch() {
    let primary = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@primary".to_string()),
        nodes: vec![
            flow_assign_node("then", external_facts("exact").with_values(["btn-primary"])),
            flow_assign_node("else", external_facts("exact").with_values(["card"])),
            ClassValueFlowNodeV0 {
                id: "merge".to_string(),
                predecessors: vec!["then".to_string(), "else".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    };
    let secondary = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@secondary".to_string()),
        nodes: vec![
            flow_assign_node(
                "base",
                external_facts("exact").with_values(["btn-secondary"]),
            ),
            ClassValueFlowNodeV0 {
                id: "refined".to_string(),
                predecessors: vec!["base".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::RefineFacts(
                    external_facts("prefix").with_prefix("btn-"),
                ),
            },
        ],
    };
    let first = analyze_class_value_flow_incremental_batch_with_reuse(
        &[primary.clone(), secondary.clone()],
        &BTreeMap::new(),
        &BTreeMap::new(),
        1,
    );
    let previous_snapshots = first
        .entries
        .iter()
        .map(|entry| {
            (
                entry.context_key.clone(),
                entry.analysis.next_snapshot.clone(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let previous_analyses = first
        .entries
        .iter()
        .map(|entry| (entry.context_key.clone(), entry.analysis.analysis.clone()))
        .collect::<BTreeMap<_, _>>();
    let changed_secondary = ClassValueFlowGraphV0 {
        context_key: Some("Button.tsx:render@secondary".to_string()),
        nodes: vec![
            flow_assign_node(
                "base",
                external_facts("exact").with_values(["btn-tertiary"]),
            ),
            ClassValueFlowNodeV0 {
                id: "refined".to_string(),
                predecessors: vec!["base".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::RefineFacts(
                    external_facts("prefix").with_prefix("btn-"),
                ),
            },
        ],
    };

    let second = analyze_class_value_flow_incremental_batch_with_reuse(
        &[primary, changed_secondary],
        &previous_snapshots,
        &previous_analyses,
        2,
    );

    assert_eq!(
        second.product,
        "omena-abstract-value.incremental-flow-analysis-batch"
    );
    assert_eq!(second.context_count, 2);
    assert_eq!(second.reused_context_count, 1);
    assert_eq!(second.dirty_context_count, 1);
    assert!(second.entries[0].analysis.reused_previous_analysis);
    assert!(!second.entries[1].analysis.reused_previous_analysis);
    assert_eq!(
        flow_value(&second.entries[1].analysis.analysis, "refined"),
        Some(&AbstractClassValueV0::Exact {
            value: "btn-tertiary".to_string()
        })
    );
}

#[test]
fn reduces_external_facts_before_reporting_domain_kind() {
    let finite_with_prefix = external_facts("finiteSet")
        .with_values(["btn-primary", "card"])
        .with_constraint_kind("prefix")
        .with_prefix("btn-");

    assert_eq!(
        reduced_abstract_class_value_from_facts(&finite_with_prefix),
        exact_class_value("btn-primary")
    );
    assert_eq!(
        reduced_value_domain_kind_from_facts(&finite_with_prefix),
        "exact"
    );

    let constrained_with_values = external_facts("constrained")
        .with_values(["btn-primary", "card"])
        .with_constraint_kind("prefix")
        .with_prefix("btn-");

    assert_eq!(
        reduced_abstract_class_value_from_facts(&constrained_with_values),
        exact_class_value("btn-primary")
    );

    let finite_with_conflicting_prefix = external_facts("finiteSet")
        .with_values(["btn-primary", "card"])
        .with_constraint_kind("prefix")
        .with_prefix("nav-");

    assert_eq!(
        reduced_abstract_class_value_from_facts(&finite_with_conflicting_prefix),
        bottom_class_value()
    );
    assert_eq!(
        reduced_value_domain_kind_from_facts(&finite_with_conflicting_prefix),
        "bottom"
    );
    assert_eq!(
        reduced_value_domain_kind_from_facts(&external_facts("unknown")),
        "none"
    );
}

#[test]
fn explains_reduced_external_fact_derivation_steps() {
    let finite_with_prefix = external_facts("finiteSet")
        .with_values(["btn-primary", "card"])
        .with_constraint_kind("prefix")
        .with_prefix("btn-");

    let derivation = reduced_class_value_derivation_from_facts(&finite_with_prefix);

    assert_eq!(derivation.schema_version, "0");
    assert_eq!(
        derivation.product,
        "omena-abstract-value.reduced-class-value-derivation"
    );
    assert_eq!(derivation.input_fact_kind, "finiteSet");
    assert_eq!(derivation.input_constraint_kind.as_deref(), Some("prefix"));
    assert_eq!(derivation.input_value_count, 2);
    assert_eq!(derivation.reduced_kind, "exact");
    assert_eq!(derivation.steps.len(), 2);
    assert_eq!(derivation.steps[0].operation, "baseFromFacts");
    assert_eq!(derivation.steps[0].result_kind, "finiteSet");
    assert_eq!(derivation.steps[1].operation, "intersectConstraint");
    assert_eq!(derivation.steps[1].input_kind, Some("finiteSet"));
    assert_eq!(derivation.steps[1].refinement_kind, Some("prefix"));
    assert_eq!(derivation.steps[1].result_kind, "exact");
}

#[test]
fn explains_constrained_finite_value_derivation_steps() {
    let constrained_with_values = external_facts("constrained")
        .with_values(["btn-primary", "btn-secondary", "card"])
        .with_constraint_kind("prefix")
        .with_prefix("btn-");

    let derivation = reduced_class_value_derivation_from_facts(&constrained_with_values);

    assert_eq!(derivation.input_fact_kind, "constrained");
    assert_eq!(derivation.input_constraint_kind.as_deref(), Some("prefix"));
    assert_eq!(derivation.input_value_count, 3);
    assert_eq!(derivation.reduced_kind, "finiteSet");
    assert_eq!(derivation.steps.len(), 2);
    assert_eq!(derivation.steps[0].operation, "baseFromFacts");
    assert_eq!(derivation.steps[0].result_kind, "prefix");
    assert_eq!(derivation.steps[1].operation, "intersectFiniteValues");
    assert_eq!(derivation.steps[1].input_kind, Some("prefix"));
    assert_eq!(derivation.steps[1].refinement_kind, Some("finiteSet"));
    assert_eq!(derivation.steps[1].result_kind, "finiteSet");
}

#[test]
fn carries_result_provenance_in_reduced_derivation_steps() {
    let widened = external_facts("finiteSet").with_values([
        "btn-alpha-active",
        "btn-beta-active",
        "btn-gamma-active",
        "btn-delta-active",
        "btn-epsilon-active",
        "btn-zeta-active",
        "btn-eta-active",
        "btn-theta-active",
        "btn-iota-active",
    ]);

    let derivation = reduced_class_value_derivation_from_facts(&widened);

    assert_eq!(derivation.reduced_kind, "automaton");
    assert_eq!(derivation.steps.len(), 1);
    assert_eq!(derivation.steps[0].operation, "baseFromFacts");
    assert_eq!(derivation.steps[0].result_kind, "automaton");
    assert_eq!(
        derivation.steps[0].result_provenance,
        Some(AbstractClassValueProvenanceV0::FiniteSetWideningAutomaton)
    );
}

#[test]
fn summarizes_exact_value_provenance_tree() {
    let value = exact_class_value("button");
    let tree = summarize_abstract_class_value_provenance_tree(&value);

    assert_eq!(tree.schema_version, "0");
    assert_eq!(tree.product, "omena-abstract-value.provenance-tree");
    assert_eq!(tree.value_kind, "exact");
    assert_eq!(tree.value, value);
    assert_eq!(tree.value_provenance, None);
    assert_eq!(tree.root.operation, "exactLiteral");
    assert_eq!(tree.root.result_kind, "exact");
    assert_eq!(tree.root.detail.as_deref(), Some("value=button"));
    assert!(tree.root.children.is_empty());
}

#[test]
fn linear_provenance_round_trips_static_labels() {
    let labels = [
        "omena-parser.custom-property-facts",
        "omena-query.style-diagnostics",
    ];
    let provenance = LinearProvenanceV0::<Lin01ProvenanceSemiringV0>::from_static_labels(&labels);

    assert_eq!(provenance.schema_version, "0");
    assert_eq!(provenance.product, "omena-abstract-value.linear-provenance");
    assert_eq!(provenance.layer_marker, "qtt-graded");
    assert_eq!(provenance.feature_gate, "qtt-provenance");
    assert_eq!(provenance.semiring, Lin01ProvenanceSemiringV0::new());
    assert_eq!(provenance.semiring_identifier(), "lin01");
    assert_eq!(provenance.term_count, 2);
    assert_eq!(provenance.labels(), labels.to_vec());
    assert!(provenance.terms.iter().all(|term| term.coefficient == 1));
}

#[test]
fn linear_provenance_preserves_ordered_legacy_labels_as_strict_superset() {
    let labels = [
        "omena-query.cross-file-summary",
        "omena-query.cross-file-summary",
        "omena-lsp-server.definition",
    ];
    let provenance = LinearProvenanceV0::<Lin01ProvenanceSemiringV0>::from_static_labels(&labels);

    assert_eq!(provenance.schema_version, "0");
    assert_eq!(provenance.labels(), labels.to_vec());
    assert_eq!(provenance.term_count, labels.len());
    assert_eq!(provenance.semiring_identifier(), "lin01");
    assert_eq!(
        provenance
            .terms
            .iter()
            .map(|term| (term.coefficient, term.label))
            .collect::<Vec<_>>(),
        labels.iter().map(|label| (1, *label)).collect::<Vec<_>>()
    );
}

#[test]
fn natural_count_linear_provenance_composes_supported_paths() {
    let labels = [
        "omena-query.cross-file-summary",
        "omena-parser.css-module-composes-facts",
    ];
    let paths = [
        LinearProvenancePathV0::supported(&labels, 2),
        LinearProvenancePathV0::unsupported(&["omena-query.unresolved-reference"]),
    ];
    let provenance =
        LinearProvenanceV0::<NaturalCountProvenanceSemiringV0>::from_composed_paths(&paths);

    assert_eq!(provenance.semiring, NaturalCountProvenanceSemiringV0::new());
    assert_eq!(provenance.semiring_identifier(), "naturalCount");
    assert_eq!(
        provenance
            .terms
            .iter()
            .map(|term| (term.coefficient, term.label))
            .collect::<Vec<_>>(),
        vec![
            (2, "omena-query.cross-file-summary"),
            (2, "omena-parser.css-module-composes-facts"),
            (0, "omena-query.unresolved-reference"),
        ]
    );
}

#[test]
fn polynomial_provenance_projects_linear_labels_to_fixture_witness_flavors() {
    let labels = [
        "omena-query.cascade-checker",
        "omena-query.cascade-confidence",
    ];
    let linear =
        LinearProvenanceV0::<NaturalCountProvenanceSemiringV0>::from_static_labels(&labels);
    let polynomial =
        summarize_polynomial_provenance_from_linear_v0(&linear, "diagnosticDefaultThreeTier");

    assert_eq!(
        polynomial.product,
        "omena-abstract-value.polynomial-provenance"
    );
    assert_eq!(polynomial.feature_gate, "qtt-provenance-polynomial-v0");
    assert_eq!(
        polynomial.polynomial_kind,
        "naturalCountPolynomialOverLabels"
    );
    assert_eq!(polynomial.claim_level, "fixtureWitnessPolynomialProjection");
    assert!(!polynomial.theorem_claimed);
    assert_eq!(
        polynomial.available_ladder_tiers,
        vec![
            "linearLabels",
            "naturalCountPolynomial",
            "homomorphicProjections"
        ]
    );
    assert_eq!(polynomial.variables.len(), 2);
    assert_eq!(polynomial.terms.len(), 2);
    assert!(
        polynomial
            .projections
            .iter()
            .any(|projection| projection.projection_kind == "why"
                && projection.semiring_identifier == "lin01")
    );
    assert!(
        polynomial
            .projections
            .iter()
            .any(|projection| projection.projection_kind == "whyNot"
                && projection.value == "noUnsupportedTermsInFixture")
    );
    assert!(
        polynomial
            .projections
            .iter()
            .any(|projection| projection.projection_kind == "confidence"
                && projection.semiring_identifier == "naturalCount")
    );
    assert!(
        polynomial
            .projections
            .iter()
            .any(|projection| projection.projection_kind == "tropical"
                && projection.semiring_identifier == "tropical")
    );
}

#[test]
fn provenance_semiring_identifiers_are_stable_and_unique() {
    let identifiers = [
        Lin01ProvenanceSemiringV0::new().semiring_identifier(),
        NaturalCountProvenanceSemiringV0::new().semiring_identifier(),
        TropicalProvenanceSemiringV0::new().semiring_identifier(),
        ViterbiProvenanceSemiringV0::new().semiring_identifier(),
        SecurityLabelProvenanceSemiringV0::new().semiring_identifier(),
    ];

    assert_eq!(
        identifiers,
        [
            "lin01",
            "naturalCount",
            "tropical",
            "viterbi",
            "securityLabel"
        ]
    );
    assert_eq!(
        identifiers
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        identifiers.len()
    );
}

#[test]
fn provenance_semiring_fixture_laws_are_enforced() {
    let reports = m4_alpha_provenance_semiring_law_reports_v0();

    assert_eq!(reports.len(), 5);
    assert!(
        reports.iter().all(|report| report.all_fixture_laws_hold),
        "{reports:#?}"
    );
    assert_eq!(
        reports
            .iter()
            .map(|report| report.semiring_identifier)
            .collect::<Vec<_>>(),
        vec![
            "lin01",
            "naturalCount",
            "tropical",
            "viterbi",
            "securityLabel"
        ]
    );
    assert!(reports.iter().all(|report| report.schema_version == "0"));
    assert!(
        reports
            .iter()
            .all(|report| report.product == "omena-abstract-value.provenance-semiring-law-report")
    );
}

#[test]
fn summarizes_finite_widening_provenance_tree() {
    let value = finite_set_class_value([
        "btn-alpha-active",
        "btn-beta-active",
        "btn-gamma-active",
        "btn-delta-active",
        "btn-epsilon-active",
        "btn-zeta-active",
        "btn-eta-active",
        "btn-theta-active",
        "btn-iota-active",
    ]);

    let tree = summarize_abstract_class_value_provenance_tree(&value);

    assert_eq!(tree.value_kind, "automaton");
    assert_eq!(
        tree.value_provenance,
        Some(AbstractClassValueProvenanceV0::FiniteSetWideningAutomaton)
    );
    assert_eq!(tree.root.operation, "finiteSetWidening");
    assert_eq!(
        tree.root.reason,
        "large finite set widened to a bounded deterministic string automaton"
    );
    assert!(tree.root.children.is_empty());
    assert!(
        tree.root
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("stateCount="))
    );
}

#[test]
fn summarizes_reduced_product_join_provenance_tree() {
    let value = intersect_abstract_class_values(
        &prefix_class_value("btn-", None),
        &suffix_class_value("-active", None),
    );

    let tree = summarize_abstract_class_value_provenance_tree(&value);

    assert_eq!(tree.value_kind, "prefixSuffix");
    assert_eq!(
        tree.value_provenance,
        Some(AbstractClassValueProvenanceV0::CompositeJoin)
    );
    assert_eq!(tree.root.operation, "reducedProductJoin");
    assert_eq!(
        tree.root.reason,
        "reduced product combined compatible constraints from multiple domains"
    );
    assert_provenance_child(&tree.root.children, "prefixConstraint", "prefix=btn-");
    assert_provenance_child(&tree.root.children, "suffixConstraint", "suffix=-active");
    assert_provenance_child(&tree.root.children, "lengthConstraint", "minLength=10");
}

#[test]
fn abstract_value_provenance_tree_evidence_graph_preserves_public_shape() -> Result<(), String> {
    let value = intersect_abstract_class_values(
        &prefix_class_value("btn-", None),
        &suffix_class_value("-active", None),
    );
    let tree = summarize_abstract_class_value_provenance_tree(&value);
    let before = serde_json::to_value(&tree).map_err(|error| error.to_string())?;
    let graph = tree
        .evidence_graph()
        .map_err(|error| format!("{error:?}"))?;
    let after = serde_json::to_value(&tree).map_err(|error| error.to_string())?;

    assert_eq!(before, after);
    assert_eq!(graph.nodes.len(), 1);
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(
        graph.nodes[0].guarantee,
        omena_evidence_graph::GuaranteeKindV0::Floor
    );
    assert_eq!(
        graph.nodes[0].key.query_identity,
        "omena-abstract-value.provenance-tree"
    );
    Ok(())
}

#[test]
fn projects_exact_and_finite_values_into_selector_universe() {
    let selectors = selector_universe(["button", "card", "link"]);

    let exact = project_abstract_value_selectors(&exact_class_value("button"), &selectors);
    assert_eq!(exact.selector_names, vec!["button".to_string()]);
    assert_eq!(exact.certainty, SelectorProjectionCertaintyV0::Exact);

    let finite = project_abstract_value_selectors(
        &finite_set_class_value(["button", "missing"]),
        &selectors,
    );
    assert_eq!(finite.selector_names, vec!["button".to_string()]);
    assert_eq!(finite.certainty, SelectorProjectionCertaintyV0::Inferred);
}

#[test]
fn selector_projection_uses_decoded_class_identity() {
    let selectors = selector_universe([r"c\61 rd"]);

    let raw = project_abstract_value_selectors(&exact_class_value(r"c\61 rd"), &selectors);
    let decoded = project_abstract_value_selectors(&exact_class_value("card"), &selectors);
    let emitted = project_abstract_value_selectors(&exact_class_value("_card_0"), &selectors);

    // Raw and decoded spellings are source-producible aliases. The emitted
    // token is deliberately outside this author-selector universe.
    assert_eq!(raw.selector_names, selectors);
    assert_eq!(decoded.selector_names, selectors);
    assert!(emitted.selector_names.is_empty());
}

#[test]
fn projects_constrained_values_into_selector_universe() {
    let selectors = selector_universe(["btn-primary", "btn-secondary", "card", "link-active"]);

    let prefix = project_abstract_value_selectors(
        &prefix_class_value("btn-", Some(AbstractClassValueProvenanceV0::PrefixJoinLcp)),
        &selectors,
    );
    assert_eq!(
        prefix.selector_names,
        vec!["btn-primary".to_string(), "btn-secondary".to_string()]
    );
    assert_eq!(prefix.certainty, SelectorProjectionCertaintyV0::Inferred);

    let edge = project_abstract_value_selectors(
        &prefix_suffix_class_value("btn-", "primary", None, None),
        &selectors,
    );
    assert_eq!(edge.selector_names, vec!["btn-primary".to_string()]);
    assert_eq!(edge.certainty, SelectorProjectionCertaintyV0::Inferred);

    let chars = project_abstract_value_selectors(
        &char_inclusion_class_value("ac", "acdr", None, false),
        &selectors,
    );
    assert_eq!(chars.selector_names, vec!["card".to_string()]);
    assert_eq!(chars.certainty, SelectorProjectionCertaintyV0::Inferred);
}

#[test]
fn derives_projection_certainty_from_domain_and_selector_coverage() {
    assert_eq!(
        derive_selector_projection_certainty(&AbstractClassValueV0::Bottom, 0, 3),
        SelectorProjectionCertaintyV0::Possible
    );
    assert_eq!(
        derive_selector_projection_certainty(&prefix_class_value("btn-", None), 3, 3,),
        SelectorProjectionCertaintyV0::Inferred
    );
    assert_eq!(
        derive_selector_projection_certainty(&top_class_value(), 3, 3),
        SelectorProjectionCertaintyV0::Possible
    );
}

fn selector_universe(values: impl IntoIterator<Item = &'static str>) -> Vec<String> {
    values.into_iter().map(str::to_string).collect()
}

fn assert_provenance_child(
    children: &[AbstractClassValueProvenanceNodeV0],
    operation: &str,
    detail: &str,
) {
    assert!(
        children.iter().any(|child| {
            child.operation == operation && child.detail.as_deref() == Some(detail)
        }),
        "missing provenance child operation={operation} detail={detail}: {children:#?}"
    );
}

fn assert_projection_equivalent(
    left: &AbstractClassValueV0,
    right: &AbstractClassValueV0,
    selectors: &[String],
) {
    assert_eq!(
        projected_names(left, selectors),
        projected_names(right, selectors)
    );
}

fn projected_names(value: &AbstractClassValueV0, selectors: &[String]) -> Vec<String> {
    project_abstract_value_selectors(value, selectors).selector_names
}

fn intersect_projected_names(
    left: &AbstractClassValueV0,
    right: &AbstractClassValueV0,
    selectors: &[String],
) -> Vec<String> {
    let right_names = projected_names(right, selectors)
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
    projected_names(left, selectors)
        .into_iter()
        .filter(|name| right_names.contains(name))
        .collect()
}

fn string_automaton_fixture_values() -> Vec<String> {
    [
        "item-aa", "item-ab", "item-ac", "item-ba", "item-bb", "item-bc", "item-ca", "item-cb",
        "item-cc",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn symbol_values(start: u32, count: usize) -> Vec<String> {
    (0..count)
        .map(|offset| {
            char::from_u32(start + u32::try_from(offset).unwrap_or_default())
                .unwrap_or('\u{fffd}')
                .to_string()
        })
        .collect()
}

fn cartesian_symbol_values(left_count: usize, right_count: usize) -> Vec<String> {
    let left = symbol_values(0x100, left_count);
    let right = symbol_values(0x200, right_count);
    left.iter()
        .flat_map(|left| right.iter().map(move |right| format!("{left}{right}")))
        .collect()
}

fn binary_language_automaton(
    depth: usize,
    left_symbol: &str,
    right_symbol: &str,
) -> AbstractStringAutomatonV0 {
    let transitions = (0..depth)
        .flat_map(|state| {
            [left_symbol, right_symbol].map(|symbol| AbstractStringAutomatonTransitionV0 {
                from: state,
                symbol: symbol.to_string(),
                to: state + 1,
            })
        })
        .collect();
    AbstractStringAutomatonV0 {
        state_count: depth + 1,
        start_state: 0,
        accept_states: vec![depth],
        transitions,
    }
}

fn two_layer_wide_language_automaton(width: usize) -> AbstractStringAutomatonV0 {
    let symbols = symbol_values(0x21, width);
    let transitions = [0_usize, 1]
        .into_iter()
        .flat_map(|state| {
            symbols
                .iter()
                .map(move |symbol| AbstractStringAutomatonTransitionV0 {
                    from: state,
                    symbol: symbol.clone(),
                    to: state + 1,
                })
        })
        .collect();
    AbstractStringAutomatonV0 {
        state_count: 3,
        start_state: 0,
        accept_states: vec![2],
        transitions,
    }
}

fn deterministic_suffix(index: usize) -> String {
    let alphabet = b"abcdefghijklmnopqrstuvwxyz";
    (0..8)
        .map(|offset| {
            let position = (index * 11 + offset * 7 + offset * offset) % alphabet.len();
            alphabet[position] as char
        })
        .collect()
}

fn automaton_parts(
    value: &AbstractClassValueV0,
) -> Option<(
    &super::AbstractStringAutomatonV0,
    Option<AbstractClassValueProvenanceV0>,
)> {
    match value {
        AbstractClassValueV0::Automaton {
            automaton,
            provenance,
            ..
        } => Some((automaton.as_ref(), *provenance)),
        _ => None,
    }
}

fn serialize_class_value(value: &AbstractClassValueV0) -> String {
    let result = serde_json::to_string_pretty(value);
    if let Err(error) = &result {
        assert!(result.is_ok(), "failed to serialize class value: {error:?}");
    }
    result.unwrap_or_default()
}

fn assert_serialized_json_matches_baseline(
    actual: &str,
    baseline: &str,
) -> Result<(), serde_json::Error> {
    let actual_json = serde_json::from_str::<serde_json::Value>(actual)?;
    let baseline_json = serde_json::from_str::<serde_json::Value>(baseline)?;
    assert_eq!(actual_json, baseline_json);
    Ok(())
}

fn flow_assign_node(id: &str, facts: ExternalStringTypeFactsV0) -> ClassValueFlowNodeV0 {
    ClassValueFlowNodeV0 {
        id: id.to_string(),
        predecessors: Vec::new(),
        boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
        transfer: ClassValueFlowTransferV0::AssignFacts(facts),
    }
}

fn property_candidate(
    property_name: &str,
    value: &str,
    pseudo_state: Option<&str>,
) -> AbstractPropertyValueCandidateV0 {
    AbstractPropertyValueCandidateV0 {
        property_name: authored_property(property_name),
        value: value.to_string(),
        pseudo_state: pseudo_state.map(str::to_string),
        condition_context: Vec::new(),
        layer_name: None,
        layer_order: None,
        source_order: None,
        important: false,
        same_selector_ordering: false,
    }
}

fn flow_exit_graph(value: &str) -> ClassValueFlowGraphV0 {
    ClassValueFlowGraphV0 {
        context_key: None,
        nodes: vec![
            flow_assign_node(
                "value",
                ExternalStringTypeFactsV0 {
                    kind: "exact".to_string(),
                    constraint_kind: None,
                    values: Some(vec![value.to_string()]),
                    prefix: None,
                    suffix: None,
                    min_len: None,
                    max_len: None,
                    char_must: None,
                    char_may: None,
                    may_include_other_chars: None,
                },
            ),
            ClassValueFlowNodeV0 {
                id: "exit".to_string(),
                predecessors: vec!["value".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    }
}

fn duplicate_node_id_flow_graph(
    first: &'static str,
    second: &'static str,
) -> ClassValueFlowGraphV0 {
    ClassValueFlowGraphV0 {
        context_key: Some("duplicate-node-id".to_string()),
        nodes: [first, second]
            .into_iter()
            .map(|value| ClassValueFlowNodeV0 {
                id: "duplicate".to_string(),
                predecessors: Vec::new(),
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::AssignFacts(
                    external_facts("exact").with_values([value]),
                ),
            })
            .collect(),
    }
}

fn reverse_propagation_flow_graph(node_count: usize) -> ClassValueFlowGraphV0 {
    ClassValueFlowGraphV0 {
        context_key: Some(format!("reverse-propagation-{node_count}")),
        nodes: (0..node_count)
            .map(|index| {
                let id = format!("n{index:02}");
                if index + 1 == node_count {
                    flow_assign_node(&id, external_facts("exact").with_values(["z"]))
                } else {
                    ClassValueFlowNodeV0 {
                        id,
                        predecessors: vec![format!("n{:02}", index + 1)],
                        boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                        transfer: ClassValueFlowTransferV0::Join,
                    }
                }
            })
            .collect(),
    }
}

fn product_shaped_growing_loop_graph() -> ClassValueFlowGraphV0 {
    ClassValueFlowGraphV0 {
        context_key: Some("product-shaped-growing-loop".to_string()),
        nodes: vec![
            flow_assign_node("seed", external_facts("exact").with_values(["z"])),
            ClassValueFlowNodeV0 {
                id: "loop-header".to_string(),
                predecessors: vec!["seed".to_string(), "loop-body".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
            ClassValueFlowNodeV0 {
                id: "loop-body".to_string(),
                predecessors: vec!["loop-header".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("exact").with_values(["z"]),
                ),
            },
            ClassValueFlowNodeV0 {
                id: "exit".to_string(),
                predecessors: vec!["loop-header".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    }
}

fn external_non_join_scc_entry_graph() -> ClassValueFlowGraphV0 {
    ClassValueFlowGraphV0 {
        context_key: Some("external-non-join-scc-entry".to_string()),
        nodes: vec![
            flow_assign_node("seed", external_facts("exact").with_values(["z"])),
            ClassValueFlowNodeV0 {
                id: "entry-concat".to_string(),
                predecessors: vec!["seed".to_string(), "internal-join".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::ConcatFacts(
                    external_facts("exact").with_values(["x"]),
                ),
            },
            ClassValueFlowNodeV0 {
                id: "internal-join".to_string(),
                predecessors: vec!["entry-concat".to_string()],
                boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
                transfer: ClassValueFlowTransferV0::Join,
            },
        ],
    }
}

fn flow_values_by_id(
    analysis: &super::ClassValueFlowAnalysisV0,
) -> BTreeMap<String, AbstractClassValueV0> {
    analysis
        .nodes
        .iter()
        .map(|node| (node.id.clone(), node.value.clone()))
        .collect()
}

fn flow_value<'a>(
    analysis: &'a super::ClassValueFlowAnalysisV0,
    id: &str,
) -> Option<&'a AbstractClassValueV0> {
    analysis
        .nodes
        .iter()
        .find(|node| node.id == id)
        .map(|node| &node.value)
}

fn external_facts(kind: &str) -> ExternalStringTypeFactsV0 {
    ExternalStringTypeFactsV0 {
        kind: kind.to_string(),
        constraint_kind: None,
        values: None,
        prefix: None,
        suffix: None,
        min_len: None,
        max_len: None,
        char_must: None,
        char_may: None,
        may_include_other_chars: None,
    }
}

trait ExternalFactsTestExt {
    fn with_values(self, values: impl IntoIterator<Item = &'static str>) -> Self;
    fn with_constraint_kind(self, value: &'static str) -> Self;
    fn with_prefix(self, value: &'static str) -> Self;
    fn with_suffix(self, value: &'static str) -> Self;
    fn with_min_len(self, value: usize) -> Self;
    fn with_max_len(self, value: usize) -> Self;
    fn with_char_must(self, value: &'static str) -> Self;
    fn with_char_may(self, value: &'static str) -> Self;
}

impl ExternalFactsTestExt for ExternalStringTypeFactsV0 {
    fn with_values(mut self, values: impl IntoIterator<Item = &'static str>) -> Self {
        self.values = Some(values.into_iter().map(str::to_string).collect());
        self
    }

    fn with_constraint_kind(mut self, value: &'static str) -> Self {
        self.constraint_kind = Some(value.to_string());
        self
    }

    fn with_prefix(mut self, value: &'static str) -> Self {
        self.prefix = Some(value.to_string());
        self
    }

    fn with_suffix(mut self, value: &'static str) -> Self {
        self.suffix = Some(value.to_string());
        self
    }

    fn with_min_len(mut self, value: usize) -> Self {
        self.min_len = Some(value);
        self
    }

    fn with_max_len(mut self, value: usize) -> Self {
        self.max_len = Some(value);
        self
    }

    fn with_char_must(mut self, value: &'static str) -> Self {
        self.char_must = Some(value.to_string());
        self
    }

    fn with_char_may(mut self, value: &'static str) -> Self {
        self.char_may = Some(value.to_string());
        self
    }
}

#[test]
fn typed_join_solver_preserves_string_api_schedule_lattice_and_output_order() {
    use crate::analyze_bounded_join_fixpoint_with_keys;
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    struct Key(&'static str);
    let specification = [
        ("z", vec!["a", "a"], None),
        ("a", vec![], Some(2_u8)),
        ("u", vec!["missing"], None),
        ("b", vec![], None),
    ];
    let string_nodes = specification
        .iter()
        .map(|(id, predecessors, transfer)| BoundedJoinFixpointNodeV0 {
            id: id.to_string(),
            predecessor_ids: predecessors.iter().map(|id| id.to_string()).collect(),
            transfer: (*id, *transfer),
        })
        .collect::<Vec<_>>();
    let typed_nodes = specification
        .iter()
        .map(|(id, predecessors, transfer)| BoundedJoinFixpointNodeV0 {
            id: Key(id),
            predecessor_ids: predecessors.iter().map(|id| Key(id)).collect(),
            transfer: (*id, *transfer),
        })
        .collect::<Vec<_>>();
    let mut string_schedule = Vec::new();
    // The original two-parameter turbofish is part of the compatibility control.
    let string = analyze_bounded_join_fixpoint::<u8, (&str, Option<u8>)>(
        &string_nodes,
        8,
        0,
        255,
        |a, b| (*a).max(*b),
        |input, (id, value)| {
            string_schedule.push(*id);
            value.unwrap_or(*input)
        },
    );
    let mut typed_schedule = Vec::new();
    let typed = analyze_bounded_join_fixpoint_with_keys(
        &typed_nodes,
        8,
        0,
        255,
        |a, b| (*a).max(*b),
        |input, (id, value)| {
            typed_schedule.push(*id);
            value.unwrap_or(*input)
        },
    );
    assert_eq!(typed_schedule, string_schedule);
    assert_eq!(typed.iteration_count, string.iteration_count);
    assert!(typed.converged && string.converged);
    assert_eq!(
        typed
            .nodes
            .iter()
            .map(|node| (node.id.0, node.input_value, node.output_value))
            .collect::<Vec<_>>(),
        vec![("z", 2, 2), ("a", 0, 2), ("u", 255, 255), ("b", 0, 0)]
    );
    assert_eq!(
        typed
            .nodes
            .iter()
            .map(|node| (node.id.0, node.input_value, node.output_value))
            .collect::<Vec<_>>(),
        string
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), node.input_value, node.output_value))
            .collect::<Vec<_>>()
    );
}

#[test]
fn typed_join_solver_keeps_cycle_bound_and_empty_bottom_contract() {
    use crate::analyze_bounded_join_fixpoint_with_keys;
    let empty: Vec<BoundedJoinFixpointNodeV0<(), u32>> = Vec::new();
    let result = analyze_bounded_join_fixpoint_with_keys(
        &empty,
        0,
        0_u8,
        255,
        |a, b| (*a).max(*b),
        |a, _| *a,
    );
    assert!(result.converged);
    assert_eq!(result.iteration_count, 0);
    assert!(result.nodes.is_empty());
    let typed = vec![BoundedJoinFixpointNodeV0 {
        id: 7_u32,
        predecessor_ids: vec![7],
        transfer: (),
    }];
    let string = vec![BoundedJoinFixpointNodeV0 {
        id: "7".to_string(),
        predecessor_ids: vec!["7".to_string()],
        transfer: (),
    }];
    let typed = analyze_bounded_join_fixpoint_with_keys(
        &typed,
        3,
        0_u8,
        255,
        |a, b| (*a).max(*b),
        |a, _| a + 1,
    );
    let string =
        analyze_bounded_join_fixpoint(&string, 3, 0_u8, 255, |a, b| (*a).max(*b), |a, _| a + 1);
    assert!(!typed.converged && !string.converged);
    assert_eq!(typed.iteration_count, 3);
    assert_eq!(typed.iteration_count, string.iteration_count);
    assert_eq!(typed.nodes[0].output_value, 3);
    assert_eq!(typed.nodes[0].output_value, string.nodes[0].output_value);
}

#[test]
#[should_panic(expected = "flow graph node ids must be unique; duplicate id 4")]
fn typed_join_solver_refuses_duplicate_typed_keys() {
    let nodes = vec![
        BoundedJoinFixpointNodeV0 {
            id: 4_u32,
            predecessor_ids: vec![],
            transfer: (),
        },
        BoundedJoinFixpointNodeV0 {
            id: 4_u32,
            predecessor_ids: vec![],
            transfer: (),
        },
    ];
    crate::analyze_bounded_join_fixpoint_with_keys(
        &nodes,
        2,
        0_u8,
        255,
        |a, b| (*a).max(*b),
        |a, _| *a,
    );
}

#[test]
fn bounded_flow_refuses_a_quiescent_but_invalid_transfer_certificate() {
    let mut attempts = 0;
    let run = crate::analyze_bounded_join_fixpoint_with_keys(
        &[BoundedJoinFixpointNodeV0 {
            id: 1_u8,
            predecessor_ids: vec![],
            transfer: (),
        }],
        8,
        0_u8,
        255,
        |a, b| (*a).max(*b),
        |_, _| {
            attempts += 1;
            if attempts > 1 { 2 } else { 1 }
        },
    );
    assert_eq!(run.iteration_count, 2);
    assert!(!run.converged);
}
