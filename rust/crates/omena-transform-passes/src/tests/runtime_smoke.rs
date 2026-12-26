use super::{
    TransformExecutionContextV0, TransformPassRuntimeStatus, execute_transform_passes_on_source,
    execute_transform_passes_on_source_with_dialect,
    execute_transform_passes_on_source_with_dialect_and_context,
};
#[cfg(feature = "transform-catalog-trace")]
use super::{
    evaluate_transform_catalog_reorderability_with_differential_corpus,
    execute_transform_passes_on_source_with_transform_catalog_trace,
    plan_transform_passes_parallel_transform_catalog_layers,
};
use crate::{
    TransformBlockedReasonV0, TransformDecision, TransformEvaluationProfileV0,
    TransformNoChangeReasonV0, TransformPreconditionV0,
};
#[cfg(feature = "transform-catalog-trace")]
use omena_lawvere::{
    TRANSFORM_CATALOG_GLOBAL_TRANSFORM_THEOREM_CLAIMED_V0, TRANSFORM_CATALOG_MECHANISM_SCOPE_V0,
    TRANSFORM_CATALOG_PRODUCT_PATH_EVIDENCE_READY_V0,
};
use omena_parser::StyleDialect;
use omena_transform_cst::TransformPassKind;

#[test]
fn execution_runtime_applies_comment_strip_without_touching_strings() {
    let source = r#".a { color: red; /* remove */ content: "/* keep */"; }"#;
    let execution = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::CommentStrip,
            TransformPassKind::HashCssModuleClassNames,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(execution.product, "omena-transform-passes.execution");
    assert_eq!(execution.mutation_count, 1);
    assert_eq!(
        execution.output_css,
        r#".a { color: red;  content: "/* keep */"; }"#
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["comment-strip", "print-css"]
    );
    assert_eq!(
        execution.planned_only_pass_ids,
        vec!["css-modules-class-hashing"]
    );
    assert!(execution.provenance_preserved);
    assert_eq!(execution.pass_plan.violated_dag_edge_count, 0);
    assert!(execution.outcomes.iter().any(|outcome| {
        outcome.pass_id == "comment-strip"
            && outcome.status == TransformPassRuntimeStatus::Applied
            && outcome.mutation_count == 1
    }));
    assert!(execution.outcomes.iter().any(|outcome| {
        outcome.pass_id == "css-modules-class-hashing"
            && outcome.status == TransformPassRuntimeStatus::PlannedOnly
    }));
    assert_eq!(execution.decisions.len(), execution.outcomes.len());
    let comment_decision = execution
        .decisions
        .iter()
        .find(|decision| decision.compatibility_outcome().pass_id == "comment-strip");
    assert!(
        comment_decision.is_some_and(|decision| decision.semantic_guarantee_tier().is_none()),
        "passes outside the semantic observer must not claim its trust tier"
    );
    assert_eq!(
        execution
            .decisions
            .iter()
            .map(TransformDecision::compatibility_outcome)
            .cloned()
            .collect::<Vec<_>>(),
        execution.outcomes
    );
    assert!(execution.decisions.iter().any(|decision| {
        matches!(
            decision,
            TransformDecision::Blocked {
                reason: TransformBlockedReasonV0::MissingPrecondition {
                    precondition: TransformPreconditionV0::SelectorIdentity,
                },
                ..
            }
        )
    }));
    assert_eq!(
        execution.provenance_derivation_forest.product,
        "omena-transform-passes.provenance-derivation-forest"
    );
    assert_eq!(execution.provenance_derivation_forest.root_count, 1);
    assert_eq!(
        execution.provenance_derivation_forest.node_count,
        execution.outcomes.len()
    );
    let comment_node = execution
        .provenance_derivation_forest
        .nodes
        .iter()
        .find(|node| node.pass_id == "comment-strip");
    assert!(
        comment_node.is_some(),
        "comment strip provenance node should exist"
    );
    let Some(comment_node) = comment_node else {
        return;
    };
    assert_eq!(comment_node.status, TransformPassRuntimeStatus::Applied);
    assert_eq!(comment_node.mutation_count, 1);
    assert_eq!(comment_node.mutation_spans.len(), 1);
    assert_eq!(comment_node.source_span_start, 17);
    assert!(comment_node.source_span_end < comment_node.input_byte_len);
    assert_eq!(comment_node.generated_span_start, 17);
    assert_eq!(comment_node.generated_span_end, 17);
    assert_eq!(
        execution.provenance_derivation_forest.nodes[0].parent_index,
        None
    );
    for (index, node) in execution
        .provenance_derivation_forest
        .nodes
        .iter()
        .enumerate()
        .skip(1)
    {
        assert_eq!(node.parent_index, Some(index - 1));
    }
}

#[test]
fn execution_runtime_distinguishes_missing_evaluator_output_from_other_profiles() {
    let source = ".card { color: red; }";
    let blocked = execute_transform_passes_on_source_with_dialect(
        source,
        StyleDialect::Scss,
        &[TransformPassKind::ScssModuleEvaluate],
    );
    let profile_only = execute_transform_passes_on_source_with_dialect(
        source,
        StyleDialect::Css,
        &[TransformPassKind::ScssModuleEvaluate],
    );

    assert!(matches!(
        blocked.decisions.as_slice(),
        [TransformDecision::Blocked {
            reason: TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::EvaluatorOutput {
                    profile: TransformEvaluationProfileV0::Scss,
                },
            },
            ..
        }]
    ));
    assert!(matches!(
        profile_only.decisions.as_slice(),
        [TransformDecision::NoChange {
            reason: TransformNoChangeReasonV0::ProfileNotApplicable {
                profile: TransformEvaluationProfileV0::Scss,
            },
            ..
        }]
    ));
    assert_eq!(
        blocked.outcomes[0].status,
        TransformPassRuntimeStatus::PlannedOnly
    );
    assert_eq!(
        profile_only.outcomes[0].status,
        TransformPassRuntimeStatus::PlannedOnly
    );
}

#[test]
fn execution_runtime_applies_conservative_whitespace_normalization() {
    let source = r#".a , .b { color : red ; content: "x y"; }"#;
    let execution = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::WhitespaceStrip,
            TransformPassKind::CommentStrip,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(execution.mutation_count, 11);
    assert_eq!(execution.output_css, r#".a,.b{color:red;content:"x y"}"#);
    assert_eq!(
        execution.executed_pass_ids,
        vec!["whitespace-strip", "comment-strip", "print-css"]
    );
}

#[cfg(feature = "transform-catalog-trace")]
#[test]
fn transform_catalog_trace_path_preserves_existing_executor_signature_and_marks_terminal_pass() {
    let requested = [
        TransformPassKind::ColorCompression,
        TransformPassKind::NumberCompression,
        TransformPassKind::PrintCss,
    ];
    let plain =
        execute_transform_passes_on_source(".a { color: #ffffff; width: 1.0px; }", &requested);
    let (traced, trace) = execute_transform_passes_on_source_with_transform_catalog_trace(
        ".a { color: #ffffff; width: 1.0px; }",
        &requested,
    );
    let parallel_plan = plan_transform_passes_parallel_transform_catalog_layers(&requested);

    assert_eq!(traced.output_css, plain.output_css);
    assert_eq!(traced.ordered_pass_ids, plain.ordered_pass_ids);
    assert!(trace.preserves_existing_executor_signature);
    assert_eq!(trace.mechanism_scope, TRANSFORM_CATALOG_MECHANISM_SCOPE_V0);
    assert_eq!(
        trace.product_path_evidence_ready,
        TRANSFORM_CATALOG_PRODUCT_PATH_EVIDENCE_READY_V0
    );
    assert_eq!(
        trace.global_transform_theorem_claimed,
        TRANSFORM_CATALOG_GLOBAL_TRANSFORM_THEOREM_CLAIMED_V0
    );
    assert_eq!(trace.terminal_pass_ids, vec!["print-css"]);
    assert!(!parallel_plan.executor_consumes_plan);
    assert_eq!(parallel_plan.scheduler_status, "independenceDataReady");
    assert_eq!(
        parallel_plan.mechanism_scope,
        TRANSFORM_CATALOG_MECHANISM_SCOPE_V0
    );
    assert_eq!(
        parallel_plan.product_path_evidence_ready,
        TRANSFORM_CATALOG_PRODUCT_PATH_EVIDENCE_READY_V0
    );
    assert_eq!(
        parallel_plan.global_transform_theorem_claimed,
        TRANSFORM_CATALOG_GLOBAL_TRANSFORM_THEOREM_CLAIMED_V0
    );
}

#[cfg(feature = "transform-catalog-trace")]
#[test]
fn transform_catalog_reorderability_combines_checked_token_with_differential_search() {
    let (certificate, witness) = evaluate_transform_catalog_reorderability_with_differential_corpus(
        TransformPassKind::NumberCompression,
        TransformPassKind::ColorCompression,
        &[
            ".a { color: rgb(255, 0, 0); margin: 0.50px; }",
            ".b { color: #ff0000; opacity: 0.500; }",
        ],
    );

    assert_eq!(
        certificate.commute_witness,
        "checkedRewriteCertificateWithDifferentialSearch"
    );
    assert_eq!(witness.fixture_count, 2);
    assert_eq!(witness.mismatch_count, 0);
    assert_eq!(certificate.differential_equal_fixture_count, 2);
    assert_eq!(
        witness.mechanism_scope,
        TRANSFORM_CATALOG_MECHANISM_SCOPE_V0
    );
    assert_eq!(
        certificate.mechanism_scope,
        TRANSFORM_CATALOG_MECHANISM_SCOPE_V0
    );
    assert_eq!(
        certificate.product_path_evidence_ready,
        TRANSFORM_CATALOG_PRODUCT_PATH_EVIDENCE_READY_V0
    );
    assert_eq!(
        certificate.global_transform_theorem_claimed,
        TRANSFORM_CATALOG_GLOBAL_TRANSFORM_THEOREM_CLAIMED_V0
    );
    assert!(certificate.accepted);
    assert!(certificate.has_checked_issuance_token_v0());
    assert!(witness.cases.iter().all(|case| case.equal_output));
}

#[cfg(feature = "transform-catalog-trace")]
#[test]
fn equal_differential_corpus_cannot_promote_an_uncommitted_pair() {
    let (certificate, witness) = evaluate_transform_catalog_reorderability_with_differential_corpus(
        TransformPassKind::CommentStrip,
        TransformPassKind::WhitespaceStrip,
        &[r#".a { color : red ; /* remove */ content : "x y" ; }"#],
    );

    assert!(witness.accepted);
    assert!(!certificate.accepted);
    assert!(!certificate.has_checked_issuance_token_v0());
    assert_eq!(
        certificate.commute_witness,
        "requiresCheckedIndependenceCertificate"
    );
}

#[cfg(feature = "transform-catalog-trace")]
#[test]
fn transform_catalog_reorderability_rejects_executor_observed_mismatches() {
    let (certificate, witness) = evaluate_transform_catalog_reorderability_with_differential_corpus(
        TransformPassKind::RuleDeduplication,
        TransformPassKind::NestingUnwrap,
        &[r#".a { & .b { color: red; } } .a .b { color: red; }"#],
    );

    assert_eq!(witness.fixture_count, 1);
    assert_eq!(witness.equal_fixture_count, 0);
    assert_eq!(witness.mismatch_count, 1);
    assert_eq!(certificate.differential_mismatch_count, 1);
    assert_eq!(
        certificate.mechanism_scope,
        TRANSFORM_CATALOG_MECHANISM_SCOPE_V0
    );
    assert_eq!(
        certificate.global_transform_theorem_claimed,
        TRANSFORM_CATALOG_GLOBAL_TRANSFORM_THEOREM_CLAIMED_V0
    );
    assert!(!witness.accepted);
    assert!(!certificate.accepted);
    assert!(witness.cases.iter().any(|case| {
        case.left_then_right_css != case.right_then_left_css && !case.equal_output
    }));
}

#[test]
fn execution_runtime_normalizes_important_annotation_whitespace() {
    let source = r#".a { color : red ! important ; margin : 0px !important ; }"#;
    let execution = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::WhitespaceStrip,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(
        execution.output_css,
        r#".a{color:red!important;margin:0px!important}"#
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["whitespace-strip", "print-css"]
    );
}

#[test]
fn execution_runtime_reduces_simple_same_unit_calc_values() {
    let source = r#".card { width: calc(1px + 2px); height: calc(10rem - 2rem); margin: calc(1px + 2rem); padding: calc(2px + 3px + 4px); margin-block-start: calc(10px - 3px - 2px); color: calc(1 + 2); gap: calc(.5rem+.25rem); inset: calc(1px - -2px); letter-spacing: calc(2px * 1); border-width: calc(1 * 3px); z-index: calc(4 / 1); scale: calc(3 * 0); box-shadow: 0 0 calc(1px + 2px) red; transform: translate(calc(10px - 2px), calc(1rem + 1rem)); min-width: min(10px, 4px); max-width: max(1rem, 2rem); block-size: min(2em, 1rem); opacity: max(.2, .5); outline-width: calc((2px * 3)); flex-basis: calc(2px * 3 * 4); inline-size: min(10px, max(2px, 4px)); line-height: clamp(.1, .5, .9); stroke-width: abs(-2px); order: sign(-10px); top: round(nearest, 10px, 3px); right: round(up, 10px, 3px); bottom: round(down, 10px, 3px); left: round(to-zero, 10px, 3px); translate: round(10px, 6px); rotate: round(nearest, 5px, 2px); margin-left: mod(10px, 3px); margin-right: rem(10px, 4px); perspective: mod(-10px, 3px); border-spacing: hypot(3px, 4px); flex-grow: hypot(3, 4); margin-bottom: hypot(3px, 4rem); animation-duration: sqrt(.25)s; grid-row: pow(2, 3); filter: brightness(exp(0)); font-size: log(100, 10)rem; min-height: sqrt(4px); line-width: pow(2px, 2); }"#;
    let execution = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::CalcReduction,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(execution.mutation_count, 31);
    assert_eq!(
        execution.output_css,
        r#".card { width: 3px; height: 8rem; margin: calc(1px + 2rem); padding: 9px; margin-block-start: 5px; color: calc(1 + 2); gap: calc(.5rem+.25rem); inset: 3px; letter-spacing: 2px; border-width: 3px; z-index: 4; scale: 0; box-shadow: 0 0 3px red; transform: translate(8px, 2rem); min-width: 4px; max-width: 2rem; block-size: min(2em, 1rem); opacity: 0.5; outline-width: 6px; flex-basis: 24px; inline-size: 4px; line-height: 0.5; stroke-width: 2px; order: -1; top: 9px; right: 12px; bottom: 9px; left: 9px; translate: 12px; rotate: round(nearest, 5px, 2px); margin-left: 1px; margin-right: 2px; perspective: mod(-10px, 3px); border-spacing: 5px; flex-grow: 5; margin-bottom: hypot(3px, 4rem); animation-duration: sqrt(.25)s; grid-row: 8; filter: brightness(1); font-size: log(100, 10)rem; min-height: sqrt(4px); line-width: pow(2px, 2); }"#
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["calc-reduction", "print-css"]
    );
}

#[test]
fn execution_runtime_removes_dead_branches_through_semantic_pass_surfaces() {
    let source = r#"@media not all { .dead { color: red; } } @supports (display: grid) { .grid { display: grid; } } @supports (display: -ms-grid) { .ms { display: -ms-grid; } } @supports (display: grid) and (color: red) { .conjunction { color: red; } }"#;
    let execution = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::DeadMediaBranchRemoval,
            TransformPassKind::DeadSupportsBranchRemoval,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(execution.mutation_count, 4);
    assert_eq!(
        execution.output_css,
        r#" .grid { display: grid; }  .conjunction { color: red; }"#
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec![
            "dead-media-branch-removal",
            "dead-supports-branch-removal",
            "print-css"
        ]
    );
}

#[test]
fn execution_runtime_removes_dark_media_branches_with_workspace_context() {
    let source = r#"@media (prefers-color-scheme: dark) { .dark { color: white; } } @media (prefers-color-scheme: light) { .light { color: black; } } @media screen and (prefers-color-scheme: dark) { .screen-dark { color: white; } }"#;
    let context = TransformExecutionContextV0 {
        drop_dark_mode_media_queries: true,
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::DeadMediaBranchRemoval,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 2);
    assert_eq!(
        execution.output_css,
        r#" @media (prefers-color-scheme: light) { .light { color: black; } } "#
    );
    assert!(!execution.output_css.contains("prefers-color-scheme: dark"));
}

#[test]
fn execution_runtime_uses_dialect_lexer_for_scss_silent_comments() {
    let source = ".a { // remove\n  color: red;\n  content: \"// keep\";\n}";
    let execution = execute_transform_passes_on_source_with_dialect(
        source,
        StyleDialect::Scss,
        &[TransformPassKind::CommentStrip],
    );

    assert_eq!(execution.mutation_count, 1);
    assert_eq!(
        execution.output_css,
        ".a { \n  color: red;\n  content: \"// keep\";\n}"
    );
}

#[test]
fn calc_fold_must_not_revive_losing_declarations_or_join_tokens() {
    for (property, expr) in [
        ("padding-left", "calc(5px - 15px)"),
        ("z-index", "calc(3 / 2)"),
        ("animation-duration", "min(-3s, 5s)"),
        ("z-index", "calc(1 - 3.5)"),
        ("column-count", "calc(1 - 1)"),
        ("width", "calc(1px+ 2px)"),
        ("width", "calc(1px/**/+/**/2px)"),
        ("transform", "translateX(calc(1px+2px))"),
        ("opacity", "calc(1e200 * 1e200)"),
        ("width", "sqrt(4)px"),
        ("opacity", "calc(1 * 1fr / 1fr)"),
        ("width", "calc(0)"),
        ("padding-left", "sign(0px)"),
        ("transform", "translateX(calc(1 - 1))"),
        ("box-shadow", "0 0 sqrt(0) blue"),
        ("width", "calc(7 + 0)"),
        ("width", "calc(2px * 2px)"),
        ("width", "calc(2px / 0)"),
        ("content", r#""calc(1px + 2px)""#),
    ] {
        let source = format!(".p{{{property}:inherit;{property}:{expr}}}");
        let out = execute_transform_passes_on_source(&source, &[TransformPassKind::CalcReduction]);
        assert_eq!(out.output_css, source, "{property}: {expr}");
    }
    let source = ":root{--w:calc(5px - 15px);--z:calc(3 / 2)}.p{width:100px;width:var(--w);z-index:99;z-index:var(--z);margin:calc(12px / 2)}";
    let out = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::StaticVarSubstitution,
            TransformPassKind::CalcReduction,
        ],
    );
    assert!(
        out.output_css.contains("width: calc(5px - 15px)"),
        "{}",
        out.output_css
    );
    assert!(out.output_css.contains("z-index: calc(3 / 2)"));
    assert!(out.output_css.contains("margin:6px"));
    assert!(out.output_css.contains("--w:calc(5px - 15px)"));
}

#[test]
fn calc_fold_preserves_small_nonzero_literals_after_substitution() {
    let source = ":root{--tiny:calc(1e-10px * 3)}.probe{margin-left:19px;margin-left:var(--tiny)}";
    let out = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::StaticVarSubstitution,
            TransformPassKind::CalcReduction,
        ],
    );
    assert!(
        out.output_css.ends_with("margin-left: 0.0000000003px}"),
        "{}",
        out.output_css
    );
}

#[test]
fn calc_folding_edits_only_each_lexed_value_span() {
    let source = ".é { WiDtH   :  \tcalc(1px + 2px)   ; height:calc(2px + 3px) \n}";
    let result = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::CalcReduction,
            TransformPassKind::PrintCss,
        ],
    );
    assert_eq!(
        result.output_css,
        ".é { WiDtH   :  \t3px   ; height:5px \n}"
    );
    assert_eq!(result.mutation_count, 2);
}
