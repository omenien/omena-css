use omena_query_checker_orchestrator::run_omena_query_checker_cascade_gate_with_standard_property_value_verdicts_v0;
#[cfg(test)]
use omena_query_checker_orchestrator::{CanonicalSelector, OmenaCheckerCascadeDeclarationInputV0};
mod confidence;
mod custom_property_registration;
mod declaration_facts;
#[cfg(test)]
mod declaration_facts_differential;
mod diagnostic_render;
mod input;
mod replica_ensemble;
mod runtime_state;
mod smt;
#[cfg(test)]
mod source_scanner;
mod theory_hints;
mod value_references;
use confidence::summarize_query_cascade_confidence_for_evaluation;
pub(super) use custom_property_registration::registration_inventory;
use diagnostic_render::{
    query_cascade_checker_code, query_cascade_checker_diagnostic_severity,
    query_cascade_checker_diagnostic_tags, summarize_query_cascade_narrowing_for_evaluation,
};
#[cfg(test)]
pub(crate) use input::cascade_declarations_collect_probe;
#[cfg(feature = "salsa-memo")]
pub(super) use input::collect_query_checker_cascade_declarations_from_syntax_and_context;
pub(in crate::style) use input::collect_query_checker_cascade_declarations_with_dialect;
pub(super) use input::{
    QueryCheckerCascadeDeclaration, collect_query_checker_cascade_declarations,
};
use input::{QueryCheckerCascadeInputCollection, collect_query_checker_cascade_input};
pub(super) use replica_ensemble::collect_query_replica_ensemble_site_outcomes;
pub(crate) use runtime_state::query_condition_context_static_supports_pruning_evidence;
pub(super) use runtime_state::query_runtime_cascade_declaration_from_input;
#[cfg(test)]
use runtime_state::query_runtime_selector_matches_anchor_classes;
pub(super) use runtime_state::query_runtime_state_confidence_tier;
pub(in crate::style) use runtime_state::query_runtime_state_scenario_with_inline_override;
pub(super) use smt::query_smt_box_shorthand_longhand_quartets;
use smt::summarize_query_smt_cascade_obligation_diagnostics;
#[cfg(test)]
use smt::{QuerySmtCascadeObligation, query_smt_layer_inversion_obligations};
pub(super) use theory_hints::query_exercised_cascade_primitive_role_pairs_from_source;
use theory_hints::{
    deduplicate_query_theory_hints_against_circular_var,
    summarize_query_categorical_cascade_evidence_diagnostics,
    summarize_query_multiscale_complexity_heuristic_coupling_diagnostics,
};

use super::{
    OmenaQueryStyleDiagnosticV0, ParserByteSpanV0, ParserRangeV0,
    omena_parser_dialect_for_style_path, omena_query_line_index, parser_range_for_byte_span,
    parser_range_for_byte_span_with_line_index,
};

#[cfg(test)]
/// Cascade diagnostics with optional theory hints; overlaps with `circularVar` fold into its provenance.
pub(super) fn summarize_query_cascade_checker_diagnostics_with_deep_analysis(
    style_uri: &str,
    source: &str,
    deep_analysis: bool,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    cascade_checker_diagnostics(style_uri, source, deep_analysis, &[], None)
}

pub(super) fn cascade_checker_diagnostics(
    style_uri: &str,
    source: &str,
    deep_analysis: bool,
    candidates: &[crate::OmenaQueryStyleHoverCandidateV0],
    bindings: Option<&super::module_values::DeclarationBindings>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let QueryCheckerCascadeInputCollection {
        checker_input,
        invalid,
        declaration_ranges,
        math_failures,
        custom_property_ranges,
        unresolved_at_root,
        topology_incomplete_unresolved_count,
        standard_property_value_verdicts,
        unresolved_values,
    } = input::collect_with_bindings(style_uri, source, bindings);
    let mut diagnostics = Vec::new();

    // Keep whole-file theory hints off the default LSP/CLI surface.
    let (multiscale_complexity_heuristic_diagnostics, categorical_diagnostics, smt_diagnostics) =
        if deep_analysis {
            (
                summarize_query_multiscale_complexity_heuristic_coupling_diagnostics(
                    source,
                    &checker_input.custom_properties,
                ),
                summarize_query_categorical_cascade_evidence_diagnostics(
                    source,
                    &checker_input.custom_properties,
                ),
                summarize_query_smt_cascade_obligation_diagnostics(
                    source,
                    &checker_input.declarations,
                    &declaration_ranges,
                ),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

    let gate = run_omena_query_checker_cascade_gate_with_standard_property_value_verdicts_v0(
        checker_input.clone(),
        &standard_property_value_verdicts,
    );
    let line_index = omena_query_line_index(source);
    if !gate.enforcement_passed {
        return vec![OmenaQueryStyleDiagnosticV0 {
            code: "checkerDiagnosticGateFailed",
            severity: "warning",
            provenance: omena_query_evidence_graph_provenance![
                "omena-query-checker-orchestrator.cascade-gate",
                "omena-query.cascade-checker",
            ],
            range: parser_range_for_byte_span_with_line_index(
                source,
                &line_index,
                ParserByteSpanV0 {
                    start: 0,
                    end: source.len(),
                },
            ),
            message: "Checker diagnostic gate rejected unregistered rule output.".to_string(),
            tags: Vec::new(),
            create_custom_property: None,
            cascade_narrowing: None,
            cascade_confidence: None,
            polynomial_provenance: None,
            cross_file_scc: None,
        }];
    }

    for span in unresolved_at_root {
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code:"unverifiedAtRoot",
            severity:"information",
            provenance:omena_query_evidence_graph_provenance!["omena-query.cascade-checker"],
            range:parser_range_for_byte_span_with_line_index(source,&line_index,span),
            message:"Cannot establish the emitted selector or enclosing rules for this Sass @at-root. Check the directive and its compiled CSS.".to_owned(),
            tags:Vec::new(),create_custom_property:None,cascade_narrowing:None,cascade_confidence:None,polynomial_provenance:None,cross_file_scc:None,
        });
    }
    // Build product diagnostics first so `circularVar` ranges are known before theory-hint deduplication.
    for (name, (span, cause)) in invalid {
        let declaration = parser_range_for_byte_span_with_line_index(source, &line_index, span);
        let Some(range) = candidates
            .iter()
            .find(|c| {
                c.kind == "customPropertyDeclaration"
                    && c.property_key.as_ref() == Some(&name)
                    && c.range.start >= declaration.start
                    && c.range.end <= declaration.end
            })
            .map(|c| c.range)
        else {
            continue;
        };
        use omena_cascade::CustomPropertyGuaranteedInvalidReasonV0 as Cause;
        let reason = match cause {
            Cause::CycleMember => "is a member of a cyclic custom-property dependency component",
            Cause::MissingReference => "references a missing custom property without a fallback",
            Cause::InvalidDependencyWithoutFallback => {
                "depends on a guaranteed-invalid custom property without a fallback"
            }
        };
        diagnostics.push(OmenaQueryStyleDiagnosticV0{
            code:"guaranteedInvalidCustomProperty",severity:"warning",
            provenance:omena_query_evidence_graph_provenance!["omena-cascade.custom-property-bindings","omena-query.cascade-aware-diagnostics"],
            range,message:format!("CSS custom property '{}' computes to the guaranteed-invalid value because it {reason}.",name.as_str()),
            tags:Vec::new(),create_custom_property:None,cascade_narrowing:None,cascade_confidence:None,polynomial_provenance:None,cross_file_scc:None,
        });
    }
    for evaluation in gate.evaluations {
        // V0 checker receives authored custom-property text for an
        // unavailable module value. That text is not a value-grammar witness.
        if evaluation.rule_code_name == "registered-property-type-mismatch"
            && evaluation
                .declaration_ids
                .iter()
                .any(|id| unresolved_values.contains(id))
        {
            continue;
        }
        if topology_incomplete_unresolved_count.is_some()
            && matches!(
                evaluation.rule_code_name,
                "dead-cascade-layer" | "unspecified-cascade-tie"
            )
        {
            continue;
        }
        if evaluation.rule_code_name == "iacvt-prone"
            && evaluation
                .custom_property_names
                .iter()
                .all(|name| !custom_property_ranges.contains_key(&name.to_custom_key()))
        {
            continue;
        }
        let range = evaluation
            .declaration_ids
            .iter()
            .find_map(|declaration_id| declaration_ranges.get(declaration_id).copied())
            .or_else(|| {
                evaluation
                    .custom_property_names
                    .iter()
                    .find_map(|name| custom_property_ranges.get(&name.to_custom_key()).copied())
            })
            .unwrap_or_else(|| {
                parser_range_for_byte_span_with_line_index(
                    source,
                    &line_index,
                    ParserByteSpanV0 {
                        start: 0,
                        end: source.len(),
                    },
                )
            });
        let mut provenance = vec![
            "omena-query-checker-orchestrator.cascade-gate",
            "omena-checker.cascade-rules",
            "omena-query.cascade-checker",
        ];
        provenance.extend(evaluation.mechanism_products.iter().copied());
        let cascade_narrowing = summarize_query_cascade_narrowing_for_evaluation(
            &evaluation,
            checker_input.declarations.as_slice(),
            topology_incomplete_unresolved_count,
        );
        if cascade_narrowing.is_some() {
            provenance.extend([
                "omena-query.cascade-narrowing",
                "omena-abstract-value.property-value-narrowing",
                "omena-abstract-value.reduced-product-iteration",
            ]);
        }
        let cascade_confidence = summarize_query_cascade_confidence_for_evaluation(
            &evaluation,
            checker_input.declarations.as_slice(),
        );
        if cascade_confidence.is_some() {
            provenance.extend(["omena-cascade.margin", "omena-query.cascade-confidence"]);
        }
        let (range, message) = if evaluation.rule_code_name == "invalid-property-value"
            && let Some(&(range, reason)) = evaluation
                .declaration_ids
                .first()
                .and_then(|id| math_failures.get(id))
        {
            use omena_query_core::CssMathReasonV0 as R;
            provenance.push("omena-abstract-value.typed-math");
            let message = match reason {
                R::IncompatibleSum => {
                    "Incompatible dimensions in CSS arithmetic. The terms must have a consistent type."
                }
                R::IncompatibleContext => {
                    "The result of this CSS calculation has the wrong dimension for the property."
                }
                R::OperatorWhitespace => {
                    "The binary + and - operators require whitespace on both sides."
                }
                R::ArgumentCount => "This CSS math function has the wrong number of arguments.",
                _ => "Invalid CSS arithmetic. Check the operands and operators.",
            };
            (range, message.to_owned())
        } else {
            (range, evaluation.message)
        };
        diagnostics.push(OmenaQueryStyleDiagnosticV0 {
            code: query_cascade_checker_code(evaluation.rule_code_name),
            severity: query_cascade_checker_diagnostic_severity(evaluation.rule_code_name),
            provenance,
            range,
            message,
            tags: query_cascade_checker_diagnostic_tags(evaluation.rule_code_name),
            create_custom_property: None,
            cascade_narrowing,
            cascade_confidence,
            polynomial_provenance: None,
            cross_file_scc: None,
        });
    }

    if deep_analysis {
        deduplicate_query_theory_hints_against_circular_var(
            &mut diagnostics,
            multiscale_complexity_heuristic_diagnostics,
            categorical_diagnostics,
        );
        // SMT cascade-violation diagnostics anchor on the specific longhand declaration that
        // breaks the obligation, not the whole-file theory-hint span. They remain distinct and
        // actionable, so append them directly without `circularVar` deduplication.
        diagnostics.extend(smt_diagnostics);
    }

    diagnostics
}

#[cfg(test)]
mod reach_tests;

#[cfg(test)]
#[allow(deprecated)]
mod tests;
