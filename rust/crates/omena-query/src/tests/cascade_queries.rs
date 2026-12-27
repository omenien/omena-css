#![allow(clippy::expect_used)]
use super::rendered_authored;
use super::*;
use crate::{
    read_omena_query_cascade_at_position, read_omena_query_cascade_at_position_analysis_result,
    read_omena_query_cascade_at_position_with_categorical_evidence,
    summarize_omena_query_evaluation_runtime,
};

#[deprecated(
    since = "0.4.0",
    note = "legacy categorical endpoint fixture owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn compatibility_categorical_endpoint_id_v0() -> &'static str {
    "rust/omena-categorical/verify-site-stability"
}

#[test]
fn read_cascade_at_position_is_query_owned() {
    let source = ":root { --surface: white; }\n:root { --surface: black; }\n.button { color: var(--surface); }\n";
    let cascade = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 2,
            character: 24,
        },
    );
    assert!(cascade.is_some());
    let Some(cascade) = cascade else {
        return;
    };

    assert_eq!(cascade.product, "omena-query.read-cascade-at-position");
    assert_eq!(cascade.status, "resolved");
    assert_eq!(cascade.cascade_engine, "omena-cascade");
    assert_eq!(cascade.reference_name.as_deref(), Some("--surface"));
    assert_eq!(cascade.winner_declaration_source_order, Some(1));
    // Unlayered ranks are opaque ordering tokens, not layer-count magnitudes.
    assert_eq!(cascade.winner_declaration_layer_rank, Some(i32::MAX));
    assert_eq!(cascade.candidate_declaration_count, 2);
    assert_eq!(cascade.shadowed_declaration_source_orders, vec![0]);
    assert_eq!(
        cascade
            .referenced_declaration_property
            .as_ref()
            .map(rendered_authored),
        Some("color".to_string())
    );
    assert_eq!(
        cascade.referenced_declaration_value.as_deref(),
        Some("var(--surface)")
    );
    assert_eq!(
        cascade.referenced_declaration_computed_value_status,
        Some("resolved")
    );
    assert_eq!(
        cascade.referenced_declaration_computed_value.as_deref(),
        Some("black")
    );
    assert!(!cascade.referenced_declaration_invalid_at_computed_value_time);
    assert_eq!(cascade.custom_property_fixed_point_iteration_count, 1);
    assert_eq!(
        cascade.custom_property_fixed_point_guaranteed_invalid_count,
        0
    );
    assert_eq!(
        cascade.reference_custom_property_fixed_point_status,
        Some("fixedPointStable")
    );
    assert_eq!(
        cascade
            .reference_custom_property_fixed_point_value
            .as_deref(),
        Some("black")
    );
    assert!(
        cascade
            .referenced_declaration_computed_value_derivation_steps
            .contains(&"computedValueResolved")
    );
    let refinement = cascade
        .refinement_evidence
        .as_ref()
        .expect("custom property fixed point refinement evidence");
    assert_eq!(
        refinement.product,
        "omena-refinement.cascade-dimensional-refinement-bridge"
    );
    assert_eq!(
        refinement.claim_level,
        "m6DimensionalRefinementBridgeSubstrate"
    );
    assert_eq!(rendered_authored(&refinement.property_name), "--surface");
    assert_eq!(refinement.predicate_count, 1);
    assert_eq!(refinement.satisfied_all_context_count, 1);
    assert_eq!(refinement.unsatisfiable_context_count, 0);
    assert!(refinement.product_path_evidence_ready);
    assert!(cascade.categorical_evidence.is_none());

    let no_reference = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 0,
            character: 1,
        },
    );
    assert!(no_reference.is_some());
    assert_eq!(
        no_reference.map(|cascade| cascade.status),
        Some("noCustomPropertyReference")
    );
}

#[test]
fn read_cascade_at_position_analysis_result_carries_revision_aligned_precision() {
    let first_source = ":root { --surface: white; }\n:root { --surface: black; }\n.button { color: var(--surface); }\n";
    let second_source = ":root { --surface: white; }\n:root { --surface: blue; }\n.button { color: var(--surface); }\n";
    let input = sample_input();
    let mut edited_input = sample_input();
    edited_input.type_facts[0].facts.suffix = Some("-primary".to_string());
    let mut runtime = OmenaQueryExpressionDomainFlowRuntimeV0::default();
    let first_runtime = summarize_omena_query_evaluation_runtime(&input, &mut runtime);
    let second_runtime = summarize_omena_query_evaluation_runtime(&edited_input, &mut runtime);
    let first = read_omena_query_cascade_at_position_analysis_result(
        "Component.module.css",
        first_source,
        &input,
        ParserPositionV0 {
            line: 2,
            character: 24,
        },
        &first_runtime,
    )
    .expect("cascade position analysis result");
    let second = read_omena_query_cascade_at_position_analysis_result(
        "Component.module.css",
        second_source,
        &edited_input,
        ParserPositionV0 {
            line: 2,
            character: 24,
        },
        &second_runtime,
    )
    .expect("cascade position analysis result after source edit");

    assert_eq!(first.product, "omena-query.analysis-result");
    assert_eq!(first.value.product, "omena-query.read-cascade-at-position");
    assert_eq!(first.precision.product, "omena-query.analysis-precision");
    assert_eq!(
        first.precision.axes.value_domain(),
        crate::ValueDomainPrecisionV1::CascadeAtPosition,
    );
    assert_eq!(
        first.precision.axes.flow(),
        crate::FlowPrecisionV1::PositionScopedCascade,
    );
    assert_eq!(
        first.precision.axes.revision(),
        crate::RevisionIdentityV1::EvaluationRuntimeExpressionDomain,
    );
    assert_eq!(
        first.precision.axes.provider_completeness(),
        crate::ProviderCompletenessV1::Complete,
    );
    assert_eq!(
        first.precision.axes.world_assumption(),
        crate::WorldAssumptionV1::Closed,
    );
    assert_eq!(
        omena_query_core::fact_precision_from_analysis_precision(&first.precision),
        crate::FactPrecision::Exact,
    );
    assert!(
        first
            .provenance
            .iter()
            .any(|entry| entry == "omena-query.read-cascade-at-position")
    );
    assert_eq!(first_runtime.expression_domain_revision, 1);
    assert_eq!(second_runtime.expression_domain_revision, 2);
    assert!(second_runtime.expression_domain_dirty_graph_count > 0);
    assert_eq!(first.revision, first_runtime.expression_domain_revision);
    assert_eq!(second.revision, second_runtime.expression_domain_revision);
    assert!(second.revision > first.revision);
    assert_eq!(
        first.value.referenced_declaration_computed_value.as_deref(),
        Some("black")
    );
    assert_eq!(
        second
            .value
            .referenced_declaration_computed_value
            .as_deref(),
        Some("blue")
    );
    let serialized = serde_json::to_value(&first).expect("analysis result serializes");
    assert_eq!(
        serialized["revision"],
        first_runtime.expression_domain_revision
    );
    assert_eq!(
        serialized["precision"]["revisionAxis"],
        "OmenaQueryEvaluationRuntimeSummaryV0.expressionDomainRevision"
    );
    assert_eq!(serialized["value"]["status"], "resolved");
}

#[test]
fn unresolved_cascade_provider_keeps_the_position_gate_unknown() {
    let input = sample_input();
    let mut runtime = OmenaQueryExpressionDomainFlowRuntimeV0::default();
    let runtime_summary = summarize_omena_query_evaluation_runtime(&input, &mut runtime);
    let result = read_omena_query_cascade_at_position_analysis_result(
        "Component.module.css",
        ".button { color: var(--missing); }",
        &input,
        ParserPositionV0 {
            line: 0,
            character: 23,
        },
        &runtime_summary,
    )
    .expect("unresolved cascade position result");
    assert_eq!(result.value.status, "unresolved");
    assert_eq!(
        result.precision.axes.provider_completeness(),
        crate::ProviderCompletenessV1::Unresolved
    );
    assert_eq!(
        result.precision.axes.world_assumption(),
        crate::WorldAssumptionV1::Open
    );
    let effective = omena_query_core::fact_precision_from_analysis_precision(&result.precision);
    assert_eq!(effective, crate::FactPrecision::Unknown);
    assert!(!effective.satisfies(crate::FactPrecision::Conservative));
}

#[test]
#[allow(deprecated)]
fn read_cascade_at_position_can_attach_categorical_evidence_when_requested() {
    let source = ":root { --surface: white; }\n.button { color: var(--surface); }\n";
    let cascade = read_omena_query_cascade_at_position_with_categorical_evidence(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 1,
            character: 24,
        },
        true,
    );
    assert!(cascade.is_some());
    let Some(cascade) = cascade else {
        return;
    };
    assert!(cascade.categorical_evidence.is_some());
    let Some(evidence) = cascade.categorical_evidence else {
        return;
    };
    assert_eq!(evidence.schema_version, "0");
    assert_eq!(evidence.layer_marker, "categorical-semantic");
    assert_eq!(evidence.endpoint_count, 10);
    assert_eq!(evidence.fixture_evidence.len(), 10);
    assert!(
        evidence
            .fixture_evidence
            .iter()
            .filter(|fixture| fixture.claim_scope == "computedEvidence")
            .all(|fixture| fixture.accepted)
    );
    assert!(evidence.fixture_evidence.iter().any(|fixture| {
        fixture.claim_scope == "researchDeferredMissingSourceSensitiveSubstrate"
            && !fixture.accepted
    }));
    assert!(
        evidence
            .endpoints
            .iter()
            .any(|endpoint| endpoint.endpoint_id == compatibility_categorical_endpoint_id_v0())
    );

    // The attached functor application is the real verdict over this cascade's
    // custom-property ranking. The ranking is acyclic (--surface is a literal),
    // so the cascade-ranking primitive keeps its single canonical role, the
    // baseline catalog is functorial, and the verdict is accepted. If the field
    // carried a constant verdict the cyclic sibling test below could not differ.
    let Some(functor) = evidence.functor_applications.first() else {
        return;
    };
    assert!(functor.accepted);
    assert!(functor.composition_preserved);
}

#[test]
fn read_cascade_at_position_categorical_evidence_rejects_cyclic_ranking() {
    // A cyclic custom-property ranking (--a -> --b -> --a) cannot converge, so
    // the cascade-ranking primitive is forced to play a conflicting second
    // categorical role. The functor object mapping is many-valued and the real
    // verdict rejects the mapping. The verdict therefore changes with the source.
    let source = r#":root {
  --a: var(--b);
  --b: var(--a);
}
.card { color: var(--a); }
"#;
    let cascade = read_omena_query_cascade_at_position_with_categorical_evidence(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 4,
            character: 22,
        },
        true,
    );
    let Some(cascade) = cascade else {
        return;
    };
    assert!(cascade.categorical_evidence.is_some());
    let Some(evidence) = cascade.categorical_evidence else {
        return;
    };
    let Some(functor) = evidence.functor_applications.first() else {
        return;
    };
    assert!(!functor.accepted);
}

#[test]
fn read_cascade_at_position_uses_exact_conditional_context() {
    let source = r#":root { --surface: base; }
@media (min-width: 40rem) {
  :root { --surface: wide; }
  .button { color: var(--surface); }
}
@media (max-width: 20rem) {
  :root { --surface: narrow; }
}
"#;
    let cascade = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 3,
            character: 25,
        },
    );
    assert!(cascade.is_some());
    let Some(cascade) = cascade else {
        return;
    };

    assert_eq!(cascade.status, "resolved");
    assert_eq!(cascade.reference_name.as_deref(), Some("--surface"));
    assert_eq!(cascade.winner_declaration_source_order, Some(1));
    assert_eq!(cascade.candidate_declaration_count, 2);
    assert_eq!(cascade.shadowed_declaration_source_orders, vec![0]);
    assert_eq!(
        cascade
            .reference_custom_property_fixed_point_value
            .as_deref(),
        Some("wide")
    );
}

#[test]
fn read_cascade_at_position_uses_layer_ranked_lfp_winner() {
    let source = r#".button { --surface: unlayered; }
@layer components {
  .button {
    --surface: layered;
    color: var(--surface);
  }
}
"#;
    let cascade = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 4,
            character: 15,
        },
    );
    assert!(cascade.is_some());
    let Some(cascade) = cascade else {
        return;
    };

    assert_eq!(cascade.status, "resolved");
    assert_eq!(cascade.reference_name.as_deref(), Some("--surface"));
    assert_eq!(cascade.winner_declaration_source_order, Some(0));
    // Unlayered ranks are opaque ordering tokens, not layer-count magnitudes.
    assert_eq!(cascade.winner_declaration_layer_rank, Some(i32::MAX));
    assert_eq!(
        cascade
            .reference_custom_property_fixed_point_value
            .as_deref(),
        Some("unlayered")
    );
}

#[test]
fn read_cascade_at_position_reports_iacvt_seed() {
    let source = ":root { --a: var(--b); --b: var(--a); }\n.button { color: var(--a); }\n";
    let cascade = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 1,
            character: 22,
        },
    );
    assert!(cascade.is_some());
    let Some(cascade) = cascade else {
        return;
    };

    assert_eq!(cascade.status, "resolved");
    assert_eq!(cascade.reference_name.as_deref(), Some("--a"));
    assert_eq!(
        cascade.referenced_declaration_computed_value_status,
        Some("invalidAtComputedValueTime")
    );
    assert_eq!(
        cascade.referenced_declaration_computed_value.as_deref(),
        Some("canvastext")
    );
    assert!(cascade.referenced_declaration_invalid_at_computed_value_time);
    assert_eq!(cascade.custom_property_fixed_point_iteration_count, 1);
    assert_eq!(
        cascade.custom_property_fixed_point_guaranteed_invalid_count,
        2
    );
    assert_eq!(
        cascade.reference_custom_property_fixed_point_status,
        Some("guaranteedInvalid")
    );
    assert_eq!(
        cascade
            .reference_custom_property_fixed_point_value
            .as_deref(),
        Some("guaranteed-invalid")
    );
    assert!(
        cascade
            .referenced_declaration_computed_value_derivation_steps
            .contains(&"invalidAtComputedValueTimeFallsBackAsUnset")
    );
    let refinement = cascade
        .refinement_evidence
        .as_ref()
        .expect("cyclic custom property refinement evidence");
    assert_eq!(
        refinement.claim_level,
        "m6DimensionalRefinementBridgeSubstrate"
    );
    assert_eq!(rendered_authored(&refinement.property_name), "--a");
    assert_eq!(refinement.satisfied_all_context_count, 0);
    assert_eq!(refinement.unsatisfiable_context_count, 1);
    assert_eq!(
        format!("{:?}", refinement.evaluations[0].combined_verdict),
        "Unsatisfiable"
    );
}

#[test]
fn read_cascade_at_position_reports_closed_kind_color_mismatch_as_iacvt() {
    let source = ":root { --tone: 12px; }\n.target { color: var(--tone); }\n";
    let cascade = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 1,
            character: 24,
        },
    )
    .expect("color var reference");

    assert_eq!(
        cascade.referenced_declaration_computed_value_status,
        Some("invalidAtComputedValueTime")
    );
    assert!(cascade.referenced_declaration_invalid_at_computed_value_time);
}

#[test]
fn read_cascade_at_position_resolves_paint_values_through_the_pinned_matcher() {
    let declaration = ".target { fill: var(--h3); stroke: var(--h6); fill: var(--context-fill); stroke: var(--context-stroke); }";
    let source = format!(
        ":root {{ --h3: #f0f; --h6: #ff00ff; --context-fill: context-fill; --context-stroke: context-stroke; }}\n{declaration}\n"
    );
    for (name, expected) in [
        ("--h3", "#f0f"),
        ("--h6", "#ff00ff"),
        ("--context-fill", "context-fill"),
        ("--context-stroke", "context-stroke"),
    ] {
        let character = declaration.find(name).expect("paint reference offset");
        let cascade = read_omena_query_cascade_at_position(
            "Component.module.css",
            source.as_str(),
            &sample_input(),
            ParserPositionV0 { line: 1, character },
        )
        .expect("paint var reference");
        assert_eq!(
            cascade.referenced_declaration_computed_value_status,
            Some("resolved"),
            "{name} must keep the spec-valid paint value {expected} resolved"
        );
        assert_eq!(
            cascade.referenced_declaration_computed_value.as_deref(),
            Some(expected),
            "{name} must preserve the computed paint value"
        );
        assert!(
            !cascade.referenced_declaration_invalid_at_computed_value_time,
            "{name} must not become invalid at computed-value time"
        );
    }
}

#[test]
fn product_grid_gap_remains_resolved_after_custom_property_substitution() {
    let source = include_str!(
        "../../../omena-benchmarks/fixtures/bundler/css-modules-product-grid.module.css"
    );
    let cascade = read_omena_query_cascade_at_position(
        "css-modules-product-grid.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 14,
            character: 13,
        },
    )
    .expect("product-grid gap var reference");

    assert_eq!(
        cascade.referenced_declaration_computed_value_status,
        Some("resolved")
    );
    assert_eq!(
        cascade.referenced_declaration_computed_value.as_deref(),
        Some("clamp(0.75rem, 1vw, 1.25rem)")
    );
}

#[test]
fn tracked_style_var_sites_have_the_pinned_product_status_distribution() {
    use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repository root");
    let tracked = Command::new("git")
        .args(["ls-files", "--", "*.css", "*.scss", "*.less"])
        .current_dir(&repo_root)
        .output()
        .expect("git ls-files for tracked style corpus");
    assert!(tracked.status.success());

    let mut site_count = 0usize;
    let mut uncertain = BTreeMap::new();
    let mut statuses = BTreeMap::<String, usize>::new();
    for relative_path in String::from_utf8(tracked.stdout)
        .expect("tracked paths are UTF-8")
        .lines()
    {
        let source = fs::read_to_string(repo_root.join(relative_path));
        assert!(
            source.is_ok(),
            "cannot read {relative_path}: {:?}",
            source.as_ref().err()
        );
        let source = source.expect("tracked style source should be readable");
        for (offset, _) in source.match_indices("var(") {
            site_count += 1;
            let line = source[..offset]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count();
            let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
            let character = source[line_start..offset + "var(".len()].chars().count();
            let cascade = read_omena_query_cascade_at_position(
                relative_path,
                source.as_str(),
                &sample_input(),
                ParserPositionV0 { line, character },
            );
            assert!(
                cascade.is_some(),
                "{relative_path}:{line}:{character} has no cascade report"
            );
            let cascade = cascade.expect("tracked var() site should have a cascade report");
            let status = cascade
                .referenced_declaration_computed_value_status
                .unwrap_or("none")
                .to_string();
            if status == "indeterminate" {
                let basename = relative_path.rsplit('/').next().expect("file");
                *uncertain
                    .entry((basename.to_owned(), line + 1))
                    .or_insert(0) += 1;
            }
            *statuses.entry(status).or_default() += 1;
        }
    }

    println!("trackedVarSiteCount={site_count} statuses={statuses:?}");
    // Explicitly pin the affected sites. Light/dark overrides differ,
    // and .summaryGrid may or may not descend from .dashboardShell.
    let mut conditional = BTreeMap::new();
    for line in [201, 203, 330, 331, 351, 351, 355, 386, 396, 397, 422] {
        *conditional
            .entry(("bootstrap-reboot-v5.3.3.css".to_owned(), line))
            .or_insert(0) += 1;
    }
    conditional.insert(("next-dashboard-shell.module.scss".to_owned(), 21), 1);
    assert_eq!(uncertain, conditional);
    assert_eq!(site_count, 41, "the git-tracked var() site census changed");
    assert_eq!(
        statuses,
        BTreeMap::from([
            ("indeterminate".to_string(), 12),
            ("invalidAtComputedValueTime".to_string(), 17),
            ("resolved".to_string(), 12),
        ]),
        "the product status distribution for tracked var() sites changed"
    );
}

#[test]
fn tracked_style_diagnostics_preserve_the_pinned_rule_census() {
    use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repository root");
    let tracked = Command::new("git")
        .args(["ls-files", "--", "*.css", "*.scss", "*.less"])
        .current_dir(&repo_root)
        .output()
        .expect("git ls-files for tracked style diagnostics corpus");
    assert!(tracked.status.success());

    let paths = String::from_utf8(tracked.stdout).expect("tracked paths are UTF-8");
    let mut counts = BTreeMap::<String, usize>::new();
    let mut analyzed_file_count = 0usize;
    for relative_path in paths.lines() {
        if relative_path.split('/').any(|component| {
            matches!(
                component,
                "node_modules" | "target" | "dist" | "build" | "coverage" | ".next" | ".turbo"
            )
        }) {
            continue;
        }
        let source = fs::read_to_string(repo_root.join(relative_path));
        assert!(
            source.is_ok(),
            "cannot read {relative_path}: {:?}",
            source.as_ref().err()
        );
        let source = source.expect("tracked style source should be readable");
        let candidates =
            crate::summarize_omena_query_style_hover_candidates(relative_path, &source);
        assert!(
            candidates.is_some(),
            "cannot derive hover candidates for {relative_path}"
        );
        let candidates = candidates.expect("tracked style source should have hover candidates");
        let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
            format!("file://{relative_path}").as_str(),
            &source,
            candidates.candidates.as_slice(),
        );
        analyzed_file_count += 1;
        for diagnostic in diagnostics.diagnostics {
            // Keep the genuine failures pinned even when swapped locations
            // would leave all aggregate counts unchanged.
            let at = (
                relative_path,
                diagnostic.range.start.line + 1,
                diagnostic.range.start.character + 1,
            );
            match diagnostic.code {
                "invalidPropertyValue" => assert_eq!(
                    at,
                    (
                        "scripts/fixtures/real-workspace-lint-corpus/src/styles/Card.module.scss",
                        12,
                        3
                    )
                ),
                _ => {}
            }
            *counts.entry(diagnostic.code.to_string()).or_default() += 1;
        }
    }

    println!("trackedStyleDiagnosticsFileCount={analyzed_file_count} ruleCounts={counts:?}");
    assert_eq!(analyzed_file_count, 201);
    assert_eq!(
        counts,
        BTreeMap::from([
            ("deprecatedSassImport".to_string(), 1),
            ("invalidPropertyValue".to_string(), 1),
            ("missingCustomProperty".to_string(), 14),
            ("missingKeyframes".to_string(), 1),
            ("missingSassSymbol".to_string(), 5),
            ("unreachableDeclaration".to_string(), 9),
            ("unspecifiedCascadeTie".to_string(), 7),
        ]),
        "the product style-diagnostics rule census changed"
    );
}

#[test]
fn read_cascade_at_position_reports_unknown_metadata_as_indeterminate() {
    let source = ".target { future-property: var(--missing, unset); }\n";
    let cascade = read_omena_query_cascade_at_position(
        "Component.module.css",
        source,
        &sample_input(),
        ParserPositionV0 {
            line: 0,
            character: 34,
        },
    );
    assert!(cascade.is_some());
    let Some(cascade) = cascade else {
        return;
    };

    assert_eq!(
        cascade.referenced_declaration_computed_value_status,
        Some("indeterminate")
    );
    assert!(cascade.referenced_declaration_computed_value.is_none());
    assert!(!cascade.referenced_declaration_invalid_at_computed_value_time);
    assert!(cascade.referenced_declaration_computed_value_indeterminate);
    // unset must consult inheritance before the initial value. This
    // property has neither metadata dependency registered.
    assert_eq!(
        cascade.referenced_declaration_computed_value_indeterminate_reason,
        Some("propertyInheritanceMetadataUnavailable")
    );
}

#[test]
fn selected_variables_keep_dependency_context_inheritance_registration_and_ownership() {
    let probe = |css: &str| {
        let src = format!("{css} .btn {{ color:var(--a, black); }}");
        read_omena_query_cascade_at_position(
            "test.css",
            &src,
            &sample_input(),
            ParserPositionV0 {
                line: 0,
                character: src.rfind("--a,").expect("reference") + 1,
            },
        )
        .expect("query")
    };
    for (css, expected) in [
        (":root{--b:red;--a:var(--b)}.btn{--b:blue}", Some("red")),
        (":root{--a:var(--b,blue)}.btn{--b:red}", Some("blue")),
        (
            ":root{--a:red}.btn{--a:green!important;--a:blue}",
            Some("green"),
        ),
        (":root{--a:red}.btn{--a:inherit}", Some("red")),
        (":root{--a:var(--none,)}", Some("")),
        (
            ":root{--a:red}.btn{--a:initial}",
            Some("guaranteed-invalid"),
        ),
        (":root{--a:var(--ok,var(--a));--ok:green}", None),
        (":root{--a:red}@media(min-width:1px){:root{--a:blue}}", None),
        (":root{--a:if(style(--x:yes):red;else:green)}", None),
        (
            ":root{--a:var(--b);--b:red}@media(min-width:1px){:root{--b:blue}}",
            None,
        ),
        (
            ":root{--a:red}@property --a{syntax:\"<color>\"; inherits:false; initial-value:green}",
            Some("green"),
        ),
        (
            ":root{--a:var(--b);--b:red}@media(min-width:1px){:root{--a:red;--b:var(--a)}}",
            Some("red"),
        ),
    ] {
        let result = probe(css);
        assert_eq!(
            result
                .reference_custom_property_fixed_point_value
                .as_deref(),
            expected,
            "{css}: {result:?}"
        );
        if expected.is_none() {
            assert_eq!(
                result.reference_custom_property_fixed_point_status,
                Some("indeterminate"),
                "{css}"
            );
            assert!(
                result.referenced_declaration_computed_value_indeterminate,
                "{css}"
            );
        }
    }
}

#[test]
fn no_cycle_is_invented_from_non_coexisting_variable_edges() {
    for (source, cycle) in [
        (
            ":root{--a:12px;--b:var(--a)}@media(prefers-color-scheme:dark){:root{--a:var(--b);--b:20px}}",
            false,
        ),
        (
            ":root{--a:12px;--b:var(--a)}@media(prefers-color-scheme:dark){:root{--a:var(--b)}}",
            true,
        ),
        (":root{--x:var(--a,var(--x));--a:green}", false),
        (":root{--x:var(--missing,var(--x))}", true),
        ("html{--x:var(--y)}:root{--y:var(--x)}", true),
        ("div.card{--x:var(--y)}.card{--y:var(--x)}", true),
        (".a{--x:var(--y)}.b{--y:var(--x)}", true),
        ("div{--x:var(--y)}span{--y:var(--x)}", false),
        (".a{--x:var(--y)}.b{--y:var(--x)}.a.b{--x:green}", false),
    ] {
        let r = crate::summarize_omena_query_style_diagnostics_for_file(
            "file:///test.css",
            source,
            &[],
        );
        assert_eq!(
            r.diagnostics.iter().any(|d| d.code == "circularVar"),
            cycle,
            "{source} {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn math_is_checked_per_feasible_element_before_guard_join() {
    let probe = |source: &str| {
        read_omena_query_cascade_at_position(
            "probe.css",
            source,
            &sample_input(),
            ParserPositionV0 {
                line: 0,
                character: source.rfind("--a").expect("reference"),
            },
        )
        .expect("query")
    };
    let css = ":root{--a:1px;--b:1px}@media (width > 800px){:root{--a:2s;--b:2s}}.p{opacity:calc(var(--a) / var(--b))}";
    let q = probe(css);
    let guarded = q.guarded_math.expect("math");
    assert_eq!(guarded.status, "valid");
    assert_eq!(guarded.arms.len(), 2);
    assert!(!q.referenced_declaration_invalid_at_computed_value_time);
    assert!(q.referenced_declaration_computed_value_indeterminate);
    let conflict = probe(&css.replace("--b:2s", "--b:2px"));
    let arms = conflict.guarded_math.expect("guarded math");
    assert_eq!(arms.status, "conditional");
    assert_eq!(arms.arms[0].status, "valid");
    assert_eq!(arms.arms[1].status, "invalid");
    assert_eq!(arms.arms[0].inactive, arms.arms[1].active);
    assert!(!conflict.referenced_declaration_invalid_at_computed_value_time);
    let missing = probe(".p{width:calc(2 * var(--a, 4px))}");
    assert_eq!(missing.guarded_math.expect("fallback").status, "valid");
    assert_eq!(
        missing.referenced_declaration_computed_value.as_deref(),
        Some("calc(2 * 4px)")
    );
    let unknown = probe(
        r#"@media print{@property --a{syntax:"<length>";inherits:false;initial-value:1px}}.p{width:calc(2 * var(--a, 4px))}"#,
    );
    let report = unknown
        .guarded_math
        .expect("a conditional registration is not an absent binding");
    assert!(!report.budget_exceeded);
    assert_eq!(report.arms[0].status, "indeterminateBinding");
    let guards = (1..=9)
        .map(|i| format!("@media(min-width:{i}px){{:root{{--a:1px}}}}"))
        .collect::<String>();
    let capped = probe(&format!("{guards}.p{{width:calc(2 * var(--a))}}"))
        .guarded_math
        .expect("budget");
    assert!(capped.budget_exceeded);
    assert_eq!(capped.status, "unknown");
    let absent = probe(".a{--x:1px}.p{width:calc(var(--x) + var(--a))}");
    assert_eq!(
        absent.guarded_math.expect("required").arms[0].status,
        "invalidSubstitution"
    );
    let guarded = probe(".a{--x:1px}.p{width:calc(var(--x) + var(--a, 1px))}");
    assert_eq!(
        guarded.guarded_math.expect("fallback").arms[0].status,
        "indeterminateBinding"
    );
    let joined = probe(".p{width:calc(var(--a, 1)px)}");
    assert_eq!(
        joined.guarded_math.expect("join").arms[0].status,
        "unsafeTokenBoundary"
    );
}

#[test]
fn computed_bindings_reach_their_consumers_before_guard_join() {
    let probe = |source: &str| {
        read_omena_query_cascade_at_position(
            "probe.css",
            source,
            &sample_input(),
            ParserPositionV0 {
                line: 0,
                character: source.rfind("var(").expect("reference") + 4,
            },
        )
        .expect("query")
    };
    for (initial, local, expected) in [
        ("calc(1 / 3)", "", "0"),
        ("calc(3 / 2)", "", "2"),
        ("calc(-3 / 2)", "", "-1"),
        ("0", "--a:calc(3 / 2);", "2"),
        ("calc(3 / 2)", "--a:1px;", "2"),
    ] {
        let css = format!(
            r#"@property --a{{syntax:"<integer>";inherits:false;initial-value:{initial}}}.p{{{local}width:calc(var(--a) * 10px)}}"#
        );
        assert_eq!(
            probe(&css).referenced_declaration_computed_value,
            Some(format!("calc({expected} * 10px)")),
            "{css}"
        );
    }
    let chain = probe(
        r#"@property --x{syntax:"<integer>";inherits:true;initial-value:0}:root{--x:calc(3 / 2);--b:calc(10px * var(--x))}.p{width:var(--b)}"#,
    );
    assert_eq!(
        chain.referenced_declaration_computed_value.as_deref(),
        Some("calc(10px * 2)")
    );
    let color = probe(
        r#"@property --x{syntax:"<color>";inherits:true;initial-value:light-dark(white,black)}:root{color-scheme:light}.p{color-scheme:dark;color:var(--x,red)}"#,
    );
    assert!(color.referenced_declaration_computed_value_indeterminate);
    assert!(color.referenced_declaration_computed_value.is_none());
    for (declarations, expected) in [
        ("--a:20px !", "10px"),
        ("--a:2px;--a:20px !", "2px"),
        ("--a:20px !bad", "10px"),
        ("--a:20px !important", "20px"),
        ("--a:20px!important", "20px"),
        ("--a:20px !/**/important", "20px"),
        ("--a:20px !important trailing", "10px"),
        ("--a:2px!important;--a:3px", "2px"),
    ] {
        let css =
            format!(":root{{{declarations};--b:var(--a,10px)}}.p{{width:calc(var(--b) + 1px)}}");
        assert_eq!(
            probe(&css).referenced_declaration_computed_value,
            Some(format!("calc({expected} + 1px)")),
            "{css}"
        );
    }
    for value in [
        "margin:calc(var(--a) + 2px) 8px",
        "transform:translateX(calc(var(--a) + 2px))",
        "transform:translate(0,calc(var(--a) + 2px))",
    ] {
        let css =
            format!(":root{{--a:4px}}@media (min-width:800px){{:root{{--a:1s}}}}.p{{{value}}}");
        let g = probe(&css).guarded_math.expect("slots");
        assert_eq!(g.status, "conditional", "{css} {g:?}");
    }
    let invalid = probe(
        ":root{--a:1s}@media(min-width:800px){:root{--a:2deg}}.p{width:calc(var(--a) + 1px)}",
    );
    assert!(invalid.referenced_declaration_invalid_at_computed_value_time);
    assert_eq!(invalid.guarded_math.expect("math").status, "invalid");
    assert!(
        invalid
            .referenced_declaration_computed_value_derivation_steps
            .contains(&"allGuardedBranchesInvalid")
    );
    let partial = probe("@media(min-width:800px){:root{--a:2px}}.p{width:calc(var(--a) + 1px)}");
    assert_eq!(partial.guarded_math.expect("math").status, "conditional");
    assert!(!partial.referenced_declaration_invalid_at_computed_value_time);
}

#[test]
fn math_error_sites_use_authored_value_offsets_and_css_dialect() {
    for (path, raw, expected) in [
        ("a.css", "calc(1px + 1s)", true),
        ("a.css", "calc(1px/**/+/**/2px)", true),
        ("a.css", "calc(1px /**/+/**/ 2px)", false),
        ("a.css", "calc(1px + 1rem)", false),
        ("a.scss", "calc(100% - math.div(16px, 2))", false),
        ("a.less", "calc(100% - @gap)", false),
    ] {
        let source = format!("/*🧩*/.p{{width:  {raw} !important;}}");
        let result = crate::summarize_omena_query_style_diagnostics_for_file(path, &source, &[]);
        let error = result
            .diagnostics
            .iter()
            .find(|d| d.code == "invalidPropertyValue");
        assert_eq!(error.is_some(), expected, "{path} {raw}: {result:?}");
        if let Some(d) = error {
            let expected = source
                .split_once('+')
                .expect("operator")
                .0
                .encode_utf16()
                .count();
            assert_eq!(d.range.start.character, expected);
            assert_eq!(d.range.end.character, expected + 1);
            assert!(d.provenance.contains(&"omena-abstract-value.typed-math"));
        }
    }
}
