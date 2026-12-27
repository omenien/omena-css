use crate::{
    TransformCssModuleComposesResolutionV0, TransformExecutionContextV0,
    TransformModuleEvaluationNativeEditV0, TransformModuleEvaluationOracleV0,
    TransformModuleEvaluationV0, execute_transform_passes_on_source_with_dialect,
    execute_transform_passes_on_source_with_dialect_and_context,
};
use omena_parser::StyleDialect;
use omena_transform_cst::TransformPassKind;

fn oracle_allowing_native_output() -> TransformModuleEvaluationOracleV0 {
    TransformModuleEvaluationOracleV0 {
        mode: "oracleOnly".to_string(),
        product_output_source: "legacyEvaluatedCss".to_string(),
        divergence_count: 0,
        all_legacy_declaration_values_preserved: true,
        ..TransformModuleEvaluationOracleV0::default()
    }
}

#[test]
fn execution_runtime_applies_explicit_scss_module_evaluation() {
    let source = r#".button { color: $brand; }"#;
    let evaluated_css = ".button { color: red; }";
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: Some(evaluated_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "red")],
            oracle: Some(oracle_allowing_native_output()),
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 1);
    assert_eq!(execution.output_css, ".button { color: red; }");
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "applied explicit SCSS module evaluation native edit output from the evaluator boundary"
        )
    );
    assert_eq!(
        execution.css_module_evaluation,
        Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: Some(evaluated_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "red")],
            oracle: Some(oracle_allowing_native_output()),
        })
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["scss-module-evaluate", "print-css"]
    );
}

#[test]
fn execution_runtime_preserves_scss_source_when_oracle_is_missing() {
    let source = r#".button { color: $brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "red")],
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("red"));
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_scss_source_when_oracle_diverges() {
    let source = r#".button { color: $brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "red")],
            oracle: Some(TransformModuleEvaluationOracleV0 {
                mode: "oracleOnly".to_string(),
                product_output_source: "legacyEvaluatedCss".to_string(),
                divergence_count: 1,
                all_legacy_declaration_values_preserved: true,
                ..TransformModuleEvaluationOracleV0::default()
            }),
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_scss_source_without_native_edits_or_oracle() {
    let source = r#".button { color: $brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("red"));
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_scss_source_when_native_output_source_is_ambiguous() {
    let source = r#".button { color: $brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: None,
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "red")],
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_scss_source_when_native_product_output_is_missing() {
    let source = r#".button { color: $brand; }"#;
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: ".button { color: legacy; }".to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_applies_explicit_less_module_evaluation() {
    let source = r#".button { color: @brand; }"#;
    let evaluated_css = ".button { color: red; }";
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: Some(evaluated_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "@brand", "red")],
            oracle: Some(oracle_allowing_native_output()),
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 1);
    assert_eq!(execution.output_css, ".button { color: red; }");
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "applied explicit Less module evaluation native edit output from the evaluator boundary"
        )
    );
    assert_eq!(
        execution.css_module_evaluation,
        Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: Some(evaluated_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "@brand", "red")],
            oracle: Some(oracle_allowing_native_output()),
        })
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["less-module-evaluate", "print-css"]
    );
}

#[test]
fn execution_runtime_preserves_less_source_when_oracle_is_missing() {
    let source = r#".button { color: @brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "@brand", "red")],
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("red"));
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_less_source_when_oracle_diverges() {
    let source = r#".button { color: @brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "@brand", "red")],
            oracle: Some(TransformModuleEvaluationOracleV0 {
                mode: "oracleOnly".to_string(),
                product_output_source: "legacyEvaluatedCss".to_string(),
                divergence_count: 1,
                all_legacy_declaration_values_preserved: true,
                ..TransformModuleEvaluationOracleV0::default()
            }),
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_less_source_when_native_output_source_is_legacy() {
    let source = r#".button { color: @brand; }"#;
    let native_css = ".button { color: red; }";
    let legacy_css = ".button { color: legacy; }";
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: Some("legacyEvaluatedCss".to_string()),
            evaluated_css: legacy_css.to_string(),
            native_edit_output: Some(native_css.to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "@brand", "red")],
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_less_source_when_native_product_output_is_missing() {
    let source = r#".button { color: @brand; }"#;
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: ".button { color: legacy; }".to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert!(!execution.output_css.contains("legacy"));
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_rejects_scss_legacy_output_without_oracle() {
    let source = r#"@use "./tokens" as tokens; .button { color: tokens.$brand; }"#;
    let evaluated_css = ".base { color: blue; } .button { color: red; }";
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "omena-query-static-scss-module-system-evaluator".to_string(),
            product_output_source: Some("legacyEvaluatedCss".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_rejects_less_legacy_output_without_oracle() {
    let source = r#"@import "./tokens.less"; .button { color: @brand; }"#;
    let evaluated_css = ".base { color: blue; } .button { color: red; }";
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "omena-query-static-less-module-system-evaluator".to_string(),
            product_output_source: Some("legacyEvaluatedCss".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_source_when_native_edits_are_stale_but_oracle_matches() {
    let source =
        r#"@brand: red; .base { color: @brand; } @local: blue; .button { color: @local; }"#;
    let evaluated_css = "@brand: red; .base { color: @brand; }  .button { color: blue; }";
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "omena-query-static-less-variable-evaluator".to_string(),
            product_output_source: Some("legacyEvaluatedCss".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: vec![TransformModuleEvaluationNativeEditV0 {
                start: 67,
                end: 73,
                replacement: "blue".to_string(),
                edit_kind: "valueReplacement".to_string(),
                abstract_value: None,
                abstract_value_kind: None,
            }],
            oracle: Some(TransformModuleEvaluationOracleV0 {
                mode: "oracleOnly".to_string(),
                product_output_source: "legacyEvaluatedCss".to_string(),
                legacy_declaration_value_count: 1,
                abstract_value_count: 1,
                exact_value_count: 1,
                raw_value_count: 0,
                bottom_value_count: 0,
                top_value_count: 0,
                divergence_count: 0,
                all_legacy_declaration_values_preserved: true,
                native_replacement_count: 1,
                native_replacement_legacy_reflection_count: 1,
                native_replacement_legacy_unreflected_count: 0,
                native_value_reference_count: 1,
                native_resolved_value_count: 1,
                native_raw_value_count: 0,
                native_top_value_count: 0,
                native_cycle_count: 0,
                native_fuel_exhausted_count: 0,
                native_unresolved_reference_count: 0,
                native_unsupported_dynamic_count: 0,
            }),
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_scss_source_when_native_edits_diverge_from_oracle() {
    let source = r#".button { color: $brand; }"#;
    let context = TransformExecutionContextV0 {
        scss_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: None,
            evaluated_css: ".button { color: red; }".to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "blue")],
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Scss,
        &[
            TransformPassKind::ScssModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

#[test]
fn execution_runtime_preserves_less_source_when_native_edits_diverge_from_oracle() {
    let source = r#".button { color: @brand; }"#;
    let context = TransformExecutionContextV0 {
        less_module_evaluation: Some(TransformModuleEvaluationV0 {
            evaluator: "less-js-compatible".to_string(),
            product_output_source: None,
            evaluated_css: ".button { color: red; }".to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "@brand", "blue")],
            oracle: None,
        }),
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Less,
        &[
            TransformPassKind::LessModuleEvaluate,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.output_css, source);
    assert_eq!(
        execution.outcomes.first().map(|outcome| outcome.detail),
        Some(
            "preserved Less source because native evaluator edits did not match the oracle boundary"
        )
    );
}

fn native_module_evaluation_edit(
    source: &str,
    needle: &str,
    replacement: &str,
) -> TransformModuleEvaluationNativeEditV0 {
    let start = source.find(needle);
    assert!(
        start.is_some(),
        "test fixture missing native edit needle: {needle}"
    );
    let start = start.unwrap_or(0);
    TransformModuleEvaluationNativeEditV0 {
        start,
        end: start + needle.len(),
        replacement: replacement.to_string(),
        edit_kind: "valueReplacement".to_string(),
        abstract_value: None,
        abstract_value_kind: None,
    }
}

#[test]
fn execution_runtime_resolves_css_module_composes_with_export_set() {
    let source = r#".button { composes: base from "./base.module.css"; color: red; } .button:hover { color: blue; } .card, .panel { composes: shared; color: green; } :local(.card) { composes: shared; color: yellow; } :local(.card, .panel) { composes: shared; color: purple; } :local { .button { composes: base; color: navy; } } :global { .button { composes: base; color: pink; } } @media (min-width: 1px) { .button { composes: base; color: black; } }"#;
    let context = TransformExecutionContextV0 {
        css_module_composes_resolutions: vec![
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "button".to_string(),
                exported_class_names: vec!["button".to_string(), "base".to_string()],
            },
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "card".to_string(),
                exported_class_names: vec!["card".to_string(), "shared".to_string()],
            },
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "panel".to_string(),
                exported_class_names: vec!["panel".to_string(), "shared".to_string()],
            },
        ],
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::ResolveCssModulesComposes,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 6);
    assert!(
        execution
            .structural_ir_transaction_telemetry
            .transaction_commit_count
            > 0
    );
    assert_eq!(
        execution.output_css,
        r#".button {  color: red; } .button:hover { color: blue; } .card, .panel {  color: green; } :local(.card) {  color: yellow; } :local(.card, .panel) {  color: purple; } :local { .button {  color: navy; } } :global { .button { composes: base; color: pink; } } @media (min-width: 1px) { .button {  color: black; } }"#
    );
    assert_eq!(
        execution.css_module_composes_exports,
        vec![
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "button".to_string(),
                exported_class_names: vec!["button".to_string(), "base".to_string()],
            },
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "card".to_string(),
                exported_class_names: vec!["card".to_string(), "shared".to_string()],
            },
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "panel".to_string(),
                exported_class_names: vec!["panel".to_string(), "shared".to_string()],
            },
        ]
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["composes-resolution", "print-css"]
    );
}

#[test]
fn execution_runtime_resolves_local_css_module_composes_without_explicit_export_set() {
    let source = r#".button { composes: base global(reset); color: red; } .base { composes: utility; color: blue; } .utility { color: green; }"#;
    let execution = execute_transform_passes_on_source_with_dialect(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::ResolveCssModulesComposes,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(execution.mutation_count, 2);
    assert!(
        execution
            .structural_ir_transaction_telemetry
            .transaction_commit_count
            > 0
    );
    assert_eq!(
        execution.output_css,
        r#".button {  color: red; } .base {  color: blue; } .utility { color: green; }"#
    );
    assert_eq!(
        execution.css_module_composes_exports,
        vec![
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "base".to_string(),
                exported_class_names: vec!["base".to_string(), "utility".to_string()],
            },
            TransformCssModuleComposesResolutionV0 {
                local_class_name: "button".to_string(),
                exported_class_names: vec![
                    "button".to_string(),
                    "base".to_string(),
                    "reset".to_string(),
                    "utility".to_string(),
                ],
            },
        ]
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["composes-resolution", "print-css"]
    );
    assert!(execution.planned_only_pass_ids.is_empty());
}

#[test]
fn wire_oracle_cannot_replace_an_unrelated_occurrence_or_reissue_preparation() -> Result<(), String>
{
    for (source, needle, replacement) in [
        (".card { color: red; }", "red", "blue"),
        (".card { color: red; }", ".card", ".foreign"),
        (
            ".card { color: $brand; }",
            "$brand",
            "red; } .foreign { color: blue",
        ),
        (".card { color: $brand; }", "$brand", "red!important"),
        (".card { color: $brand; }", "$bran", "red"),
        (".card { color: red; /* $brand */ }", "$brand", "blue"),
        (".card { content: '$brand'; }", "$brand", "blue"),
    ] {
        let output = source.replace(needle, replacement);
        let ctx = TransformExecutionContextV0 {
            scss_module_evaluation: Some(TransformModuleEvaluationV0 {
                evaluator: "wire".into(),
                product_output_source: Some("nativeEditOutput".into()),
                evaluated_css: output.clone(),
                native_edit_output: Some(output),
                native_replacements: vec![],
                native_edits: vec![native_module_evaluation_edit(source, needle, replacement)],
                oracle: Some(oracle_allowing_native_output()),
            }),
            ..Default::default()
        };
        let run = execute_transform_passes_on_source_with_dialect_and_context(
            source,
            StyleDialect::Scss,
            &[TransformPassKind::ScssModuleEvaluate],
            &ctx,
        );
        assert_eq!(run.output_css, source);
    }
    let source = "$brand: red; .card { color: $brand; }";
    let prepared = crate::PreparedStylesheetV0::prepare(source, StyleDialect::Scss, &[], &[])
        .map_err(|e| format!("{e:?}"))?
        .ok_or("native preparation")?;
    let ctx = TransformExecutionContextV0 {
        scss_module_evaluation: Some(prepared.evaluation().clone()),
        prepared_stylesheet: Some(prepared),
        ..Default::default()
    };
    let run = |source: &str, ctx: &TransformExecutionContextV0| {
        execute_transform_passes_on_source_with_dialect_and_context(
            source,
            StyleDialect::Scss,
            &[TransformPassKind::ScssModuleEvaluate],
            ctx,
        )
        .output_css
    };
    assert!(!run(source, &ctx).contains("$brand"));
    let changed = source.replace("red", "tan");
    assert_eq!(run(&changed, &ctx), changed);
    let decoded: TransformExecutionContextV0 =
        serde_json::from_value(serde_json::to_value(&ctx).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    assert!(decoded.prepared_stylesheet.is_none());
    assert_eq!(run(&changed, &decoded), changed);
    Ok(())
}

#[test]
fn sass_output_checks_module_identity_and_actual_css() -> Result<(), String> {
    let evaluate = |source: &str| -> Result<_, String> {
        let prepared = crate::PreparedStylesheetV0::prepare(source, StyleDialect::Scss, &[], &[])
            .map_err(|e| format!("{e:?}"))?;
        let ctx = TransformExecutionContextV0 {
            scss_module_evaluation: prepared.as_ref().map(|p| p.evaluation().clone()),
            prepared_stylesheet: prepared,
            ..Default::default()
        };
        Ok(execute_transform_passes_on_source_with_dialect_and_context(
            source,
            StyleDialect::Scss,
            &[TransformPassKind::ScssModuleEvaluate],
            &ctx,
        ))
    };
    for (input, expected) in [
        (
            r#"@use "sass:math" as m;.x{width:m.div(12px,3)}"#,
            ".x{width:4px}",
        ),
        (
            r#"@use "sass:color";.x{z-index:color.channel(#fe0000,"red")}"#,
            ".x{z-index:254}",
        ),
        (
            r#".x{z-index:red(#fe0000);content:"t.fn() @use"}"#,
            r#".x{z-index:red(#fe0000);content:"t.fn() @use"}"#,
        ),
        ("$w:12px/3;.x{width:$w}", ".x{width:12px / 3}"),
    ] {
        let run = evaluate(input)?;
        run.validate_sass_output("Button.module.scss")?;
        assert_eq!(run.output_css, expected);
    }
    for input in [
        r#"@use "sass:math" as m;.x{width:math.div(12px,3)}"#,
        r#"@use "sass:math";.x{width:math.div(12px,0)}"#,
        r#"@use "sass:math";.x{width:math.div(12px,3px)}"#,
        r#"@use "sass:meta";.x{width:meta.call(foo,1px)}"#,
        r#"@use "sass:math";.x{width:math.fn(1)}"#,
        r#"@use "sass:math";.x{--width:math.div(12px,3)}"#,
        r#"@use "./theme";.x{color:theme.$ink}"#,
        "@if false {.a{color:blue}} @elseif true {.a{color:red}}",
        "$x:red !default !default;.a{color:$x}",
    ] {
        assert!(
            evaluate(input)?
                .validate_sass_output("Button.module.scss")
                .is_err(),
            "{input}"
        );
    }
    Ok(())
}
