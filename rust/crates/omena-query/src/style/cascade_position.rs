use std::collections::{BTreeMap, VecDeque};

use crate::EngineInputV2;
use omena_bridge::{OmenaBridgeParserRangeV0, StyleSemanticGraphSummaryV0};
use omena_cascade::{
    CascadeComputedValueInputV0, CascadeDeclaration, CascadeKey, CascadeLevel, CascadeValue,
    ComputedCascadeValueStatusV0, CustomPropertyEnv, LayerOrdinal, OpenWorldTieEvidence,
    Specificity, compute_cascade_computed_value_with_standard_value_validator_v0,
    normalized_layer_rank,
};
use omena_parser::{ParserByteSpanV0, ParserPositionV0, ParserRangeV0};
use omena_query_core::SpecStandardPropertyValueValidatorV0;
use omena_query_transform_runner::parse_static_css_cascade_value;
use omena_semantic::DesignTokenRankedReferenceV0;
use omena_syntax::ident::{AuthoredPropertyTextV0, CanonicalCustomPropertyNameV0, render_authored};

use crate::{
    AbstractPropertyValueV0, AnalysisPrecisionV1, CascadeContextV0,
    CascadeDimensionalRefinementBridgeV0, CascadeValueFamilyMemberV0, ContextPrecisionV1,
    FlowPrecisionV1, OmenaQueryAnalysisPrecisionV0, OmenaQueryAnalysisResultV0,
    OmenaQueryCascadeAtPositionV0, OmenaQueryEvaluationRuntimeSummaryV0, ProviderCompletenessV1,
    RefinementPropertyPredicateV0, RevisionIdentityV1, ValueDomainPrecisionV1, WorldAssumptionV1,
    derive_context_indexed_cascade_restriction_maps_v0,
    summarize_cascade_dimensional_refinement_bridge_v0,
    summarize_context_indexed_cascade_value_family_v0,
};

use super::{
    byte_offset_for_parser_position_with_line_index, omena_query_line_index,
    parser_range_for_byte_span_with_line_index,
    summarize_omena_query_style_semantic_graph_from_source,
};

pub fn read_omena_query_cascade_at_position(
    style_path: &str,
    style_source: &str,
    input: &EngineInputV2,
    position: ParserPositionV0,
) -> Option<OmenaQueryCascadeAtPositionV0> {
    let graph =
        summarize_omena_query_style_semantic_graph_from_source(style_path, style_source, input)?;
    Some(read_omena_query_cascade_at_position_from_graph(
        style_path,
        style_source,
        &graph,
        position,
    ))
}

pub fn read_omena_query_cascade_at_position_analysis_result(
    style_path: &str,
    style_source: &str,
    input: &EngineInputV2,
    position: ParserPositionV0,
    runtime_summary: &OmenaQueryEvaluationRuntimeSummaryV0,
) -> Option<OmenaQueryAnalysisResultV0<OmenaQueryCascadeAtPositionV0>> {
    let value = read_omena_query_cascade_at_position(style_path, style_source, input, position)?;
    Some(cascade_at_position_analysis_result(
        value,
        runtime_summary.expression_domain_revision,
    ))
}

fn cascade_at_position_analysis_result(
    value: OmenaQueryCascadeAtPositionV0,
    revision: u64,
) -> OmenaQueryAnalysisResultV0<OmenaQueryCascadeAtPositionV0> {
    let unresolved_provider_count = usize::from(
        value.status == "unresolved" || value.referenced_declaration_computed_value_indeterminate,
    );
    OmenaQueryAnalysisResultV0::new(
        value,
        OmenaQueryAnalysisPrecisionV0::new(
            "omena-query.analysis-precision",
            AnalysisPrecisionV1::from_axes(
                ValueDomainPrecisionV1::CascadeAtPosition,
                FlowPrecisionV1::PositionScopedCascade,
                ContextPrecisionV1::StyleSemanticGraph,
                ProviderCompletenessV1::from_unresolved_count(unresolved_provider_count),
                WorldAssumptionV1::from_closed_world(unresolved_provider_count == 0),
                RevisionIdentityV1::EvaluationRuntimeExpressionDomain,
            ),
        ),
        vec![
            "omena-query.read-cascade-at-position".to_string(),
            "omena-cascade.winner-resolution".to_string(),
        ],
        revision,
    )
}

#[allow(deprecated)]
pub fn read_omena_query_cascade_at_position_with_categorical_evidence(
    style_path: &str,
    style_source: &str,
    input: &EngineInputV2,
    position: ParserPositionV0,
    include_categorical_evidence: bool,
) -> Option<OmenaQueryCascadeAtPositionV0> {
    let mut result =
        read_omena_query_cascade_at_position(style_path, style_source, input, position)?;
    if include_categorical_evidence {
        let exercised_primitive_role_pairs =
            super::cascade_checker::query_exercised_cascade_primitive_role_pairs_from_source(
                style_source,
            );
        result.categorical_evidence = Some(
            omena_query_checker_orchestrator::checker_categorical_cascade_evidence_for_exercised_primitives_v0(
                "omena-query.read-cascade-at-position",
                &exercised_primitive_role_pairs,
            ),
        );
    }
    Some(result)
}

pub fn read_omena_query_cascade_at_position_from_graph(
    style_path: &str,
    style_source: &str,
    graph: &StyleSemanticGraphSummaryV0,
    position: ParserPositionV0,
) -> OmenaQueryCascadeAtPositionV0 {
    let dialect = super::omena_parser_dialect_for_style_path(style_path);
    let positioned_references = positioned_custom_property_reference_facts(
        style_source,
        dialect,
        graph
            .parser_facts
            .custom_properties
            .ref_facts
            .iter()
            .map(|fact| CustomPropertyReferenceFactView {
                name: &fact.name,
                source_order: fact.source_order,
            }),
    );
    let reference = positioned_references
        .iter()
        .find(|(_, range)| parser_range_contains_position(range, position));

    let Some((reference, reference_range)) = reference else {
        let fixed_point = super::summarize_static_css_custom_property_fixed_point_from_source(
            style_source,
            dialect,
        );
        return OmenaQueryCascadeAtPositionV0 {
            schema_version: "0",
            product: "omena-query.read-cascade-at-position",
            style_path: style_path.to_string(),
            query_position: position,
            status: "noCustomPropertyReference",
            cascade_engine: "omena-cascade",
            reference_name: None,
            reference_range: None,
            winner_declaration_source_order: None,
            winner_declaration_file_path: None,
            winner_declaration_range: None,
            winner_context_kind: None,
            winner_declaration_layer_rank: None,
            winner_declaration_layer_name: None,
            candidate_declaration_count: 0,
            shadowed_declaration_source_orders: Vec::new(),
            referenced_declaration_property: None,
            referenced_declaration_value: None,
            referenced_declaration_computed_value_status: None,
            referenced_declaration_computed_value: None,
            referenced_declaration_invalid_at_computed_value_time: false,
            referenced_declaration_computed_value_indeterminate: false,
            referenced_declaration_computed_value_indeterminate_reason: None,
            referenced_declaration_computed_value_derivation_steps: Vec::new(),
            custom_property_fixed_point_iteration_count: fixed_point.iteration_count,
            custom_property_fixed_point_guaranteed_invalid_count: fixed_point
                .guaranteed_invalid_count,
            reference_custom_property_fixed_point_status: None,
            reference_custom_property_fixed_point_value: None,
            guarded_math: None,
            refinement_evidence: None,
            categorical_evidence: None,
        };
    };

    let ranking = graph
        .design_token_semantics
        .cascade_ranking_signal
        .ranked_references
        .iter()
        .find(|ranking| {
            ranking.reference_name.to_custom_key() == reference.name.to_custom_key()
                && ranking.reference_source_order == reference.source_order
        });
    let declarations =
        super::cascade_checker::collect_query_checker_cascade_declarations_with_dialect(
            style_source,
            super::omena_parser_dialect_for_style_path(style_path),
        );
    let key = reference.name.to_custom_key();
    let line_index = omena_query_line_index(style_source);
    let offset = byte_offset_for_parser_position_with_line_index(
        style_source,
        &line_index,
        reference_range.start,
    );
    let owners = declarations
        .iter()
        .filter(|d| offset.is_some_and(|at| d.byte_span.start <= at && at < d.byte_span.end))
        .collect::<Vec<_>>();
    let owner = owners.first().copied();
    let mut roots = std::collections::BTreeSet::from([key.clone()]);
    let registrations = super::custom_bindings::registrations(style_path, style_source);
    let mut selected = super::custom_bindings::Selected::default();
    let mut math = GuardedMath::default();
    if let Some(d) = owner {
        roots.extend(d.input.var_references.iter().map(|n| n.to_custom_key()));
        let property = d.input.property.to_property_name();
        let name = property.canonical_name();
        let css_stage = dialect == omena_parser::StyleDialect::Css;
        math.seen_math =
            css_stage && omena_query_core::inspect_css_math_use_v0(name, &d.input.value).is_some();
        let expr = if css_stage && d.property_key.as_standard().is_some() {
            parse_static_css_cascade_value(&d.input.value)
        } else {
            None
        };
        for branch in owners {
            let selector = branch.input.selector.as_str();
            let conditions = &branch.input.condition_context;
            selected.merge(super::custom_bindings::select_observed(
                &declarations,
                &registrations,
                selector,
                conditions,
                &roots,
                &mut |on, guards, env, overflow| {
                    if let Some(value) = &expr {
                        math.observe(name, selector, value, env, (on, guards), overflow);
                    }
                },
            ));
        }
    } else {
        selected =
            super::custom_bindings::select(&declarations, &registrations, ":root", &[], &roots);
    }
    let fixed_point = &selected.result;
    let fixed_point_entry = fixed_point.values.get(&key);
    let winner = selected.winners.get(&key).copied().flatten();
    let selected_declaration = winner.and_then(|span| {
        graph
            .parser_facts
            .custom_properties
            .decl_facts
            .iter()
            .find(|d| {
                d.name.to_custom_key() == key
                    && d.byte_span.start < span.end
                    && d.byte_span.end > span.start
            })
    });
    let selected_order = selected_declaration.map(|d| d.source_order);
    let selected_range = selected_declaration.map(|d| {
        parser_range_for_byte_span_with_line_index(
            style_source,
            &line_index,
            ParserByteSpanV0 {
                start: d.byte_span.start,
                end: d.byte_span.end,
            },
        )
    });
    // A ranked declaration is display evidence only when it is also the
    // selected declaration. In particular, the historical ranking lacks
    // importance, and cannot grant a winner across unresolved guards.
    let ranking = ranking.filter(|r| {
        r.winner_declaration_file_path
            .as_deref()
            .is_some_and(|p| p != style_path)
            || winner.is_some()
                && selected_order.is_none_or(|o| o == r.winner_declaration_source_order)
    });
    let declaration = owner.map(|d| StyleDeclarationAtOffset {
        property: d.input.property.clone(),
        value: d.input.value.clone(),
        source_order: d.input.source_order as usize,
    });
    let guarded_math = math.finish();
    let mut computed = declaration.and_then(|d| {
        compute_referenced_declaration_cascade_value_seed(
            style_path,
            d,
            &fixed_point.values,
            guarded_math.as_ref(),
        )
    });
    if let Some(seed) = &mut computed
        && let Some(e) = fixed_point.evidence.get(&key)
    {
        use omena_cascade::CustomBindingReasonV0 as R;
        let reason = if e.reasons.contains(&R::ExpansionLimit) {
            Some("customPropertyExpansionLimit")
        } else if e.reasons.contains(&R::AmbiguousCycle) {
            Some("customPropertyFallbackCyclePolicy")
        } else if e.reasons.contains(&R::Conditional) {
            Some("customPropertyConditionalWinners")
        } else if e.reasons.contains(&R::IncompleteCascade) {
            Some("customPropertyIncompleteCascade")
        } else if e.reasons.contains(&R::Registration) {
            Some("customPropertyRegistrationContext")
        } else if e.reasons.contains(&R::Unsupported) {
            Some("customPropertyUnsupportedValue")
        } else if e.reasons.contains(&R::InvalidDependency) {
            Some("customPropertyDependency")
        } else {
            None
        };
        if fixed_point_entry == Some(&CascadeValue::Indeterminate)
            && seed.indeterminate
            && let Some(r) = reason
        {
            seed.indeterminate_reason = Some(r);
            seed.derivation_steps.push(r);
        }
        if e.inherited {
            seed.derivation_steps
                .push("inheritedComputedCustomProperty");
        }
        if e.reasons.contains(&R::InvalidSyntax) {
            seed.derivation_steps
                .push("customPropertyRegisteredSyntaxRejected");
        }
        if fixed_point.cycles.contains(&key) {
            seed.derivation_steps.push("customPropertyCycle");
        }
    }
    let fixed_point_value = fixed_point_entry.and_then(render_query_cascade_value);
    let refinement_evidence = fixed_point_value
        .as_deref()
        .map(|value| summarize_query_cascade_refinement_evidence(reference.name, value, ranking));

    let mut rendered_reference_name = String::new();
    let _ = render_authored(reference.name, &mut rendered_reference_name);
    OmenaQueryCascadeAtPositionV0 {
        schema_version: "0",
        product: "omena-query.read-cascade-at-position",
        style_path: style_path.to_string(),
        query_position: position,
        status: if ranking.is_some()
            || selected_order.is_some()
            || (fixed_point_entry.is_some_and(|v| *v != CascadeValue::Indeterminate)
                && registrations.contains_key(&key))
        {
            "resolved"
        } else {
            "unresolved"
        },
        cascade_engine: "omena-cascade",
        reference_name: Some(rendered_reference_name),
        reference_range: Some(*reference_range),
        winner_declaration_source_order: selected_order
            .or_else(|| ranking.map(|ranking| ranking.winner_declaration_source_order)),
        winner_declaration_file_path: ranking
            .and_then(|ranking| ranking.winner_declaration_file_path.clone()),
        winner_declaration_range: ranking
            .and_then(|ranking| ranking.winner_declaration_range)
            .map(parser_range_from_semantic_range)
            .or(selected_range),
        winner_context_kind: ranking.map(|ranking| ranking.winner_context_kind),
        winner_declaration_layer_rank: ranking.map(|ranking| ranking.winner_declaration_layer_rank),
        winner_declaration_layer_name: ranking
            .and_then(|ranking| ranking.winner_declaration_layer_name.clone()),
        candidate_declaration_count: ranking
            .map(|ranking| ranking.candidate_declaration_count)
            .unwrap_or(0),
        shadowed_declaration_source_orders: ranking
            .map(|ranking| ranking.shadowed_declaration_source_orders.clone())
            .unwrap_or_default(),
        referenced_declaration_property: computed
            .as_ref()
            .map(|computed| computed.property.clone()),
        referenced_declaration_value: computed.as_ref().map(|computed| computed.value.clone()),
        referenced_declaration_computed_value_status: computed
            .as_ref()
            .map(|computed| computed.status),
        referenced_declaration_computed_value: computed
            .as_ref()
            .and_then(|computed| computed.computed_value.clone()),
        referenced_declaration_invalid_at_computed_value_time: computed
            .as_ref()
            .is_some_and(|computed| computed.invalid_at_computed_value_time),
        referenced_declaration_computed_value_indeterminate: computed
            .as_ref()
            .is_some_and(|computed| computed.indeterminate),
        referenced_declaration_computed_value_indeterminate_reason: computed
            .as_ref()
            .and_then(|computed| computed.indeterminate_reason),
        referenced_declaration_computed_value_derivation_steps: computed
            .map(|computed| computed.derivation_steps)
            .unwrap_or_default(),
        custom_property_fixed_point_iteration_count: fixed_point.component_count.max(1),
        custom_property_fixed_point_guaranteed_invalid_count: fixed_point
            .values
            .values()
            .filter(|v| **v == CascadeValue::GuaranteedInvalid)
            .count(),
        reference_custom_property_fixed_point_status: fixed_point_entry.map(|v| match v {
            CascadeValue::Indeterminate => "indeterminate",
            CascadeValue::GuaranteedInvalid => "guaranteedInvalid",
            _ if selected.raw.get(&key) != Some(v) => "resolvedByLeastFixedPoint",
            _ => "fixedPointStable",
        }),
        reference_custom_property_fixed_point_value: fixed_point_value,
        guarded_math,
        refinement_evidence,
        categorical_evidence: None,
    }
}

#[derive(Default)]
struct GuardedMath {
    arms: Vec<crate::OmenaQueryMathArmV0>,
    seen_math: bool,
    bytes: usize,
    truncated: bool,
}
impl GuardedMath {
    fn observe(
        &mut self,
        property: &str,
        selector: &str,
        value: &CascadeValue,
        env: &CustomPropertyEnv,
        conditions: (
            &std::collections::BTreeSet<&str>,
            &std::collections::BTreeSet<&str>,
        ),
        overflow: bool,
    ) {
        use omena_cascade::{
            render_substituted_standard_value, substitute_custom_properties_against_resolved_env,
        };
        use omena_query_core::{CssMathJudgementV0 as J, inspect_css_math_use_v0};
        if self.truncated {
            return;
        }
        let (active, guards) = conditions;
        let expanded = substitute_custom_properties_against_resolved_env(value, env);
        let text = render_substituted_standard_value(&expanded);
        let judgement = text
            .as_deref()
            .and_then(|s| inspect_css_math_use_v0(property, s));
        self.seen_math |= judgement.is_some();
        let status = match judgement {
            Some(J::Valid { .. }) => "valid",
            Some(J::Invalid { .. }) => "invalid",
            Some(J::Unknown { .. }) => "unknown",
            None if expanded == CascadeValue::GuaranteedInvalid => "invalidSubstitution",
            None if expanded == CascadeValue::Indeterminate => "indeterminateBinding",
            None if text.is_none() => "unsafeTokenBoundary",
            None => "otherGrammar",
        };
        let extra = selector.len()
            + active
                .iter()
                .chain(guards.iter())
                .map(|g| g.len())
                .sum::<usize>()
            + text.as_ref().map_or(0, String::len);
        if self.arms.len() >= 256 || extra > 256 * 1024 - self.bytes || overflow {
            self.truncated = true;
            return;
        }
        self.bytes += extra;
        self.arms.push(crate::OmenaQueryMathArmV0 {
            selector: selector.to_owned(),
            active: active.iter().map(|s| s.to_string()).collect(),
            inactive: guards.difference(active).map(|s| s.to_string()).collect(),
            status,
            substituted: text,
            judgement,
        });
    }

    fn finish(self) -> Option<crate::OmenaQueryGuardedMathV0> {
        if !self.seen_math {
            return None;
        }
        let invalid =
            |a: &crate::OmenaQueryMathArmV0| matches!(a.status, "invalid" | "invalidSubstitution");
        let status = if self.truncated || self.arms.is_empty() {
            "unknown"
        } else if self.arms.iter().all(|a| a.status == "valid") {
            "valid"
        } else if self.arms.iter().all(invalid) {
            "invalid"
        } else if self.arms.iter().any(invalid) && self.arms.iter().any(|a| a.status == "valid") {
            "conditional"
        } else {
            "unknown"
        };
        Some(crate::OmenaQueryGuardedMathV0 {
            status,
            budget_exceeded: self.truncated,
            arms: self.arms,
        })
    }
}

#[derive(Debug, Clone)]
struct ReferencedDeclarationComputedValueSeed {
    property: AuthoredPropertyTextV0,
    value: String,
    status: &'static str,
    computed_value: Option<String>,
    invalid_at_computed_value_time: bool,
    indeterminate: bool,
    indeterminate_reason: Option<&'static str>,
    derivation_steps: Vec<&'static str>,
}

impl PartialEq for ReferencedDeclarationComputedValueSeed {
    fn eq(&self, other: &Self) -> bool {
        self.property
            .to_property_name()
            .same_as(&other.property.to_property_name())
            && self.value == other.value
            && self.status == other.status
            && self.computed_value == other.computed_value
            && self.invalid_at_computed_value_time == other.invalid_at_computed_value_time
            && self.indeterminate == other.indeterminate
            && self.indeterminate_reason == other.indeterminate_reason
            && self.derivation_steps == other.derivation_steps
    }
}

impl Eq for ReferencedDeclarationComputedValueSeed {}

#[derive(Debug, Clone)]
struct StyleDeclarationAtOffset {
    property: AuthoredPropertyTextV0,
    value: String,
    source_order: usize,
}

impl PartialEq for StyleDeclarationAtOffset {
    fn eq(&self, other: &Self) -> bool {
        self.property
            .to_property_name()
            .same_as(&other.property.to_property_name())
            && self.value == other.value
            && self.source_order == other.source_order
    }
}

impl Eq for StyleDeclarationAtOffset {}

fn compute_referenced_declaration_cascade_value_seed(
    style_path: &str,
    declaration: StyleDeclarationAtOffset,
    custom_property_env: &CustomPropertyEnv,
    guarded_math: Option<&crate::OmenaQueryGuardedMathV0>,
) -> Option<ReferencedDeclarationComputedValueSeed> {
    let cascade_value = parse_static_css_cascade_value(&declaration.value)?;
    let property_key = declaration.property.to_property_name().canonical_key();
    let declaration_id = format!("{style_path}:{property_key:?}:{}", declaration.source_order);
    // The join of unequal token streams can be indeterminate while their
    // computed outcomes coincide. Only carry failure across the join if
    // every branch closes at the validator boundary for this property.
    use omena_cascade::CascadeStandardValueVerdictV0 as Verdict;
    let all_invalid = guarded_math.is_some_and(|g| {
        g.status == "invalid"
            && g.arms.len() > 1
            && g.arms.iter().all(|a| {
                a.status == "invalidSubstitution"
                    || a.substituted.as_ref().is_some_and(|text| {
                        omena_query_checker_orchestrator::standard_property_value_verdict_v0(
                            property_key.as_str(),
                            text,
                        ) == Verdict::Unmatched
                    })
            })
    });
    let standard_property_value_verdicts = if property_key.as_custom().is_none() {
        BTreeMap::from([(
            declaration_id.clone(),
            if all_invalid {
                Verdict::Unmatched
            } else {
                omena_query_checker_orchestrator::standard_property_value_verdict_v0(
                    property_key.as_str(),
                    &declaration.value,
                )
            },
        )])
    } else {
        BTreeMap::new()
    };
    let mut result = compute_cascade_computed_value_with_standard_value_validator_v0(
        CascadeComputedValueInputV0 {
            property: declaration.property.clone(),
            declarations: vec![CascadeDeclaration {
                id: declaration_id,
                property: declaration.property.clone(),
                property_key: property_key.clone(),
                value: cascade_value,
                key: CascadeKey::new(
                    CascadeLevel::AuthorNormal,
                    normalized_layer_rank(false, LayerOrdinal::new(0)),
                    0,
                    Specificity::ZERO,
                    declaration.source_order.min(u32::MAX as usize) as u32,
                ),
                open_world_tie_evidence: OpenWorldTieEvidence::NONE,
                specificity_exactness: omena_cascade::SpecificityExactnessV0::Exact,
            }],
            custom_property_env: custom_property_env.clone(),
            parent_computed_value: None,
            registered_custom_property: None,
            standard_property_value_verdicts,
        },
        &SpecStandardPropertyValueValidatorV0,
    );

    if all_invalid {
        result
            .derivation_steps
            .insert(0, "allGuardedBranchesInvalid");
    }
    Some(ReferencedDeclarationComputedValueSeed {
        property: declaration.property,
        value: declaration.value,
        status: query_computed_cascade_value_status(&result.status),
        computed_value: render_query_cascade_value(&result.value),
        invalid_at_computed_value_time: result.invalid_at_computed_value_time,
        indeterminate: result.status == ComputedCascadeValueStatusV0::Indeterminate,
        indeterminate_reason: result.indeterminate_reason.map(|reason| reason.wire_name()),
        derivation_steps: result.derivation_steps,
    })
}

fn summarize_query_cascade_refinement_evidence(
    reference_name: &AuthoredPropertyTextV0,
    fixed_point_value: &str,
    ranking: Option<&DesignTokenRankedReferenceV0>,
) -> CascadeDimensionalRefinementBridgeV0 {
    let mut rendered_reference_name = String::new();
    let _ = render_authored(reference_name, &mut rendered_reference_name);
    let layers = ranking
        .and_then(|ranking| ranking.winner_declaration_layer_name.clone())
        .into_iter()
        .collect::<Vec<_>>();
    let context = CascadeContextV0 {
        id: format!("custom-property-fixed-point:{rendered_reference_name}"),
        parent_id: None,
        selectors: Vec::new(),
        conditions: Vec::new(),
        layers,
    };
    let members = vec![CascadeValueFamilyMemberV0 {
        context,
        value: AbstractPropertyValueV0::Exact {
            property_name: reference_name.clone(),
            value: fixed_point_value.to_string(),
            pseudo_state: None,
        },
    }];
    let restrictions = derive_context_indexed_cascade_restriction_maps_v0(members.as_slice());
    let family = summarize_context_indexed_cascade_value_family_v0(
        reference_name.clone(),
        members,
        restrictions,
    );
    let predicate = RefinementPropertyPredicateV0::Not {
        predicate: Box::new(RefinementPropertyPredicateV0::ExactValue {
            property_name: reference_name.clone(),
            value: "guaranteed-invalid".to_string(),
        }),
    };
    summarize_cascade_dimensional_refinement_bridge_v0(&family, &[predicate])
}

fn query_computed_cascade_value_status(status: &ComputedCascadeValueStatusV0) -> &'static str {
    match status {
        ComputedCascadeValueStatusV0::Resolved => "resolved",
        ComputedCascadeValueStatusV0::Inherited => "inherited",
        ComputedCascadeValueStatusV0::Initial => "initial",
        ComputedCascadeValueStatusV0::Indeterminate => "indeterminate",
        ComputedCascadeValueStatusV0::InvalidAtComputedValueTime => "invalidAtComputedValueTime",
    }
}

fn render_query_cascade_value(value: &CascadeValue) -> Option<String> {
    match value {
        CascadeValue::Literal(value) => Some(value.clone()),
        CascadeValue::Composite(parts) => {
            let mut output = String::new();
            for part in parts {
                output.push_str(&render_query_cascade_value(part)?);
            }
            Some(output)
        }
        CascadeValue::Initial => Some("initial".to_string()),
        CascadeValue::Inherit => Some("inherit".to_string()),
        CascadeValue::Indeterminate => None,
        CascadeValue::GuaranteedInvalid => Some("guaranteed-invalid".to_string()),
        CascadeValue::Unset => Some("unset".to_string()),
        CascadeValue::Var { .. } => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct CustomPropertyReferenceFactView<'a> {
    name: &'a AuthoredPropertyTextV0,
    source_order: usize,
}

fn positioned_custom_property_reference_facts<'a>(
    source: &str,
    dialect: omena_parser::StyleDialect,
    ref_facts: impl IntoIterator<Item = CustomPropertyReferenceFactView<'a>>,
) -> Vec<(CustomPropertyReferenceFactView<'a>, ParserRangeV0)> {
    let ref_facts = ref_facts.into_iter().collect::<Vec<_>>();
    let line_index = omena_query_line_index(source);
    let mut ranges_by_name =
        BTreeMap::<CanonicalCustomPropertyNameV0, VecDeque<ParserRangeV0>>::new();
    let lexed = omena_parser::lex(source, dialect);
    for token in omena_parser::custom_property_reference_tokens_v0(lexed.tokens()) {
        let key = omena_syntax::ident::PropertyNameV0::canonical_custom_key(&token.text);
        let span = ParserByteSpanV0 {
            start: u32::from(token.range.start()) as usize,
            end: u32::from(token.range.end()) as usize,
        };
        ranges_by_name.entry(key).or_default().push_back(
            parser_range_for_byte_span_with_line_index(source, &line_index, span),
        );
    }
    let mut ordered_ref_facts = ref_facts;
    ordered_ref_facts.sort_by_key(|fact| fact.source_order);
    ordered_ref_facts
        .into_iter()
        .filter_map(|fact| {
            ranges_by_name
                .get_mut(&fact.name.to_custom_key())
                .and_then(VecDeque::pop_front)
                .map(|range| (fact, range))
        })
        .collect()
}

fn parser_range_from_semantic_range(range: OmenaBridgeParserRangeV0) -> ParserRangeV0 {
    ParserRangeV0 {
        start: ParserPositionV0 {
            line: range.start.line,
            character: range.start.character,
        },
        end: ParserPositionV0 {
            line: range.end.line,
            character: range.end.character,
        },
    }
}

fn parser_range_contains_position(range: &ParserRangeV0, position: ParserPositionV0) -> bool {
    parser_position_is_after_or_equal(position, range.start)
        && parser_position_is_before(position, range.end)
}

fn parser_position_is_after_or_equal(position: ParserPositionV0, start: ParserPositionV0) -> bool {
    position.line > start.line
        || (position.line == start.line && position.character >= start.character)
}

fn parser_position_is_before(position: ParserPositionV0, end: ParserPositionV0) -> bool {
    position.line < end.line || (position.line == end.line && position.character < end.character)
}

#[cfg(test)]
mod authored_property_identity_tests {
    use super::*;

    #[test]
    fn referenced_computed_value_seed_identity_uses_sealed_property_keys() {
        let seed = |property: &str| ReferencedDeclarationComputedValueSeed {
            property: AuthoredPropertyTextV0::new(property),
            value: "red".to_string(),
            status: "resolved",
            computed_value: Some("red".to_string()),
            invalid_at_computed_value_time: false,
            indeterminate: false,
            indeterminate_reason: None,
            derivation_steps: vec!["test"],
        };

        assert_eq!(seed("COLOR"), seed(r"C\4f LOR"));
        assert_ne!(seed("--foo"), seed("--FOO"));
    }

    #[test]
    fn style_declaration_at_offset_identity_uses_sealed_property_keys() {
        let declaration = |property: &str| StyleDeclarationAtOffset {
            property: AuthoredPropertyTextV0::new(property),
            value: "red".to_string(),
            source_order: 0,
        };

        assert_eq!(declaration("COLOR"), declaration(r"C\4f LOR"));
        assert_ne!(declaration("--foo"), declaration("--FOO"));
    }
}

#[cfg(test)]
#[path = "cascade_precision_probes.rs"]
mod precision_probe_tests;
