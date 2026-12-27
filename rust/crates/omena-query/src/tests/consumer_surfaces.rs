use crate::{
    OmenaQueryStyleSourceInputV0, OmenaQueryTargetTransformOptionsV0,
    OmenaQueryTransformExecutionContextV0, OmenaQueryTransformModuleEvaluationNativeEditV0,
    OmenaQueryTransformModuleEvaluationOracleV0, OmenaQueryTransformModuleEvaluationV0,
    execute_omena_query_consumer_build_style_source,
    execute_omena_query_consumer_build_style_source_for_target_query,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes,
    execute_omena_query_consumer_build_style_source_for_target_query_with_options,
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options,
    execute_omena_query_consumer_build_style_sources_with_context,
    summarize_omena_query_consumer_check_style_source,
};
use std::collections::BTreeSet;
use std::{fs, path::PathBuf, time::SystemTime};

#[test]
fn exposes_consumer_check_facade_from_query() {
    let summary = summarize_omena_query_consumer_check_style_source(
        "Button.module.scss",
        "@keyframes fade { to { opacity: 1; } }\n.card { color: red; animation: fade 1s; }\n:root { --brand: blue; color: var(--brand); }",
    );

    assert_eq!(summary.product, "omena-query.consumer-check-style-source");
    assert_eq!(summary.style_path, "Button.module.scss");
    assert_eq!(summary.dialect, "scss");
    assert_eq!(summary.parser_error_count, 0);
    assert_eq!(summary.class_selector_count, 1);
    assert_eq!(summary.custom_property_count, 1);
    assert_eq!(summary.keyframe_count, 1);
    assert!(summary.ready_surfaces.contains(&"consumerCheckFacade"));
    assert!(
        summary
            .ready_surfaces
            .contains(&"semanticRuntimeIndexFacts")
    );
}

#[test]
fn consumer_check_keeps_parser_fallback_for_extensionless_style_path() {
    let summary = summarize_omena_query_consumer_check_style_source(
        "virtual-style",
        ".card { --brand: blue; color: var(--brand); }",
    );

    assert_eq!(summary.class_selector_count, 1);
    assert_eq!(summary.custom_property_count, 1);
    assert!(summary.ready_surfaces.contains(&"parserFactSummary"));
}

#[test]
fn exposes_consumer_build_facade_from_query() {
    let pass_ids = vec![
        "color-compression".to_string(),
        "unknown-transform-pass".to_string(),
    ];
    let summary = execute_omena_query_consumer_build_style_source(
        "Button.module.css",
        ".card { color: #ffffff; }",
        &pass_ids,
    );

    assert_eq!(summary.product, "omena-query.consumer-build-style-source");
    assert_eq!(summary.dialect, "css");
    assert_eq!(summary.requested_pass_ids, pass_ids);
    assert_eq!(summary.target_query, None);
    assert_eq!(summary.unknown_pass_ids, vec!["unknown-transform-pass"]);
    assert!(summary.execution.output_css.contains("#fff"));
    assert!(summary.ready_surfaces.contains(&"consumerBuildFacade"));
}

#[test]
fn consumer_build_keeps_native_css_static_eval_explicit_opt_in() {
    let source = ".card { display: if(supports(display: grid): grid; else: block); }";
    let default_summary =
        execute_omena_query_consumer_build_style_source("Button.module.css", source, &[]);

    assert!(
        !default_summary
            .execution
            .executed_pass_ids
            .contains(&"native-css-static-eval")
    );
    assert!(default_summary.execution.output_css.contains("if("));

    let explicit_summary = execute_omena_query_consumer_build_style_source(
        "Button.module.css",
        source,
        &[
            "native-css-static-eval".to_string(),
            "print-css".to_string(),
        ],
    );

    assert!(
        explicit_summary
            .execution
            .executed_pass_ids
            .contains(&"native-css-static-eval")
    );
    assert!(
        explicit_summary
            .execution
            .output_css
            .contains("display: grid")
    );
    assert!(!explicit_summary.execution.output_css.contains("if("));
}

#[test]
fn consumer_build_reports_the_effective_default_plan_that_executes() {
    let summary = execute_omena_query_consumer_build_style_source(
        "Baseline.module.css",
        ".a { color: #ffffff; margin: 0px; } .a { color: #ffffff; margin: 0px; }",
        &[],
    );

    assert!(summary.requested_pass_ids.is_empty());
    assert!(!summary.effective_pass_ids.is_empty());
    for closed_world_pass in [
        "layer-flatten",
        "tree-shake-class",
        "tree-shake-keyframes",
        "tree-shake-value",
        "tree-shake-custom-property",
    ] {
        assert!(
            !summary
                .effective_pass_ids
                .iter()
                .any(|id| id == closed_world_pass)
        );
    }
    let effective = summary
        .effective_pass_ids
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let planned = summary
        .execution
        .ordered_pass_ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    assert_eq!(planned, effective);
    assert_eq!(
        summary.execution.requested_pass_ids,
        summary
            .effective_pass_ids
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
    );
    assert!(summary.execution.output_css.starts_with("._"));
    assert!(
        summary
            .execution
            .output_css
            .ends_with("_a{color:#fff;margin:0}")
    );
    assert!(summary.open_world_snapshot.is_none());
}

#[test]
fn consumer_build_derives_single_source_transform_context() {
    let summary = execute_omena_query_consumer_build_style_source(
        "Button.module.css",
        ".button { composes: base; color: red; } .base { color: blue; }",
        &[
            "composes-resolution".to_string(),
            "css-modules-class-hashing".to_string(),
            "print-css".to_string(),
        ],
    );

    assert!(
        summary
            .ready_surfaces
            .contains(&"singleSourceTransformContextProducer")
    );
    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"composes-resolution")
    );
    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"css-modules-class-hashing")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"composes-resolution")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"css-modules-class-hashing")
    );
    assert!(!summary.execution.output_css.contains("composes:"));
    assert!(summary.execution.output_css.contains("_button"));
}

#[test]
fn exposes_consumer_build_facade_from_target_query() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query(
        "Button.module.css",
        ".card { display: flex; color: light-dark(#000, #fff); }",
        "ie 11",
    );

    assert_eq!(summary.product, "omena-query.consumer-build-style-source");
    assert_eq!(summary.dialect, "css");
    assert!(summary.unknown_pass_ids.is_empty());
    assert!(summary.target_query.is_some());
    let Some(target_query) = summary.target_query.as_ref() else {
        return;
    };
    assert_eq!(target_query.profile_id, "browserslist-resolved");
    assert_eq!(target_query.resolved_targets, vec!["ie 11"]);
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "vendor-prefixing")
    );
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "light-dark-lowering")
    );
    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"css-modules-class-hashing")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"css-modules-class-hashing")
    );
    assert!(summary.execution.output_css.contains("_card"));
    assert!(summary.ready_surfaces.contains(&"targetQueryBuildFacade"));
}

#[test]
fn target_query_build_emits_ms_vendor_prefixes_for_ie_target_only() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query(
        "Grid.module.css",
        ".card { display: grid; transform: translateX(1px); columns: 2; touch-action: manipulation; } .flex { display: flex; align-items: flex-start; justify-content: space-between; flex-direction: row-reverse; flex-wrap: wrap; } @supports (display: grid) { .query { display: grid; } }",
        "ie 11",
    );

    assert!(summary.unknown_pass_ids.is_empty());
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "vendor-prefixing")
    );
    assert!(summary.target_query.is_some());
    let Some(target_query) = summary.target_query.as_ref() else {
        return;
    };
    assert_eq!(target_query.resolved_targets, vec!["ie 11"]);
    assert!(target_query.support.vendor_prefix_required);
    assert!(target_query.vendor_prefix_policy.is_some());
    let Some(policy) = target_query.vendor_prefix_policy else {
        return;
    };
    assert!(!policy.webkit);
    assert!(!policy.moz);
    assert!(policy.ms);
    assert!(summary.execution.output_css.contains("display: -ms-grid"));
    assert!(
        summary
            .execution
            .output_css
            .contains("-ms-transform: translateX(1px)")
    );
    assert!(
        summary
            .execution
            .output_css
            .contains("-ms-touch-action: manipulation")
    );
    assert!(
        summary
            .execution
            .output_css
            .contains("-ms-flex-pack: justify")
    );
    assert!(summary.execution.output_css.contains("-ms-flex-wrap: wrap"));
    assert!(!summary.execution.output_css.contains("-webkit-"));
    assert!(!summary.execution.output_css.contains("-moz-"));
    assert!(
        summary
            .execution
            .output_css
            .contains("@supports ((display: grid) or (display: -ms-grid))")
    );
    assert!(summary.ready_surfaces.contains(&"targetQueryBuildFacade"));
}

#[test]
fn target_query_build_emits_webkit_vendor_prefixes_without_ms_for_webkit_target() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query(
        "Motion.module.css",
        ".card { transform: translateX(1px); user-select: none; } @supports (transform: translateX(1px)) { .query { transform: translateX(1px); } } @keyframes fade { to { opacity: 1; } }",
        "chrome 40",
    );

    assert!(summary.unknown_pass_ids.is_empty());
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "vendor-prefixing")
    );
    assert!(summary.target_query.is_some());
    let Some(target_query) = summary.target_query.as_ref() else {
        return;
    };
    assert_eq!(target_query.resolved_targets, vec!["chrome 40"]);
    assert!(target_query.support.vendor_prefix_required);
    assert!(target_query.vendor_prefix_policy.is_some());
    let Some(policy) = target_query.vendor_prefix_policy else {
        return;
    };
    assert!(policy.webkit);
    assert!(!policy.moz);
    assert!(!policy.ms);
    assert!(
        summary
            .execution
            .output_css
            .contains("-webkit-transform: translateX(1px)")
    );
    assert!(
        summary
            .execution
            .output_css
            .contains("@-webkit-keyframes fade")
    );
    assert!(!summary.execution.output_css.contains("-ms-"));
    assert!(!summary.execution.output_css.contains("-moz-"));
    assert!(summary.execution.output_css.contains(
        "@supports ((transform: translateX(1px)) or (-webkit-transform: translateX(1px)))"
    ));
}

#[test]
fn target_query_build_composes_prefixing_with_minification() {
    let source = "/* note */ .card { display: flex; } .empty {}";
    let minify_passes = vec![
        "comment-strip".to_string(),
        "empty-rule-removal".to_string(),
        "whitespace-strip".to_string(),
    ];
    let legacy = execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
        "Theme.css",
        source,
        "ie 11",
        &OmenaQueryTransformExecutionContextV0::default(),
        OmenaQueryTargetTransformOptionsV0::default(),
        &minify_passes,
    );
    let modern = execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
        "Theme.css",
        source,
        "chrome 123",
        &OmenaQueryTransformExecutionContextV0::default(),
        OmenaQueryTargetTransformOptionsV0::default(),
        &minify_passes,
    );

    for pass_id in [
        "vendor-prefixing",
        "comment-strip",
        "empty-rule-removal",
        "whitespace-strip",
    ] {
        assert!(
            legacy
                .requested_pass_ids
                .iter()
                .any(|requested| requested == pass_id),
            "legacy target should compose pass {pass_id}"
        );
        assert!(legacy.execution.executed_pass_ids.contains(&pass_id));
    }
    assert!(legacy.execution.output_css.contains("display:-ms-flexbox"));
    assert!(!legacy.execution.output_css.contains("/* note */"));
    assert!(!legacy.execution.output_css.contains(".empty"));
    let recorded_mutation_count = legacy
        .execution
        .decisions
        .iter()
        .map(|decision| decision.compatibility_outcome().mutation_count)
        .sum::<usize>();
    assert_eq!(recorded_mutation_count, legacy.execution.mutation_count);
    assert!(legacy.execution.decisions.iter().any(|decision| {
        let outcome = decision.compatibility_outcome();
        outcome.pass_id == "vendor-prefixing" && outcome.mutation_count > 0
    }));
    assert!(
        legacy
            .execution
            .semantic_preservation_telemetry
            .observed_pass_count
            > 0
    );
    assert_eq!(
        legacy
            .execution
            .semantic_preservation_telemetry
            .observed_pass_count,
        legacy
            .execution
            .semantic_preservation_telemetry
            .preserved_pass_count
    );
    assert_eq!(
        legacy
            .execution
            .semantic_preservation_telemetry
            .blocked_pass_count,
        0
    );

    assert!(
        !modern
            .requested_pass_ids
            .iter()
            .any(|requested| requested == "vendor-prefixing")
    );
    assert!(
        modern
            .requested_pass_ids
            .contains(&"whitespace-strip".to_string())
    );
    assert!(!modern.execution.output_css.contains("-ms-"));
}

#[test]
fn target_query_build_lowers_static_colors_only_for_unsupported_targets() {
    let source = ".card { color: light-dark(#000, #fff); background: color-mix(in srgb, red 50%, blue 50%); border-color: rgb(from red r g b); }";
    let minify_passes = vec!["whitespace-strip".to_string()];
    let legacy = execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
        "Theme.css",
        source,
        "ie 11",
        &OmenaQueryTransformExecutionContextV0::default(),
        OmenaQueryTargetTransformOptionsV0::default(),
        &minify_passes,
    );
    let modern = execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
        "Theme.css",
        source,
        "chrome 123",
        &OmenaQueryTransformExecutionContextV0::default(),
        OmenaQueryTargetTransformOptionsV0::default(),
        &minify_passes,
    );

    for pass_id in [
        "light-dark-lowering",
        "color-mix-lowering",
        "relative-color-lowering",
    ] {
        assert!(legacy.execution.executed_pass_ids.contains(&pass_id));
        assert!(legacy.execution.decisions.iter().any(|decision| {
            let outcome = decision.compatibility_outcome();
            outcome.pass_id == pass_id && outcome.mutation_count > 0
        }));
        assert!(
            !modern
                .requested_pass_ids
                .iter()
                .any(|requested| requested == pass_id),
            "supported target should not request pass {pass_id}"
        );
    }
    assert!(!legacy.execution.output_css.contains("light-dark("));
    assert!(!legacy.execution.output_css.contains("color-mix("));
    assert!(!legacy.execution.output_css.contains("rgb(from"));
    assert!(!legacy.execution.output_css.contains("@media"));
    assert!(legacy.execution.output_css.contains("color:#000;"));
    assert!(legacy.execution.output_css.contains("rgb(128,0,128)"));
    assert!(
        legacy
            .execution
            .output_css
            .contains("border-color:rgb(255,0,0)")
    );
    assert!(
        legacy
            .execution
            .semantic_preservation_telemetry
            .observed_pass_count
            > 0
    );
    assert_eq!(
        legacy
            .execution
            .semantic_preservation_telemetry
            .observed_pass_count,
        legacy
            .execution
            .semantic_preservation_telemetry
            .preserved_pass_count
    );
    assert_eq!(
        legacy
            .execution
            .semantic_preservation_telemetry
            .blocked_pass_count,
        0
    );
    assert!(modern.execution.output_css.contains("light-dark("));
    assert!(modern.execution.output_css.contains("color-mix("));
    assert!(modern.execution.output_css.contains("rgb(from"));
}

#[test]
fn exposes_consumer_build_facade_from_target_query_options() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        "Button.module.css",
        ".card { margin-inline: 1rem; @scope (.card) { & { color: red; } } }",
        "ie 11",
        OmenaQueryTargetTransformOptionsV0 {
            allow_logical_to_physical: true,
            allow_scope_flatten: true,
            allow_layer_flatten: true,
            enable_supports_static_eval: true,
            enable_media_static_eval: true,
            enable_container_static_eval: false,
            drop_dark_mode_media_queries: false,
        },
    );

    assert!(summary.unknown_pass_ids.is_empty());
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "logical-to-physical")
    );
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "scope-flatten")
    );
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "supports-static-eval")
    );
}

#[test]
fn chrome_122_target_query_build_preserves_light_dark_supports_guard() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        "Theme.css",
        r#"@supports (color: light-dark(#000, #fff)) { .theme { color: red; } }"#,
        "chrome 122",
        OmenaQueryTargetTransformOptionsV0 {
            allow_logical_to_physical: false,
            allow_scope_flatten: false,
            allow_layer_flatten: false,
            enable_supports_static_eval: true,
            enable_media_static_eval: false,
            enable_container_static_eval: false,
            drop_dark_mode_media_queries: false,
        },
    );

    assert!(summary.target_query.is_some());
    let Some(target_query) = summary.target_query.as_ref() else {
        return;
    };
    assert!(!target_query.support.supports_light_dark);
    assert!(
        summary
            .requested_pass_ids
            .iter()
            .any(|pass_id| pass_id == "supports-static-eval")
    );
    assert!(summary.execution.output_css.contains("@supports"));
    assert!(summary.execution.output_css.contains("light-dark"));
    assert!(
        summary
            .execution
            .output_css
            .contains(".theme { color: red; }")
    );
}

#[test]
fn chrome_123_target_query_build_strips_light_dark_supports_guard() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        "Theme.css",
        r#"@supports (color: light-dark(#000, #fff)) { .theme { color: red; } }"#,
        "chrome 123",
        OmenaQueryTargetTransformOptionsV0 {
            allow_logical_to_physical: false,
            allow_scope_flatten: false,
            allow_layer_flatten: false,
            enable_supports_static_eval: true,
            enable_media_static_eval: false,
            enable_container_static_eval: false,
            drop_dark_mode_media_queries: false,
        },
    );

    assert!(summary.target_query.is_some());
    let Some(target_query) = summary.target_query.as_ref() else {
        return;
    };
    assert!(target_query.support.supports_light_dark);
    assert!(!summary.execution.output_css.contains("@supports"));
    assert!(
        summary
            .execution
            .output_css
            .contains(".theme { color: red; }")
    );
}

#[test]
fn multi_source_target_query_build_preserves_light_dark_supports_guard() {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "Theme.css".to_string(),
            style_source: r#"@supports (color: light-dark(#000, #fff)) { .theme { color: red; } }"#
                .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "tokens.css".to_string(),
            style_source: ":root { --brand: red; }".to_string(),
        },
    ];
    let summary_result =
        execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options(
            "Theme.css",
            &sources,
            "chrome 122",
            &OmenaQueryTransformExecutionContextV0::default(),
            OmenaQueryTargetTransformOptionsV0 {
                allow_logical_to_physical: false,
                allow_scope_flatten: false,
                allow_layer_flatten: false,
                enable_supports_static_eval: true,
                enable_media_static_eval: false,
                enable_container_static_eval: false,
                drop_dark_mode_media_queries: false,
            },
            &[],
        );
    assert!(summary_result.is_ok());
    let Ok(summary) = summary_result else {
        return;
    };

    assert!(summary.target_query.is_some());
    let Some(target_query) = summary.target_query.as_ref() else {
        return;
    };
    assert!(!target_query.support.supports_light_dark);
    assert!(summary.execution.output_css.contains("@supports"));
    assert!(summary.execution.output_css.contains("light-dark"));
}

#[test]
fn target_query_options_drop_dark_media_branches_through_execution_context() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        "Theme.css",
        r#"@media (prefers-color-scheme: dark) { .dark { color: white; } } @media (prefers-color-scheme: light) { .light { color: black; } }"#,
        "modern",
        OmenaQueryTargetTransformOptionsV0 {
            allow_logical_to_physical: false,
            allow_scope_flatten: false,
            allow_layer_flatten: false,
            enable_supports_static_eval: false,
            enable_media_static_eval: false,
            enable_container_static_eval: false,
            drop_dark_mode_media_queries: true,
        },
    );

    assert!(
        summary
            .requested_pass_ids
            .contains(&"dead-media-branch-removal".to_string())
    );
    assert!(
        !summary
            .execution
            .output_css
            .contains("prefers-color-scheme: dark")
    );
    assert!(
        summary
            .execution
            .output_css
            .contains("prefers-color-scheme: light")
    );
}

#[test]
fn target_query_layer_flatten_needs_an_actual_bundle() {
    let summary = execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        "Theme.css",
        r#"@layer theme { .card { color: red; } }"#,
        "ie 11",
        OmenaQueryTargetTransformOptionsV0 {
            allow_logical_to_physical: false,
            allow_scope_flatten: false,
            allow_layer_flatten: true,
            enable_supports_static_eval: false,
            enable_media_static_eval: false,
            enable_container_static_eval: false,
            drop_dark_mode_media_queries: false,
        },
    );

    assert!(
        summary
            .requested_pass_ids
            .contains(&"layer-flatten".to_string())
    );
    assert!(
        !summary
            .execution
            .executed_pass_ids
            .contains(&"layer-flatten")
    );
    assert!(
        summary
            .execution
            .planned_only_pass_ids
            .contains(&"layer-flatten")
    );
    assert!(summary.execution.output_css.contains("@layer"));
    assert!(summary.open_world_snapshot.is_some());
    assert!(!summary.ready_surfaces.contains(&"closedWorldBundle"));
    assert!(summary.ready_surfaces.contains(&"targetQueryBuildFacade"));
}

#[test]
fn consumer_build_accepts_explicit_scss_evaluator_context() {
    let source = ".button { color: $brand; }";
    let context = OmenaQueryTransformExecutionContextV0 {
        scss_module_evaluation: Some(OmenaQueryTransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: ".button { color: red; }".to_string(),
            native_edit_output: Some(".button { color: red; }".to_string()),
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "red")],
            oracle: Some(oracle_allowing_native_output()),
        }),
        ..OmenaQueryTransformExecutionContextV0::default()
    };
    let summary =
        execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options(
            "Button.module.scss",
            source,
            "ie 11",
            &context,
            OmenaQueryTargetTransformOptionsV0 {
                allow_logical_to_physical: false,
                allow_scope_flatten: false,
                allow_layer_flatten: false,
                enable_supports_static_eval: false,
                enable_media_static_eval: false,
                enable_container_static_eval: false,
                drop_dark_mode_media_queries: false,
            },
        );

    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"scss-module-evaluate")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"scss-module-evaluate")
    );
    assert!(summary.execution.output_css.contains("color: red"));
    assert!(summary.execution.output_css.contains("_button"));
}

#[test]
fn consumer_build_preserves_source_when_scss_evaluator_native_edits_diverge() {
    let source = ".button { color: $brand; }";
    let context = OmenaQueryTransformExecutionContextV0 {
        scss_module_evaluation: Some(OmenaQueryTransformModuleEvaluationV0 {
            evaluator: "dart-sass-compatible".to_string(),
            product_output_source: None,
            evaluated_css: ".button { color: red; }".to_string(),
            native_edit_output: None,
            native_replacements: Vec::new(),
            native_edits: vec![native_module_evaluation_edit(source, "$brand", "blue")],
            oracle: None,
        }),
        ..OmenaQueryTransformExecutionContextV0::default()
    };
    let summary =
        execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options(
            "Button.module.scss",
            source,
            "ie 11",
            &context,
            OmenaQueryTargetTransformOptionsV0 {
                allow_logical_to_physical: false,
                allow_scope_flatten: false,
                allow_layer_flatten: false,
                enable_supports_static_eval: false,
                enable_media_static_eval: false,
                enable_container_static_eval: false,
                drop_dark_mode_media_queries: false,
            },
        );

    assert!(summary.execution.output_css.contains("color: $brand"));
    assert!(!summary.execution.output_css.contains("color: red"));
    assert!(!summary.execution.output_css.contains("color: blue"));
    assert_eq!(
        summary
            .execution
            .outcomes
            .iter()
            .find(|outcome| outcome.pass_id == "scss-module-evaluate")
            .map(|outcome| outcome.detail),
        Some(
            "preserved SCSS source because native evaluator edits did not match the oracle boundary"
        )
    );
}

fn native_module_evaluation_edit(
    source: &str,
    needle: &str,
    replacement: &str,
) -> OmenaQueryTransformModuleEvaluationNativeEditV0 {
    let start = source.find(needle).unwrap_or(source.len());
    assert!(
        start < source.len(),
        "test fixture missing native edit needle: {needle}"
    );
    OmenaQueryTransformModuleEvaluationNativeEditV0 {
        start,
        end: start + needle.len(),
        replacement: replacement.to_string(),
        edit_kind: "valueReplacement".to_string(),
        abstract_value: None,
        abstract_value_kind: None,
    }
}

fn oracle_allowing_native_output() -> OmenaQueryTransformModuleEvaluationOracleV0 {
    OmenaQueryTransformModuleEvaluationOracleV0 {
        mode: "oracleOnly".to_string(),
        product_output_source: "legacyEvaluatedCss".to_string(),
        divergence_count: 0,
        all_legacy_declaration_values_preserved: true,
        ..OmenaQueryTransformModuleEvaluationOracleV0::default()
    }
}

#[test]
fn consumer_build_derives_workspace_context_for_import_inline_and_composes() {
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "Button.module.css".to_string(),
            style_source:
                r#"@import "./tokens.css" supports(display: grid) screen and (min-width: 40rem); .button { composes: base; color: var(--brand); } .base { color: blue; }"#
                    .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "tokens.css".to_string(),
            style_source: ":root { --brand: red; }".to_string(),
        },
    ];
    let pass_ids = vec![
        "import-inline".to_string(),
        "composes-resolution".to_string(),
    ];
    let summary_result = execute_omena_query_consumer_build_style_sources_with_context(
        "Button.module.css",
        &sources,
        &pass_ids,
        &OmenaQueryTransformExecutionContextV0::default(),
        &[],
    );
    assert!(summary_result.is_ok());
    let Ok(summary) = summary_result else {
        return;
    };

    assert!(
        summary
            .ready_surfaces
            .contains(&"multiSourceTransformContextProducer")
    );
    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"import-inline")
    );
    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"composes-resolution")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"import-inline")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"composes-resolution")
    );
    assert!(summary.execution.output_css.contains("--brand: red"));
    assert!(
        summary
            .execution
            .output_css
            .contains("@media screen and (min-width: 40rem) { @supports (display: grid) { :root { --brand: red; } } }")
    );
    assert!(!summary.execution.output_css.contains("@import"));
    assert!(!summary.execution.output_css.contains("composes:"));
}

#[test]
fn consumer_build_derives_nested_next_alias_context_for_composes()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("omena_query_transform_next_alias")?;
    let app_dir = root.join("apps/web");
    let source_path = app_dir.join("src/App.module.scss");
    let base_path = app_dir.join("src/styles/base.module.scss");
    fs::create_dir_all(
        base_path
            .parent()
            .ok_or_else(|| std::io::Error::other("base style parent"))?,
    )?;
    fs::write(
        app_dir.join("next.config.mjs"),
        r#"export default { resolve: { alias: { "@styles": "./src/styles" } } };"#,
    )?;
    let sources = vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: source_path.to_string_lossy().to_string(),
            style_source:
                r#".button { composes: base from "@styles/base.module.scss"; color: red; }"#
                    .to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: base_path.to_string_lossy().to_string(),
            style_source: ".base { color: blue; }".to_string(),
        },
    ];
    let pass_ids = vec!["composes-resolution".to_string()];

    let summary = execute_omena_query_consumer_build_style_sources_with_context(
        source_path.to_string_lossy().as_ref(),
        &sources,
        &pass_ids,
        &OmenaQueryTransformExecutionContextV0::default(),
        &[],
    )?;

    assert!(
        summary
            .execution
            .executed_pass_ids
            .contains(&"composes-resolution")
    );
    assert!(
        !summary
            .execution
            .planned_only_pass_ids
            .contains(&"composes-resolution")
    );
    assert!(!summary.execution.output_css.contains("composes:"));
    let _ = fs::remove_dir_all(root);
    Ok(())
}

fn temp_dir(prefix: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let suffix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let path = std::env::temp_dir().join(format!("{prefix}-{suffix}"));
    fs::create_dir_all(path.as_path())?;
    Ok(path)
}

#[test]
fn flatten_requires_peers_even_if_a_linked_module_is_locally_closed() -> Result<(), String> {
    use crate::{
        OmenaQueryStyleSourceInputV0 as Source,
        run_omena_query_bundle_with_execution_scope_for_style_sources_with_context_and_options as bundle,
    };
    let run = |parent: &str, child: &str, pass: &str| {
        let sources = [
            Source {
                style_path: "/work/main.css".into(),
                style_source: format!("@import \"./dep.css\";{parent}"),
            },
            Source {
                style_path: "/work/dep.css".into(),
                style_source: child.into(),
            },
        ];
        bundle(
            "/work/main.css",
            &sources,
            &["import-inline".into(), pass.into()],
            &Default::default(),
            &[],
            &[],
            &Default::default(),
        )
        .map(|r| r.bundle_result.artifact.output_css)
    };
    let scope = run(
        ".btn{color:blue}",
        "@scope (:root){.btn{color:red}}",
        "scope-flatten",
    )?;
    assert!(scope.contains("@scope"), "{scope}");
    let layered = run(
        ".btn{color:blue!important}",
        "@layer tea{.btn{color:red}}",
        "layer-flatten",
    )?;
    assert!(layered.contains("@layer"), "{layered}");
    let order = run(
        "@layer x,y;",
        "@layer y{.btn{color:red}}@layer x{.btn{color:blue}}",
        "layer-flatten",
    )?;
    assert!(order.contains("@layer y"), "{order}");
    let unlayered_first = run(
        "@layer theme{.btn{color:blue}}",
        ".btn{color:red}",
        "layer-flatten",
    )?;
    assert!(
        unlayered_first.contains("@layer theme"),
        "{unlayered_first}"
    );
    let independent = run(
        "div{color:blue}",
        "@layer tea{span.btn{color:red}}",
        "layer-flatten",
    )?;
    assert!(!independent.contains("@layer"), "{independent}");
    assert!(independent.contains("color:red") && independent.contains("color:blue"));
    Ok(())
}

fn target_css(query: &str, css: &str) -> String {
    execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        "Theme.css",
        css,
        query,
        OmenaQueryTargetTransformOptionsV0 {
            enable_supports_static_eval: true,
            ..Default::default()
        },
    )
    .execution
    .output_css
}

#[test]
fn resolved_supports_requires_the_feature_subgrammar_on_every_release() {
    let mix = "(color:color-mix(red,blue))";
    for (q, condition, reduce) in [
        ("chrome 140", "(color:color-mix(in srgb,red,blue))", true),
        ("chrome 140", mix, false),
        ("chrome 145", mix, true),
        ("safari 26.1", mix, false),
        ("safari 26.2", mix, true),
        ("chrome 145, firefox 146", mix, false),
        ("chrome 145, firefox 147", mix, true),
        (
            "firefox 149",
            "(color:color-mix(in srgb,red,blue,lime))",
            false,
        ),
        (
            "firefox 150",
            "(color:color-mix(in srgb,red,blue,lime))",
            true,
        ),
        ("safari 17.4", "(color:rgb(from red r g b))", false),
        ("safari tp", "(color:light-dark(red,blue))", false),
        ("ie 11", "(color:light-dark(red,blue))", false),
        (
            "chrome 140",
            "(color:light-dark(red,blue)) and (margin-inline-start:1px)",
            true,
        ),
        (
            "chrome 140",
            "(color:light-dark(red,blue)) or (margin-inline-start:1px) and (color:light-dark(red,blue))",
            false,
        ),
        ("chrome 140", "not(color:light-dark(red,blue))", false),
        ("chrome 140", "not (color:light-dark(1px,3px))", false),
    ] {
        let source = format!("@supports {condition} {{ .probe {{color:blue}} }}");
        let result = target_css(q, &source);
        assert_eq!(
            !result.contains("@supports"),
            reduce,
            "{q}, {condition} -> {result}"
        );
        assert!(result.contains(".probe"), "{q}, {condition} -> {result}");
    }
    for invalid in [
        "color:color-mix(no such thing)",
        "color:color-mix(in srgb, red, bogus)",
        "color:color-mix(in srgb, red 0%, blue 0%)",
        "color:light-dark(red,blue,green)",
        "color:light-dark(1px,3px)",
        "width:color(display-p3 1 0 0)",
        "color:color(unknown 1 0 0)",
        "color:rgb(from invalid r g b)",
        "color:oklab(none nope 45)",
        "color:oklch(from blue b l t)",
        "totally-inline-new-key:10px",
        "margin-inline-start:bork",
    ] {
        let source = format!("@supports ({invalid}) {{ .probe {{color:blue}} }}");
        assert_eq!(target_css("chrome 145", &source), source, "{invalid}");
    }
}

#[test]
fn resolved_prefix_pairs_require_a_supported_value_and_a_following_peer() {
    let pair = ".p{-webkit-user-select:none;user-select:none}";
    for q in [
        "safari 16",
        "chrome 140, safari 16",
        "safari tp",
        "broken target",
        "chrome > 999",
    ] {
        assert_eq!(target_css(q, pair), pair, "{q}");
    }
    assert_eq!(target_css("chrome 140", pair), ".p{user-select:none}");
    let added = target_css("safari 16", ".p{user-select:none}");
    assert!(added.contains("-webkit-user-select:"), "{added}");
    assert_eq!(target_css("safari 16", &added), added);
    for source in [
        ".p{user-select:none;user-select:text;-webkit-user-select:none}",
        ".p{-webkit-user-select:none;all:initial;user-select:none}",
        ".p{-webkit-user-select:none!important;user-select:none}",
        ".p{-webkit-user-select:var(--v);user-select:var(--v)}",
        ".p{-webkit-user-select:bogus;user-select:bogus}",
        ".p{-webkit-mask-composite:add;mask-composite:add}",
    ] {
        assert_eq!(target_css("chrome 140", source), source);
    }
}

#[test]
fn resolved_color_lowering_preserves_the_used_scheme_and_serializes_only_generated_colors() {
    let source = ".p{color-scheme:dark;color:light-dark(red,blue)!important;color:green}";
    let legacy = target_css("ie 11", source);
    assert_eq!(
        legacy,
        ".p{color-scheme:dark;color: blue!important;color:green}"
    );
    for q in ["chrome 122", "chrome 122, chrome 123", "chrome 140, ie 11"] {
        let out = target_css(q, source);
        assert!(
            out.contains("color: blue!important; color:light-dark(red,blue)!important;color:green"),
            "{q}: {out}"
        );
        assert!(!out.contains("@media"));
        assert_eq!(target_css(q, &out), out);
    }
    for css in [
        ".p{color:green;color:light-dark(bad,red)}",
        ".p{color:other-light-dark(red,blue)}",
        ".p{background:url('light-dark(red,blue)')}",
        ".p{background:other(color-mix(in srgb,red,blue))}",
        ".p{color-scheme:var(--v);color:light-dark(red,blue)}",
        ":root{color-scheme:dark}.p{color:light-dark(red,blue)}",
    ] {
        assert_eq!(target_css("ie 11", css), css);
    }
    let css = ".p{background:linear-gradient(rgb(1 2 3),color-mix(in srgb,red 25%,blue 25%))}";
    assert_eq!(
        target_css("ie 11", css),
        ".p{background:linear-gradient(rgb(1 2 3),rgba(128,0,128,.5))}"
    );
    assert_eq!(target_css("safari tp", css), css);
}

#[test]
fn resolved_nested_selectors_check_generated_syntax_before_emitting_the_group() {
    for css in [
        "#t,.m{& .b{color:blue}}",
        ".p{&:has(.x){color:blue}}",
        ".p{&:where(.x){color:blue}}",
        ".p{&:has(:has(.x)){color:blue}}",
        r#".p{&[title="{"]:has(.x){color:blue}}"#,
    ] {
        assert_eq!(target_css("ie 11", css), css);
    }
    assert!(target_css("ie 11", ".p{& .b{color:blue}}").contains(".p .b"));
    let output = target_css("chrome 110", "#t,.m{& .b{color:blue}}");
    assert!(output.contains(":is("), "{output}");
}

#[test]
fn target_display_flex_uses_the_value_interval_not_the_flex_shorthand() {
    let css = ".p{display:flex}";
    for (q, prefix) in [
        ("opera 12.1", false),
        ("opera 15", true),
        ("opera 16", false),
        ("opera 15, opera 16", true),
    ] {
        let out = target_css(q, css);
        assert!(out.contains("display:flex"), "{q}: {out}");
        assert_eq!(out.contains("-webkit-flex"), prefix, "{q}: {out}");
        let out = target_css(
            q,
            ".p{display:inline-flex!important}@supports (display:flex){.x{color:red}}",
        );
        assert_eq!(
            out.contains("display: -webkit-inline-flex!important"),
            prefix,
            "{q}: {out}"
        );
        assert_eq!(
            out.contains("(display: -webkit-flex)"),
            prefix,
            "{q}: {out}"
        );
        assert_eq!(target_css(q, &out), out);
    }
}

#[test]
fn local_sass_selected_sources_follow_the_buffer_through_the_whole_route()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("omena-sass-live")?.canonicalize()?;
    let lib = root.join("lib");
    fs::create_dir(&lib)?;
    fs::write(lib.join("_tokens.scss"), "@forward './obsolete';")?;
    fs::write(lib.join("_obsolete.scss"), "$old:red;")?;
    fs::write(lib.join("_current.scss"), "$current:blue;")?;
    let inputs = crate::OmenaQueryStyleResolutionInputsV0 {
        sass_load_paths: Some(vec![lib.to_string_lossy().into_owned()]),
        ..Default::default()
    };
    let mut styles = vec![OmenaQueryStyleSourceInputV0 {
        style_path: root.join("App.module.scss").to_string_lossy().into_owned(),
        style_source: "@use 'tokens'; .a { color: tokens.$current }".into(),
    }];
    let (_, disk) = crate::resolve_local_style_diagnostic_inputs(&styles, &[], &inputs);
    assert_eq!(disk.len(), 2);
    assert!(disk.iter().any(|s| s.style_source == "$old:red;"));
    for path in [lib.join("_tokens.scss"), root.join("_tokens.scss")] {
        styles.truncate(1);
        styles.push(OmenaQueryStyleSourceInputV0 {
            style_path: path.to_string_lossy().into_owned(),
            style_source: "@forward 'current';".into(),
        });
        let (resolved, extra) = crate::resolve_local_style_diagnostic_inputs(&styles, &[], &inputs);
        assert_eq!(extra.len(), 1, "{extra:?}");
        assert_eq!(extra[0].style_source, "$current:blue;");
        assert!(
            !resolved
                .bridge_urls
                .iter()
                .any(|url| url.contains("obsolete"))
        );
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn local_sass_import_only_and_module_targets_have_distinct_admissions()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("omena-sass-admissions")?.canonicalize()?;
    let lib = root.join("node_modules/kit");
    fs::create_dir_all(&lib)?;
    fs::write(lib.join("_colors.scss"), "$normal:blue;")?;
    fs::write(lib.join("_colors.import.scss"), "$legacy:red;")?;
    let sources = [OmenaQueryStyleSourceInputV0 {
        style_path: root.join("App.module.scss").to_string_lossy().into_owned(),
        style_source: "@use 'pkg:kit/colors' as c; @import 'pkg:kit/colors';".into(),
    }];
    let resolution = crate::resolve_omena_query_bridge_external_sifs_for_style_sources_with_trust(
        &sources,
        &[],
        &crate::OmenaQueryStyleResolutionInputsV0 {
            sass_load_paths: Some(vec![]),
            ..Default::default()
        },
    );
    let edges = &resolution.resolution_edges;
    assert_eq!(edges.len(), 2, "{edges:?}");
    assert_ne!(edges[0].directive, edges[1].directive);
    assert_ne!(edges[0].resolved_style_url, edges[1].resolved_style_url);
    assert_eq!(edges[0].sif_canonical_url, edges[1].sif_canonical_url);
    assert_eq!(resolution.trust_records.len(), 2);
    assert_eq!(
        resolution
            .resolution
            .external_sifs
            .iter()
            .filter(|s| s.canonical_url == "pkg:kit/colors")
            .flat_map(|s| &s.admitted_resolution_edges)
            .count(),
        2
    );
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn local_sass_forward_admits_the_promoted_document_without_regenerating_the_package()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("omena-sass-package-forward")?.canonicalize()?;
    let lib = root.join("styles");
    let kit = root.join("node_modules/kit");
    fs::create_dir(&lib)?;
    fs::create_dir_all(&kit)?;
    fs::write(root.join("omena.toml"), "[sass]\nloadPaths=['styles']")?;
    fs::write(lib.join("_theme.scss"), "@forward 'pkg:kit';")?;
    fs::write(
        kit.join("package.json"),
        r#"{"name":"kit","sass":"_index.scss"}"#,
    )?;
    fs::write(kit.join("_index.scss"), "$brand:blue;")?;
    let inputs = crate::load_omena_query_workspace_style_resolution_inputs(
        Some(&crate::file_uri::path_to_file_uri(&root)),
        &[],
    );
    let app = OmenaQueryStyleSourceInputV0 {
        style_path: root.join("App.module.scss").to_string_lossy().into_owned(),
        style_source: "@use 'theme'; .a{color:theme.$brand}".into(),
    };
    let (admitted, docs) = crate::resolve_local_style_diagnostic_inputs(&[app], &[], &inputs);
    assert_eq!(docs.len(), 1);
    assert_eq!(admitted.generation_count, 2);
    let edges = admitted
        .external_sifs
        .iter()
        .flat_map(|s| &s.admitted_resolution_edges)
        .filter(|e| e.specifier == "pkg:kit")
        .collect::<Vec<_>>();
    assert!(edges.iter().any(|edge| matches!(&edge.importer, crate::OmenaQueryExternalSifImportOriginV0::Document { style_path } if *style_path == docs[0].style_path)), "{edges:?}");
    assert!(
        edges.iter().any(|edge| matches!(
            &edge.importer,
            crate::OmenaQueryExternalSifImportOriginV0::Sif { .. }
        )),
        "{edges:?}"
    );
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn local_css_module_inputs_only_promote_selected_current_documents()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("omena-css-inputs")?.canonicalize()?;
    let base = root.join("base.module.css");
    let tokens = root.join("tokens.module.css");
    fs::write(&base, ".base{color:red}")?;
    fs::write(&tokens, "@value brand:blue;")?;
    fs::write(root.join("other.module.css"), ".unrelated{}")?;
    let inputs = crate::load_omena_query_workspace_style_resolution_inputs(
        Some(&crate::file_uri::path_to_file_uri(&root)),
        &[],
    );
    let mut docs = vec![OmenaQueryStyleSourceInputV0 {
        style_path: root.join("App.module.css").to_string_lossy().into_owned(),
        style_source: "@value brand from './tokens.module.css';.btn{composes:base from './base.module.css';color:brand}".into(),
    }];
    let (admitted, extra) = crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
    assert_eq!(admitted.generation_count, 0);
    assert_eq!(extra.len(), 2, "{extra:?}");
    docs.push(OmenaQueryStyleSourceInputV0 {
        style_path: base.to_string_lossy().into_owned(),
        style_source: ".live{}".into(),
    });
    let (_, extra) = crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
    assert_eq!(extra.len(), 1);
    assert_eq!(extra[0].style_source, "@value brand:blue;");
    fs::write(tokens, "@value replacement:orange;")?;
    let (_, stale) = crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
    assert!(stale.is_empty(), "{stale:?}");
    fs::remove_dir_all(root)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn local_sass_aliases_and_linked_packages_use_the_selected_logical_candidate()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;
    let parent = temp_dir("omena-lexical-probe")?.canonicalize()?;
    let physical = parent.join("workspace");
    let root = parent.join("logical");
    let package = parent.join("packages/kit");
    fs::create_dir_all(physical.join("src"))?;
    fs::create_dir_all(physical.join("node_modules"))?;
    fs::create_dir_all(&package)?;
    symlink(&physical, &root)?;
    symlink(&package, root.join("node_modules/kit"))?;
    fs::write(
        root.join("omena.toml"),
        "[sass]\nloadPaths=['src','node_modules']",
    )?;
    fs::write(
        root.join("src/_tokens.scss"),
        "@forward './stale'; $disk:red;",
    )?;
    fs::write(root.join("src/_stale.scss"), "$obsolete: true;")?;
    fs::write(
        root.join("tsconfig.json"),
        r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}"#,
    )?;
    fs::write(
        root.join("vite.config.ts"),
        r#"export default { resolve:{alias:{"@styles":"./src"}} }"#,
    )?;
    fs::write(package.join("_colors.scss"), "%btn{color:red}")?;
    fs::write(physical.join("_outside.scss"), "$outside:red;")?;
    let uri = omena_resolver::file_uri::path_to_file_uri_from_normalized_path(&root);
    let inputs = crate::load_omena_query_workspace_style_resolution_inputs(Some(&uri), &[]);
    let source = |name: &str, text: &str| OmenaQueryStyleSourceInputV0 {
        style_path: root.join(name).to_string_lossy().into_owned(),
        style_source: text.into(),
    };
    let mut bad = Vec::new();
    for request in ["@/tokens", "@styles/tokens", "tokens"] {
        let docs = [
            source(
                "App.module.scss",
                &format!("@use '{request}' as t; .a{{color:t.$edit}}"),
            ),
            source("src/_tokens.scss", "$edit:blue;"),
        ];
        let (resolution, extra) = crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
        if resolution.generation_count != 0
            || !extra.is_empty()
            || resolution.bridge_urls.iter().any(|u| u.contains("stale"))
            || !resolution
                .bridge_urls
                .iter()
                .any(|u| u == &format!("{uri}/src/_tokens.scss"))
        {
            bad.push((request, extra, resolution.bridge_urls));
        }
    }
    fs::create_dir_all(root.join("src/real"))?;
    symlink("real", root.join("src/alias"))?;
    symlink("real", root.join("src/alias2"))?;
    fs::write(
        root.join("src/real/_c.scss"),
        "@forward '../stale'; $disk:red;",
    )?;
    for (specifier, open) in [("real/c", "alias"), ("alias/c", "real")] {
        let app = source(
            "App.module.scss",
            &format!("@use '{specifier}' as t; .a{{color:t.$edit}}"),
        );
        let overlay = source(&format!("src/{open}/_c.scss"), "$edit:blue;");
        for docs in [
            [app.clone(), overlay.clone()],
            [overlay.clone(), app.clone()],
        ] {
            let (resolution, extra) =
                crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
            assert!(extra.is_empty(), "{specifier}: {extra:?}");
            assert_eq!(resolution.generation_count, 0);
            assert!(!resolution.bridge_urls.iter().any(|u| u.contains("stale")));
            assert!(
                resolution
                    .bridge_urls
                    .iter()
                    .any(|u| u.ends_with(&format!("/{open}/_c.scss")))
            );
        }
    }
    let docs = [
        source("App.module.scss", "@use 'real/c';"),
        source("src/alias/_c.scss", "$a:red;"),
        source("src/alias2/_c.scss", "$b:blue;"),
    ];
    let (resolution, extra) = crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
    assert!(extra.is_empty(), "{extra:?}");
    assert_eq!(resolution.generation_count, 0);
    let paths = docs
        .iter()
        .map(|d| d.style_path.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let at = docs[0].style_path.as_str();
    let roots = [root.join("src").to_string_lossy().into_owned()];
    let resolver = omena_resolver::SassResolverV0 {
        load_paths: Some(&roots),
        ..Default::default()
    };
    let kind = omena_resolver::SassDirectiveV0::Module;
    let live = omena_resolver::SourceStyleViewV0::live(paths.iter().copied());
    let frozen = omena_resolver::SourceStyleViewV0::frozen(paths.iter().copied(), &[]);
    let result = resolver.resolve_in_view(at, "real/c", kind, &live);
    let index = crate::build_omena_resolver_style_module_confirmation_identity_index(&paths, &[]);
    let graph = resolver.resolve_in_graph(at, "real/c", kind, &paths, Some(&index));
    assert_eq!(result.ambiguous.len(), 2);
    assert_eq!(result.ambiguous, graph.ambiguous);
    assert!(graph.resolution.resolved_style_path.is_none());
    assert!(result.resolution.resolved_style_path.is_none());
    let exact = resolver.resolve_in_view(at, "alias/c", kind, &live);
    assert_eq!(
        exact.resolution.resolved_style_path.as_deref(),
        Some(docs[1].style_path.as_str())
    );
    let recorded = resolver.resolve_in_view(at, "real/c", kind, &frozen);
    assert!(recorded.ambiguous.is_empty() && recorded.resolution.resolved_style_path.is_none());
    for (request, expected) in [
        ("kit/colors", 1),
        ("node_modules/kit/colors", 1),
        ("../_outside", 0),
        ("pkg:kit/colors", 0),
    ] {
        let docs = [source(
            "App.module.scss",
            &format!("@use '{request}'; .a{{@extend %btn}}"),
        )];
        let (resolution, extra) = crate::resolve_local_style_diagnostic_inputs(&docs, &[], &inputs);
        if extra.len() != expected || extra.iter().any(|s| s.style_source != "%btn{color:red}") {
            bad.push((request, extra, resolution.bridge_urls));
        }
    }
    fs::remove_dir_all(parent)?;
    assert!(bad.is_empty(), "{bad:?}");
    Ok(())
}
#[test]
fn local_css_module_reads_follow_selected_edges_with_an_unrelated_explicit_interface()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("omena-css-chain")?.canonicalize()?;
    fs::create_dir_all(root.join("lib"))?;
    fs::write(root.join("lib/_theme.scss"), "$brand:red;")?;
    fs::write(root.join("base.module.css"), ".base{color:red}")?;
    fs::write(
        root.join("tokens.module.css"),
        "@value brand from './leaf.module.css';",
    )?;
    fs::write(
        root.join("leaf.module.css"),
        "@value brand:blue;:import('./tokens.module.css'){x:brand}",
    )?;
    fs::write(root.join("icss.module.css"), ":export{value:green}")?;
    fs::write(root.join("other.module.css"), ".unrelated{}")?;
    let inputs = crate::load_omena_query_workspace_style_resolution_inputs(
        Some(&crate::file_uri::path_to_file_uri(&root)),
        &[],
    );
    let doc = |path: &str, css: &str| OmenaQueryStyleSourceInputV0 {
        style_path: root.join(path).to_string_lossy().into_owned(),
        style_source: css.into(),
    };
    let (admitted, _) = crate::resolve_local_style_diagnostic_inputs(
        &[doc("Owner.module.scss", "@use './lib/theme';")],
        &[],
        &inputs,
    );
    assert_eq!(admitted.external_sifs.len(), 1);
    let mut docs = vec![doc(
        "App.module.css",
        "@value brand from './tokens.module.css';:import('./icss.module.css'){ n:value } .a{composes:base from './base.module.css';color:brand}",
    )];
    for explicit in [admitted.external_sifs.as_slice(), &[]] {
        let (_, extra) = crate::resolve_local_style_diagnostic_inputs(&docs, explicit, &inputs);
        let names = extra
            .iter()
            .map(|d| {
                std::path::Path::new(&d.style_path)
                    .file_name()
                    .and_then(|file| file.to_str())
                    .ok_or("invalid resolved style input path")
            })
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
        assert_eq!(
            names,
            [
                "base.module.css",
                "tokens.module.css",
                "icss.module.css",
                "leaf.module.css"
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(extra.len(), 4);
    }
    docs.push(doc("tokens.module.css", "@value brand:lime;"));
    let (_, extra) =
        crate::resolve_local_style_diagnostic_inputs(&docs, &admitted.external_sifs, &inputs);
    assert_eq!(extra.len(), 2, "{extra:?}");
    assert!(
        extra
            .iter()
            .all(|d| !d.style_path.contains("leaf") && !d.style_path.contains("tokens"))
    );
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn property_grammar_reads_bound_values_without_borrowing_foreign_coordinates()
-> Result<(), &'static str> {
    let doc = |name: &str, text: &str| OmenaQueryStyleSourceInputV0 {
        style_path: format!("/workspace/{name}.module.css"),
        style_source: text.into(),
    };
    let mut cases = Vec::new();
    #[cfg(feature = "salsa-memo")]
    let mut host = crate::OmenaQueryStyleMemoHostV0::new();
    for (leaf, invalid) in [("20px", false), ("blue", true), ("20px", false)] {
        let docs = vec![
            doc(
                "app",
                r#"@value size from "./mid.module.css";
:import("./leaf.module.css"){n:local}
.a{width:size}
.b{width:n}
.c{width:bad}
.d{content:"size"}
.e{width:calc(size + 1px)}"#,
            ),
            doc("mid", "@value size from './leaf.module.css';"),
            doc(
                "leaf",
                &format!("@value size:{leaf}; :export{{local:{leaf}}}"),
            ),
        ];
        for mut inputs in [docs.clone(), docs.into_iter().rev().collect()] {
            #[allow(unused_mut)]
            let mut check =
                |inputs: &[OmenaQueryStyleSourceInputV0]| -> Result<Vec<_>, &'static str> {
                    let result = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
                        "/workspace/app.module.css",
                        inputs,
                        &[],
                        &[],
                        None,
                    )
                    .ok_or("workspace diagnostics must include the app")?;
                    let locations = |report: &crate::OmenaQueryStyleDiagnosticsForFileV0| {
                        let mut ranges = report
                            .diagnostics
                            .iter()
                            .filter(|d| d.code == "invalidPropertyValue")
                            .map(|d| {
                                (
                                    d.range.start.line,
                                    d.range.start.character,
                                    d.range.end.line,
                                    d.range.end.character,
                                )
                            })
                            .collect::<Vec<_>>();
                        ranges.sort();
                        ranges
                    };
                    let ranges = locations(&result);
                    #[cfg(feature = "salsa-memo")]
                    {
                        let path = "/workspace/app.module.css";
                        let config = crate::OmenaQueryStyleResolutionInputsV0::default();
                        let memo = host
                            .workspace_style_diagnostics(path, inputs, &[], &[], &[], &config)
                            .ok_or("memoized diagnostics must include the app")?;
                        assert_eq!(locations(&memo), ranges, "memo {leaf}");
                        let committed = host
                            .workspace_revision_selector(inputs, &[], &[], &[], &config)
                            .ok_or("commit must succeed for the current input generation")?
                            .workspace_style_diagnostics(path)
                            .ok_or("committed diagnostics must include the app")?;
                        assert_eq!(locations(&committed), ranges, "committed {leaf}");
                    }
                    for &(line, start, end_line, end) in &ranges {
                        assert_eq!(line, end_line);
                        if line == 6 {
                            assert_eq!(
                                start, 3,
                                "the generated math locus is not an authored position"
                            );
                            assert!(end <= 26);
                        }
                    }
                    Ok(ranges.into_iter().map(|r| r.0).collect::<Vec<_>>())
                };
            cases.push((
                leaf,
                check(&inputs)?,
                if invalid { vec![2, 3, 4, 6] } else { vec![4] },
            ));
            inputs.retain(|d| !d.style_path.contains("leaf."));
            cases.push(("unavailable", check(&inputs)?, vec![4]));
        }
    }
    let wrong = cases
        .into_iter()
        .filter(|(_, found, expected)| found != expected)
        .collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{wrong:?}");
    Ok(())
}

#[test]
fn registered_values_follow_module_bindings_and_keep_independent_failures()
-> Result<(), &'static str> {
    let reg = r#"@property --w { syntax: "<length>"; inherits: false; initial-value: 0px; }"#;
    let path = "/workspace/app.module.scss";
    let provider = "/workspace/theme.module.scss";
    let mut failures = Vec::new();
    for (prefix, value, expected) in [
        ("@value size:20px;", "", false),
        ("@value size:20px // silent\n;", "", false),
        ("@value size:blue;", "", true),
        ("@value size:blue // silent\n;", "", true),
        (
            "@value size from './theme.module.scss';",
            "@value size:20px // silent\n;",
            false,
        ),
        (
            ":import('./theme.module.scss'){size:local}",
            ":export{local:20px // silent\n;}",
            false,
        ),
        (
            ":import('./theme.module.scss'){size:local}",
            ":export{local:red;}",
            true,
        ),
        (
            "@value size from './theme.module.scss';",
            "@value size:blue;",
            true,
        ),
        ("@value size from './absent.module.scss';", "", false),
        (
            "@value other from './absent.module.scss';@value size:blue;",
            "",
            true,
        ),
        (
            "@value other from './absent.module.scss';@value size:other;",
            "",
            false,
        ),
        ("@value a:b;@value b:a;@value size:red;", "", true),
    ] {
        let docs = [
            OmenaQueryStyleSourceInputV0 {
                style_path: path.into(),
                style_source: format!(
                    "{prefix}\n{reg}\n.a{{--w:size;width:var(--w);margin:size 10px}}\n.b{{--w:blue;width:surely-invalid}}"
                ),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: provider.into(),
                style_source: value.into(),
            },
        ];
        for inputs in [docs.clone(), [docs[1].clone(), docs[0].clone()]] {
            let result = crate::summarize_omena_query_style_diagnostics_for_workspace_file(
                path,
                &inputs,
                &[],
                &[],
                None,
            )
            .ok_or("workspace diagnostics")?;
            let locations = |code: &str| {
                let mut rows = result
                    .diagnostics
                    .iter()
                    .filter(|d| d.code == code)
                    .map(|d| d.range.start.line)
                    .collect::<Vec<_>>();
                rows.sort();
                rows
            };
            let first = prefix.bytes().filter(|&b| b == b'\n').count() + 2;
            let rows = if expected {
                vec![first, first + 1]
            } else {
                vec![first + 1]
            };
            for code in ["invalidPropertyValue", "registeredPropertyTypeMismatch"] {
                let actual = locations(code);
                if actual != rows {
                    failures.push((prefix, value, code, actual, rows.clone()));
                }
            }
            if !expected {
                assert!(locations("iacvtProne").is_empty(), "{prefix}: {result:?}");
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    Ok(())
}
