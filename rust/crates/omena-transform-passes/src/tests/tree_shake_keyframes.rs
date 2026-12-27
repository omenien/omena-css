use super::execute_transform_passes_on_source_with_closed_world_context;
use crate::{TransformExecutionContextV0, execute_transform_passes_on_source};
use omena_parser::StyleDialect;
use omena_transform_cst::TransformPassKind;

#[test]
fn execution_runtime_keeps_keyframe_tree_shaking_planned_without_closed_world_context() {
    let source = r#"@keyframes unused { to { opacity: 1; } } .btn { color: red; }"#;
    let execution = execute_transform_passes_on_source(
        source,
        &[
            TransformPassKind::TreeShakeKeyframes,
            TransformPassKind::PrintCss,
        ],
    );

    assert_eq!(execution.output_css, source);
    assert_eq!(execution.mutation_count, 0);
    assert_eq!(execution.executed_pass_ids, vec!["print-css"]);
    assert_eq!(
        execution.planned_only_pass_ids,
        vec!["tree-shake-keyframes"]
    );
}

#[test]
fn execution_runtime_tree_shakes_keyframes_with_closed_world_context() {
    let source = r#"@-webkit-keyframes fade { to { opacity: 1; } } @keyframes fade { to { opacity: 1; } } @-webkit-keyframes spin { to { transform: rotate(1turn); } } @keyframes spin { to { transform: rotate(1turn); } } @-webkit-keyframes dead { to { opacity: 0; } } @keyframes dead { to { opacity: 0; } } @keyframes ghost { to { opacity: .5; } } .btn { animation: 1s ease fade; } .dead-ref { animation: ghost 1s ease; }"#;
    let context = TransformExecutionContextV0 {
        reachable_class_names: vec!["btn".to_string()],
        reachable_keyframe_names: vec!["spin".to_string()],
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_closed_world_context(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::TreeShakeKeyframes,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 3);
    assert_eq!(
        execution.output_css,
        r#"@-webkit-keyframes fade { to { opacity: 1; } } @keyframes fade { to { opacity: 1; } } @-webkit-keyframes spin { to { transform: rotate(1turn); } } @keyframes spin { to { transform: rotate(1turn); } }    .btn { animation: 1s ease fade; } .dead-ref { animation: ghost 1s ease; }"#
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["tree-shake-keyframes", "print-css"]
    );
    assert_eq!(execution.semantic_removals.len(), 3);
    assert!(
        execution
            .semantic_removals
            .iter()
            .all(|removal| removal.symbol_kind == "keyframes")
    );
    assert!(
        execution
            .semantic_removals
            .iter()
            .any(|removal| removal.name == "dead" && removal.pass_id == "tree-shake-keyframes")
    );
    assert!(
        execution.semantic_removals.iter().any(|removal| {
            removal.name == "ghost" && removal.pass_id == "tree-shake-keyframes"
        })
    );
}

#[test]
fn execution_runtime_tree_shakes_nested_keyframes_with_closed_world_context() {
    let source = r#"@media screen { @keyframes spin { to { opacity: 1; } } @keyframes ghost { to { opacity: 0; } } } @supports (display: grid) { @-webkit-keyframes dead { to { opacity: .5; } } } .btn { animation: spin 1s; }"#;
    let context = TransformExecutionContextV0 {
        reachable_class_names: vec!["btn".to_string()],
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_closed_world_context(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::TreeShakeKeyframes,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 2);
    assert_eq!(
        execution.output_css,
        r#"@media screen { @keyframes spin { to { opacity: 1; } }  } @supports (display: grid) {  } .btn { animation: spin 1s; }"#
    );
    assert!(
        execution
            .semantic_removals
            .iter()
            .any(|removal| removal.name == "ghost")
    );
    assert!(
        execution
            .semantic_removals
            .iter()
            .any(|removal| removal.name == "dead")
    );
}

#[test]
fn execution_runtime_tree_shakes_quoted_keyframes_with_closed_world_context() {
    let source = r#"@keyframes "slide" { to { opacity: 1; } } @keyframes "fade in" { to { opacity: 1; } } @keyframes "ghost" { to { opacity: 0; } } .btn { animation-name: "slide"; } .alt { animation: "slide" 1s ease; } .space { animation: "fade in" 1s ease; }"#;
    let context = TransformExecutionContextV0 {
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_closed_world_context(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::TreeShakeKeyframes,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert_eq!(execution.mutation_count, 1);
    assert_eq!(
        execution.output_css,
        r#"@keyframes "slide" { to { opacity: 1; } } @keyframes "fade in" { to { opacity: 1; } }  .btn { animation-name: "slide"; } .alt { animation: "slide" 1s ease; } .space { animation: "fade in" 1s ease; }"#
    );
    assert_eq!(
        execution.executed_pass_ids,
        vec!["tree-shake-keyframes", "print-css"]
    );
}

#[test]
fn execution_runtime_tree_shakes_escaped_keyframes_with_closed_world_context() {
    let source = r#"@keyframes spin\:fast { to { opacity: 1; } } @keyframes hex\3A fast { to { opacity: .5; } } @keyframes dead { to { opacity: 0; } } .btn { animation: spin\:fast 1s ease; } .dead-ref { animation: dead 1s ease; }"#;
    let context = TransformExecutionContextV0 {
        reachable_class_names: vec!["btn".to_string()],
        reachable_keyframe_names: vec!["hex:fast".to_string()],
        ..TransformExecutionContextV0::default()
    };
    let execution = execute_transform_passes_on_source_with_closed_world_context(
        source,
        StyleDialect::Css,
        &[
            TransformPassKind::TreeShakeKeyframes,
            TransformPassKind::PrintCss,
        ],
        &context,
    );

    assert!(execution.output_css.contains("@keyframes spin\\:fast"));
    assert!(execution.output_css.contains("@keyframes hex\\3A fast"));
    assert!(!execution.output_css.contains("@keyframes dead"));
    assert!(
        execution
            .output_css
            .contains(".btn { animation: spin\\:fast 1s ease; }")
    );
    assert_eq!(execution.mutation_count, 1);
    assert_eq!(
        execution.executed_pass_ids,
        vec!["tree-shake-keyframes", "print-css"]
    );
    assert!(
        execution
            .semantic_removals
            .iter()
            .any(|removal| { removal.name == "dead" && removal.pass_id == "tree-shake-keyframes" })
    );
}

#[test]
fn live_keyword_and_string_names_survive_with_comments_and_nested_rules() {
    for (name, declaration) in [
        ("linear", "animation:linear linear"),
        ("ease", "animation:linear(0, 1) ease"),
        ("ease", "-webkit-animation:0s ease-in ease!important"),
        ("ms", "animation:1s/* unit */ ms"),
        ("--time", "animation-name:--time"),
        ("slide", r#"anima\74 ion:1s sl\69 de"#),
        (r#""none""#, r#"animation:1s "none""#),
        (r#""f\6f o""#, r#"animation-name:foo"#),
        ("s", "animation:1s s; & .desc { color:red }"),
    ] {
        let source = format!(
            "@keyframes {name} {{to{{opacity:1}}}} @keyframes dead {{to{{opacity:0}}}} .btn {{{declaration}}}"
        );
        let out = execute_transform_passes_on_source_with_closed_world_context(
            &source,
            StyleDialect::Css,
            &[
                TransformPassKind::TreeShakeKeyframes,
                TransformPassKind::PrintCss,
            ],
            &TransformExecutionContextV0::default(),
        );
        assert_eq!(
            out.output_css,
            source.replace("@keyframes dead {to{opacity:0}}", ""),
            "{declaration}"
        );
        assert_eq!(out.semantic_removals.len(), 1);
        assert_eq!(out.semantic_removals[0].name, "dead");
    }
}

#[test]
fn an_opaque_substitution_is_not_a_negative_keyframe_read() {
    for declaration in [
        "animation: VAR(--name) 1s",
        r"animation-name:v\61 r(--name)",
        "animation:attr(data-anim type(<custom-ident>)) 1s",
    ] {
        let source = format!("@keyframes live {{to{{opacity:1}}}}.btn {{{declaration}}}");
        let out = execute_transform_passes_on_source_with_closed_world_context(
            &source,
            StyleDialect::Css,
            &[
                TransformPassKind::TreeShakeKeyframes,
                TransformPassKind::PrintCss,
            ],
            &TransformExecutionContextV0::default(),
        );
        assert!(out.semantic_removals.is_empty(), "{declaration}");
        assert_eq!(out.output_css, source);
    }
}

#[test]
fn at_root_live_reads_are_not_owned_by_a_discarded_lexical_parent() {
    let context = TransformExecutionContextV0 {
        reachable_class_names: vec!["live".into()],
        ..TransformExecutionContextV0::default()
    };
    let mut failures = Vec::new();
    for body in [
        "@at-root .live{animation:1s spin;color:var(--direct);background:ink}",
        "@at-root{.live{animation:1s spin;color:var(--direct);background:ink}}",
        "@at-root (without: rule){.live{animation:1s spin;color:var(--direct);background:ink}}",
    ] {
        let source = format!(
            "@value ink:red;@value other:blue;:root{{--live:red;--direct:white;--unused:blue}}@keyframes spin{{to{{opacity:var(--live)}}}}@keyframes lost{{to{{opacity:0}}}} .dead{{{body}}}"
        );
        for pass in [
            TransformPassKind::TreeShakeKeyframes,
            TransformPassKind::TreeShakeCustomProperty,
            TransformPassKind::TreeShakeClass,
            TransformPassKind::TreeShakeValue,
        ] {
            let execution = execute_transform_passes_on_source_with_closed_world_context(
                &source,
                StyleDialect::Scss,
                &[pass, TransformPassKind::PrintCss],
                &context,
            );
            if (pass == TransformPassKind::TreeShakeKeyframes
                && execution.output_css.contains("@keyframes lost"))
                || (pass == TransformPassKind::TreeShakeCustomProperty
                    && execution.output_css.contains("--unused:blue"))
                || !execution.output_css.contains("@keyframes spin")
                || !execution.output_css.contains("--live:red")
                || !execution.output_css.contains("--direct:white")
                || !execution.output_css.contains("@value ink:red")
                || (pass == TransformPassKind::TreeShakeValue
                    && execution.output_css.contains("@value other:blue"))
                || !execution.output_css.contains("animation:1s spin")
            {
                failures.push((pass, execution.output_css));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn sass_hoisted_declarations_do_not_inherit_class_liveness() {
    let context = TransformExecutionContextV0 {
        reachable_class_names: vec!["live".into()],
        ..Default::default()
    };
    let mut bad = Vec::new();
    for rule in [
        "@keyframes spin{to{opacity:var(--live);color:ink}}",
        "@font-face{font-family:ink;src:var(--live)}",
        "@counter-style count{system:cyclic;symbols:ink var(--live)}",
        "@page{color:ink;margin:var(--live)}",
        "@property --size{syntax:'*';inherits:false;initial-value:ink var(--live)}",
        "@font-palette-values --theme{font-family:ink;base-palette:var(--live)}",
        "@color-profile --custom{src:var(--live);rendering-intent:ink}",
        "@position-try --tip{top:var(--live);color:ink}",
        "@view-transition{navigation:var(--live);types:ink}",
        "@font-feature-values Demo{@styleset{sample:var(--live);flag:ink}}",
        "@mixin m{opacity:var(--live);color:ink} @at-root .live{@include m}",
        "@at-root :global{.ext{opacity:var(--live);color:ink}}",
        "@at-root :global, .local{.ext{opacity:var(--live);color:ink}}",
        "@at-root :global, .#{$dyn}{.ext{opacity:var(--live);color:ink}}",
        "@at-root .#{$dyn}, :global{.ext{opacity:var(--live);color:ink}}",
        "@at-root .local, :global{.ext{opacity:var(--live);color:ink}}",
        ":global, .local{.ext{opacity:var(--live);color:ink}}",
        ".local, :global{.ext{opacity:var(--live);color:ink}}",
        ":global /* comment */{.ext{opacity:var(--live);color:ink}}",
    ] {
        let source = format!(
            "@value ink:red;@value other:blue;:root{{--live:1;--unused:2}} .dead{{{rule}}} .live{{animation:spin 1s;width:var(--size)}}"
        );
        for pass in [
            TransformPassKind::TreeShakeCustomProperty,
            TransformPassKind::TreeShakeValue,
            TransformPassKind::TreeShakeClass,
        ] {
            let css = execute_transform_passes_on_source_with_closed_world_context(
                &source,
                StyleDialect::Scss,
                &[pass, TransformPassKind::PrintCss],
                &context,
            )
            .output_css;
            if !css.contains("var(--live)")
                || !css.contains("--live:1")
                || !css.contains("@value ink:red")
                || (pass == TransformPassKind::TreeShakeCustomProperty
                    && css.contains("--unused:2"))
                || (pass == TransformPassKind::TreeShakeValue && css.contains("@value other:blue"))
            {
                bad.push((pass, css));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn global_expansion_protects_only_its_branch_descendants() {
    let context = TransformExecutionContextV0 {
        reachable_class_names: vec!["live".into()],
        ..Default::default()
    };
    for selector in [
        ":global(.external),.scope",
        r#"[data-kind=":global"]"#,
        ":global .external :local .scope",
        ":is(:global(.x),.y)",
        ":local /* :global */",
    ] {
        let css = format!(
            "{selector}{{.unused{{color:red}}}} :global,.group{{.ext{{color:blue}}}} .other{{color:green}} .live{{color:black}}"
        );
        let output = execute_transform_passes_on_source_with_closed_world_context(
            &css,
            StyleDialect::Scss,
            &[
                TransformPassKind::TreeShakeClass,
                TransformPassKind::PrintCss,
            ],
            &context,
        )
        .output_css;
        assert!(
            output.contains("color:blue")
                && output.contains("color:black")
                && !output.contains("color:red")
                && !output.contains("color:green"),
            "{selector}: {output}"
        );
    }
}
