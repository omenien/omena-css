#![allow(clippy::expect_used)]
#![allow(deprecated)]
use super::rendered_authored;
use crate::{
    OmenaQueryExternalSifInputV0, OmenaQuerySourceDocumentInputV0,
    OmenaQuerySourceImportedStyleBindingV0, OmenaQuerySourceSelectorReferenceFactV0,
    OmenaQuerySourceSelectorReferenceMatchKindV0, OmenaQuerySourceStylePropertyAccessFactV0,
    OmenaQuerySourceSyntaxIndexV0, OmenaQueryStyleDiagnosticsForFileV0,
    OmenaQueryStyleSourceInputV0, ParserByteSpanV0, ParserPositionV0, ParserRangeV0,
};

#[test]
fn custom_property_escape_identity_resolves_without_case_merging() {
    let source = r#"
:root { --foo: red; --FOO: blue; }
.card { color: var(--f\6f o); }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.css", source)
            .expect("identity fixture should produce hover candidates");
    let missing = crate::summarize_omena_query_missing_custom_property_diagnostics(
        "file:///workspace/src/Component.module.css",
        source,
        candidates.candidates.as_slice(),
    );
    let cascade = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.css",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        missing.is_empty(),
        "escape-equivalent var() reference is declared"
    );
    assert!(cascade.diagnostics.iter().all(|diagnostic| {
        diagnostic.code != "unreachableDeclaration"
            && diagnostic.code != "unspecifiedCascadeTie"
            && diagnostic.code != "iacvtProne"
    }));
    let authored_custom_names = candidates
        .candidates
        .iter()
        .filter(|candidate| candidate.kind == "customPropertyDeclaration")
        .map(|candidate| rendered_authored(&candidate.name))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        authored_custom_names,
        ["--FOO".to_string(), "--foo".to_string()]
            .into_iter()
            .collect()
    );
}

#[test]
fn missing_custom_property_diagnostics_are_query_owned() -> Result<(), serde_json::Error> {
    let source = ":root { --brand: red; }\n.alert { color: var(--missing); }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source);
    assert!(candidates.is_some());
    let Some(candidates) = candidates else {
        return Ok(());
    };

    let diagnostics = crate::summarize_omena_query_missing_custom_property_diagnostics(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.code, "missingCustomProperty");
    assert_eq!(
        diagnostic.message,
        "CSS custom property '--missing' not found in indexed style tokens."
    );
    assert_eq!(
        diagnostic.range,
        ParserRangeV0 {
            start: ParserPositionV0 {
                line: 1,
                character: 20,
            },
            end: ParserPositionV0 {
                line: 1,
                character: 29,
            },
        }
    );
    assert_eq!(
        diagnostic
            .create_custom_property
            .as_ref()
            .map(|action| action.new_text.as_str()),
        Some("\n\n:root {\n  --missing: ;\n}\n")
    );
    assert_eq!(
        diagnostic
            .create_custom_property
            .as_ref()
            .map(|action| action.range),
        Some(ParserRangeV0 {
            start: ParserPositionV0 {
                line: 1,
                character: 33,
            },
            end: ParserPositionV0 {
                line: 1,
                character: 33,
            },
        })
    );

    let summary = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/App.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    assert_eq!(summary.product, "omena-query.diagnostics-for-file");
    assert_eq!(summary.file_kind, "style");
    assert_eq!(summary.diagnostic_count, 1);
    assert_eq!(summary.diagnostics[0].code, "missingCustomProperty");
    assert_eq!(summary.diagnostics[0].severity, "warning");
    assert_eq!(
        summary.diagnostics[0].provenance.as_slice(),
        [
            "omena-parser.custom-property-facts",
            "omena-query.style-diagnostics",
            "omena-query-checker-orchestrator.product-diagnostic-gate",
            "omena-checker.rule-registry",
        ]
    );
    let linear_provenance = summary.diagnostics[0].linear_provenance();
    assert_eq!(
        linear_provenance.product,
        "omena-abstract-value.linear-provenance"
    );
    assert_eq!(
        linear_provenance.labels(),
        summary.diagnostics[0].provenance
    );
    assert_eq!(linear_provenance.term_count, 4);

    let serialized = serde_json::to_value(&summary.diagnostics[0])?;
    assert_eq!(
        serialized
            .pointer("/provenance/0")
            .and_then(|value| value.as_str()),
        Some("omena-parser.custom-property-facts")
    );
    assert!(
        serialized.get("linearProvenance").is_none(),
        "linear provenance remains a method-only strict-superset projection"
    );
    assert_eq!(
        serialized
            .pointer("/polynomialProvenance/product")
            .and_then(|value| value.as_str()),
        Some("omena-abstract-value.polynomial-provenance")
    );
    assert_eq!(
        serialized
            .pointer("/polynomialProvenance/claimLevel")
            .and_then(|value| value.as_str()),
        Some("fixtureWitnessPolynomialProjection")
    );
    assert_eq!(
        serialized.pointer("/polynomialProvenance/theoremClaimed"),
        Some(&serde_json::json!(false))
    );
    assert_eq!(
        serialized
            .pointer("/polynomialProvenance/projections")
            .and_then(|value| value.as_array())
            .map(Vec::len),
        Some(4)
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"missingCustomPropertyDiagnostics")
    );
    assert!(
        summary
            .ready_surfaces
            .contains(&"checkerProductDiagnosticGate")
    );
    Ok(())
}

#[test]
fn missing_custom_property_diagnostics_fail_closed_without_sealed_identity() {
    let candidate = crate::OmenaQueryStyleHoverCandidateV0 {
        kind: "customPropertyReference",
        name: omena_syntax::ident::AuthoredPropertyTextV0::new("--missing"),
        selector_key: None,
        property_key: None,
        range: ParserRangeV0 {
            start: ParserPositionV0 {
                line: 0,
                character: 0,
            },
            end: ParserPositionV0 {
                line: 0,
                character: 9,
            },
        },
        source: "malformedFixture",
        namespace: None,
    };

    assert!(
        crate::summarize_omena_query_missing_custom_property_diagnostics(
            "file:///workspace/src/Component.module.css",
            ":root {}",
            &[candidate],
        )
        .is_empty(),
        "a custom-property candidate without a sealed key must not fall back to authored identity",
    );
}

#[test]
fn statement_layer_order_controls_the_winner_and_dead_layer_anchor() {
    // Reversion witness: replace the semantic layer ordinal with declaration encounter order.
    let source = r#"
@layer overrides, base;
@layer base {
  .target { color: red; }
}
@layer overrides {
  .target { color: blue; }
}
"#;
    let outcomes = crate::summarize_omena_query_cascade_section_outcomes_from_source(source);
    let outcome = outcomes
        .iter()
        .filter(|outcome| {
            outcome.selector == ".target"
                && outcome.property.to_standard_key()
                    == omena_syntax::ident::PropertyNameV0::canonical_standard_key("color")
        })
        .collect::<Vec<_>>();
    // For normal declarations, the later declared layer `base` outranks `overrides`.
    assert_eq!(outcome.len(), 1);
    assert!(outcome.iter().all(|outcome| outcome.winning_value == "red"));

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///tmp/test.css",
        source,
        &[],
    );
    let dead_layer = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "deadCascadeLayer")
        .collect::<Vec<_>>();
    assert_eq!(dead_layer.len(), 1);
    let runtime_state = dead_layer[0]
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .expect("statement-order diagnostic should carry runtime state");
    assert_eq!(runtime_state.result_certainty(), "staticDefinite");
    assert!(
        dead_layer
            .iter()
            .all(|diagnostic| diagnostic.range.start.line == 6)
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "unspecifiedCascadeTie")
    );
}

#[test]
fn invalid_layer_block_declarations_do_not_participate_in_the_cascade() {
    let source = r#"
@layer a b { .target { color: red; } }
@layer real { .target { color: blue; } }
"#;
    let outcomes = crate::summarize_omena_query_cascade_section_outcomes_from_source(source);
    let color = outcomes
        .iter()
        .filter(|outcome| {
            outcome.selector == ".target"
                && outcome.property.to_standard_key()
                    == omena_syntax::ident::PropertyNameV0::canonical_standard_key("color")
        })
        .collect::<Vec<_>>();

    assert_eq!(color.len(), 1, "{outcomes:#?}");
    assert_eq!(color[0].winning_value, "blue");
}

#[test]
fn nested_layer_paths_do_not_collapse_into_a_source_order_tie() {
    // Reversion witness: replace canonical nested bindings with the local layer name.
    let source = r#"
@layer b {
  .target { color: blue; }
}
@layer a {
  @layer b {
    .target { color: purple; }
  }
}
"#;
    let outcomes = crate::summarize_omena_query_cascade_section_outcomes_from_source(source);
    let outcome = outcomes
        .iter()
        .filter(|outcome| {
            outcome.selector == ".target"
                && outcome.property.to_standard_key()
                    == omena_syntax::ident::PropertyNameV0::canonical_standard_key("color")
        })
        .collect::<Vec<_>>();
    // The nested `a.b` layer is a distinct later layer and therefore wins.
    assert_eq!(outcome.len(), 1);
    assert!(
        outcome
            .iter()
            .all(|outcome| outcome.winning_value == "purple")
    );

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///tmp/test.css",
        source,
        &[],
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "unspecifiedCascadeTie")
    );
    let runtime_state = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "deadCascadeLayer")
        .and_then(|diagnostic| diagnostic.cascade_narrowing.as_ref())
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .expect("nested-layer diagnostic should carry runtime state");
    assert_eq!(runtime_state.result_certainty(), "staticDefinite");
}

#[test]
fn important_statement_layer_order_is_reversed_on_both_cascade_planes() {
    // Reversion witness: normalize important layers without reversing their ordinal.
    assert_important_layer_order_is_reversed(
        r#"
@layer base, overrides;
@layer base { .target { color: red !important; } }
@layer overrides { .target { color: blue !important; } }
"#,
    );
}

#[test]
fn important_block_layer_order_is_reversed_on_both_cascade_planes() {
    // Reversion witness: normalize important layers without reversing their ordinal.
    assert_important_layer_order_is_reversed(
        r#"
@layer base { .target { color: red !important; } }
@layer overrides { .target { color: blue !important; } }
"#,
    );
}

fn assert_important_layer_order_is_reversed(source: &str) {
    let outcomes = crate::summarize_omena_query_cascade_section_outcomes_from_source(source);
    assert_eq!(outcomes.len(), 1);

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///tmp/important-layers.css",
        source,
        &[],
    );
    let diagnostic = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "deadCascadeLayer")
        .expect("important layered declarations should expose the losing layer");
    let runtime_state = diagnostic
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .expect("important layered diagnostic should carry runtime state");
    let runtime_winner = runtime_state.scenarios[0]
        .winner_value
        .as_deref()
        .expect("important layered runtime state should select a winner");
    assert_eq!(
        outcomes[0].winning_value, runtime_winner,
        "replica and runtime cascade planes must agree"
    );
    assert_eq!(outcomes[0].winning_value, "red");
    assert_eq!(runtime_state.result_certainty(), "staticDefinite");
    assert_eq!(
        diagnostic
            .cascade_confidence
            .as_ref()
            .map(|confidence| confidence.dominant_axis),
        Some("layerRank")
    );
}

#[test]
fn unlayered_normal_declaration_outranks_layered_normal_declaration() {
    // Reversion witness: normalize an unlayered normal declaration to rank zero.
    let source = r#"
.target { color: blue; }
@layer base { .target { color: red; } }
"#;
    let outcomes = crate::summarize_omena_query_cascade_section_outcomes_from_source(source);
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].winning_value, "blue");

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///tmp/unlayered-normal.css",
        source,
        &[],
    );
    let diagnostic = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "deadCascadeLayer")
        .expect("layered declaration should be reported as the losing layer");
    let runtime_state = diagnostic
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .expect("layered diagnostic should carry runtime state");
    assert_eq!(
        runtime_state.scenarios[0].winner_value.as_deref(),
        Some("blue")
    );
    assert_eq!(runtime_state.result_certainty(), "staticDefinite");
    assert_eq!(
        diagnostic
            .cascade_confidence
            .as_ref()
            .map(|confidence| confidence.dominant_axis),
        Some("layerRank")
    );
}

#[test]
fn ordinary_named_layer_order_remains_a_green_control() {
    let source = r#"
@layer base { .target { color: red; } }
@layer overrides { .target { color: blue; } }
"#;
    let outcomes = crate::summarize_omena_query_cascade_section_outcomes_from_source(source);
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].winning_value, "blue");

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///tmp/normal-layer-control.css",
        source,
        &[],
    );
    let runtime_state = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "deadCascadeLayer")
        .and_then(|diagnostic| diagnostic.cascade_narrowing.as_ref())
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .expect("normal-layer control should carry runtime state");
    assert_eq!(
        runtime_state.scenarios[0].winner_value.as_deref(),
        Some("blue")
    );
    assert_eq!(runtime_state.result_certainty(), "staticDefinite");
}

#[test]
fn incomplete_layer_topology_is_typed_and_never_static_definite() {
    assert_incomplete_layer_topology(
        r#"
@layer stable { .target { color: red; } }
@layer { .target { color: blue; } }
"#,
    );
}

#[test]
fn anonymous_only_layer_topology_is_never_static_definite() {
    for source in [
        r#"
@layer { .target { color: red; } }
.target { color: blue; }
"#,
        r#"
@layer { .target { color: red !important; } }
.target { color: blue !important; }
"#,
    ] {
        assert_incomplete_layer_topology(source);
    }
}

fn assert_incomplete_layer_topology(source: &str) {
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///tmp/incomplete-layers.css",
        source,
        &[],
    );

    assert!(diagnostics.diagnostics.iter().all(|diagnostic| !matches!(
        diagnostic.code,
        "deadCascadeLayer" | "unspecifiedCascadeTie"
    )));
    let diagnostic = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .expect("conservative unlayered evaluation should retain actionable diagnostics");
    let runtime_state = diagnostic
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .expect("incomplete topology should be disclosed with the runtime result");
    assert_eq!(runtime_state.confidence_tier, "staticDefinite");
    assert_eq!(runtime_state.result_certainty(), "staticIndeterminate");
    assert_eq!(
        runtime_state
            .cascade_layer_topology_incomplete()
            .map(|reason| reason.unresolved_count),
        Some(1)
    );
}

#[test]
fn workspace_style_diagnostics_include_sass_module_identity_conflicts() {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/tokens.scss".to_string(),
            style_source: "$brand: blue !default;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/theme.scss".to_string(),
            style_source:
                r#"@forward "./tokens" with ($brand: red); @forward "./tokens" with ($brand: blue);"#
                    .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./theme" as theme;"#.to_string(),
        },
    ];

    let summary =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Ignored,
            &[],
            &crate::OmenaQueryStyleResolutionInputsV0::default(),
        )
        .expect("workspace diagnostics should read target style");

    assert!(
        summary
            .ready_surfaces
            .contains(&"sassModuleResolutionIdentityDiagnostics")
    );
    assert!(
        summary.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "sassModuleConfigurationConflict"
                && diagnostic.severity == "error"
                && diagnostic.message.contains("/tmp/tokens.scss")
                && diagnostic.message.contains("brand=3:red")
                && diagnostic.message.contains("brand=4:blue")
                && diagnostic
                    .provenance
                    .contains(&"omena-query.style-diagnostics")
        }),
        "workspace diagnostics must surface query-owned Sass module identity conflicts: {summary:?}"
    );
}

#[test]
fn style_diagnostics_for_file_include_cascade_aware_lints() -> Result<(), &'static str> {
    let source = r#"
@layer base {
  .btn { color: red; }
  .dead { border-color: red; }
}
@layer overrides {
  .btn { color: blue; }
  .dead { border-color: blue; }
}
:root {
  --cycle-a: var(--cycle-b);
  --cycle-b: var(--cycle-a);
  --cycle-user: var(--cycle-a);
  --bad: var(--missing);
}
.card { color: var(--bad); }
.tie { color: red; color: green; }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    assert_eq!(diagnostics.product, "omena-query.diagnostics-for-file");
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"cascadeAwareDiagnostics")
    );
    assert_eq!(
        diagnostics
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "guaranteedInvalidCustomProperty")
            .count(),
        4
    );
    let guaranteed_invalid_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "guaranteedInvalidCustomProperty")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert!(guaranteed_invalid_messages.iter().any(|message| {
        message.contains("'--cycle-a'") && message.contains("cyclic custom-property")
    }));
    assert!(guaranteed_invalid_messages.iter().any(|message| {
        message.contains("'--cycle-user'")
            && message.contains("guaranteed-invalid custom property without a fallback")
    }));
    let missing_message = guaranteed_invalid_messages
        .iter()
        .find(|message| message.contains("'--bad'"))
        .ok_or("missing-reference guaranteed-invalid diagnostic")?;
    assert!(missing_message.contains("missing custom property without a fallback"));
    assert!(!missing_message.contains("cyclic"));
    let diagnostic_codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(diagnostic_codes.contains("unreachableDeclaration"));
    assert!(diagnostic_codes.contains("deadCascadeLayer"));
    assert!(diagnostic_codes.contains("iacvtProne"));
    assert!(diagnostic_codes.contains("circularVar"));
    assert!(diagnostic_codes.contains("unspecifiedCascadeTie"));
    assert_eq!(
        diagnostics
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
            .ok_or("unreachable declaration diagnostic")?
            .tags
            .as_slice(),
        &[1]
    );
    assert_eq!(
        diagnostics
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
            .ok_or("unreachable declaration diagnostic")?
            .severity,
        "hint"
    );
    let unreachable = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .ok_or("unreachable declaration diagnostic")?;
    let narrowing = unreachable
        .cascade_narrowing
        .as_ref()
        .ok_or("cascade narrowing evidence")?;
    assert_eq!(narrowing.product, "omena-query.cascade-narrowing-evidence");
    assert_eq!(narrowing.selector, ".btn");
    assert_eq!(narrowing.selector_class_names, vec!["btn".to_string()]);
    assert_eq!(rendered_authored(&narrowing.property_name), "color");
    assert_eq!(
        rendered_authored(&narrowing.property_value_narrowing.property_name),
        "color"
    );
    assert_eq!(narrowing.property_value_narrowing.candidate_count, 2);
    assert_eq!(
        narrowing.property_value_narrowing.matched_candidate_count,
        1
    );
    assert_eq!(
        narrowing.property_value_narrowing.requested_layer_scope,
        "exactLayer"
    );
    assert_eq!(
        narrowing.property_value_narrowing.product,
        "omena-abstract-value.property-value-narrowing"
    );
    assert_eq!(
        narrowing.element_class_iteration.product,
        "omena-abstract-value.reduced-product-iteration"
    );
    let confidence = unreachable
        .cascade_confidence
        .as_ref()
        .ok_or("cascade confidence evidence")?;
    assert_eq!(confidence.product, "omena-query.cascade-confidence");
    assert_eq!(confidence.feature_gate, "cascade-confidence-v0");
    assert_eq!(confidence.claim_level, "fixtureWitnessResearchHint");
    assert!(!confidence.theorem_claimed);
    assert!(!confidence.public_safety_claim_ready);
    assert_eq!(
        confidence.calibration_stage,
        "fixtureWitnessTierWeightSigmoidV0"
    );
    assert_eq!(confidence.margin_product, "omena-cascade.margin");
    assert!(confidence.confidence_score_basis_points > 5_000);
    assert!(confidence.challenger_declaration_id.is_some());
    assert_eq!(
        narrowing
            .runtime_state
            .as_ref()
            .ok_or("runtime state scenario evidence")?
            .static_boundary
            .boundary_kind,
        "staticValueAssumingNoRuntimeOverride"
    );
    assert!(
        unreachable
            .provenance
            .contains(&"omena-query.cascade-narrowing")
    );
    assert!(
        unreachable
            .provenance
            .contains(&"omena-abstract-value.property-value-narrowing")
    );
    assert!(
        unreachable
            .provenance
            .contains(&"omena-abstract-value.reduced-product-iteration")
    );
    assert!(unreachable.provenance.contains(&"omena-cascade.margin"));
    assert!(
        unreachable
            .provenance
            .contains(&"omena-query.cascade-confidence")
    );
    assert_eq!(
        diagnostics
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "deadCascadeLayer")
            .ok_or("dead cascade layer diagnostic")?
            .tags
            .as_slice(),
        &[1]
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "iacvtProne")
            .ok_or("iacvt diagnostic")?
            .tags
            .is_empty()
    );
    Ok(())
}

#[test]
fn cascade_narrowing_evidence_identity_uses_sealed_property_keys() -> Result<(), &'static str> {
    let source = r#"
@layer base { .btn { color: red; } }
@layer overrides { .btn { color: blue; } }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let plain: crate::OmenaQueryCascadeNarrowingEvidenceV0 = diagnostics
        .diagnostics
        .iter()
        .find_map(|diagnostic| diagnostic.cascade_narrowing.clone())
        .ok_or("cascade narrowing evidence")?;
    let mut escaped = plain.clone();
    escaped.property_name = omena_syntax::ident::AuthoredPropertyTextV0::new(r"C\4f LOR");
    assert_eq!(plain, escaped);

    escaped.property_name = omena_syntax::ident::AuthoredPropertyTextV0::new("background");
    escaped.property_key = escaped.property_name.to_property_name().canonical_key();
    assert_ne!(plain, escaped);
    Ok(())
}

#[test]
fn registered_property_type_mismatch_surfaces_as_product_diagnostic() -> Result<(), &'static str> {
    let source = r#"@property --gap { syntax: '<length>'; inherits: false; initial-value: 8px; }
@property --mode { syntax: '*'; inherits: false; }
.bad { --gap: red; }
.good { --gap: 16px; }
.dynamic { --gap: var(--runtime-gap); }
.plain { --unregistered: red; }
.mode { --mode: red; }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let registered_property_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "registeredPropertyTypeMismatch")
        .collect::<Vec<_>>();

    assert_eq!(registered_property_diagnostics.len(), 1);
    let diagnostic = registered_property_diagnostics[0];
    assert_eq!(diagnostic.severity, "warning");
    assert!(diagnostic.tags.is_empty());
    assert_eq!(diagnostic.range.start.line, 2);
    assert_eq!(diagnostic.range.end.line, 2);
    assert!(
        diagnostic
            .message
            .contains("does not match its same-file @property syntax registration")
    );
    Ok(())
}

#[test]
fn invalid_property_value_surfaces_as_product_diagnostic() -> Result<(), &'static str> {
    let source = r#".bad { box-sizing: inline-box; }
.good { box-sizing: border-box; }
.global { box-sizing: inherit; }
.dynamic { box-sizing: var(--mode); }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let invalid_value_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "invalidPropertyValue")
        .collect::<Vec<_>>();

    assert_eq!(invalid_value_diagnostics.len(), 1);
    let diagnostic = invalid_value_diagnostics[0];
    assert_eq!(diagnostic.severity, "warning");
    assert!(diagnostic.tags.is_empty());
    assert_eq!(diagnostic.range.start.line, 0);
    assert!(
        diagnostic
            .message
            .contains("does not match the pinned property grammar")
    );
    Ok(())
}

#[test]
fn closed_token_kind_mismatch_emits_a_definite_product_diagnostic() -> Result<(), &'static str> {
    let source = r#".good { margin: -10px; }
.bad { margin: -10px totally-bogus; }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let invalid_value_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "invalidPropertyValue")
        .collect::<Vec<_>>();

    assert_eq!(invalid_value_diagnostics.len(), 1);
    assert_eq!(invalid_value_diagnostics[0].range.start.line, 1);
    Ok(())
}

#[test]
fn paint_context_keywords_do_not_emit_invalid_property_value_diagnostics()
-> Result<(), &'static str> {
    let source = r#".paint {
  fill: context-fill;
  stroke: context-stroke;
}
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.svg.css", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.svg.css",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "invalidPropertyValue"),
        "spec-valid paint context keywords must not produce invalidPropertyValue: {:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

#[test]
fn oracle_accepted_matcher_gaps_remain_non_definite_on_the_query_surface()
-> Result<(), &'static str> {
    let source = r#".compatibility {
  content: open-quote;
  outline: 4px auto -webkit-focus-ring-color;
}
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.css", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.css",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "invalidPropertyValue"),
        "oracle-accepted or vendor matcher gaps must stay non-definite: {:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

#[test]
fn workspace_cascade_diagnostics_join_runtime_state_scenarios_and_inline_overrides()
-> Result<(), &'static str> {
    let target_style_path = "file:///workspace/src/App.module.scss";
    let style_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: r#"
.btn { color: red; }
@media (hover: hover) {
  .btn:hover {
    color: blue;
    color: green;
  }
}
@supports not (display: grid) {
  .btn { color: orange; }
}
"#
        .to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "file:///workspace/src/App.tsx".to_string(),
        source_source: r#"import styles from "./App.module.scss";
export function App() {
  return <button className={styles.btn} style={{ color: "rebeccapurple" }} />;
}"#
        .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let unreachable = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .ok_or("unreachable declaration diagnostic")?;
    let runtime_state = unreachable
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;

    assert_eq!(
        runtime_state.product,
        "omena-query.runtime-state-scenario-evidence"
    );
    assert_eq!(runtime_state.selector_class_names, vec!["btn".to_string()]);
    assert_eq!(rendered_authored(&runtime_state.property_name), "color");
    assert_eq!(
        runtime_state.scenario_join_kind,
        "fixtureWitnessedScenarioJoin"
    );
    assert_eq!(runtime_state.confidence_tier, "conditionalDefinite");
    assert_eq!(
        runtime_state.confidence_tier_within_modeled_environment,
        "conditionalDefiniteWithinModeledEnvironment"
    );
    assert_eq!(runtime_state.result_certainty(), "conditionalIndeterminate");
    assert_eq!(
        runtime_state.result_certainty_within_modeled_environment(),
        "conditionalIndeterminateWithinModeledEnvironment"
    );
    let serialized_runtime_state =
        serde_json::to_value(runtime_state).map_err(|_| "serialize runtime state")?;
    assert_eq!(
        serialized_runtime_state["confidenceTier"],
        "conditionalDefinite"
    );
    assert_eq!(
        serialized_runtime_state["confidenceTierWithinModeledEnvironment"],
        "conditionalDefiniteWithinModeledEnvironment"
    );
    assert_eq!(
        serialized_runtime_state["resultCertainty"],
        "conditionalIndeterminate"
    );
    assert_eq!(
        serialized_runtime_state["resultCertaintyWithinModeledEnvironment"],
        "conditionalIndeterminateWithinModeledEnvironment"
    );
    assert_eq!(
        serialized_runtime_state
            .as_object()
            .ok_or("runtime state object")?
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec![
            "schemaVersion",
            "product",
            "selector",
            "selectorClassNames",
            "propertyName",
            "scenarioJoinKind",
            "confidenceTier",
            "confidenceTierWithinModeledEnvironment",
            "resultCertainty",
            "resultCertaintyWithinModeledEnvironment",
            "staticBoundary",
            "driverSummaries",
            "scenarios",
            "staticConditionPruning",
            "inlineStyleOverrides",
        ]
    );
    assert!(
        runtime_state
            .driver_summaries
            .iter()
            .any(|driver| driver.driver == "pseudoStateScenarioSweep"
                && driver.status == "fixtureWitnessed")
    );
    assert!(
        runtime_state
            .driver_summaries
            .iter()
            .any(|driver| driver.driver == "mediaEnvironmentScenarioSweep"
                && driver.status == "fixtureWitnessed")
    );
    assert!(
        runtime_state
            .driver_summaries
            .iter()
            .any(|driver| driver.driver == "inlineStyleCascadeJoin"
                && driver.status == "sourceFactsJoined"
                && driver.scenario_count == 1)
    );
    assert!(runtime_state.scenarios.iter().any(|scenario| {
        scenario.pseudo_state.as_deref() == Some("hover")
            && scenario
                .condition_context
                .iter()
                .any(|condition| condition.contains("@media"))
            && scenario.winner_value.as_deref() == Some("green")
    }));
    assert_eq!(runtime_state.inline_style_overrides.len(), 1);
    assert_eq!(
        runtime_state.inline_style_overrides[0].cascade_tier,
        "authorInlineStyle"
    );
    assert_eq!(
        rendered_authored(&runtime_state.inline_style_overrides[0].property_name),
        "color"
    );
    assert_eq!(
        runtime_state.inline_style_overrides[0].value.as_deref(),
        Some("\"rebeccapurple\"")
    );
    assert!(runtime_state.scenarios.iter().any(|scenario| {
        scenario.scenario_kind == "inlineStyleOverride"
            && scenario
                .winner_declaration_id
                .as_deref()
                .is_some_and(|id| id.starts_with("inline-style:"))
            && scenario.winner_value.as_deref() == Some("\"rebeccapurple\"")
    }));
    assert!(
        runtime_state
            .static_boundary
            .static_value_assuming_no_runtime_override
    );
    assert!(!runtime_state.static_boundary.tracks_class_list_mutation);
    Ok(())
}

#[test]
fn workspace_inline_override_joins_the_author_cascade_before_selecting_a_winner()
-> Result<(), &'static str> {
    let target_style_path = "file:///workspace/src/App.module.css";
    let style_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: ".btn { color: black; color: red !important; }".to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "file:///workspace/src/App.tsx".to_string(),
        source_source: r#"import styles from "./App.module.css";
export function App() {
  return <button className={styles.btn} style={{ color: "blue" }} />;
}"#
        .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let runtime_state = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .and_then(|diagnostic| diagnostic.cascade_narrowing.as_ref())
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;
    let inline_scenario = runtime_state
        .scenarios
        .iter()
        .find(|scenario| scenario.scenario_kind == "inlineStyleOverride")
        .ok_or("joined inline scenario")?;

    assert_eq!(runtime_state.result_certainty(), "conditionalDefinite");
    assert_eq!(inline_scenario.winner_value.as_deref(), Some("red"));
    assert!(
        inline_scenario
            .declaration_ids
            .iter()
            .any(|id| id.starts_with("inline-style:"))
    );
    assert!(
        inline_scenario
            .declaration_ids
            .iter()
            .any(|id| id.starts_with("decl-"))
    );
    Ok(())
}

#[test]
fn workspace_inline_important_suffix_fact_stays_observational() -> Result<(), &'static str> {
    let target_style_path = "file:///workspace/src/App.module.css";
    let style_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: ".btn { color: black; color: red; }".to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "file:///workspace/src/App.tsx".to_string(),
        source_source: r#"import styles from "./App.module.css";
export function App() {
  return <button className={styles.btn} style={{ color: "blue !important" }} />;
}"#
        .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let runtime_state = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .and_then(|diagnostic| diagnostic.cascade_narrowing.as_ref())
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;
    let inline_scenario = runtime_state
        .scenarios
        .iter()
        .find(|scenario| scenario.scenario_kind == "inlineStyleOverride")
        .ok_or("joined inline scenario")?;

    assert_eq!(inline_scenario.winner_value.as_deref(), Some("red"));
    assert!(
        inline_scenario
            .winner_declaration_id
            .as_deref()
            .is_some_and(|id| id.starts_with("decl-"))
    );
    assert!(
        inline_scenario
            .declaration_ids
            .iter()
            .all(|id| !id.starts_with("inline-style:"))
    );
    assert_eq!(runtime_state.inline_style_overrides.len(), 1);
    assert!(runtime_state.inline_style_overrides[0].important_suffix_present());
    Ok(())
}

#[test]
fn runtime_state_payload_preserves_unknown_complex_selector_activation() -> Result<(), &'static str>
{
    let runtime_state = runtime_state_payload_for_unreachable_declaration(
        ".b { color: blue; color: navy; }\n.a:hover .b { color: red; }",
    )?;

    assert_eq!(runtime_state["confidenceTier"], "staticDefinite");
    assert_eq!(runtime_state["resultCertainty"], "staticUnknown");
    assert_eq!(
        runtime_state["resultCertaintyWithinModeledEnvironment"],
        "staticUnknownWithinModeledEnvironment"
    );
    let scenarios = runtime_state["scenarios"]
        .as_array()
        .ok_or("runtime state scenarios")?;
    let unknown_scenario = scenarios
        .iter()
        .find(|scenario| {
            scenario["unknownActivationDeclarationIds"]
                .as_array()
                .is_some_and(|ids| !ids.is_empty())
        })
        .ok_or("Unknown activation scenario")?;
    let unknown_ids = unknown_scenario["unknownActivationDeclarationIds"]
        .as_array()
        .ok_or("Unknown activation declaration IDs")?;
    let declaration_ids = unknown_scenario["declarationIds"]
        .as_array()
        .ok_or("scenario declaration IDs")?;
    assert!(
        unknown_ids
            .iter()
            .all(|unknown_id| declaration_ids.contains(unknown_id)),
        "Unknown activations must remain members of the scenario universe: {runtime_state}"
    );
    assert!(
        declaration_ids
            .iter()
            .all(|declaration_id| !declaration_id.as_str().is_some_and(|id| id.contains('\0'))),
        "internal activation markers must not cross the JSON boundary: {runtime_state}"
    );
    assert_eq!(
        unknown_scenario
            .as_object()
            .ok_or("Unknown activation scenario object")?
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec![
            "scenarioKind",
            "conditionContext",
            "declarationIds",
            "unknownActivationDeclarationIds",
            "propertyValueNarrowing",
        ],
        "Unknown activation schema names and order must remain exact"
    );
    assert!(
        scenarios
            .iter()
            .all(|scenario| scenario["winnerValue"] != "navy"),
        "Unknown activation must forbid the previous definite winner: {runtime_state}"
    );
    Ok(())
}

#[test]
fn runtime_state_payload_separates_static_result_certainty() -> Result<(), &'static str> {
    let runtime_state = runtime_state_payload_for_unreachable_declaration(
        ":is(.target, :unknown(.fallback)) { color: red; color: blue; }",
    )?;

    assert_eq!(runtime_state["confidenceTier"], "staticDefinite");
    assert_eq!(runtime_state["resultCertainty"], "staticIndeterminate");
    assert_eq!(
        runtime_state["resultCertaintyWithinModeledEnvironment"],
        "staticIndeterminateWithinModeledEnvironment"
    );
    let scenarios = runtime_state["scenarios"]
        .as_array()
        .ok_or("runtime state scenarios")?;
    assert!(
        scenarios
            .iter()
            .all(|scenario| scenario["winnerDeclarationId"].is_null()),
        "inexact specificity must not claim a winner: {runtime_state}"
    );
    assert!(
        scenarios
            .iter()
            .all(|scenario| scenario.get("unknownActivationDeclarationIds").is_none()),
        "parse-successful inexact specificity is Indeterminate, not Unknown: {runtime_state}"
    );
    Ok(())
}

fn runtime_state_payload_for_unreachable_declaration(
    source: &str,
) -> Result<serde_json::Value, &'static str> {
    let target_style_path = "file:///workspace/src/RuntimeState.module.scss";
    let style_sources = [OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: source.to_string(),
    }];
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let runtime_state = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .and_then(|diagnostic| diagnostic.cascade_narrowing.as_ref())
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;

    serde_json::to_value(runtime_state).map_err(|_| "serialize runtime state")
}

#[test]
fn runtime_state_prunes_statically_false_supports_contexts() -> Result<(), &'static str> {
    let target_style_path = "file:///workspace/src/App.module.scss";
    let style_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: r#"
.button { color: red; color: maroon; }
@supports (display: grid) { .button { color: green; } }
@supports not (display: grid) { .button { color: blue; } }
@supports font-tech(unknown-thing) { .button { color: teal; } }
"#
        .to_string(),
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let unreachable = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .ok_or("unreachable declaration diagnostic")?;
    let runtime_state = unreachable
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;

    assert!(
        !runtime_state
            .scenarios
            .iter()
            .any(|scenario| scenario.condition_context
                == vec!["@supports not (display: grid)".to_string()]),
        "statically false @supports context must be pruned: {:?}",
        runtime_state.scenarios
    );
    assert!(runtime_state.scenarios.iter().any(
        |scenario| scenario.condition_context == vec!["@supports (display: grid)".to_string()]
    ));
    assert!(
        runtime_state
            .scenarios
            .iter()
            .any(|scenario| scenario.condition_context
                == vec!["@supports font-tech(unknown-thing)".to_string()])
    );
    assert_eq!(runtime_state.static_condition_pruning.len(), 1);
    let pruning = &runtime_state.static_condition_pruning[0];
    assert_eq!(
        pruning.condition_context,
        vec!["@supports not (display: grid)".to_string()]
    );
    assert_eq!(pruning.assumption, "modernBrowser");
    assert_eq!(pruning.verdict, "AlwaysFalse");
    assert!(pruning.pruned);
    assert!(!pruning.anchor_context);
    assert!(runtime_state.driver_summaries.iter().any(|driver| {
        driver.driver == "mediaEnvironmentScenarioSweep" && driver.scenario_count == 2
    }));
    assert!(runtime_state.driver_summaries.iter().any(|driver| {
        driver.driver == "pseudoStateScenarioSweep" && driver.scenario_count == 0
    }));
    Ok(())
}

#[test]
fn runtime_state_preserves_statically_false_anchor_context() -> Result<(), &'static str> {
    let target_style_path = "file:///workspace/src/App.module.scss";
    let style_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: r#"
@supports not (display: grid) { .button { color: red; color: maroon; } }
@supports (display: grid) { .button { color: green; } }
@supports font-tech(unknown-thing) { .button { color: teal; } }
"#
        .to_string(),
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let unreachable = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .ok_or("unreachable declaration diagnostic")?;
    let runtime_state = unreachable
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;

    assert!(
        runtime_state
            .scenarios
            .iter()
            .any(|scenario| scenario.condition_context
                == vec!["@supports not (display: grid)".to_string()])
    );
    assert_eq!(runtime_state.static_condition_pruning.len(), 1);
    let pruning = &runtime_state.static_condition_pruning[0];
    assert_eq!(
        pruning.condition_context,
        vec!["@supports not (display: grid)".to_string()]
    );
    assert_eq!(pruning.verdict, "AlwaysFalse");
    assert!(!pruning.pruned);
    assert!(pruning.anchor_context);
    assert!(runtime_state.driver_summaries.iter().any(|driver| {
        driver.driver == "mediaEnvironmentScenarioSweep" && driver.scenario_count == 3
    }));
    Ok(())
}

#[test]
fn workspace_runtime_state_uses_selector_co_match_for_superset_classes() -> Result<(), &'static str>
{
    let target_style_path = "file:///workspace/src/App.module.scss";
    let style_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: target_style_path.to_string(),
        style_source: r#"
.btn {
  color: red;
  color: maroon;
}
.btn.active {
  color: blue;
}
"#
        .to_string(),
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        target_style_path,
        style_sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let unreachable = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unreachableDeclaration")
        .ok_or("unreachable declaration diagnostic")?;
    let runtime_state = unreachable
        .cascade_narrowing
        .as_ref()
        .and_then(|narrowing| narrowing.runtime_state.as_ref())
        .ok_or("runtime state scenario evidence")?;

    assert!(
        runtime_state.scenarios.iter().any(|scenario| {
            scenario.winner_value.as_deref() == Some("blue")
                && scenario.declaration_ids.iter().any(|id| id == "decl-2")
        }),
        "runtime-state scenarios must include the .btn.active candidate for the .btn anchor: {:?}",
        runtime_state.scenarios
    );
    Ok(())
}

#[test]
fn cascade_aware_lints_do_not_compare_across_conditional_contexts() -> Result<(), &'static str> {
    let source = r#"
.btn { color: red; }
@media (min-width: 40rem) {
  .btn { color: blue; }
}
@supports (display: grid) {
  .btn { color: green; }
}
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let diagnostic_codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<std::collections::BTreeSet<_>>();

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"cascadeAwareDiagnostics")
    );
    assert!(!diagnostic_codes.contains("unreachableDeclaration"));
    assert!(!diagnostic_codes.contains("unspecifiedCascadeTie"));
    Ok(())
}

#[test]
fn cascade_aware_lints_do_not_compare_nested_ampersand_across_parent_contexts()
-> Result<(), &'static str> {
    let source = r#"
.article {
  &.box {
    &.fill { padding: 1px 5px; }
  }
  &.capsule {
    &.fill { padding: 1px 6px; }
  }
}
"#;
    let diagnostic_codes = cascade_diagnostic_code_set(source)?;

    assert!(!diagnostic_codes.contains("unreachableDeclaration"));
    assert!(!diagnostic_codes.contains("unspecifiedCascadeTie"));
    Ok(())
}

#[test]
fn cascade_aware_lints_still_compare_duplicate_declarations_inside_same_nested_context()
-> Result<(), &'static str> {
    let source = r#"
.article {
  &.box {
    &.fill {
      padding: 1px 5px;
      padding: 1px 6px;
    }
  }
}
"#;
    let diagnostic_codes = cascade_diagnostic_code_set(source)?;

    assert!(diagnostic_codes.contains("unreachableDeclaration"));
    assert!(diagnostic_codes.contains("unspecifiedCascadeTie"));
    Ok(())
}

#[test]
fn cascade_aware_lints_do_not_flag_resassigned_sass_variable_as_cascade_tie()
-> Result<(), &'static str> {
    // RFC-0007-K (#51): re-binding a Sass `$`-variable inside a rule is a
    // compile-time binding (dart-sass rc=0, `.a { margin: 16px; }`). It must not
    // be misreported as a duplicate CSS declaration / cascade tie.
    let source = r#"
.a {
  $gap: 8px;
  $gap: 16px;
  margin: $gap;
}
"#;
    let diagnostic_codes = cascade_diagnostic_code_set(source)?;

    assert!(!diagnostic_codes.contains("unreachableDeclaration"));
    assert!(!diagnostic_codes.contains("unspecifiedCascadeTie"));
    Ok(())
}

#[test]
fn cascade_aware_lints_still_flag_real_tie_when_rule_also_rebinds_sass_variable()
-> Result<(), &'static str> {
    // Over-correction guard for #51: dropping the `$`-var assignment must not
    // suppress a genuine same-selector/same-property CSS duplicate that sits in
    // the same rule.
    let source = r#"
.a {
  $gap: 8px;
  $gap: 16px;
  color: red;
  color: green;
}
"#;
    let diagnostic_codes = cascade_diagnostic_code_set(source)?;

    assert!(diagnostic_codes.contains("unreachableDeclaration"));
    assert!(diagnostic_codes.contains("unspecifiedCascadeTie"));
    Ok(())
}

#[test]
fn cascade_aware_lints_carry_variational_designer_intent_evidence() -> Result<(), &'static str> {
    let source = r#"
.button--primary {
  color: red;
  color: blue;
}
.u-color-red {
  color: red;
  color: blue;
}
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.css", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.css",
        source,
        candidates.candidates.as_slice(),
    );
    let designer_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "designerIntentInconsistency")
        .collect::<Vec<_>>();

    assert_eq!(designer_diagnostics.len(), 1);
    assert_eq!(designer_diagnostics[0].severity, "hint");
    assert!(
        designer_diagnostics[0]
            .provenance
            .contains(&"omena-variational.designer-intent-posterior")
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "unspecifiedCascadeTie")
    );
    Ok(())
}

#[test]
fn cascade_aware_lints_carry_multiscale_complexity_heuristic_coupling_spectrum_evidence()
-> Result<(), &'static str> {
    // Divergent stylesheet: the custom-property reference graph has a cycle
    // (--a -> --b -> --a), so the extracted coupling space grows its k_cycle
    // coordinate between the before/after RG step. The real
    // estimate_coupling_jacobian_spectrum_v0 linearization drives the spectral
    // radius above one and the multiscale-complexity-heuristic theory gate fires.
    //
    // WP7-b (#38): the multiscale-complexity-heuristic hint is an opt-in deep-analysis diagnostic and is
    // deduplicated against the product `circularVar` warning. On the DEFAULT
    // surface the hint is off entirely; with deep-analysis ON it is folded into
    // the `circularVar` diagnostic's provenance instead of triple-firing.
    let divergent = r#"
:root {
  --a: var(--b);
  --b: var(--a);
}
"#;
    let divergent_candidates =
        crate::summarize_omena_query_style_hover_candidates("Tokens.module.css", divergent)
            .ok_or("divergent candidates")?;

    // Default surface: the multiscale-complexity-heuristic theory hint must NOT appear.
    let default_diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Tokens.module.css",
        divergent,
        divergent_candidates.candidates.as_slice(),
    );
    assert!(
        default_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| {
                diagnostic.code
                    != crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
            }),
        "multiscale-complexity-heuristic hint must be off on the default surface"
    );

    // Deep-analysis surface: the hint is deduplicated into `circularVar`, so no
    // standalone compatibility diagnostic surfaces, but its provenance
    // is folded into the surviving `circularVar` warning.
    let deep_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Tokens.module.css",
            divergent,
            divergent_candidates.candidates.as_slice(),
            true,
        );
    assert!(
        deep_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| {
                diagnostic.code
                    != crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
            }),
        "multiscale-complexity-heuristic hint must be deduplicated against circularVar under deep analysis"
    );
    let circular_var = deep_diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "circularVar")
        .ok_or("circularVar must still fire on a real var cycle")?;
    assert!(
        circular_var
            .provenance
            .contains(&"omena-rg-flow.coupling-jacobian-spectrum"),
        "multiscale-complexity-heuristic coupling-spectrum provenance should be folded into circularVar: {:?}",
        circular_var.provenance
    );
    assert!(
        circular_var.provenance.contains(
            &crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_PROVENANCE_V0[0],
        ),
        "multiscale-complexity-heuristic gate provenance should be folded into circularVar: {:?}",
        circular_var.provenance
    );

    // Settled stylesheet: same number of custom properties and the same
    // var-reference fan-out, but acyclic (--a -> --b, --b literal). The coupling
    // space is identical before/after, the spectral radius is zero, and the gate
    // surfaces nothing even under deep analysis. If the spectrum were replaced by
    // a constant the divergent case would still emit but so would this one.
    let settled = r#"
:root {
  --a: var(--b);
  --b: 4px;
}
"#;
    let settled_candidates =
        crate::summarize_omena_query_style_hover_candidates("Tokens.module.css", settled)
            .ok_or("settled candidates")?;
    let settled_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Tokens.module.css",
            settled,
            settled_candidates.candidates.as_slice(),
            true,
        );
    assert!(settled_diagnostics.diagnostics.iter().all(|diagnostic| {
        diagnostic.code
            != crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
    }));
    Ok(())
}

#[test]
fn cascade_aware_lints_surface_standalone_multiscale_complexity_heuristic_for_acyclic_high_gain_hub()
 {
    let high_gain = r#"
:root {
  --seed: 1px;
  --a: var(--seed);
  --b: var(--seed);
  --c: var(--seed);
  --d: var(--seed);
}
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Tokens.module.css", high_gain)
            .expect("high-gain candidates");

    let default_diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Tokens.module.css",
        high_gain,
        candidates.candidates.as_slice(),
    );
    assert!(
        default_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| {
                diagnostic.code
                    != crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
            }),
        "multiscale-complexity-heuristic hint must stay off on the default surface"
    );

    let deep_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Tokens.module.css",
            high_gain,
            candidates.candidates.as_slice(),
            true,
        );
    let multiscale_complexity_heuristic = deep_diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code
                == crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
        })
        .expect("acyclic high-gain hub should surface a standalone multiscale-complexity-heuristic hint");
    assert!(
        deep_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "circularVar"),
        "standalone multiscale-complexity-heuristic hint must not depend on circularVar"
    );
    assert!(
        multiscale_complexity_heuristic
            .provenance
            .contains(&"omena-rg-flow.coupling-jacobian-spectrum"),
        "multiscale-complexity-heuristic coupling-spectrum provenance should be carried: {:?}",
        multiscale_complexity_heuristic.provenance
    );
    assert!(
        multiscale_complexity_heuristic
            .message
            .contains("opt-in deep-analysis hint"),
        "multiscale-complexity-heuristic product message must name the opt-in surface: {}",
        multiscale_complexity_heuristic.message
    );
    assert!(
        multiscale_complexity_heuristic
            .message
            .contains("not a default product decision mechanism"),
        "multiscale-complexity-heuristic product message must not overclaim default decision status: {}",
        multiscale_complexity_heuristic.message
    );
}

#[test]
fn cascade_aware_lints_carry_categorical_functor_evidence() -> Result<(), &'static str> {
    // Cyclic custom-property ranking: --a -> --b -> --a. The least-fixed-point
    // ranking colimit cannot converge, so the cascade-ranking primitive is
    // forced to play a second, conflicting categorical role. The functor object
    // mapping becomes many-valued (one primitive -> two role objects), the real
    // apply_cascade_role_mapping_functor_v0 verdict rejects the mapping, and the
    // categorical theory gate fires.
    //
    // WP7-b (#38): the categorical hint is an opt-in deep-analysis diagnostic and
    // is deduplicated against the product `circularVar` warning — off entirely on
    // the default surface, folded into `circularVar`'s provenance with deep
    // analysis ON.
    let cyclic = r#"
:root {
  --a: var(--b);
  --b: var(--a);
}
.alert {
  color: var(--a);
}
"#;
    let cyclic_candidates =
        crate::summarize_omena_query_style_hover_candidates("Alert.module.css", cyclic)
            .ok_or("cyclic candidates")?;

    // Default surface: the categorical theory hint must NOT appear.
    let default_diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Alert.module.css",
        cyclic,
        cyclic_candidates.candidates.as_slice(),
    );
    assert!(
        default_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "categoricalCascadeEvidenceInconsistency"),
        "categorical hint must be off on the default surface"
    );

    // Deep-analysis surface: deduplicated into `circularVar`'s provenance.
    let deep_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Alert.module.css",
            cyclic,
            cyclic_candidates.candidates.as_slice(),
            true,
        );
    assert!(
        deep_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "categoricalCascadeEvidenceInconsistency"),
        "categorical hint must be deduplicated against circularVar under deep analysis"
    );
    let circular_var = deep_diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "circularVar")
        .ok_or("circularVar must still fire on a real var cycle")?;
    assert!(
        circular_var
            .provenance
            .contains(&"omena-categorical.cascade-primitive-role-functor"),
        "categorical functor provenance should be folded into circularVar: {:?}",
        circular_var.provenance
    );
    assert!(
        circular_var
            .provenance
            .contains(&"omena-query-checker-orchestrator.categorical-gate"),
        "categorical gate provenance should be folded into circularVar: {:?}",
        circular_var.provenance
    );

    // Acyclic custom-property ranking: --a -> --b, --b literal. The ranking
    // colimit converges, the cascade-ranking primitive maps to exactly one
    // categorical role, the functor accepts the mapping, and nothing is surfaced
    // even under deep analysis. If the functor verdict were a constant the cyclic
    // case would still emit but so would this one.
    let acyclic = r#"
:root {
  --a: var(--b);
  --b: 4px;
}
.alert {
  margin: var(--a);
}
"#;
    let acyclic_candidates =
        crate::summarize_omena_query_style_hover_candidates("Alert.module.css", acyclic)
            .ok_or("acyclic candidates")?;
    let acyclic_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Alert.module.css",
            acyclic,
            acyclic_candidates.candidates.as_slice(),
            true,
        );
    assert!(
        acyclic_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "categoricalCascadeEvidenceInconsistency")
    );
    Ok(())
}

#[test]
fn lab_backed_style_diagnostics_keep_serialized_contract() -> Result<(), &'static str> {
    let designer_source = r#"
.button--primary {
  color: red;
  color: blue;
}
.u-color-red {
  color: red;
  color: blue;
}
"#;
    let candidates = crate::summarize_omena_query_style_hover_candidates(
        "Component.module.css",
        designer_source,
    )
    .ok_or("style candidates")?;
    let designer_diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.css",
        designer_source,
        candidates.candidates.as_slice(),
    );
    let mut records = designer_diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "designerIntentInconsistency")
        .map(|diagnostic| {
            serde_json::json!({
                "code": diagnostic.code,
                "severity": diagnostic.severity,
                "message": diagnostic.message,
                "provenance": diagnostic.provenance,
            })
        })
        .collect::<Vec<_>>();
    let smt_source = r#"
.box {
  margin-top: 1px;
  margin-right: 2px;
  margin-bottom: 3px;
  margin-left: 4px !important;
}
"#;
    let smt_candidates =
        crate::summarize_omena_query_style_hover_candidates("Box.module.css", smt_source)
            .ok_or("smt candidates")?;
    let smt_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Box.module.css",
            smt_source,
            smt_candidates.candidates.as_slice(),
            true,
        );
    records.extend(
        smt_diagnostics
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "cascadeSmtViolation")
            .map(|diagnostic| {
                serde_json::json!({
                    "code": diagnostic.code,
                    "severity": diagnostic.severity,
                    "message": diagnostic.message,
                    "provenance": diagnostic.provenance,
                })
            }),
    );
    let rg_source = r#"
:root {
  --seed: 1px;
  --a: var(--seed);
  --b: var(--seed);
  --c: var(--seed);
  --d: var(--seed);
}
"#;
    let rg_candidates =
        crate::summarize_omena_query_style_hover_candidates("Tokens.module.css", rg_source)
            .ok_or("rg candidates")?;
    let rg_diagnostics = crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
        "file:///workspace/src/Tokens.module.css",
        rg_source,
        rg_candidates.candidates.as_slice(),
        true,
    );
    records.extend(
        rg_diagnostics
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic.code
                    == crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
            })
            .map(|diagnostic| {
                serde_json::json!({
                    "code": diagnostic.code,
                    "severity": diagnostic.severity,
                    "message": diagnostic.message,
                    "provenance": diagnostic.provenance,
                })
            }),
    );
    let categorical_source = r#"
:root {
  --a: var(--b);
  --b: var(--a);
}
.alert {
  color: var(--a);
}
"#;
    let categorical_candidates =
        crate::summarize_omena_query_style_hover_candidates("Alert.module.css", categorical_source)
            .ok_or("categorical candidates")?;
    let categorical_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Alert.module.css",
            categorical_source,
            categorical_candidates.candidates.as_slice(),
            true,
        );
    records.extend(
        categorical_diagnostics
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic.code == "circularVar"
                    && diagnostic
                        .provenance
                        .contains(&"omena-categorical.cascade-primitive-role-functor")
            })
            .map(|diagnostic| {
                serde_json::json!({
                    "code": diagnostic.code,
                    "severity": diagnostic.severity,
                    "message": diagnostic.message,
                    "provenance": diagnostic.provenance,
                })
            }),
    );
    let ensemble_sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/app.module.scss".to_string(),
            style_source: r#"@use "./theme";
.button { color: red; }
.button { color: green; }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_theme.scss".to_string(),
            style_source: r#".button { color: red; }
.button { color: blue; }"#
                .to_string(),
        },
    ];
    let ensemble_diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/app.module.scss",
        ensemble_sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("ensemble diagnostics")?;
    records.extend(
        ensemble_diagnostics
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "replicaEnsembleInconsistency")
            .map(|diagnostic| {
                serde_json::json!({
                    "code": diagnostic.code,
                    "severity": diagnostic.severity,
                    "message": diagnostic.message,
                    "provenance": diagnostic.provenance,
                })
            }),
    );
    let actual = serde_json::to_string(&records).map_err(|_| "serialize")?;
    let expected = concat!(
        r#"[{"code":"designerIntentInconsistency","severity":"hint","message":"Variational designer-intent posterior classifies this selector as BEM, but the declarations rely on source order as the final tie-breaker.","provenance":["omena-query-checker-orchestrator.cascade-gate","omena-checker.cascade-rules","omena-query.cascade-checker","omena-variational.designer-intent-posterior","omena-query.cascade-narrowing","omena-abstract-value.property-value-narrowing","omena-abstract-value.reduced-product-iteration","omena-query-checker-orchestrator.product-diagnostic-gate","omena-checker.rule-registry"]}"#,
        r#",{"code":"cascadeSmtViolation","severity":"warning","message":"Box-shorthand combination proof obligation is unsatisfiable: these longhands cannot be safely combined into the shorthand without changing the cascade outcome.","provenance":["omena-query-checker-orchestrator.smt-gate","omena-checker.smt-rules","omena-query.cascade-checker","omena-smt.backend-check","omena-smt.backend.stub","omena-query-checker-orchestrator.product-diagnostic-gate","omena-checker.rule-registry"]}"#,
        r#",{"code":"__MULTISCALE_COMPAT_CODE__","severity":"hint","message":"__MULTISCALE_COMPAT_MESSAGE__","provenance":["__MULTISCALE_COMPAT_GATE__","__MULTISCALE_COMPAT_RULES__","omena-query.cascade-checker","omena-rg-flow.coupling-jacobian-spectrum","omena-query-checker-orchestrator.product-diagnostic-gate","omena-checker.rule-registry"]}"#,
        r#",{"code":"circularVar","severity":"warning","message":"Custom property dependency graph contains a cycle.","provenance":["omena-query-checker-orchestrator.cascade-gate","omena-checker.cascade-rules","omena-query.cascade-checker","__MULTISCALE_COMPAT_GATE__","__MULTISCALE_COMPAT_RULES__","omena-rg-flow.coupling-jacobian-spectrum","omena-query-checker-orchestrator.categorical-gate","omena-checker.categorical-rules","omena-categorical.cascade-primitive-role-functor","omena-query-checker-orchestrator.product-diagnostic-gate","omena-checker.rule-registry"]}"#,
        r#",{"code":"replicaEnsembleInconsistency","severity":"hint","message":"Replica-ensemble cross-file consistency hint found inconsistent cascade outcomes; this is not a default product decision mechanism.","provenance":["omena-query-checker-orchestrator.replica-ensemble-gate","omena-checker.replica-ensemble-rules","omena-ensemble.cross-file-inconsistency-report","omena-query.cross-file-replica-ensemble","omena-ensemble.cross-file-inconsistency-report","omena-query-checker-orchestrator.product-diagnostic-gate","omena-checker.rule-registry"]}]"#,
    )
    .replace(
        "__MULTISCALE_COMPAT_CODE__",
        crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0,
    )
    .replace(
        "__MULTISCALE_COMPAT_MESSAGE__",
        crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_MESSAGE_V0,
    )
    .replace(
        "__MULTISCALE_COMPAT_GATE__",
        crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_PROVENANCE_V0[0],
    )
    .replace(
        "__MULTISCALE_COMPAT_RULES__",
        crate::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_PROVENANCE_V0[1],
    )
    .replace(
        "omena-smt.backend.stub",
        if cfg!(feature = "smt-z3") {
            "omena-smt.backend.z3"
        } else {
            "omena-smt.backend.stub"
        },
    );
    assert_eq!(actual, expected);
    Ok(())
}

#[test]
fn cascade_aware_lints_preserve_flatten_invariance_for_nested_ampersand() -> Result<(), &'static str>
{
    let nested = r#"
.article {
  &.box {
    &.fill {
      padding: 1px 5px;
      padding: 1px 6px;
    }
  }
}
"#;
    let flat = r#"
.article.box.fill {
  padding: 1px 5px;
  padding: 1px 6px;
}
"#;

    assert_eq!(
        cascade_diagnostic_code_set(nested)?,
        cascade_diagnostic_code_set(flat)?
    );
    Ok(())
}

#[test]
fn cascade_aware_lints_run_without_custom_property_declarations() -> Result<(), &'static str> {
    let source = ".btn { color: red; color: blue; }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.css", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.css",
        source,
        candidates.candidates.as_slice(),
    );
    let diagnostic_codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<std::collections::BTreeSet<_>>();

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"cascadeAwareDiagnostics")
    );
    assert!(diagnostic_codes.contains("unreachableDeclaration"));
    assert!(diagnostic_codes.contains("unspecifiedCascadeTie"));
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "unreachableDeclaration"
                && diagnostic.tags.as_slice() == [1])
    );
    Ok(())
}

fn cascade_diagnostic_code_set(
    source: &str,
) -> Result<std::collections::BTreeSet<&'static str>, &'static str> {
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    Ok(diagnostics
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic.code {
            "unreachableDeclaration"
            | "deadCascadeLayer"
            | "iacvtProne"
            | "circularVar"
            | "unspecifiedCascadeTie" => Some(diagnostic.code),
            _ => None,
        })
        .collect())
}

#[test]
fn style_diagnostics_collect_uppercase_and_fallback_var_references() -> Result<(), &'static str> {
    let source = r#"
:root {
  --cycle-a: VAR(--missing, var(--cycle-b));
  --cycle-b: var(--cycle-a);
}
.card { color: var(--cycle-a); }
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let diagnostic_codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<std::collections::BTreeSet<_>>();

    assert!(diagnostic_codes.contains("circularVar"));
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "circularVar"
                && diagnostic.message == "Custom property dependency graph contains a cycle.")
    );
    Ok(())
}

#[test]
fn style_diagnostics_for_file_include_keyframes_resolution_lints() -> Result<(), &'static str> {
    let source = ".button { animation: fade 1s ease; }\n@keyframes spin { to { opacity: 1; } }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.css", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.css",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"missingKeyframesDiagnostics")
    );
    let keyframes_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingKeyframes")
        .collect::<Vec<_>>();
    assert_eq!(keyframes_diagnostics.len(), 1);
    assert_eq!(
        keyframes_diagnostics[0].message,
        "@keyframes 'fade' not found in this file."
    );
    Ok(())
}

#[test]
fn style_diagnostics_for_file_include_same_file_sass_symbol_lints() -> Result<(), &'static str> {
    let source = "$known: 1rem;\n@mixin raised() { box-shadow: 0 0 $known; }\n.button { color: $missing; @include absent; }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"missingSassSymbolDiagnostics")
    );
    let messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        messages,
        vec![
            "Sass variable '$missing' not found in this file.",
            "Sass mixin '@mixin absent' not found in this file.",
        ]
    );
    Ok(())
}

#[test]
fn missing_sass_symbol_folds_hyphen_underscore_in_same_file() {
    // #48 FP no-fire: Sass treats `$a-b` and `$a_b` as the *same* identifier, so a
    // reference spelled with the opposite separator must NOT be flagged missing. This
    // hits the single-file inline key path that previously bypassed the fold chokepoint.
    let source = "$a-b: 1;\n.x { width: $a_b; }";
    let diagnostics = crate::summarize_omena_query_missing_sass_symbol_diagnostics(
        "file:///workspace/src/Component.module.scss",
        source,
    );
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"),
        "$a_b must resolve to the $a-b declaration (Sass identifier fold), got {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );

    // Reverse direction must also hold: declare `$a_b`, reference `$a-b`.
    let reverse = "$a_b: 1;\n.x { width: $a-b; }";
    let reverse_diagnostics = crate::summarize_omena_query_missing_sass_symbol_diagnostics(
        "file:///workspace/src/Component.module.scss",
        reverse,
    );
    assert!(
        reverse_diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"),
        "$a-b must resolve to the $a_b declaration (reverse fold), got {:?}",
        reverse_diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn missing_sass_symbol_fold_preserves_distinct_identifiers() {
    // #48 over-correction guard: the fold collapses only `_` vs `-`. Two genuinely
    // different identifiers ($foo vs $bar) must STILL be flagged as missing — the fix
    // must not silence true positives.
    let source = "$foo: 1;\n.x { width: $bar; }";
    let messages = crate::summarize_omena_query_missing_sass_symbol_diagnostics(
        "file:///workspace/src/Component.module.scss",
        source,
    )
    .into_iter()
    .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
    .map(|diagnostic| diagnostic.message)
    .collect::<Vec<_>>();
    assert_eq!(
        messages,
        vec!["Sass variable '$bar' not found in this file.".to_string()],
        "$bar is a distinct identifier from $foo and must remain flagged"
    );
}

#[test]
fn missing_sass_symbol_folds_hyphen_underscore_across_files() {
    // #48 FP no-fire on the cross-file/workspace key path: an imported `$ns_token`
    // definition must satisfy a `$ns-token` reference (the real-corpus repro of a
    // hyphenated reference against an underscored forwarded definition).
    let style_sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_tokens.scss".to_string(),
            style_source: "$ns_token: 1rem;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/Button.module.scss".to_string(),
            style_source: "@import \"./tokens\";\n.root { width: $ns-token; }".to_string(),
        },
    ];
    let folded = crate::summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
        "/tmp/Button.module.scss",
        style_sources.as_slice(),
        &[],
    );
    assert!(
        folded
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"),
        "$ns-token must resolve to the imported $ns_token (cross-file fold), got {:?}",
        folded
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );

    // Over-correction guard on the cross-file path: a genuinely-absent symbol still fires.
    let distinct_sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_tokens.scss".to_string(),
            style_source: "$ns_token: 1rem;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/Button.module.scss".to_string(),
            style_source: "@import \"./tokens\";\n.root { width: $other-token; }".to_string(),
        },
    ];
    let distinct = crate::summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
        "/tmp/Button.module.scss",
        distinct_sources.as_slice(),
        &[],
    );
    assert!(
        distinct
            .iter()
            .any(|diagnostic| diagnostic.code == "missingSassSymbol"),
        "$other-token is genuinely absent and must remain flagged across files"
    );
}

#[test]
fn style_diagnostics_omena_ignore_next_line_suppresses_targeted_code_only()
-> Result<(), &'static str> {
    let source = r#"/* omena-ignore-next-line missingSassSymbol */
.button { color: $missing; animation: fade 1s ease; }"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"diagnosticSuppressionSyntax")
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol")
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "missingKeyframes")
    );
    Ok(())
}

#[test]
fn style_diagnostics_omena_ignore_file_respects_rule_code_filters() -> Result<(), &'static str> {
    let source = r#"/* omena-ignore-file missingSassSymbol */
.button { color: $missing; animation: fade 1s ease; }"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    let codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<Vec<_>>();
    assert!(!codes.contains(&"missingSassSymbol"));
    assert!(codes.contains(&"missingKeyframes"));
    Ok(())
}

#[test]
fn style_diagnostics_omena_ignore_block_suppresses_targeted_code_only() -> Result<(), &'static str>
{
    let source = r#"/* omena-ignore: unspecifiedCascadeTie [reason: 'legacy cascade order'] */
.button {
  color: red;
  color: blue;
  animation: fade 1s ease;
}"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    let codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<Vec<_>>();
    assert!(!codes.contains(&"unspecifiedCascadeTie"));
    assert!(codes.contains(&"unreachableDeclaration"));
    assert!(codes.contains(&"missingKeyframes"));
    let suppression = diagnostics
        .suppression_summary
        .as_ref()
        .ok_or("suppression summary")?;
    assert_eq!(suppression.suppression_reasons.len(), 1);
    assert_eq!(
        suppression.suppression_reasons[0].reason,
        "legacy cascade order"
    );
    assert_eq!(
        suppression.suppression_reasons[0].codes,
        vec!["unspecifiedCascadeTie"]
    );
    Ok(())
}

#[test]
fn style_diagnostics_omena_expect_error_suppresses_expected_diagnostic() -> Result<(), &'static str>
{
    let source = r#"/* omena-expect-error missingSassSymbol */
.button { color: $missing; }"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"
                && diagnostic.code != "unusedOmenaExpectError")
    );
    Ok(())
}

#[test]
fn style_diagnostics_omena_expect_error_reports_unused_directive() -> Result<(), &'static str> {
    let source = r#"/* omena-expect-error missingSassSymbol */
.button { color: red; }"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );

    let unused = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "unusedOmenaExpectError")
        .collect::<Vec<_>>();
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].message, "Unused omena-expect-error directive.");
    Ok(())
}

#[test]
fn style_diagnostics_for_file_suppresses_sass_builtins_and_hints_imports()
-> Result<(), &'static str> {
    let source = r#"@use "sass:color";
@use "sass:math" as m;
@use "sass:list";
@use "sass:map" as *;
@use "sass:meta";
@use "sass:string";
@use "sass:selector";
@import "./legacy";
.button {
  color: color.adjust(red);
  width: m.div(10px, 2);
  border-width: list.length(1px 2px 3px);
  z-index: get(("a": 1), "a");
  content: meta.inspect(red);
  font-family: string.quote(Demo);
  outline-color: selector.unify(".a", ".b");
  padding: $missing;
}"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    let import_hints = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "deprecatedSassImport")
        .collect::<Vec<_>>();
    assert_eq!(import_hints.len(), 1);
    assert_eq!(import_hints[0].severity, "information");

    let missing_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        missing_messages,
        vec!["Sass variable '$missing' not found in this file."]
    );
    Ok(())
}

#[test]
fn deprecated_sass_import_skips_css_form_imports_but_still_flags_partials() {
    // #44 D1. Sass deprecated `@import` only for Sass partials. CSS-form imports
    // (`url(...)`, `.css` targets, protocol/`//` URLs, media-qualified targets) are
    // explicitly KEPT and must NOT be flagged. A genuine partial in the same file
    // MUST still warn.
    let source = r#"@import url(theme.css);
@import "vendor.css";
@import "//cdn.example/reset.css";
@import "https://x.com/y.css";
@import "print" print;
@import "responsive" (min-width: 100px);
@import 'partial';
.x { color: red; }"#;
    let diagnostics = crate::summarize_omena_query_sass_import_deprecation_hints(
        "file:///workspace/src/Component.module.scss",
        source,
    );
    let flagged: Vec<&str> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "deprecatedSassImport")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    // Exactly one deprecation hint: the Sass-form `'partial'`. The CSS-form imports
    // (incl. the two media-qualified ones) are suppressed.
    assert_eq!(
        flagged.len(),
        1,
        "only the Sass-form partial should warn; CSS-form imports must be skipped (got {flagged:?})"
    );
}

#[test]
fn deprecated_sass_import_classifies_per_target_in_multi_target_statement() {
    // #44 D1 over-correction guard: per-target classification. In a comma-peer
    // statement mixing a CSS target and a Sass partial, the partial MUST still warn
    // and the CSS target MUST stay suppressed (each peer is its own Import edge).
    let source = r#"@import "vendor.css", "partial";"#;
    let diagnostics = crate::summarize_omena_query_sass_import_deprecation_hints(
        "file:///workspace/src/Component.module.scss",
        source,
    );
    let flagged: Vec<&str> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "deprecatedSassImport")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        flagged.len(),
        1,
        "the Sass partial peer must still warn even when a CSS peer is suppressed (got {flagged:?})"
    );
}

#[test]
fn missing_sass_symbol_allows_meta_apply_and_get_mixin_but_flags_unknown() {
    // #44 D2. `meta.apply` (mixin) and `meta.get-mixin` (function) are real
    // `sass:meta` members in Sass 1.77 and must NOT be flagged. An actually-unknown
    // member MUST still flag (over-correction guard).
    let source = r#"@use "sass:meta";
@mixin theme($c) { color: $c; }
.x {
  @include meta.apply(meta.get-mixin("theme"), red);
  content: meta.not-a-real-member();
}"#;
    let diagnostics = crate::summarize_omena_query_missing_sass_symbol_diagnostics(
        "file:///workspace/src/Component.module.scss",
        source,
    );
    let flagged: Vec<&str> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    // `meta.apply` and `meta.get-mixin` must be absent from the flagged set.
    assert!(
        !flagged.iter().any(|message| message.contains("apply")),
        "meta.apply must not be flagged (got {flagged:?})"
    );
    assert!(
        !flagged.iter().any(|message| message.contains("get-mixin")),
        "meta.get-mixin must not be flagged (got {flagged:?})"
    );
    // The genuinely-unknown member must still flag.
    assert!(
        flagged
            .iter()
            .any(|message| message.contains("not-a-real-member")),
        "an unknown sass:meta member must still be flagged (got {flagged:?})"
    );
}

#[test]
fn style_diagnostics_for_workspace_file_resolve_sass_module_graph_symbols()
-> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./tokens" as tokens;
@import "./legacy";
.button {
  color: tokens.$token-brand;
  @include tokens.token-tone;
  margin: $legacy-gap;
  border-color: tokens.$token-secret;
  padding: $missing;
}"#
            .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_tokens.scss".to_string(),
            style_source: r#"@forward "./palette" as token-* show $token-brand, token-tone;"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_palette.scss".to_string(),
            style_source: r#"$brand: red; $secret: blue; @mixin tone { color: $brand; }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_legacy.scss".to_string(),
            style_source: r#"$legacy-gap: 1rem;"#.to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"graphAwareSassSymbolDiagnostics")
    );
    let missing_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        missing_messages,
        vec![
            "Sass variable '$token-secret' not found in the visible Sass module graph.",
            "Sass variable '$missing' not found in the visible Sass module graph.",
        ]
    );
    let import_hints = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "deprecatedSassImport")
        .collect::<Vec<_>>();
    assert_eq!(import_hints.len(), 1);
    Ok(())
}

#[test]
fn style_diagnostics_respect_prefixed_forward_show_filters() -> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./tokens" as tokens;
.button {
  color: tokens.$token-brand;
  @include tokens.token-tone;
}"#
            .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_tokens.scss".to_string(),
            style_source: r#"@forward "./palette" as token-* show $brand, tone;"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_palette.scss".to_string(),
            style_source: r#"$brand: red; @mixin tone { color: $brand; }"#.to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let missing_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();

    assert!(
        missing_messages
            .iter()
            .any(|message| message.contains("$token-brand")),
        "show filters on prefixed forwards must match the exposed name, not the source name: {missing_messages:?}"
    );
    assert!(
        missing_messages
            .iter()
            .any(|message| message.contains("token-tone")),
        "prefixed mixin references must remain missing when show lists the unprefixed source name: {missing_messages:?}"
    );
    Ok(())
}

#[test]
fn style_diagnostics_resolve_load_path_rooted_use_symbols() -> Result<(), &'static str> {
    // RFC-0007-I (#49): a load-path-rooted `@use 'src/scss/design-system.scss' as *` (dart-sass
    // `--load-path=<pkg-root>`) must join the in-graph producer, so its symbols are visible and
    // do NOT become `missingSassSymbol` false positives. The consumer lives in a subdirectory so
    // the file-relative join misses; only the load-path root reaches the target.
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/pkg-root/components/consumer.scss".to_string(),
            style_source: r#"@use "src/scss/design-system.scss" as *;
.x { color: $brand; }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/pkg-root/src/scss/design-system.scss".to_string(),
            style_source: r#"$brand: #c00;"#.to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/pkg-root/components/consumer.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"),
        "load-path-rooted @use should make $brand visible: {:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

#[test]
fn style_diagnostics_still_flag_missing_load_path_rooted_target() -> Result<(), &'static str> {
    // Over-correction guard: when the load-path-rooted target is genuinely absent from the graph
    // (no in-graph file at any root), the symbol it would have provided MUST still flag as
    // `missingSassSymbol`. The fix must not blanket-suppress path-shaped @use specifiers.
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/pkg-root/components/consumer.scss".to_string(),
        style_source: r#"@use "src/scss/design-system.scss" as *;
.x { color: $brand; }"#
            .to_string(),
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/pkg-root/components/consumer.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;

    let missing_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingSassSymbol")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        missing_messages,
        vec!["Sass variable '$brand' not found in the visible Sass module graph."],
        "{:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_reports_missing_sif_boundary() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];

    let ignored_diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("ignored workspace diagnostics")?;
    assert!(
        ignored_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingExternalSif")
    );

    let sif_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("sif workspace diagnostics")?;

    assert!(
        sif_diagnostics
            .ready_surfaces
            .contains(&"externalSifBoundaryDiagnostics")
    );
    assert!(
        sif_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol")
    );
    let boundary_messages = sif_diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExternalSif")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        boundary_messages,
        vec![
            "External Sass module 'https://cdn.example/tokens.scss' is missing (topAny); generate or provide a SIF artifact, or use --external ignored.",
        ]
    );
    Ok(())
}

#[test]
fn style_diagnostics_auto_external_mode_preserves_source_available_zero_sif_output()
-> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: r#"@use "./tokens" as tokens;
.button { color: tokens.$brand; }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_tokens.scss".to_string(),
            style_source: "$brand: red;\n".to_string(),
        },
    ];

    let ignored =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Ignored,
            &[],
        )
        .ok_or("ignored diagnostics")?;
    let auto =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Auto,
            &[],
        )
        .ok_or("auto diagnostics")?;

    assert_eq!(
        serde_json::to_value(&auto).map_err(|_| "auto json")?,
        serde_json::to_value(&ignored).map_err(|_| "ignored json")?,
        "auto mode must be byte-identical for source-available zero-SIF graphs",
    );
    Ok(())
}

#[test]
fn style_diagnostics_auto_external_mode_classifies_partial_sif_edges_independently()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as tokens;
@use "https://cdn.example/missing.scss" as missing;
.button { color: tokens.$brand; border-color: missing.$accent; }"#
            .to_string(),
    }];
    let sif = omena_sif::OmenaSifV1::from_static_exports(
        "https://cdn.example/tokens.scss",
        omena_sif::OmenaSifGeneratorV1 {
            name: "fixture-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "fixture-sifgen@0.1.0".to_string(),
        },
        omena_sif::OmenaSifSourceV1 {
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
        },
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$brand".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$brand: red !default;",
    )
    .map_err(|_| "sif fixture")?;
    let external_sifs = vec![OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url: "https://cdn.example/tokens.scss".to_string(),
        sif,
    }];

    let auto =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Auto,
            external_sifs.as_slice(),
        )
        .ok_or("auto diagnostics")?;

    assert!(
        auto.ready_surfaces
            .contains(&"externalSifBoundaryDiagnostics"),
        "auto mode should surface external boundary readiness when a target edge needs it",
    );
    assert!(
        auto.diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"),
        "TopAny external edges should not double-flag as missing Sass symbols: {:?}",
        auto.diagnostics,
    );
    let boundary_messages = auto
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExternalSif")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        boundary_messages,
        vec![
            "External Sass module 'https://cdn.example/missing.scss' is missing (topAny); generate or provide a SIF artifact, or use --external ignored.",
        ],
        "the SIF-backed edge should resolve while the unmatched edge remains an independent missing boundary",
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_resolves_symbols_from_sif_artifact()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let sif = omena_sif::OmenaSifV1::from_static_exports(
        "https://cdn.example/tokens.scss",
        omena_sif::OmenaSifGeneratorV1 {
            name: "fixture-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "fixture-sifgen@0.1.0".to_string(),
        },
        omena_sif::OmenaSifSourceV1 {
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
        },
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$brand".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$brand: red !default;",
    )
    .map_err(|_| "sif fixture")?;
    let external_sifs = vec![OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url: "https://cdn.example/tokens.scss".to_string(),
        sif,
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
        )
        .ok_or("sif workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingExternalSif"
                && diagnostic.code != "missingSassSymbol")
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_resolves_bare_canonical_url_sif() -> Result<(), &'static str>
{
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "design-system/tokens" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let sif = omena_sif::OmenaSifV1::from_static_exports(
        "design-system/tokens",
        omena_sif::OmenaSifGeneratorV1 {
            name: "fixture-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "fixture-sifgen@0.1.0".to_string(),
        },
        omena_sif::OmenaSifSourceV1 {
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
        },
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$brand".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$brand: red !default;",
    )
    .map_err(|_| "bare canonical-url sif fixture")?;
    let external_sifs = vec![OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url: "design-system/tokens".to_string(),
        sif,
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
        )
        .ok_or("bare canonical-url sif workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(
                |diagnostic| diagnostic.code != "unresolvedExternalReference"
                    && diagnostic.code != "missingExternalSif"
                    && diagnostic.code != "missingSassSymbol"
            ),
        "bare canonicalUrl backed by a SIF must resolve through the external path: {:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_resolves_bundler_alias_canonical_url_sif()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/App.module.scss".to_string(),
        style_source: r#"@use "@remote/tokens" as remote;
.button { color: remote.$accent; }"#
            .to_string(),
    }];
    let sif = omena_sif::OmenaSifV1::from_static_exports(
        "/workspace/vendor/tokens.scss",
        omena_sif::OmenaSifGeneratorV1 {
            name: "fixture-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "fixture-sifgen@0.1.0".to_string(),
        },
        omena_sif::OmenaSifSourceV1 {
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
        },
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$accent".to_string(),
                defaulted: true,
                value_repr: Some("blue".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$accent: blue !default;",
    )
    .map_err(|_| "bundler alias canonical-url sif fixture")?;
    let external_sifs = vec![OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url: "/workspace/vendor/tokens.scss".to_string(),
        sif,
    }];
    let resolution_inputs = crate::OmenaQueryStyleResolutionInputsV0 {
        bundler_path_mappings: vec![crate::OmenaQueryBundlerPathAliasMappingV0 {
            pattern: "@remote".to_string(),
            target_path: "/workspace/vendor".to_string(),
        }],
        ..Default::default()
    };

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs(
            "/workspace/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
            &resolution_inputs,
        )
        .ok_or("bundler alias canonical-url sif workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(
                |diagnostic| diagnostic.code != "unresolvedExternalReference"
                    && diagnostic.code != "missingExternalSif"
                    && diagnostic.code != "missingSassSymbol"
            ),
        "bundler alias canonicalUrl backed by a SIF must resolve through the external path: {:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_flattens_forwarded_sif_exports() -> Result<(), &'static str>
{
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "design-system/index" as ds;
.button { color: ds.$brand; }"#
            .to_string(),
    }];
    let generator = || omena_sif::OmenaSifGeneratorV1 {
        name: "fixture-sifgen".to_string(),
        version: "0.1.0".to_string(),
        toolchain_id: "fixture-sifgen@0.1.0".to_string(),
    };
    let source = || omena_sif::OmenaSifSourceV1 {
        syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
    };
    let root_sif = omena_sif::OmenaSifV1::from_static_exports(
        "design-system/index",
        generator(),
        source(),
        omena_sif::OmenaSifExportsV1 {
            variables: Vec::new(),
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: vec![omena_sif::OmenaSifForwardExportV1 {
                canonical_url: "design-system/tokens".to_string(),
                prefix: None,
                show: Vec::new(),
                hide: Vec::new(),
            }],
        },
        Vec::new(),
        b"@forward \"design-system/tokens\";",
    )
    .map_err(|_| "forwarding sif fixture")?;
    let tokens_sif = omena_sif::OmenaSifV1::from_static_exports(
        "design-system/tokens",
        generator(),
        source(),
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$brand".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$brand: red !default;",
    )
    .map_err(|_| "forwarded sif fixture")?;
    let external_sifs = vec![
        OmenaQueryExternalSifInputV0 {
            admitted_resolution_edges: Vec::new(),
            canonical_url: "design-system/index".to_string(),
            sif: root_sif,
        },
        OmenaQueryExternalSifInputV0 {
            admitted_resolution_edges: Vec::new(),
            canonical_url: "design-system/tokens".to_string(),
            sif: tokens_sif,
        },
    ];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
        )
        .ok_or("forwarded sif workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(
                |diagnostic| diagnostic.code != "unresolvedExternalReference"
                    && diagnostic.code != "missingExternalSif"
                    && diagnostic.code != "missingSassSymbol"
            ),
        "forwarded SIF exports should be visible through the root external module: {:?}",
        diagnostics.diagnostics
    );
    Ok(())
}

// #33/#34: a cross-file `@use "file:///…"` edge — the canonical-URL form a bridge-generated SIF
// carries — now routes through the external-SIF branch (resolver kind `externalIgnored` ->
// `status == "external"`). With a matching SIF in scope, the referenced symbol resolves from the
// SIF interface and `missingSassSymbol` is suppressed in-process, exactly like the `https://`
// case. Before the resolver classification fix, the `file://` edge was demoted to `unresolved`, so
// the SIF never engaged and `remote.$brand` was wrongly flagged.
#[test]
fn style_diagnostics_external_sif_mode_resolves_symbols_from_file_uri_sif()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "file:///workspace/vendor/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let sif = omena_sif::OmenaSifV1::from_static_exports(
        "file:///workspace/vendor/tokens.scss",
        omena_sif::OmenaSifGeneratorV1 {
            name: "fixture-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "fixture-sifgen@0.1.0".to_string(),
        },
        omena_sif::OmenaSifSourceV1 {
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
        },
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$brand".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$brand: red !default;",
    )
    .map_err(|_| "sif fixture")?;
    let external_sifs = vec![OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url: "file:///workspace/vendor/tokens.scss".to_string(),
        sif,
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
        )
        .ok_or("file-uri sif workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingExternalSif"
                && diagnostic.code != "missingSassSymbol"),
        "file:// @use with matching SIF must suppress both boundary and symbol diagnostics: {:?}",
        diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>(),
    );
    Ok(())
}

// #33/#34 over-correction guard: a `file://` `@use` edge with NO SIF in scope is genuinely
// external-unresolved. It must stay in the external lane and surface `missingExternalSif` (the #34
// boundary state) — never silently dropped, and never demoted to a workspace-local
// `missing-module`. This proves the classification routes through the external branch rather than
// just suppressing everything.
#[test]
fn style_diagnostics_external_sif_mode_file_uri_without_sif_flags_missing_boundary()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "file:///workspace/vendor/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("file-uri no-sif workspace diagnostics")?;

    // No workspace-local file-not-found error: a `file://` edge is external, not relative.
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missing-module"),
        "file:// @use must not be flagged as a workspace-local missing-module",
    );
    let boundary_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExternalSif")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        boundary_messages,
        vec![
            "External Sass module 'file:///workspace/vendor/tokens.scss' is missing (topAny); generate or provide a SIF artifact, or use --external ignored.",
        ]
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_classifies_partial_boundary() -> Result<(), &'static str> {
    // The SIF in scope only exports `$brand`, but the file references both `$brand` and
    // `$accent` through the same namespace — a Partial boundary (#34).
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; border-color: remote.$accent; }"#
            .to_string(),
    }];
    let sif = omena_sif::OmenaSifV1::from_static_exports(
        "https://cdn.example/tokens.scss",
        omena_sif::OmenaSifGeneratorV1 {
            name: "fixture-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "fixture-sifgen@0.1.0".to_string(),
        },
        omena_sif::OmenaSifSourceV1 {
            syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
        },
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$brand".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$brand: red !default;",
    )
    .map_err(|_| "sif fixture")?;
    let external_sifs = vec![OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url: "https://cdn.example/tokens.scss".to_string(),
        sif,
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
        )
        .ok_or("sif workspace diagnostics")?;

    let partial = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "partialExternalSif")
        .ok_or("expected partialExternalSif boundary diagnostic")?;
    assert_eq!(partial.severity, "information");
    assert!(
        partial.message.contains("partial (topAny)"),
        "{}",
        partial.message
    );
    // A Partial boundary stays TopAny, so the still-unknown `$accent` reference is NOT
    // double-flagged as a plain missing symbol.
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingExternalSif"
                && diagnostic.code != "missingSassSymbol")
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_classifies_unresolved_boundary() -> Result<(), &'static str>
{
    // The fifth boundary state (#34): a bare specifier the resolver cannot canonicalize
    // (no SIF, not a relative path, not a `sass:`/`http(s)://` external) folds through the
    // resolver-error channel onto `Unresolved`. A second `https://` edge with no SIF in
    // scope is the over-correction guard: the existing Missing branch must still fire.
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "bootstrap" as bs;
@use "https://cdn.example/tokens.scss" as remote;
.button { color: bs.$brand; border-color: remote.$accent; }"#
            .to_string(),
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("sif workspace diagnostics")?;

    // The bare `bootstrap` edge surfaces the Unresolved boundary state.
    let unresolved = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unresolvedExternalReference")
        .ok_or("expected unresolvedExternalReference boundary diagnostic")?;
    assert_eq!(unresolved.severity, "warning");
    assert!(
        unresolved
            .message
            .contains("'bootstrap' is unresolved (topAny)"),
        "{}",
        unresolved.message
    );
    // Over-correction guard: the `https://` edge with no SIF still fires Missing.
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "missingExternalSif"
                && diagnostic
                    .message
                    .contains("'https://cdn.example/tokens.scss' is missing")),
        "missing external boundary must still fire: {:?}",
        diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );
    // A bare unresolved reference is NOT a workspace-local file, so it is never the hard
    // `missing-module` error — only the boundary state surfaces.
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missing-module")
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_does_not_double_flag_local_unresolved_boundary()
-> Result<(), &'static str> {
    // Over-correction guard for the Unresolved widening (#34): a workspace-local unresolved
    // specifier (`./missing`) is already a hard `missing-module` error, so it must NOT also
    // surface as an `unresolvedExternalReference` boundary state.
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: "@use \"./missing\";\n.a { color: red; }".to_string(),
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("sif workspace diagnostics")?;

    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "missing-module"),
        "workspace-local unresolved must still be a hard missing-module error: {:?}",
        diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "unresolvedExternalReference"),
        "workspace-local unresolved must not double-flag as a boundary state"
    );
    Ok(())
}

#[test]
fn style_diagnostics_external_sif_mode_classifies_stale_boundary() -> Result<(), &'static str> {
    // The root SIF records a dependency interface hash, but the dependency SIF in scope
    // has a different interface — a Stale boundary (#34).
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let generator = || omena_sif::OmenaSifGeneratorV1 {
        name: "fixture-sifgen".to_string(),
        version: "0.1.0".to_string(),
        toolchain_id: "fixture-sifgen@0.1.0".to_string(),
    };
    let source = || omena_sif::OmenaSifSourceV1 {
        syntax: omena_sif::OmenaSifSourceSyntaxV1::Scss,
    };
    let brand_exports = || omena_sif::OmenaSifExportsV1 {
        variables: vec![omena_sif::OmenaSifVariableExportV1 {
            name: "$brand".to_string(),
            defaulted: true,
            value_repr: Some("red".to_string()),
        }],
        mixins: Vec::new(),
        functions: Vec::new(),
        placeholders: Vec::new(),
        forwards: Vec::new(),
    };
    // Root SIF declares a dependency on `_base.scss` with a STALE interface hash.
    let root_sif = omena_sif::OmenaSifV1::from_static_exports(
        "https://cdn.example/tokens.scss",
        generator(),
        source(),
        brand_exports(),
        vec![omena_sif::OmenaSifDependencyInterfaceHashV1 {
            canonical_url: "https://cdn.example/_base.scss".to_string(),
            interface_hash: omena_sif::compute_omena_sif_interface_hash_v1(
                "fixture-sifgen@0.1.0",
                &omena_sif::OmenaSifExportsV1::default(),
            )
            .map_err(|_| "stale dep hash")?,
        }],
        b"$brand: red !default;",
    )
    .map_err(|_| "root sif fixture")?;
    // The dependency SIF actually in scope exports `$base`, so its interface hash differs
    // from the empty-exports hash recorded by the root SIF.
    let dependency_sif = omena_sif::OmenaSifV1::from_static_exports(
        "https://cdn.example/_base.scss",
        generator(),
        source(),
        omena_sif::OmenaSifExportsV1 {
            variables: vec![omena_sif::OmenaSifVariableExportV1 {
                name: "$base".to_string(),
                defaulted: false,
                value_repr: Some("black".to_string()),
            }],
            mixins: Vec::new(),
            functions: Vec::new(),
            placeholders: Vec::new(),
            forwards: Vec::new(),
        },
        Vec::new(),
        b"$base: black;",
    )
    .map_err(|_| "dependency sif fixture")?;
    let external_sifs = vec![
        OmenaQueryExternalSifInputV0 {
            admitted_resolution_edges: Vec::new(),
            canonical_url: "https://cdn.example/tokens.scss".to_string(),
            sif: root_sif,
        },
        OmenaQueryExternalSifInputV0 {
            admitted_resolution_edges: Vec::new(),
            canonical_url: "https://cdn.example/_base.scss".to_string(),
            sif: dependency_sif,
        },
    ];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
            external_sifs.as_slice(),
        )
        .ok_or("sif workspace diagnostics")?;

    let stale = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "staleExternalSif")
        .ok_or("expected staleExternalSif boundary diagnostic")?;
    assert_eq!(stale.severity, "warning");
    assert!(
        stale.message.contains("stale (topAny)"),
        "{}",
        stale.message
    );
    Ok(())
}

#[test]
fn style_diagnostics_strictness_sigil_strict_escalates_missing_boundary_to_error()
-> Result<(), &'static str> {
    // Strict mode escalates a missing external boundary from warning to error
    // while preserving the diagnostic code and message.
    let strict_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"// @omena-strict: strict
@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let strict =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            strict_sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("strict sif workspace diagnostics")?;
    assert!(
        strict.ready_surfaces.contains(&"strictnessSigilGating"),
        "strictnessSigilGating ready surface missing"
    );
    let strict_boundary = strict
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "missingExternalSif")
        .ok_or("expected missingExternalSif under strict")?;
    assert_eq!(strict_boundary.severity, "error");

    // Over-correction guard: the SAME file without the sigil keeps the default `warning`.
    let default_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let default =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            default_sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("default sif workspace diagnostics")?;
    let default_boundary = default
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "missingExternalSif")
        .ok_or("expected missingExternalSif under default")?;
    assert_eq!(default_boundary.severity, "warning");
    // Code and message are identical — only severity differs between the two levels.
    assert_eq!(strict_boundary.code, default_boundary.code);
    assert_eq!(strict_boundary.message, default_boundary.message);
    Ok(())
}

#[test]
fn style_diagnostics_strictness_sigil_relaxed_suppresses_boundary() -> Result<(), &'static str> {
    // `// @omena-strict: relaxed` drops every external-boundary diagnostic.
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"// @omena-strict: relaxed
@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("relaxed sif workspace diagnostics")?;
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingExternalSif"),
        "relaxed must suppress missingExternalSif: {:?}",
        diagnostics.diagnostics
    );
    // The TopAny suppression still ran, so the external symbol is not re-flagged either.
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol")
    );
    Ok(())
}

#[test]
fn style_diagnostics_strictness_sigil_closed_escalates_unknown_external_symbol()
-> Result<(), &'static str> {
    // `// @omena-strict: closed` flips the boundary to TopOpaque: the genuinely-unknown
    // external `$brand` reference (no SIF in scope) is no longer suppressed and is escalated
    // to `error`.
    let closed_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"// @omena-strict: closed
@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let closed =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            closed_sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("closed sif workspace diagnostics")?;
    let exposed = closed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "missingSassSymbol")
        .ok_or("closed must expose the unknown external symbol")?;
    assert_eq!(exposed.severity, "error");

    // Default-level over-correction guard: the same file without the sigil keeps the symbol
    // suppressed (TopAny default behaviour, unchanged).
    let default_sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];
    let default =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            default_sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("default sif workspace diagnostics")?;
    assert!(
        default
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingSassSymbol"),
        "default level must keep the unknown external symbol suppressed"
    );
    Ok(())
}

#[test]
fn style_diagnostics_suppression_applies_to_external_sif_boundary() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/App.module.scss".to_string(),
        style_source: r#"/* omena-ignore-next-line missingExternalSif */
@use "https://cdn.example/tokens.scss" as remote;
.button { color: remote.$brand; }"#
            .to_string(),
    }];

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode(
            "/tmp/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Sif,
        )
        .ok_or("sif workspace diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"diagnosticSuppressionSyntax")
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missingExternalSif")
    );
    Ok(())
}

#[test]
fn style_diagnostics_for_workspace_file_include_css_modules_resolution_lints()
-> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/Component.module.css".to_string(),
            style_source: r#".button { composes: missingLocal; }
.missingModule { composes: root from "./Missing.module.css"; }
.external { composes: ghost from "./Base.module.css"; }
@value primary from "./MissingTokens.module.css";
@value absent from "./Tokens.module.css";"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/Base.module.css".to_string(),
            style_source: ".base { color: blue; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/Tokens.module.css".to_string(),
            style_source: "@value accent: blue;".to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/Component.module.css",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace style diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"cssModulesComposesResolutionDiagnostics")
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"cssModulesValueResolutionDiagnostics")
    );
    let messages = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.message.as_str()))
        .collect::<Vec<_>>();
    assert!(messages.contains(&(
        "missingComposedSelector",
        "Selector '.missingLocal' not found in this file for composes.",
    )));
    assert!(messages.contains(&(
        "missingComposedModule",
        "Cannot resolve composed CSS Module './Missing.module.css'.",
    )));
    assert!(messages.contains(&(
        "missingComposedSelector",
        "Selector '.ghost' not found in composed module './Base.module.css'.",
    )));
    assert!(messages.contains(&(
        "missingValueModule",
        "Cannot resolve imported @value module './MissingTokens.module.css'.",
    )));
    assert!(messages.contains(&(
        "missingImportedValue",
        "@value 'absent' not found in './Tokens.module.css'.",
    )));
    Ok(())
}

#[test]
fn style_diagnostics_for_workspace_file_include_unused_selector_lints() -> Result<(), &'static str>
{
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.css".to_string(),
        style_source:
            ".used { color: red; }\n.ghost { color: blue; }\n.composed { composes: used; }"
                .to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/App.tsx".to_string(),
        source_source: r#"import styles from "./App.module.css";
export function App() {
  return <div className={styles.composed}>hi</div>;
}"#
        .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/App.module.css",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("workspace style diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"unusedSelectorDiagnostics")
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"checkerProductDiagnosticGate")
    );
    let unused = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "unusedSelector")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        unused,
        vec!["Selector '.ghost' is declared but never used."]
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "unusedSelector"
                && diagnostic.severity == "hint"
                && diagnostic.provenance.as_slice()
                    == [
                        "omena-parser.selector-facts",
                        "omena-query.source-selector-usage",
                        "omena-query-checker-orchestrator.product-diagnostic-gate",
                        "omena-checker.rule-registry"
                    ])
    );
    Ok(())
}

#[test]
fn complete_empty_source_corpus_reports_unused_selectors() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.css".to_string(),
        style_source: ".unused { color: red; }".to_string(),
    }];
    let resolution_inputs = crate::OmenaQueryStyleResolutionInputsV0::default();

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_complete_source_corpus(
        "/workspace/src/App.module.css",
        sources.as_slice(),
        &[],
        &[],
        None,
        crate::OmenaQueryExternalModuleModeV0::Ignored,
        &[],
        &resolution_inputs,
    )
    .ok_or("workspace style diagnostics")?;

    assert_eq!(
        unused_selector_messages(&diagnostics),
        vec!["Selector '.unused' is declared but never used."]
    );
    Ok(())
}

#[test]
#[cfg(feature = "salsa-memo")]
fn committed_selector_preserves_complete_empty_source_corpus() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.css".to_string(),
        style_source: ".unused { color: red; }".to_string(),
    }];
    let resolution_inputs = crate::OmenaQueryStyleResolutionInputsV0::default();
    let mut host = crate::OmenaQueryStyleMemoHostV0::new();
    let incomplete_selector = host
        .workspace_revision_selector(sources.as_slice(), &[], &[], &[], &resolution_inputs)
        .ok_or("incomplete committed selector")?;
    let incomplete_revision = incomplete_selector.revision();
    let incomplete_diagnostics = incomplete_selector
        .workspace_style_diagnostics("/workspace/src/App.module.css")
        .ok_or("incomplete workspace style diagnostics")?;
    assert!(unused_selector_messages(&incomplete_diagnostics).is_empty());

    let selector = host
        .workspace_revision_selector_with_complete_source_corpus(
            sources.as_slice(),
            &[],
            &[],
            &[],
            &resolution_inputs,
        )
        .ok_or("committed selector")?;
    assert_eq!(selector.revision().value, incomplete_revision.value + 1);
    let diagnostics = selector
        .workspace_style_diagnostics("/workspace/src/App.module.css")
        .ok_or("workspace style diagnostics")?;

    assert_eq!(
        unused_selector_messages(&diagnostics),
        vec!["Selector '.unused' is declared but never used."]
    );
    Ok(())
}

#[test]
fn style_diagnostics_unused_selector_consumes_precomputed_source_syntax_index()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.css".to_string(),
        style_source: ".used { color: red; }\n.ghost { color: blue; }\n".to_string(),
    }];
    let source = "const local = used;\n";
    let used_start = source
        .find("used")
        .ok_or("fixture should contain indexed selector token")?;
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/App.tsx".to_string(),
        source_source: source.to_string(),
        source_syntax_index: Some(OmenaQuerySourceSyntaxIndexV0 {
            schema_version: "0",
            module_accesses: Vec::new(),
            module_reads: None,
            product: "omena-bridge.source-syntax-index",
            imported_style_bindings: vec![OmenaQuerySourceImportedStyleBindingV0 {
                binding: "styles".to_string(),
                style_uri: "/workspace/src/App.module.css".to_string(),
            }],
            class_string_literals: Vec::new(),
            style_property_accesses: Vec::new(),
            inline_style_declarations: Vec::new(),
            selector_references: vec![OmenaQuerySourceSelectorReferenceFactV0 {
                syntax: Default::default(),
                byte_span: ParserByteSpanV0 {
                    start: used_start,
                    end: used_start + "used".len(),
                },
                selector_name: Some("used".to_string()),
                match_kind: OmenaQuerySourceSelectorReferenceMatchKindV0::Exact,
                target_style_uri: Some("/workspace/src/App.module.css".to_string()),
                surface: Default::default(),
            }],
            type_fact_targets: Vec::new(),
            type_fact_target_skipped: Vec::new(),
            type_fact_target_skipped_count: 0,
            type_fact_provider_unavailable: Vec::new(),
            class_value_universes: Vec::new(),
            domain_class_references: Vec::new(),
            source_elements: Vec::new(),
            element_parent_edges: Vec::new(),
        }),
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/App.module.css",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("indexed source syntax workspace style diagnostics")?;

    let unused = unused_selector_messages(&diagnostics);
    assert!(
        !unused.iter().any(|message| message.contains("'.used'")),
        "precomputed source syntax index should mark .used as referenced: {unused:?}"
    );
    assert!(
        unused.iter().any(|message| message.contains("'.ghost'")),
        "non-indexed selector should still be reported unused: {unused:?}"
    );
    Ok(())
}

#[test]
fn style_diagnostics_unused_selector_falls_back_when_source_syntax_index_is_empty()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "file:///tmp/cme-rust-lsp-style-provider/src/App.module.css".to_string(),
        style_source: ".used { color: red; }\n.ghost { color: blue; }\n".to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "file:///tmp/cme-rust-lsp-style-provider/src/App.tsx".to_string(),
        source_source: "import styles from \"./App.module.css\";\nconst view = styles.used;\n"
            .to_string(),
        source_syntax_index: Some(OmenaQuerySourceSyntaxIndexV0 {
            schema_version: "0",
            module_accesses: Vec::new(),
            module_reads: None,
            product: "omena-bridge.source-syntax-index",
            imported_style_bindings: Vec::new(),
            class_string_literals: Vec::new(),
            style_property_accesses: Vec::new(),
            inline_style_declarations: Vec::new(),
            selector_references: Vec::new(),
            type_fact_targets: Vec::new(),
            type_fact_target_skipped: Vec::new(),
            type_fact_target_skipped_count: 0,
            type_fact_provider_unavailable: Vec::new(),
            class_value_universes: Vec::new(),
            domain_class_references: Vec::new(),
            source_elements: Vec::new(),
            element_parent_edges: Vec::new(),
        }),
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "file:///tmp/cme-rust-lsp-style-provider/src/App.module.css",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("fallback source syntax workspace style diagnostics")?;

    let unused = unused_selector_messages(&diagnostics);
    assert!(
        !unused.iter().any(|message| message.contains("'.used'")),
        "empty precomputed index should fall back to text-backed source usage: {unused:?}"
    );
    assert!(
        unused.iter().any(|message| message.contains("'.ghost'")),
        "fallback should still report genuinely unused selectors: {unused:?}"
    );
    Ok(())
}

#[test]
fn style_diagnostics_unused_selector_consumes_precomputed_style_property_accesses()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.css".to_string(),
        style_source: ".used { color: red; }\n.ghost { color: blue; }\n".to_string(),
    }];
    let source = "const view = styles.used;\n";
    let used_start = source
        .find("used")
        .ok_or("fixture should contain property access selector token")?;
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/App.tsx".to_string(),
        source_source: source.to_string(),
        source_syntax_index: Some(OmenaQuerySourceSyntaxIndexV0 {
            schema_version: "0",
            module_accesses: Vec::new(),
            module_reads: None,
            product: "omena-bridge.source-syntax-index",
            imported_style_bindings: vec![OmenaQuerySourceImportedStyleBindingV0 {
                binding: "styles".to_string(),
                style_uri: "/workspace/src/App.module.css".to_string(),
            }],
            class_string_literals: Vec::new(),
            style_property_accesses: vec![OmenaQuerySourceStylePropertyAccessFactV0 {
                byte_span: ParserByteSpanV0 {
                    start: used_start,
                    end: used_start + "used".len(),
                },
                target_style_uri: None,
            }],
            inline_style_declarations: Vec::new(),
            selector_references: Vec::new(),
            type_fact_targets: Vec::new(),
            type_fact_target_skipped: Vec::new(),
            type_fact_target_skipped_count: 0,
            type_fact_provider_unavailable: Vec::new(),
            class_value_universes: Vec::new(),
            domain_class_references: Vec::new(),
            source_elements: Vec::new(),
            element_parent_edges: Vec::new(),
        }),
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/App.module.css",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("indexed style property access workspace style diagnostics")?;

    let unused = unused_selector_messages(&diagnostics);
    assert!(
        !unused.iter().any(|message| message.contains("'.used'")),
        "precomputed style property access should mark .used as referenced: {unused:?}"
    );
    assert!(
        unused.iter().any(|message| message.contains("'.ghost'")),
        "non-indexed selector should still be reported unused: {unused:?}"
    );
    Ok(())
}

#[test]
fn style_diagnostics_unused_selector_consumes_provider_fixture_property_accesses()
-> Result<(), &'static str> {
    let style_uri = "file:///tmp/cme-rust-lsp-style-provider/src/App.module.scss";
    let source = "import styles from \"./App.module.scss\";\nconst view = <div className={styles.root} />;\nconst bracket = styles[\"theme\"];\n";
    let root_start = source
        .find("root")
        .ok_or("fixture should contain root property access")?;
    let theme_start = source
        .find("theme")
        .ok_or("fixture should contain bracket property access")?;
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: style_uri.to_string(),
        style_source: ".root { color: red; }\n.theme { color: blue; }\n.alert { color: green; }\n"
            .to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "file:///tmp/cme-rust-lsp-style-provider/src/App.tsx".to_string(),
        source_source: source.to_string(),
        source_syntax_index: Some(OmenaQuerySourceSyntaxIndexV0 {
            schema_version: "0",
            module_accesses: Vec::new(),
            module_reads: None,
            product: "omena-bridge.source-syntax-index",
            imported_style_bindings: vec![OmenaQuerySourceImportedStyleBindingV0 {
                binding: "styles".to_string(),
                style_uri: style_uri.to_string(),
            }],
            class_string_literals: Vec::new(),
            style_property_accesses: vec![
                OmenaQuerySourceStylePropertyAccessFactV0 {
                    byte_span: ParserByteSpanV0 {
                        start: root_start,
                        end: root_start + "root".len(),
                    },
                    target_style_uri: Some(style_uri.to_string()),
                },
                OmenaQuerySourceStylePropertyAccessFactV0 {
                    byte_span: ParserByteSpanV0 {
                        start: theme_start,
                        end: theme_start + "theme".len(),
                    },
                    target_style_uri: Some(style_uri.to_string()),
                },
            ],
            inline_style_declarations: Vec::new(),
            selector_references: Vec::new(),
            type_fact_targets: Vec::new(),
            type_fact_target_skipped: Vec::new(),
            type_fact_target_skipped_count: 0,
            type_fact_provider_unavailable: Vec::new(),
            class_value_universes: Vec::new(),
            domain_class_references: Vec::new(),
            source_elements: Vec::new(),
            element_parent_edges: Vec::new(),
        }),
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        style_uri,
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("provider fixture workspace style diagnostics")?;

    let unused = unused_selector_messages(&diagnostics);
    assert!(
        !unused.iter().any(|message| message.contains("'.root'")),
        "precomputed provider fixture access should mark .root as referenced: {unused:?}"
    );
    assert!(
        !unused.iter().any(|message| message.contains("'.theme'")),
        "precomputed provider fixture access should mark .theme as referenced: {unused:?}"
    );
    assert!(
        unused.iter().any(|message| message.contains("'.alert'")),
        "unused selector pass should still report genuinely unused selectors: {unused:?}"
    );
    Ok(())
}

#[test]
fn style_diagnostics_walk_anonymous_arrow_default_export_for_unused_selector_lints()
-> Result<(), &'static str> {
    // Regression for RFC-0007 #53: `export default () => <JSX/>` was never walked, so every
    // selector it referenced was wrongly flagged `unusedSelector`. Cover the three failing forms
    // (concise JSX, block body, parenthesized) plus a genuinely-unused selector that MUST stay
    // flagged so the fix does not silence true positives.
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/Arrow.module.css".to_string(),
        style_source: ".arrowUsed { color: red; }\n.arrowGhost { color: blue; }\n".to_string(),
    }];
    let forms = [
        // concise-expression body
        r#"import s from "./Arrow.module.css";
export default () => <i className={s.arrowUsed} />;"#,
        // block body with explicit return
        r#"import s from "./Arrow.module.css";
export default () => { return <i className={s.arrowUsed} />; };"#,
        // parenthesized body
        r#"import s from "./Arrow.module.css";
export default () => (<i className={s.arrowUsed} />);"#,
    ];

    for source_source in forms {
        let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/src/Arrow.tsx".to_string(),
            source_source: source_source.to_string(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        }];

        let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
            "/workspace/src/Arrow.module.css",
            sources.as_slice(),
            source_documents.as_slice(),
            &[],
            None,
        )
        .ok_or("anonymous arrow default export workspace style diagnostics")?;

        let unused = unused_selector_messages(&diagnostics);
        // FP gone: the referenced `.arrowUsed` is no longer flagged.
        assert!(
            !unused.contains(&"Selector '.arrowUsed' is declared but never used."),
            "anon-arrow form should mark .arrowUsed as used: {source_source}",
        );
        // True positive preserved: the genuinely-unused `.arrowGhost` is still flagged.
        assert_eq!(
            unused,
            vec!["Selector '.arrowGhost' is declared but never used."],
            "anon-arrow form must still flag .arrowGhost: {source_source}",
        );
    }

    Ok(())
}

#[test]
fn style_diagnostics_unused_selector_respects_classname_transform_aliases()
-> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/Button.module.scss".to_string(),
        style_source: ".btn-primary { color: red; }\n.orphan { color: blue; }\n".to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/App.tsx".to_string(),
        source_source: r#"import styles from "./Button.module.scss";
export function App() {
  return <div className={styles.btnPrimary}>hi</div>;
}"#
        .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let as_is = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/Button.module.scss",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        Some("asIs"),
    )
    .ok_or("as-is workspace style diagnostics")?;
    assert!(
        unused_selector_messages(&as_is)
            .contains(&"Selector '.btn-primary' is declared but never used.")
    );

    let camel_case = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/Button.module.scss",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        Some("camelCase"),
    )
    .ok_or("camel-case workspace style diagnostics")?;
    assert_eq!(
        unused_selector_messages(&camel_case),
        vec!["Selector '.orphan' is declared but never used."]
    );

    Ok(())
}

// RFC-0007-J (#50): a component that imports its style module through an unresolved workspace
// alias (`@/styles/...` with no tsconfig/bundler path mapping wired in) must NOT have every
// selector dimmed `unusedSelector`. References/goto stay lenient with the unresolved target, so
// the negative assertion has to be conservative too: an unresolvable style import means the file
// is "possibly using" its selectors, and the lint is suppressed for that target.
#[test]
fn style_diagnostics_alias_import_suppresses_unused_selector_fp() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/a.module.scss".to_string(),
        style_source: ".foo { color: red; }\n.bar { color: blue; }\n".to_string(),
    }];
    // `@/styles/a.module.scss` is a workspace alias; without path mappings it does not resolve to
    // any in-graph style path, so the `cx('foo')` usage cannot be attributed to a module.
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/component.tsx".to_string(),
        source_source: r#"import classNames from 'classnames/bind';
import styles from '@/styles/a.module.scss';
const cx = classNames.bind(styles);
export default () => <span className={cx('foo')} />;"#
            .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/a.module.scss",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("alias-import workspace style diagnostics")?;

    // FP gone: neither selector is dimmed, even though only `.foo` is referenced — because we
    // cannot resolve the alias we refuse to assert ANY selector is unused.
    assert!(
        unused_selector_messages(&diagnostics).is_empty(),
        "alias-import doc must not dim any selector: {:?}",
        unused_selector_messages(&diagnostics)
    );
    Ok(())
}

// RFC-0007-J (#50) over-correction guard: when the same style module is imported through a
// RESOLVABLE relative specifier, a genuinely-unused selector MUST still flag `unusedSelector`.
// The alias safety net must not silence true positives in correctly-resolved modules, and a
// non-style unresolved import (e.g. `react`) must not trip the safety net either.
#[test]
fn style_diagnostics_resolved_import_still_flags_unused_selector() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/a.module.scss".to_string(),
        style_source: ".foo { color: red; }\n.bar { color: blue; }\n".to_string(),
    }];
    // A resolvable relative import alongside a non-style unresolved import (`react`). The relative
    // style import resolves, so usage is attributable and the safety net does NOT engage.
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/component.tsx".to_string(),
        source_source: r#"import React from 'react';
import styles from './a.module.scss';
export default () => <span className={styles.foo} />;"#
            .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/workspace/src/a.module.scss",
        sources.as_slice(),
        source_documents.as_slice(),
        &[],
        None,
    )
    .ok_or("resolved-import workspace style diagnostics")?;

    // True positive preserved: `.foo` is used, `.bar` is genuinely unused and still flagged.
    assert_eq!(
        unused_selector_messages(&diagnostics),
        vec!["Selector '.bar' is declared but never used."],
        "resolved import must still flag the genuinely-unused .bar",
    );
    Ok(())
}

// RFC-0007-J (#50) root fix: when the workspace's tsconfig path mappings ARE wired in, the alias
// import `@/styles/a.module.scss` resolves to its real module, so the unused-selector usage
// collector attributes `cx('foo')` precisely — exactly like the reference/goto path. The lint then
// stays accurate rather than being globally suppressed: the used `.foo` is NOT dimmed, but the
// genuinely-unused `.bar` IS still flagged.
#[test]
fn style_diagnostics_alias_import_resolves_with_path_mappings() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/styles/a.module.scss".to_string(),
        style_source: ".foo { color: red; }\n.bar { color: blue; }\n".to_string(),
    }];
    let source_documents = vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/src/component.tsx".to_string(),
        source_source: r#"import classNames from 'classnames/bind';
import styles from '@/styles/a.module.scss';
const cx = classNames.bind(styles);
export default () => <span className={cx('foo')} />;"#
            .to_string(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }];
    // tsconfig `paths`: `@/*` -> `src/*` rooted at the workspace, so `@/styles/a.module.scss`
    // resolves to `/workspace/src/styles/a.module.scss`.
    let resolution_inputs = crate::OmenaQueryStyleResolutionInputsV0 {
        tsconfig_path_mappings: vec![crate::OmenaQueryTsconfigPathMappingV0 {
            base_path: "/workspace".to_string(),
            pattern: "@/*".to_string(),
            target_patterns: vec!["src/*".to_string()],
        }],
        ..Default::default()
    };

    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs(
            "/workspace/src/styles/a.module.scss",
            sources.as_slice(),
            source_documents.as_slice(),
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Ignored,
            &[],
            &resolution_inputs,
        )
        .ok_or("alias-import workspace style diagnostics with path mappings")?;

    // Precise (not merely suppressed): `.foo` used -> not dimmed; `.bar` unused -> flagged.
    assert_eq!(
        unused_selector_messages(&diagnostics),
        vec!["Selector '.bar' is declared but never used."],
        "resolved alias import must dim only the genuinely-unused .bar: {:?}",
        unused_selector_messages(&diagnostics)
    );
    Ok(())
}

fn missing_keyframes_messages(diagnostics: &[crate::OmenaQueryStyleDiagnosticV0]) -> Vec<&str> {
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingKeyframes")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

fn missing_custom_property_messages(
    diagnostics: &[crate::OmenaQueryStyleDiagnosticV0],
) -> Vec<&str> {
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingCustomProperty")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

// RFC-0007-C / #43 C1: a vendor-prefixed `@-webkit-keyframes spin` resolves the
// `animation: spin` reference — no false `missingKeyframes`.
#[test]
fn vendor_prefixed_keyframes_suppress_missing_keyframes_fp() -> Result<(), &'static str> {
    let source = "@-webkit-keyframes spin { from { opacity: 0; } to { opacity: 1; } }\n.x { animation: spin 1s linear; }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    assert!(missing_keyframes_messages(&diagnostics.diagnostics).is_empty());
    Ok(())
}

// RFC-0007-C / #43 C1 over-correction guard: an animation referencing a keyframes name
// declared by NO at-rule (prefixed or not) must still fire `missingKeyframes`.
#[test]
fn truly_missing_keyframes_still_fires() -> Result<(), &'static str> {
    let source = ".x { animation: spin 1s linear; }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    assert_eq!(
        missing_keyframes_messages(&diagnostics.diagnostics),
        vec!["@keyframes 'spin' not found in this file."]
    );
    Ok(())
}

// RFC-0007-C / #43 C2: an interpolated animation name emits no keyframes reference on the
// literal fragment, so no `missingKeyframes` fires.
#[test]
fn interpolated_animation_name_suppresses_missing_keyframes_fp() -> Result<(), &'static str> {
    for source in [
        "$p: brand; .x { animation: #{$p}-spin 1s; }",
        "$p: brand; .x { animation: spin-#{$p} 1s; }",
        "$p: brand; .x { animation-name: #{$p}-spin; }",
    ] {
        let candidates =
            crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
                .ok_or("style candidates")?;
        let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
            "file:///workspace/src/Component.module.scss",
            source,
            candidates.candidates.as_slice(),
        );
        assert!(
            missing_keyframes_messages(&diagnostics.diagnostics).is_empty(),
            "unexpected missingKeyframes for {source:?}"
        );
    }
    Ok(())
}

// RFC-0007-C / #43 C3: `var(--undeclared, blue)` with a fallback does not fire
// `missingCustomProperty` (the fallback guarantees a value).
#[test]
fn var_fallback_suppresses_missing_custom_property_fp() -> Result<(), &'static str> {
    let source = ".x { --declared: red; color: var(--undeclared, blue); }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_missing_custom_property_diagnostics(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    assert!(missing_custom_property_messages(&diagnostics).is_empty());
    Ok(())
}

// RFC-0007-C / #43 C3 over-correction guard: a fallback-less `var(--undeclared)` still
// fires, and per-`var()` scoping keeps a nested fallback-less `var(--b)` live in
// `var(--a, var(--b))` (the outer `--a` is the only one suppressed).
#[test]
fn fallback_less_var_still_fires_missing_custom_property() -> Result<(), &'static str> {
    let source = ".x { --declared: red; color: var(--undeclared); }";
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", source)
            .ok_or("style candidates")?;
    let diagnostics = crate::summarize_omena_query_missing_custom_property_diagnostics(
        "file:///workspace/src/Component.module.scss",
        source,
        candidates.candidates.as_slice(),
    );
    assert_eq!(
        missing_custom_property_messages(&diagnostics),
        vec!["CSS custom property '--undeclared' not found in indexed style tokens."]
    );

    let nested = ".x { --declared: red; color: var(--a, var(--b)); }";
    let nested_candidates =
        crate::summarize_omena_query_style_hover_candidates("Component.module.scss", nested)
            .ok_or("style candidates")?;
    let nested_diagnostics = crate::summarize_omena_query_missing_custom_property_diagnostics(
        "file:///workspace/src/Component.module.scss",
        nested,
        nested_candidates.candidates.as_slice(),
    );
    assert_eq!(
        missing_custom_property_messages(&nested_diagnostics),
        vec!["CSS custom property '--b' not found in indexed style tokens."]
    );
    Ok(())
}

fn unused_selector_messages(summary: &OmenaQueryStyleDiagnosticsForFileV0) -> Vec<&str> {
    summary
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "unusedSelector")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

fn sass_use_cycle_messages(summary: &OmenaQueryStyleDiagnosticsForFileV0) -> Vec<&str> {
    summary
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "sassUseCycle")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

// RFC-0007-E2 (#45): the `@use`/`@forward` cycle signal is already computed in
// `summarize_sass_module_cross_file_resolution` but no diagnostic read it. The cross-file
// resolution is `error`-severity in dart-sass; this proves the now-wired consumer fires on a real
// `a <-> b` module loop and anchors to the `@use` statement that closes it.
#[test]
fn style_diagnostics_for_workspace_file_flag_sass_use_cycle() -> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_a.scss".to_string(),
            style_source: r#"@use "./b";"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_b.scss".to_string(),
            style_source: r#"@use "./a";"#.to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/_a.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"sassUseCycleDiagnostics")
    );
    let cycle_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "sassUseCycle")
        .collect::<Vec<_>>();
    assert_eq!(cycle_diagnostics.len(), 1, "exactly one cycle on _a.scss");
    let cycle = cycle_diagnostics[0];
    assert_eq!(cycle.severity, "error");
    assert!(
        cycle.message.contains("/tmp/_a.scss")
            && cycle.message.contains("/tmp/_b.scss")
            && cycle.message.contains("Sass module loop"),
        "message names the loop: {}",
        cycle.message
    );
    // The squiggle must land on the `@use "./b";` statement, not the whole file.
    assert_eq!(cycle.range.start.line, 0);
    assert!(cycle.range.end.character > cycle.range.start.character);
    Ok(())
}

#[cfg(feature = "hypergraph-monotone-fact-propagation")]
#[test]
fn style_diagnostics_for_workspace_file_flags_unified_cross_file_composes_cycle()
-> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/a.module.scss".to_string(),
            style_source: r#".a { composes: b from "./b.module.scss"; }"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/b.module.scss".to_string(),
            style_source: r#".b { composes: a from "./a.module.scss"; }"#.to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/a.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"crossFileSccDiagnostics")
    );
    let cycle = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "crossFileStyleCycle")
        .ok_or("cross-file style cycle diagnostic")?;
    assert_eq!(cycle.severity, "warning");
    assert!(
        cycle.message.contains("/tmp/a.module.scss")
            && cycle.message.contains("/tmp/b.module.scss")
            && cycle.message.contains("composesExternal"),
        "message names the unified graph cycle: {}",
        cycle.message
    );
    let evidence = cycle
        .cross_file_scc
        .as_ref()
        .ok_or("cross-file SCC evidence")?;
    assert_eq!(evidence.feature_gate, "cross-file-scc-v0");
    assert_eq!(evidence.claim_level, "fixtureWitnessExactTarjanScc");
    assert_eq!(evidence.connectivity_backend, "exactTarjanScc");
    assert_eq!(evidence.polylog_bound_scope, "notClaimedExactTraversal");
    assert!(!evidence.theorem_claimed);
    assert!(evidence.cross_file);
    assert!(evidence.edge_kinds.contains(&"composesExternal"));
    Ok(())
}

// Self-loop (`@use './self'`) is likewise a hard error in dart-sass.
#[test]
fn style_diagnostics_for_workspace_file_flag_sass_use_self_loop() -> Result<(), &'static str> {
    let sources = vec![OmenaQueryStyleSourceInputV0 {
        style_path: "/tmp/_self.scss".to_string(),
        style_source: r#"@use "./self";"#.to_string(),
    }];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/_self.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;

    let messages = sass_use_cycle_messages(&diagnostics);
    assert_eq!(messages.len(), 1, "self-loop emits one cycle: {messages:?}");
    assert!(messages[0].contains("/tmp/_self.scss"));
    Ok(())
}

// Over-correction guard (#45): an acyclic `a -> b -> c` `@use` chain MUST emit no cycle
// diagnostic. A fix that silenced the FP by suppressing genuine cycles would also break the test
// above; this proves the consumer is cycle-discriminating, not blanket-silent.
#[test]
fn style_diagnostics_for_workspace_file_acyclic_use_chain_has_no_cycle() -> Result<(), &'static str>
{
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_a.scss".to_string(),
            style_source: r#"@use "./b";"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_b.scss".to_string(),
            style_source: r#"@use "./c";"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_c.scss".to_string(),
            style_source: r#"$gap: 1rem;"#.to_string(),
        },
    ];

    for entry in ["/tmp/_a.scss", "/tmp/_b.scss", "/tmp/_c.scss"] {
        let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
            entry,
            sources.as_slice(),
            &[],
            &[],
            None,
        )
        .ok_or("workspace diagnostics")?;
        assert!(
            sass_use_cycle_messages(&diagnostics).is_empty(),
            "acyclic chain must not flag {entry}: {:?}",
            sass_use_cycle_messages(&diagnostics)
        );
    }
    Ok(())
}

// RFC-0007-E1 (#45): `@extend` target validation.
#[test]
fn missing_extend_target_fires_on_unresolved_non_optional_targets() {
    let messages = crate::summarize_omena_query_missing_extend_target_diagnostics(
        "App.module.scss",
        ".a { @extend %nonexistent; } .b { @extend .missing; }",
    )
    .into_iter()
    .map(|diagnostic| {
        assert_eq!(diagnostic.code, "missingExtendTarget");
        assert_eq!(diagnostic.severity, "error");
        diagnostic.message
    })
    .collect::<Vec<_>>();
    assert_eq!(messages.len(), 2);
    assert!(
        messages
            .iter()
            .any(|message| message.contains("'%nonexistent'"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("'.missing'"))
    );
}

#[test]
fn missing_extend_target_skips_valid_targets_and_optional_flag() {
    // A resolvable `%real` / `.base`, and a missing-but-`!optional` target, all stay silent.
    let diagnostics = crate::summarize_omena_query_missing_extend_target_diagnostics(
        "App.module.scss",
        "%real { color: red; } .base { color: blue; } \
         .a { @extend %real; } .b { @extend .base; } .c { @extend %gone !optional; }",
    );
    assert!(
        diagnostics.is_empty(),
        "valid + optional extends must not fire: {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn missing_extend_target_keeps_placeholder_and_class_namespaces_distinct() {
    // `%foo` declared but `.foo` extended: dart-sass errors (the class selector does not exist).
    let diagnostics = crate::summarize_omena_query_missing_extend_target_diagnostics(
        "App.module.scss",
        "%foo { color: red; } .b { @extend .foo; }",
    );
    assert_eq!(diagnostics.len(), 1);
    assert!(diagnostics[0].message.contains("'.foo'"));
}

#[test]
fn missing_extend_target_workspace_resolves_cross_file_placeholder() -> Result<(), &'static str> {
    // A `%base` declared in an imported partial must NOT false-positive; a target declared nowhere
    // in the corpus still fires.
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: "@use \"base\";\n.a { @extend %base; }\n.b { @extend %gone; }"
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_base.scss".to_string(),
            style_source: "%base { color: red; }".to_string(),
        },
    ];
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let extend_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExtendTarget")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(extend_messages.len(), 1, "got {extend_messages:?}");
    assert!(extend_messages[0].contains("'%gone'"));
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"missingExtendTargetDiagnostics")
    );
    Ok(())
}

#[test]
fn missing_extend_target_workspace_fires_on_unrelated_non_imported_placeholder()
-> Result<(), &'static str> {
    // RFC-0007-E1 (#45): an `@extend %lonely` where `%lonely` is declared ONLY in an unrelated file
    // that the target does NOT `@use`/`@forward`/`@import` must fire — the corpus-wide union used to
    // (wrongly) suppress it. The over-correction guard: a `%shared` placeholder that IS reachable via
    // `@use "shared"` stays silent in the same file.
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: "@use \"shared\";\n.a { @extend %shared; }\n.b { @extend %lonely; }"
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_shared.scss".to_string(),
            style_source: "%shared { color: red; }".to_string(),
        },
        // Unrelated: declares `%lonely` but is never imported by App.module.scss.
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/unrelated.module.scss".to_string(),
            style_source: "%lonely { color: blue; }".to_string(),
        },
    ];
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let extend_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExtendTarget")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    // Exactly the unrelated-file target fires; the reachable `%shared` stays silent.
    assert_eq!(extend_messages.len(), 1, "got {extend_messages:?}");
    assert!(
        extend_messages[0].contains("'%lonely'"),
        "got {extend_messages:?}"
    );
    Ok(())
}

#[test]
fn missing_extend_target_workspace_resolves_class_through_transitive_forward()
-> Result<(), &'static str> {
    // RFC-0007-E1 (#45): a class reachable through a transitive `@forward` chain (App -> mid ->
    // leaf) must NOT fire — the closure walk follows resolved `@use`/`@forward` edges transitively.
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: "@use \"mid\";\n.a { @extend .leaf; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_mid.scss".to_string(),
            style_source: "@forward \"leaf\";".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_leaf.scss".to_string(),
            style_source: ".leaf { color: red; }".to_string(),
        },
    ];
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let extend_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExtendTarget")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert!(
        extend_messages.is_empty(),
        "transitively-reachable .leaf must not fire: {extend_messages:?}"
    );
    Ok(())
}

// A placeholder reachable only through a tsconfig-aliased `@use` must not
// produce an `@extend` error once path mappings reach the dependency walk.
// A target absent from the whole closure must still report in the same file.
#[test]
fn missing_extend_target_workspace_resolves_placeholder_behind_tsconfig_alias()
-> Result<(), &'static str> {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/App.module.scss".to_string(),
            style_source: "@use \"@app/base\";\n.a { @extend %base; }\n.b { @extend %gone; }"
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/app/_base.scss".to_string(),
            style_source: "%base { color: red; }".to_string(),
        },
    ];
    // tsconfig `paths`: `@app/*` -> `src/app/*` rooted at the workspace, so `@app/base` resolves
    // to `/workspace/src/app/_base.scss`.
    let resolution_inputs = crate::OmenaQueryStyleResolutionInputsV0 {
        tsconfig_path_mappings: vec![crate::OmenaQueryTsconfigPathMappingV0 {
            base_path: "/workspace".to_string(),
            pattern: "@app/*".to_string(),
            target_patterns: vec!["src/app/*".to_string()],
        }],
        ..Default::default()
    };
    let diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs(
            "/workspace/src/App.module.scss",
            sources.as_slice(),
            &[],
            &[],
            None,
            crate::OmenaQueryExternalModuleModeV0::Ignored,
            &[],
            &resolution_inputs,
        )
        .ok_or("aliased workspace extend-target diagnostics")?;
    let extend_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingExtendTarget")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    // `%base` resolves through the alias -> silent; `%gone` is genuinely missing -> still fires.
    assert_eq!(extend_messages.len(), 1, "got {extend_messages:?}");
    assert!(
        extend_messages[0].contains("'%gone'"),
        "got {extend_messages:?}"
    );
    Ok(())
}

// RFC-0007-E3 (#45): unresolved workspace-local Sass `@import`/`@use`.
#[test]
fn unresolved_sass_import_fires_on_local_path_but_not_external_or_bare() -> Result<(), &'static str>
{
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/App.module.scss".to_string(),
            style_source: "@import \"./missing\";\n@use \"../gone\";\n@use \"sass:math\";\n\
                           @import \"https://cdn.example/x.css\";\n@import \"bare-partial\";\n\
                           @use \"./present\";\n.a { color: red; }"
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_present.scss".to_string(),
            style_source: "$x: 1;".to_string(),
        },
    ];
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/App.module.scss",
        sources.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("workspace diagnostics")?;
    let module_messages = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missing-module")
        .map(|diagnostic| {
            assert_eq!(diagnostic.severity, "error");
            diagnostic.message.as_str()
        })
        .collect::<Vec<_>>();
    // Only the relative `./missing` and `../gone` fire; sass:/https/bare-partial/resolved stay silent.
    assert_eq!(module_messages.len(), 2, "got {module_messages:?}");
    assert!(
        module_messages
            .iter()
            .any(|message| message.contains("'./missing'"))
    );
    assert!(
        module_messages
            .iter()
            .any(|message| message.contains("'../gone'"))
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"unresolvedSassImportDiagnostics")
    );
    Ok(())
}

// RFC-0007-E4 (#45): nested `@at-root <selector> {}` is included in cascade analysis.
#[test]
fn at_root_selector_block_is_included_in_cascade_analysis() {
    let candidates = crate::summarize_omena_query_style_hover_candidates("App.module.scss", "")
        .map(|summary| summary.candidates)
        .unwrap_or_default();
    let fired = crate::summarize_omena_query_style_diagnostics_for_file(
        "App.module.scss",
        ".a { @at-root .b { color: red; color: blue; } }",
        candidates.as_slice(),
    );
    let codes = fired
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<Vec<_>>();
    assert!(
        codes.contains(&"unreachableDeclaration"),
        "duplicate `color` inside @at-root .b must be analyzed: {codes:?}"
    );

    // Control: a non-duplicate @at-root selector block must NOT fire.
    let clean = crate::summarize_omena_query_style_diagnostics_for_file(
        "App.module.scss",
        ".a { @at-root .b { color: red; } }",
        candidates.as_slice(),
    );
    assert!(
        clean
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "unreachableDeclaration"),
        "non-duplicate @at-root block must stay clean: {:?}",
        clean
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn cascade_smt_violation_surfaces_for_unsatisfiable_box_shorthand_obligation()
-> Result<(), &'static str> {
    // #38 / L8: the SMT precision-checker family is wired onto the real product
    // path. A selector that declares the complete canonical `margin` longhand
    // quartet is a box-shorthand combination candidate; the
    // omena-query-checker-orchestrator smt-gate builds the canonical obligation
    // from the parsed longhands and runs the real evaluate_omena_checker_smt_rules
    // mechanism. Default builds use the product-owned propositional backend;
    // opt-in `smt-z3` builds route this product gate through the z3 backend.
    //
    // Here the last longhand is `!important`, so the obligation's
    // `no-important-longhand` precondition is violated, the backend verdict on the
    // conjunction is Unsat, and `cascadeSmtViolation` is surfaced. (Deep-analysis
    // only — the diagnostic is off on the default surface.)
    let unsat = r#"
.box {
  margin-top: 1px;
  margin-right: 2px;
  margin-bottom: 3px;
  margin-left: 4px !important;
}
"#;
    let unsat_candidates =
        crate::summarize_omena_query_style_hover_candidates("Box.module.css", unsat)
            .ok_or("unsat candidates")?;

    // Default surface: the SMT theory diagnostic must NOT appear.
    let default_diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
        "file:///workspace/src/Box.module.css",
        unsat,
        unsat_candidates.candidates.as_slice(),
    );
    assert!(
        default_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "cascadeSmtViolation"),
        "smt violation must be off on the default surface: {:?}",
        default_diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );

    // Deep-analysis surface: the real Unsat verdict surfaces the violation, with
    // the orchestrator gate + backend-check provenance attached.
    let deep_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Box.module.css",
            unsat,
            unsat_candidates.candidates.as_slice(),
            true,
        );
    let smt_violation = deep_diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "cascadeSmtViolation")
        .ok_or("cascadeSmtViolation must fire on an unsatisfiable box-shorthand obligation")?;
    assert_eq!(smt_violation.severity, "warning");
    assert!(
        smt_violation
            .provenance
            .contains(&"omena-query-checker-orchestrator.smt-gate"),
        "smt-gate provenance must be attached: {:?}",
        smt_violation.provenance
    );
    assert!(
        smt_violation
            .provenance
            .contains(&"omena-smt.backend-check"),
        "omena-smt.backend-check mechanism provenance must be attached: {:?}",
        smt_violation.provenance
    );
    assert!(
        smt_violation
            .provenance
            .contains(&if cfg!(feature = "smt-z3") {
                "omena-smt.backend.z3"
            } else {
                "omena-smt.backend.stub"
            }),
        "active backend provenance must be attached: {:?}",
        smt_violation.provenance
    );

    // Satisfiable counterpart: the SAME canonical `margin` quartet with no
    // `!important` longhand and adjacent source order. Every precondition holds,
    // the backend verdict is Sat, and nothing is surfaced even under deep
    // analysis. If the solver verdict were replaced by a constant the Unsat case
    // would still emit but so would this one — so a satisfiable obligation
    // emitting nothing is the mutation guard.
    let sat = r#"
.box {
  margin-top: 1px;
  margin-right: 2px;
  margin-bottom: 3px;
  margin-left: 4px;
}
"#;
    let sat_candidates = crate::summarize_omena_query_style_hover_candidates("Box.module.css", sat)
        .ok_or("sat candidates")?;
    let sat_diagnostics =
        crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
            "file:///workspace/src/Box.module.css",
            sat,
            sat_candidates.candidates.as_slice(),
            true,
        );
    assert!(
        sat_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "cascadeSmtViolation"),
        "a satisfiable box-shorthand obligation must surface no smt violation: {:?}",
        sat_diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn cascade_smt_layer_inversion_is_explicit_z3_product_lane() -> Result<(), &'static str> {
    // The first empty `base` layer block establishes base below utilities.
    // `utilities` then declares the winning layered value before `base` declares
    // a later source-order value. Flattening layer boundaries would therefore
    // invert the winner. The default build stays solver-free and does not emit;
    // the `smt-z3` feature routes the same query diagnostic path through z3 and
    // surfaces the inversion as `cascadeSmtViolation`.
    let source = r#"
@layer base {}
@layer utilities {
  .box { color: blue; }
}
@layer base {
  .box { color: red; }
}
"#;
    let candidates =
        crate::summarize_omena_query_style_hover_candidates("Layered.module.css", source)
            .ok_or("layered candidates")?;
    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
        "file:///workspace/src/Layered.module.css",
        source,
        candidates.candidates.as_slice(),
        true,
    );
    let smt_diagnostics = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "cascadeSmtViolation")
        .collect::<Vec<_>>();

    if cfg!(feature = "smt-z3") {
        let smt_violation = smt_diagnostics
            .first()
            .ok_or("smt-z3 product lane must surface layer inversion")?;
        assert!(
            smt_violation.message.contains("@layer ordering inversion"),
            "diagnostic must explain the layer inversion: {}",
            smt_violation.message
        );
        assert!(
            smt_violation.provenance.contains(&"omena-smt.backend.z3"),
            "z3 backend provenance must be attached: {:?}",
            smt_violation.provenance
        );
        assert!(
            smt_violation
                .provenance
                .contains(&"omena-query-checker-orchestrator.smt-layer-inversion-gate"),
            "layer inversion product gate provenance must be attached: {:?}",
            smt_violation.provenance
        );
        assert!(
            smt_violation
                .provenance
                .contains(&"omena-smt.layer-flatten-inversion"),
            "layer inversion mechanism provenance must be attached: {:?}",
            smt_violation.provenance
        );
    } else {
        assert!(
            smt_diagnostics.is_empty(),
            "default solver-free product scope must not emit z3-only layer inversion diagnostics: {:?}",
            smt_diagnostics
        );
    }
    Ok(())
}

// L0 (#33): two cross-file CSS modules that resolve a SHARED `(selector, property)`
// cascade outcome to DIFFERENT winning values must surface a cross-file
// `replicaEnsembleInconsistency`, while modules that agree on every shared outcome
// must NOT — the only difference between the two fixtures below is the winning
// `color` value in the imported module, so the diagnostic is driven by the real
// per-file cascade winners, not by structure.
#[test]
fn cross_file_replica_ensemble_inconsistency_fires_on_disagreeing_modules()
-> Result<(), &'static str> {
    let disagreeing = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/app.module.scss".to_string(),
            style_source: r#"@use "./theme";
.button { color: red; }
.button { color: green; }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_theme.scss".to_string(),
            // Same `.button { color }` site, but this module's cascade resolves it to
            // blue — a genuine cross-module disagreement on the shared outcome.
            style_source: r#".button { color: red; }
.button { color: blue; }"#
                .to_string(),
        },
    ];

    let diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/app.module.scss",
        disagreeing.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("disagreeing workspace diagnostics")?;

    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"crossFileReplicaEnsembleDiagnostics"),
        "the cross-file replica-ensemble surface must be advertised"
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"crossFileReplicaEnsembleHintScope"),
        "the cross-file replica-ensemble scope must be advertised as a hint"
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "replicaEnsembleInconsistency"),
        "disagreeing modules must surface replicaEnsembleInconsistency (got {:?})",
        diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );
    let diagnostic = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "replicaEnsembleInconsistency")
        .expect("replica ensemble diagnostic");
    assert_eq!(diagnostic.severity, "hint");
    assert!(
        diagnostic
            .message
            .contains("not a default product decision mechanism"),
        "diagnostic must expose the product hint scope, got {:?}",
        diagnostic.message
    );

    // Consistent variant: the imported module now resolves `.button { color }` to the
    // SAME winner (green) as the target. Same files, same graph, same site — only the
    // winning value agrees, so nothing must surface.
    let consistent = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/app.module.scss".to_string(),
            style_source: r#"@use "./theme";
.button { color: red; }
.button { color: green; }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_theme.scss".to_string(),
            style_source: r#".button { color: red; }
.button { color: green; }"#
                .to_string(),
        },
    ];

    let consistent_diagnostics = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
        "/tmp/app.module.scss",
        consistent.as_slice(),
        &[],
        &[],
        None,
    )
    .ok_or("consistent workspace diagnostics")?;

    assert!(
        consistent_diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "replicaEnsembleInconsistency"),
        "modules that agree on every shared cascade outcome must NOT surface \
         replicaEnsembleInconsistency (got {:?})",
        consistent_diagnostics
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );

    Ok(())
}

#[test]
fn module_flow_keys_use_reaching_values_without_authorizing_partial_rename()
-> Result<(), &'static str> {
    let path = "/workspace/src/a.module.css";
    let styles = [OmenaQueryStyleSourceInputV0 {
        style_path: path.into(),
        style_source: ".foo{color:red}.bar{color:blue}.other{color:black}".into(),
    }];
    for (body, expected) in [
        ("let key='foo'; if(a) key='bar';", true),
        ("let v='foo'; if(a) v='bar'; const key=v;", true),
        ("const key=a?'foo':'bar';", true),
        ("let key='foo'; if(a) key=x;", false),
        ("let key='foo'; while(a){key='bar'; break}", false),
        ("const pick=()=>a?'foo':'bar'; const key=pick();", false),
        (
            "let key='foo';const cb=()=>{key='bar'};external(cb);",
            false,
        ),
    ] {
        let docs = [OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/src/view.tsx".into(),
            source_source: format!(
                "import s from './a.module.css'; function View(a,x){{{body}return s[key];}}"
            ),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        }];
        let got = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
            path,
            &styles,
            &docs,
            &[],
            None,
        )
        .ok_or("diagnostics")?;
        let want = if expected {
            vec!["Selector '.other' is declared but never used."]
        } else {
            vec![]
        };
        assert_eq!(unused_selector_messages(&got), want, "{body}");
        if expected {
            let edit = crate::summarize_omena_query_rename_plan_for_workspace_class(
                "foo",
                "next",
                Some(path),
                &styles,
                &docs,
                &[],
            );
            assert!(edit.edits.is_empty(), "{body}: {edit:?}");
        }
    }
    Ok(())
}

#[test]
fn sass_lexical_scopes_preserve_shadow_capture_and_actual_unbound_spans() {
    for (src, absent) in [
        (".a{$x:red;color:$x}.b{color:$x}", vec!["$x"]),
        ("$x:red;.a{$x:blue;color:$x}.b{color:$x}", vec![]),
        (".a{color:$x}$x:red", vec!["$x"]),
        ("$x:$x;", vec!["$x"]),
        (
            "$x:1;@for $x from $x through 2 {.a{color:$x}} .b{color:$x}",
            vec![],
        ),
        (
            "@for $x from $x through 2 {.a{color:$x}} .b{color:$x}",
            vec!["$x", "$x"],
        ),
        (
            "@each $x,$y in ((1,2),){.a{top:$x;left:$y}}.b{left:$y}",
            vec!["$y"],
        ),
        ("@if true {$x:red;} .b{color:$x}", vec!["$x"]),
        ("$x:null;@if true {$x:red;} .b{color:$x}", vec![]),
        ("@mixin a($x){.a{color:$x}} .b{color:$x}", vec!["$x"]),
        ("@mixin a(){.a{color:$x}} $x:red; @include a();", vec![]),
        (
            "@mixin a($x: $missing, $y: $x){color:$y;} .b{@include a();}",
            vec!["$missing"],
        ),
        (
            "@mixin a($x){} @include a($x: 42); .b{color:$x}",
            vec!["$x"],
        ),
        (
            "@mixin a($v...){@content;} @include a() using ($a){color:$a;} .b{top:$a}",
            vec!["$a"],
        ),
        ("@mixin a($x){} @include a($x: $ghost);", vec!["$ghost"]),
        (
            "@use 'sass:color' as c; .b{color:c.is_in_gamut(blue)}",
            vec![],
        ),
        (
            "@use 'sass:color'; .b{color:color.hsl(0,0%,50%)}",
            vec!["hsl"],
        ),
    ] {
        let path = "/tmp/app.scss";
        let file = OmenaQueryStyleSourceInputV0 {
            style_path: path.to_string(),
            style_source: src.to_string(),
        };
        for diagnostics in [
            crate::summarize_omena_query_missing_sass_symbol_diagnostics(path, src),
            crate::summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
                path,
                &[file],
                &[],
            ),
        ] {
            let actual = diagnostics
                .iter()
                .map(|d| &src[d.range.start.character..d.range.end.character])
                .collect::<Vec<_>>();
            assert_eq!(actual, absent, "{src} => {diagnostics:?}");
            if absent.len() == 1 {
                assert_eq!(
                    diagnostics[0].range.start.character,
                    if src == ".a{color:$x}$x:red" {
                        src.find(absent[0])
                    } else {
                        src.rfind(absent[0])
                    }
                    .unwrap_or_default(),
                    "{src}"
                );
            }
        }
    }
}

#[test]
fn sass_graph_exports_do_not_include_private_members_or_lexical_locals() {
    let target = "/tmp/app.scss";
    let files = [
        OmenaQueryStyleSourceInputV0 {
            style_path: target.into(),
            style_source: "@use './lib' as l;.a{color:l.$foo_bar;top:l.$hidden;left:l.$_private}"
                .into(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/tmp/_lib.scss".into(),
            style_source: "$foo-bar:red; $_private:0; .s{$hidden:1px;}".into(),
        },
    ];
    let ds = crate::summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
        target,
        &files,
        &[],
    );
    assert_eq!(ds.len(), 2, "{ds:?}");
    assert!(ds[0].message.contains("hidden"));
    assert!(ds[1].message.contains("_private"));
}

#[test]
fn sass_forward_filters_match_the_exposed_kind_and_fold_only_members() {
    let target = "/tmp/app.scss";
    for (selector, missing) in [
        ("show $ui-x-t_ink", vec![2, 3]),
        ("hide ui_x-t_ink", vec![2, 3]),
        ("show ui_x-t-ink", vec![1]),
        ("hide $ui-x-t-ink", vec![1]),
        ("show t-ink", vec![1, 2, 3]),
        ("show $t-ink", vec![1, 2, 3]),
        ("show $ui_x-t-ink, ui-x-t_ink", vec![]),
    ] {
        let files = [
            OmenaQueryStyleSourceInputV0 {
                style_path: target.into(),
                style_source: "@use './index' as theme_a; .a {\ncolor:theme_a.$ui_x-t-ink;\n@include theme_a.ui-x-t_ink;\nbackground: theme_a.ui-x-t-ink();\n}".into(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/_index.scss".into(),
                style_source: format!("@forward './lib' as ui_x-* {selector};"),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/_lib.scss".into(),
                style_source: "$t_ink:red; @mixin t_ink {color:red;} @function t_ink(){@return blue;}".into(),
            },
        ];
        let ds = crate::summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
            target,
            &files,
            &[],
        );
        assert_eq!(
            ds.iter().map(|d| d.range.start.line).collect::<Vec<_>>(),
            missing,
            "{selector}: {ds:?}"
        );
    }
}

#[test]
fn sass_static_interface_requires_selected_dependencies_even_when_its_lock_matches()
-> Result<(), Box<dyn std::error::Error>> {
    use omena_sif::{
        OmenaSifSourceSyntaxV1, OmenaSifStaticGeneratorInputV1, generate_static_omena_sif_v1,
        read_omena_sif_json_v1, write_omena_sif_json_v1,
    };
    let make = |url: &str,
                source: &str|
     -> Result<crate::OmenaQueryExternalSifInputV0, serde_json::Error> {
        let artifact = generate_static_omena_sif_v1(OmenaSifStaticGeneratorInputV1 {
            source,
            canonical_url: url,
            syntax: OmenaSifSourceSyntaxV1::Scss,
        })?;
        Ok(crate::OmenaQueryExternalSifInputV0 {
            canonical_url: url.into(),
            sif: read_omena_sif_json_v1(&write_omena_sif_json_v1(&artifact)?)?,
            admitted_resolution_edges: vec![],
        })
    };
    let base = make(
        "brand/base",
        "$t_ink:#f00 !default; $-secret:#fff; @mixin t_ink {} @function t_ink(){@return 1}",
    )?;
    let alias = make("brand/mid", "@forward 'brand/base' as _p-*;")?;
    let again = make("brand/index", "@forward 'brand/mid' as q-*;")?;
    let rebound = make("brand/base", "$t_ink:red !default;$t-ink:blue;")?;
    let root = make(
        "brand/index",
        "@forward 'brand/base' as ui_x-* show $ui-x-t_ink; $own:red;",
    )?;
    let plain = make("brand/index", "@use 'brand/base' as base; $own:red;")?;
    let cycle = make("brand/base", "@forward 'brand/index'; $t-ink:red;")?;
    let configured = make(
        "brand/index",
        "@forward 'brand/base' with ($t-ink:#00f); $own:red;",
    )?;
    let composed = make("brand/index", "@forward 'brand/bridge'; $own:red;")?;
    let intermediate = make("brand/bridge", "@use 'brand/base' as b;")?;
    for artifact in [&root, &plain, &configured] {
        let bytes = write_omena_sif_json_v1(&artifact.sif)?;
        let lock = omena_sif::OmenaLockV1::new(vec![omena_sif::build_omena_lock_sif_entry_v1(
            "index.json",
            &artifact.sif,
        )?]);
        assert!(omena_sif::verify_omena_lock_frozen_v1(&lock, |_| Ok(bytes.clone())).verified);
    }
    let path = "/tmp/App.module.scss";
    let own = "@use 'brand/index' as t; .a{color:t.$own}";
    let diagnostics = |text: &str, sifs: &[crate::OmenaQueryExternalSifInputV0]| {
        crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            path,&[OmenaQueryStyleSourceInputV0{style_path:path.into(),style_source:text.into()}],&[],&[],None,
            crate::OmenaQueryExternalModuleModeV0::Sif,sifs)
            .map(|result|result.diagnostics).ok_or("no diagnostics")
    };
    let use_base = "@use 'brand/base' as t; .a{color:t.$t-ink}";
    let prefix = "@use 'brand/index' as t; .a{color:t.$ui_x-t-ink}";
    for (text, inputs, reason) in [
        (own, vec![&plain], "absent"),
        (own, vec![&root], "absent"),
        (own, vec![&composed, &intermediate], "absent"),
        (own, vec![&cycle, &root], "cycle"),
        (own, vec![&configured, &base], "configuration"),
        (
            "@use 'brand/base' as t with ($t-ink:#0f0);.a{color:t.$t-ink}",
            vec![&base],
            "configuration",
        ),
        (
            "@use 'brand/base' as t;.a{color:t.$-secret}",
            vec![&base],
            "only 0/1",
        ),
        (
            "@use 'brand/index' as t;.a{@include t.ui-x-t-ink}",
            vec![&root, &base],
            "only 0/1",
        ),
        (use_base, vec![&base], ""),
        (use_base, vec![&rebound], ""),
        (
            "@use 'brand/mid' as *; .a{color:$-p-t-ink}",
            vec![&base, &alias],
            "",
        ),
        (
            "@use 'brand/mid' as t; .a{color:t.$-p-t-ink}",
            vec![&base, &alias],
            "only 0/1",
        ),
        (
            "@use 'brand/index' as t; .a{color:t.$q--p-t-ink}",
            vec![&base, &alias, &again],
            "",
        ),
        (
            "@use 'brand/index' as t; .a{color:t.$q--p--secret}",
            vec![&base, &alias, &again],
            "only 0/1",
        ),
        (prefix, vec![&root, &base], ""),
        (own, vec![&plain, &base], ""),
        (own, vec![&composed, &base, &intermediate], ""),
    ] {
        let mut inputs = inputs.into_iter().cloned().collect::<Vec<_>>();
        for _ in 0..2 {
            let actual = diagnostics(text, &inputs)?;
            let boundaries: Vec<_> = actual
                .iter()
                .filter(|d| d.code.ends_with("ExternalSif") || d.code == "missingSassSymbol")
                .collect();
            assert_eq!(
                boundaries.len(),
                usize::from(!reason.is_empty()),
                "{text}, {reason}, {actual:?}"
            );
            if !reason.is_empty() {
                assert_eq!(boundaries[0].code, "partialExternalSif");
                assert!(boundaries[0].message.contains(reason), "{actual:?}");
            }
            inputs.reverse();
        }
    }
    // Two occurrences of the same specifier need separate coverage reports.
    let two =
        "@use 'brand/base' as a;\n@use 'brand/base' as b; .a{color:a.$t-ink; color:b.$unknown}";
    let actual = diagnostics(two, std::slice::from_ref(&base))?;
    assert_eq!(
        actual
            .iter()
            .filter(|d| d.code == "partialExternalSif")
            .map(|d| d.range.start.line)
            .collect::<Vec<_>>(),
        [1]
    );
    let mut tampered = base;
    tampered.sif.exports.variables.clear();
    assert!(
        diagnostics(use_base, &[tampered])?
            .iter()
            .any(|d| d.code == "staleExternalSif")
    );
    Ok(())
}

#[test]
fn sass_plain_import_neither_introduces_members_nor_claims_arbitrary_unqualified_reads()
-> Result<(), &'static str> {
    let path = "/tmp/Button.module.scss";
    for request in [
        "'./theme.css'",
        "'./theme' screen",
        "url('https://example.com/a.css')",
        "'https://example.com/x.css'",
        "'./theme'",
    ] {
        let sources = [
            OmenaQueryStyleSourceInputV0 {
                style_path: path.into(),
                style_source: format!(
                    "@import {request};\n.x{{color:$brand; background:$unknown}}"
                ),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/_theme.scss".into(),
                style_source: "$brand:red;".into(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/tmp/theme.css".into(),
                style_source: ".brand{color:red}".into(),
            },
        ];
        let actual=crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs(
            path,&sources,&[],&[],None,crate::OmenaQueryExternalModuleModeV0::Sif,&[])
            .ok_or("no diagnostics")?;
        let missing = actual
            .diagnostics
            .iter()
            .filter(|d| d.code == "missingSassSymbol")
            .count();
        assert_eq!(
            missing,
            if request == "'./theme'" { 1 } else { 2 },
            "{request}: {:?}",
            actual.diagnostics
        );
    }
    Ok(())
}

#[test]
fn sass_roots_report_the_same_ambiguous_and_missing_sites_before_and_after_workspace_analysis()
-> Result<(), &'static str> {
    let path = "file:///workspace/src/App.scss";
    let text = "@use 'tokens' as a;\n@use 'tokens' as b;\n@import './gone';\n@import './gone';\n@import './ghost.css';\n@use './ok' as x;\n";
    let style = |path: &str, text: &str| OmenaQueryStyleSourceInputV0 {
        style_path: path.to_owned(),
        style_source: text.to_owned(),
    };
    let sources = vec![
        style(path, text),
        style("file:///workspace/a/_tokens.scss", "$ink:red;"),
        style("file:///workspace/a/tokens.sass", "$ink: red\n"),
        style("file:///workspace/b/tokens.scss", "$ink:blue;"),
        style("file:///workspace/b/_ok.scss", "$ink:black;"),
    ];
    let engine = crate::OmenaWorkspaceEngineV0::default();
    for (roots, count) in [(["a", "b"], 2), (["b", "a"], 0), (["a", "b"], 2)] {
        let inputs = crate::OmenaQueryStyleResolutionInputsV0 {
            sass_load_paths: Some(roots.map(|n| format!("/workspace/{n}")).to_vec()),
            ..Default::default()
        };
        let fast = engine.target_sass_import_diagnostics(path, text, &sources, &inputs, &[]);
        let full=crate::summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs(
            path,&sources,&[],&[],None,crate::OmenaQueryExternalModuleModeV0::Ignored,&[],&inputs
        ).ok_or("expected workspace report")?;
        for diagnostics in [fast.as_slice(), full.diagnostics.as_slice()] {
            let mut sites = diagnostics
                .iter()
                .filter(|d| matches!(d.code, "missing-module" | "ambiguousSassModule"))
                .map(|d| {
                    if d.code == "ambiguousSassModule" {
                        assert!(
                            d.message.contains("/a/tokens.sass")
                                && d.message.contains("/a/_tokens.scss"),
                            "{d:?}"
                        );
                    }
                    (d.range.start.line, d.code)
                })
                .collect::<Vec<_>>();
            sites.sort();
            let mut expected = vec![(2, "missing-module"), (3, "missing-module")];
            if count == 2 {
                expected.extend([(0, "ambiguousSassModule"), (1, "ambiguousSassModule")]);
                expected.sort();
            }
            assert_eq!(sites, expected, "{roots:?}: {diagnostics:?}");
        }
    }
    Ok(())
}

#[test]
fn keyframes_follow_actual_sass_include_bindings_and_report_the_read_span() {
    for (producer, live, missing) in [
        (
            "@mixin k($n){@keyframes a-#{$n}{to{opacity:1}}}@include k(foo);",
            "a-foo",
            "a-bar",
        ),
        (
            "@mixin k($n:foo){@keyframes #{$n}{to{opacity:1}}}@include k;",
            "foo",
            "bar",
        ),
        (
            "@mixin k($t-v){@keyframes #{$t_v}{to{opacity:1}}}@include k($t_v:foo);",
            "foo",
            "bar",
        ),
        (
            "@mixin k($n,$p){@keyframes #{$p}-#{$n}{to{opacity:1}}}@mixin a($q){@include k($q,x)}@include a(foo);",
            "x-foo",
            "x-bar",
        ),
        (
            "@mixin k(){@keyframes old{to{opacity:1}}}@mixin a(){@include k();}@mixin k(){@keyframes new{to{opacity:1}}}@include a();",
            "new",
            "old",
        ),
        (
            "@keyframes foo{to{opacity:1}} @mixin uncalled(){@keyframes other{to{opacity:0}}}",
            "foo",
            "other",
        ),
        (
            "$s: foo; @keyframes spin-#{$s}-x{to{opacity:1}}",
            "spin-foo-x",
            "spin-foo-y",
        ),
        (
            "@if false{@keyframes other{to{opacity:0}}} @keyframes foo{to{opacity:1}}",
            "foo",
            "other",
        ),
        (r"@keyframes f\6f o{to{opacity:1}}", "foo", "Foo"),
        (r#"@keyframes "none"{to{opacity:1}}"#, r#""none""#, "ghost"),
    ] {
        let source = format!("{producer}\n.x{{content:'🍎';animation:{live} 1s,{missing} 1s}}");
        let out = crate::summarize_omena_query_style_diagnostics_for_file("a.scss", &source, &[]);
        let warnings = out
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code, "missingKeyframes" | "unverifiedKeyframes"))
            .collect::<Vec<_>>();
        assert_eq!(warnings.len(), 1, "{source} {warnings:?}");
        let d = warnings[0];
        assert_eq!(d.code, "missingKeyframes", "{source}");
        assert_eq!(
            d.message,
            format!("@keyframes '{missing}' not found in this file."),
            "{source}"
        );
        let start = format!(".x{{content:'🍎';animation:{live} 1s,")
            .encode_utf16()
            .count();
        assert_eq!(d.range.start.line, 1);
        assert_eq!(d.range.start.character as usize, start);
        assert_eq!(d.range.end.character as usize, start + missing.len());
    }
}

#[test]
fn opaque_keyframe_producer_only_weakens_compatible_absence_claims() {
    let source = "@use 'sass:string';$s:string.unique-id();@keyframes spin-#{$s}-x{to{opacity:1}}\n.x{animation:spin 1s,spin-foo-x 1s,spin-foo-y 1s}";
    let out = crate::summarize_omena_query_style_diagnostics_for_file("a.scss", source, &[]);
    assert_eq!(
        missing_keyframes_messages(&out.diagnostics),
        vec![
            "@keyframes 'spin' not found in this file.",
            "@keyframes 'spin-foo-y' not found in this file."
        ]
    );
    let possible = out
        .diagnostics
        .iter()
        .filter(|d| d.code == "unverifiedKeyframes")
        .collect::<Vec<_>>();
    assert_eq!(possible.len(), 1);
    assert_eq!(possible[0].severity, "information");
    assert!(
        possible[0].message.contains("'spin-foo-x'")
            && possible[0].message.contains("interpolation at 1:")
    );
    assert_eq!(possible[0].range.start.line, 1);
}

#[test]
fn unresolved_at_root_is_a_local_gap_with_a_header_range() {
    let source = ".p { @at-root (without: $where) {.child {color:blue}} width: 2px; width: 3px; }";
    let report = crate::summarize_omena_query_style_diagnostics_for_file("a.scss", source, &[]);
    let codes = report
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect::<Vec<_>>();
    assert!(codes.contains(&"unverifiedAtRoot"), "{codes:?}");
    assert!(codes.contains(&"unreachableDeclaration"), "{codes:?}");
    for d in report
        .diagnostics
        .iter()
        .filter(|d| d.code == "unverifiedAtRoot")
    {
        assert_eq!(d.range.start.character, 5);
        assert_eq!(d.severity, "information");
    }
}

#[test]
fn legacy_import_visibility_tracks_insertion_scope_and_export_only_at_root() {
    let check = |middle: &str, target: &str| {
        let sources = [
            ("/tmp/_b.scss", "$v:red;"),
            ("/tmp/_m.scss", middle),
            ("/tmp/user.scss", "@use './m' as m; .u{ color:m.$v; }"),
        ]
        .map(|(path, text)| OmenaQueryStyleSourceInputV0 {
            style_path: path.into(),
            style_source: text.into(),
        });
        crate::summarize_omena_query_missing_sass_symbol_diagnostics_for_workspace(
            target,
            &sources,
            &[],
        )
        .into_iter()
        .filter(|d| d.code == "missingSassSymbol")
        .map(|d| d.range.start.character)
        .collect::<Vec<_>>()
    };
    let nested = ".a{color:$v; @import './b'; color:$v}.c{color:$v}";
    assert_eq!(
        check(nested, "/tmp/_m.scss"),
        [
            nested.find("$v").unwrap_or_default(),
            nested.rfind("$v").unwrap_or_default()
        ]
    );
    assert_eq!(check(nested, "/tmp/user.scss").len(), 1);
    let root = format!("{nested} @import './b'; .u{{color:$v;}}");
    assert_eq!(check(&root, "/tmp/_m.scss"), check(nested, "/tmp/_m.scss"));
    assert!(check(&root, "/tmp/user.scss").is_empty());
}

#[test]
fn nested_sass_visibility_survives_partial_index_without_erasing_sibling_diagnostics() {
    let uri = "file:///workspace/app.scss";
    let text = ".a{@import './p';color:$v;@extend %b;} .b{color:$v;@extend %b;}";
    let candidates = crate::summarize_omena_query_style_hover_candidates(uri, text)
        .expect("candidates")
        .candidates;
    let mut summary =
        crate::summarize_omena_query_style_diagnostics_for_file(uri, text, &candidates);
    summary.retain_observed_diagnostics(uri, text, &candidates, true, false);
    let positions = summary
        .diagnostics
        .iter()
        .filter(|d| d.code == "missingSassSymbol")
        .map(|d| d.range.start.character)
        .collect::<Vec<_>>();
    assert_eq!(positions, [text.rfind("$v").expect("sibling")]);
    assert!(
        !summary
            .diagnostics
            .iter()
            .any(|d| d.code == "missingExtendTarget")
    );
}

#[test]
fn resident_sass_sites_keep_spelling_separate_from_export_identity_and_document_revision()
-> Result<(), &'static str> {
    let engine = crate::OmenaWorkspaceEngineV0::default();
    let path = "/workspace/App.module.scss";
    let read = |name: &str| -> Result<_, &'static str> {
        let source = format!("/*🚀*/ $ink_name: red; .a{{color:${name}}}");
        let sites = engine.sass_binding_ranges(path, &source);
        let hover =
            crate::summarize_omena_query_style_hover_candidates(path, &source).ok_or("hover")?;
        let token = hover
            .candidates
            .iter()
            .find(|c| c.kind == "sassVariableReference")
            .ok_or("reference")?;
        assert_eq!(sites.symbol_spelling(token.range, "mixin"), None);
        assert_eq!(sites.symbol_spelling(token.range, "variable"), Some(name));
        Ok((sites, token.range))
    };
    let (first, original) = read("ink-name")?;
    let (second, edited) = read("ink-lost")?;
    assert_eq!(original, edited);
    assert_eq!(
        first.origin(original),
        first.exported("variable", "ink_name")
    );
    assert!(first.origin(original).is_some());
    assert!(second.origin(edited).is_none());
    assert_eq!(first.symbol_spelling(edited, "variable"), Some("ink-name"));
    assert_eq!(second.symbol_spelling(edited, "variable"), Some("ink-lost"));
    assert_eq!(read("ink-name")?, (first, original));
    Ok(())
}

#[test]
fn import_diagnostics_follow_the_importers_language() -> Result<(), &'static str> {
    for (path, request, owner) in [
        ("/tmp/app.css", "./asset.css", None),
        ("/tmp/app.css", "./without-extension", None),
        ("/tmp/app.scss", "./asset.css", None),
        ("/tmp/app.scss", "./missing", Some("Sass module")),
        ("/tmp/app.less", "./missing.less", Some("Less import")),
    ] {
        let text = format!("@import '{request}';.a{{color:red}}");
        let docs = [OmenaQueryStyleSourceInputV0 {
            style_path: path.to_string(),
            style_source: text.clone(),
        }];
        let workspace = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
            path,
            &docs,
            &[],
            &[],
            None,
        )
        .ok_or("workspace diagnostics")?;
        let immediate = crate::OmenaWorkspaceEngineV0::default().target_sass_import_diagnostics(
            path,
            &text,
            &docs,
            &Default::default(),
            &[],
        );
        for diagnostics in [workspace.diagnostics, immediate] {
            let relevant = diagnostics
                .iter()
                .filter(|d| d.code == "missing-module")
                .collect::<Vec<_>>();
            assert_eq!(
                relevant.len(),
                usize::from(owner.is_some()),
                "{path} {request}: {diagnostics:?}"
            );
            if let Some(label) = owner {
                assert!(
                    relevant[0].message.contains(label) && relevant[0].message.contains(request)
                );
            }
        }
    }
    Ok(())
}
