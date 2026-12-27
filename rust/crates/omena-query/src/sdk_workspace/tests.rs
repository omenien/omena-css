//! Exercise the SDK entry points, counting parser materializations at the
//! parser itself (including accidental parses below the query facade).
use super::*;
use omena_parser::with_omena_parser_parse_instrumentation as count;
use serde_json::{Value, json};

const BUTTON: &str = "/app/button.module.css";
const BASE: &str = "/app/base.module.css";
const BODY: &str = ".button {composes: base from './base.module.css'} :export { tone: red }";

fn sources(button: &str) -> Vec<OmenaQueryStyleSourceInputV0> {
    [(BUTTON, button), (BASE, ".base { color: red }")]
        .into_iter()
        .map(|(path, text)| OmenaQueryStyleSourceInputV0 {
            style_path: path.into(),
            style_source: text.into(),
        })
        .collect()
}

fn open(button: &str) -> Result<OmenaSdkWorkspaceV0, OmenaError> {
    OmenaSdkWorkspaceV0::open(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        sources(button),
    )
}

fn read(w: &OmenaSdkWorkspaceV0, kind: &str, input: Value) -> Result<Value, OmenaError> {
    Ok(w.execute_query(OmenaSdkQueryRequestV0 {
        snapshot_id: w.snapshot_id(),
        query_kind: kind.into(),
        input: Some(input),
    })?
    .payload)
}

fn module(w: &OmenaSdkWorkspaceV0, view: &str) -> Result<Value, OmenaError> {
    read(w, "cssModule", json!({"stylePath":BUTTON,"view":view}))
}

fn consumer_reads(w: &OmenaSdkWorkspaceV0, source: &str) -> Result<Value, OmenaError> {
    let snapshot_id = w.snapshot_id();
    let plan = module(w, "plan")?;
    assert_eq!(plan["ready"], false);
    assert_eq!(
        plan["inputPlan"]["compositionImports"],
        json!(["./base.module.css"])
    );
    let declaration = module(w, "declaration")?;
    assert_eq!(declaration["ready"], false);
    assert_eq!(declaration["moduleProjection"]["emissions"], json!([]));
    for kind in [
        "styleSummary",
        "hoverCandidates",
        "semanticGraphOwnership",
        "renamePlan",
    ] {
        read(
            w,
            kind,
            json!({"stylePath":BUTTON,"className":"button","newName":"next"}),
        )?;
    }
    let graph = w.semantic_view();
    w.execute_consumer_check(snapshot_id, BUTTON)?;
    w.execute_diagnostics(OmenaSdkDiagnosticsRequestV0 {
        snapshot_id,
        style_path: BUTTON.into(),
        style_source: source.into(),
    })?;
    let runtime = module(w, "runtime")?;
    assert_eq!(runtime["ready"], true);
    assert_eq!(runtime["composesEdges"][0]["moduleId"], BASE);
    assert_eq!(
        runtime["typescriptDeclaration"],
        declaration["typescriptDeclaration"]
    );
    assert!(std::ptr::eq(graph, w.semantic_view()));
    Ok(runtime)
}

#[test]
fn one_parse_per_changed_input_across_real_sdk_readers() -> Result<(), OmenaError> {
    let mut w = open(BODY)?;
    let (first, cold) = count(|| consumer_reads(&w, BODY));
    let first = first?;
    assert_eq!(cold.parse_invocation_count, 2, "{cold:?}");
    let old = w.clone();
    let (again, warm) = count(|| consumer_reads(&w, BODY));
    assert_eq!(again?, first);
    assert_eq!(warm.parse_invocation_count, 0);
    let edit = format!("/* 🍎 */\n{BODY}");
    let (changed, delta) = count(|| {
        w.replace_style_sources(sources(&edit))?;
        consumer_reads(&w, &edit)
    });
    let mut changed = changed?;
    assert_eq!(delta.parse_invocation_count, 1);
    assert_eq!(
        changed["typescriptDeclaration"],
        first["typescriptDeclaration"]
    );
    assert_ne!(
        changed["moduleProjection"]["bindings"],
        first["moduleProjection"]["bindings"]
    );
    assert!(w.execute_consumer_check(old.snapshot_id(), BUTTON).is_err());
    assert_eq!(consumer_reads(&old, BODY)?, first);
    changed["snapshotId"] = first["snapshotId"].clone();
    assert_eq!(changed, consumer_reads(&open(&edit)?, &edit)?);
    let (undo, restored) = count(|| {
        w.replace_style_sources(sources(BODY))?;
        consumer_reads(&w, BODY)
    });
    let mut undo = undo?;
    undo["snapshotId"] = first["snapshotId"].clone();
    assert_eq!(undo, first);
    assert_eq!(restored.parse_invocation_count, 0);
    Ok(())
}

#[test]
fn resolution_edit_changes_runtime_without_reparsing_or_renaming_exports() -> Result<(), OmenaError>
{
    let body = ".button{composes:base from '@styles/base.module.css'}";
    let mut w = open(body)?;
    let (before, local) = count(|| module(&w, "declaration"));
    let before = before?;
    assert_eq!(local.parse_invocation_count, 1);
    let (pending, unresolved) = count(|| module(&w, "runtime"));
    assert_eq!(pending?["ready"], false);
    assert_eq!(
        unresolved.parse_invocation_count, 0,
        "do not parse rejected candidates"
    );
    w.replace_style_resolution_inputs(OmenaQueryStyleResolutionInputsV0 {
        bundler_path_mappings: vec![crate::OmenaQueryBundlerPathAliasMappingV0 {
            pattern: "@styles".into(),
            target_path: "/app".into(),
        }],
        ..Default::default()
    })?;
    let (resolved, stats) = count(|| module(&w, "runtime"));
    let resolved = resolved?;
    assert_eq!(resolved["ready"], true, "{resolved}");
    assert_eq!(resolved["composesEdges"][0]["moduleId"], BASE);
    assert_eq!(
        resolved["typescriptDeclaration"],
        before["typescriptDeclaration"]
    );
    assert_eq!(
        stats.parse_invocation_count, 1,
        "the first successful selection parses only the newly selected base"
    );
    let (again, warm) = count(|| module(&w, "runtime"));
    assert_eq!(again?, resolved);
    assert_eq!(warm.parse_invocation_count, 0);
    w.replace_style_resolution_inputs(Default::default())?;
    let (reverted, undo) = count(|| module(&w, "runtime"));
    assert_eq!(reverted?["ready"], false);
    assert_eq!(undo.parse_invocation_count, 0);
    Ok(())
}

#[test]
fn resident_counts_match_the_language_index_for_mixed_and_duplicate_names() {
    for path in ["a.module.css", "a.scss", "a.less", "a.sass"] {
        let source =
            r".a, .a, .한글, .\61 { --x: 1; width: var(--x); color:var(--ref) } @keyframes fade {}";
        let Some(expected) =
            omena_semantic::summarize_style_runtime_index_facts_from_source(path, source)
        else {
            continue;
        };
        let actual = crate::style::ResidentStyleV0::new(
            path,
            source,
            crate::style::input_dialect(path, &[]),
        );
        let check = actual.check();
        assert_eq!(
            check.class_selector_count,
            expected.class_selector_names.len(),
            "{path}"
        );
        assert_eq!(
            check.custom_property_count,
            expected.custom_property_names.len(),
            "{path}"
        );
        assert_eq!(
            check.keyframe_count,
            expected.keyframe_names.len(),
            "{path}"
        );
    }
}

#[test]
fn linked_build_reuses_input_analysis_across_modules() -> Result<(), String> {
    let mut last = None;
    for size in [4_u64, 16, 32] {
        let mut inputs = vec![OmenaQueryStyleSourceInputV0 {
            style_path: "/app/index.css".into(),
            style_source: (0..size)
                .map(|i| format!("@import './item{i}.css';\n"))
                .collect(),
        }];
        inputs.extend((0..size).map(|i| OmenaQueryStyleSourceInputV0 {
            style_path: format!("/app/item{i}.css"),
            style_source: format!(".item{i}{{opacity:.{i}}}"),
        }));
        crate::style::style_facts_collect_probe::reset();
        let (bundle, stats) = count(|| {
            crate::run_omena_query_bundle_for_style_sources_with_context(
                "/app/index.css",
                &inputs,
                &["import-inline".into()],
                &Default::default(),
                &[],
                &[],
            )
        });
        let bundle = bundle?;
        let calls = crate::style::style_facts_collect_probe::count();
        eprintln!(
            "linked size={size} parser={} tokens={} entries={calls}",
            stats.parse_invocation_count, stats.parse_token_count
        );
        for i in 0..size {
            assert_eq!(bundle.output_css.matches(&format!(".item{i}{{")).count(), 1);
        }
        last = Some((size, stats, calls));
    }
    if let Some((size, stats, calls)) = last {
        assert!(
            calls <= ((size + 1) * 2) as usize,
            "repeated workspace collection: {calls}"
        );
        assert!(
            stats.parse_invocation_count <= 16 * (size + 1),
            "repeated parse: {stats:?}"
        );
    }
    Ok(())
}

fn build_module(w: &OmenaSdkWorkspaceV0, linked: bool) -> Result<Value, OmenaError> {
    read(
        w,
        "cssModuleBuild",
        json!({"stylePath":BUTTON,"view":"runtime","build":{"passIds":[],"linked":linked}}),
    )
}

#[test]
fn scoped_export_sites_are_the_emitted_sites() -> Result<(), OmenaError> {
    for linked in [false, true] {
        let css = |v: &Value| {
            if linked {
                v["summary"]["outputCss"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            } else {
                v["summary"]["execution"]["outputCss"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            }
        };
        let global = build_module(&open(":global(.reset){color:red}")?, linked)?;
        assert_eq!(global["moduleInterface"]["classExports"], json!({}));
        assert_eq!(css(&global), ".reset{color:red}");
        let only = build_module(&open(":export { tone:red }")?, linked)?;
        assert_eq!(
            only["moduleInterface"]["valueExports"],
            json!({"tone":"red"})
        );
        assert_eq!(css(&only).trim(), "");
        let body = r#":global .foo, :local .foo:has(.child):is(.foo,:global(.child))[title=".foo"] {color:red}"#;
        let w = open(body)?;
        let response = build_module(&w, linked)?;
        let actual = css(&response);
        let m = &response["moduleInterface"];
        let token = |name: &str| m["classExports"][name].as_str().unwrap_or_default();
        assert_eq!(
            m["typescriptDeclaration"],
            module(&w, "declaration")?["typescriptDeclaration"]
        );
        assert_eq!(
            m["moduleProjection"]["bindings"],
            module(&w, "declaration")?["moduleProjection"]["bindings"]
        );
        assert!(!token("foo").is_empty() && !token("child").is_empty());
        assert!(actual.trim_start().starts_with(".foo,"), "{actual}");
        let expected = format!(
            r#".{}:has(.{}):is(.{},.child)[title=".foo"]"#,
            token("foo"),
            token("child"),
            token("foo")
        );
        assert!(
            actual.contains(&expected),
            "{actual} should contain {expected}"
        );
    }
    Ok(())
}

#[test]
fn invalid_input_never_issues_a_new_artifact_and_unrelated_errors_do_not_hide_bindings()
-> Result<(), OmenaError> {
    let header = format!("/* unchanged 🚀 */\n{BODY}");
    let valid = build_module(&open(&header)?, true)?;
    assert!(
        valid["summary"]["outputCss"]
            .as_str()
            .is_some_and(|s| s.contains("/* unchanged 🚀 */") && !s.contains("composes"))
    );
    let w = open(".foo {color:")?;
    assert!(module(&w, "declaration")?["moduleProjection"].is_object());
    let response = build_module(&w, false)?;
    assert_eq!(
        response["moduleInterface"]["diagnostics"][0]["code"],
        "invalidModuleSyntax"
    );
    assert!(response["summary"].is_null());
    let mut input = sources(".foo {color:red}");
    input[1].style_source = ".bad{color:".into();
    let mut workspace = OmenaSdkWorkspaceV0::open(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        input.clone(),
    )?;
    for linked in [true, false] {
        assert_eq!(
            build_module(&workspace, linked)?["moduleInterface"]["ready"],
            true
        );
    }
    let old = workspace.snapshot_id();
    input[0].style_source = BODY.into();
    input[1].style_source = ".base{color:".into();
    workspace.replace_style_sources(input)?;
    assert!(workspace.execute_query(OmenaSdkQueryRequestV0{snapshot_id:old,query_kind:"cssModuleBuild".into(),
        input:Some(json!({"stylePath":BUTTON,"view":"runtime","build":{"passIds":[],"linked":true}}))}).is_err());
    assert!(build_module(&workspace, true).is_err());
    Ok(())
}

#[test]
fn linked_value_uses_the_same_private_and_public_bindings_in_css_and_js() -> Result<(), OmenaError>
{
    for (import, theme) in [
        (
            ":import('./base.module.css'){brand:primary}",
            ":export{primary:rgb(4,5,6)}",
        ),
        (
            "@value primary as brand from './base.module.css';",
            "@value primary:rgb(4,5,6);",
        ),
        (
            ":import('./base.module.css'){brand:primary}",
            "@value primary:rgb(4,5,6);",
        ),
        (
            "@value primary as brand from './base.module.css';",
            ":export{primary:rgb(4,5,6)}",
        ),
    ] {
        let body = format!(r#"{import}:export{{tone:brand; label:"brand"}}.foo{{color:brand}}"#);
        let mut input = sources(&body);
        input[1].style_source = theme.to_owned();
        let w = OmenaSdkWorkspaceV0::open(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: "/app".into(),
            },
            input,
        )?;
        assert_eq!(
            module(&w, "plan")?["inputPlan"]["valueImports"],
            json!(["./base.module.css"])
        );
        assert!(build_module(&w, false).is_err());
        let result = build_module(&w, true)?;
        let m = &result["moduleInterface"];
        let text = result["summary"]["outputCss"].as_str().unwrap_or_default();
        assert_eq!(
            m["typescriptDeclaration"],
            module(&w, "declaration")?["typescriptDeclaration"]
        );
        assert_eq!(
            m["moduleProjection"]["bindings"],
            module(&w, "declaration")?["moduleProjection"]["bindings"]
        );
        let tone = m["valueExports"]["tone"].as_str().unwrap_or_default();
        assert!(
            !tone.is_empty() && tone != "brand" && text.contains(tone),
            "{text} {tone}"
        );
        assert_eq!(m["valueExports"]["label"], r#""brand""#);
        assert_eq!(
            m["valueExports"]["brand"].is_string(),
            import.starts_with('@')
        );
        assert!(
            !text.contains(":export")
                && !text.contains("@value")
                && !text.contains(":import")
                && !text.contains("brand")
        );
    }
    Ok(())
}

#[test]
fn imported_value_cycles_and_missing_exports_are_local_failures() -> Result<(), OmenaError> {
    for base in [
        ":export{other:red}",
        ":import('./button.module.css'){x:tone}:export{primary:x}",
    ] {
        let mut input = sources(
            ":import('./base.module.css'){brand:primary}:export{tone:brand}.foo{color:brand}",
        );
        input[1].style_source = base.to_string();
        let w = OmenaSdkWorkspaceV0::open(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: "/app".into(),
            },
            input,
        )?;
        let result = build_module(&w, true)?;
        assert_eq!(
            result["moduleInterface"]["diagnostics"][0]["code"],
            "unresolvedModuleValue"
        );
        assert!(result["summary"].is_null());
        assert!(
            module(&w, "declaration")?["typescriptDeclaration"]
                .as_str()
                .is_some_and(|d| d.contains("tone"))
        );
    }
    Ok(())
}

#[test]
fn paired_build_refuses_mismatched_scope_invalid_rewrites_and_conflicting_plans()
-> Result<(), OmenaError> {
    let w = open(".root{color:red}")?;
    for (view, build) in [
        ("plan", json!({"linked":true,"passIds":[]})),
        ("runtime", json!({"linked":false,"passIds":["not-a-pass"]})),
        (
            "runtime",
            json!({"linked":false,"passIds":["color-mix-lowering","color-function-lowering"]}),
        ),
        (
            "runtime",
            json!({"linked":false,"passIds":[],"context":{"emitModuleCss":false}}),
        ),
        (
            "runtime",
            json!({"linked":false,"passIds":[],"context":{"classNameRewrites":[{"originalName":"missing","rewrittenName":"x"}]}}),
        ),
        (
            "runtime",
            json!({"linked":false,"passIds":[],"context":{"classNameRewrites":[{"originalName":"root","rewrittenName":"x.y"}]}}),
        ),
        (
            "runtime",
            json!({"linked":true,"passIds":[],"context":{"classNameRewrites":[{"originalName":"root","rewrittenName":"x"}]}}),
        ),
    ] {
        let result = read(
            &w,
            "cssModuleBuild",
            json!({"stylePath":BUTTON,"view":view,"build":build}),
        );
        assert!(result.is_err(), "{view} {build}");
    }
    let ok = read(
        &w,
        "cssModuleBuild",
        json!({"stylePath":BUTTON,"view":"runtime","build":{"linked":false,"passIds":[],"context":{"classNameRewrites":[{"originalName":"root","rewrittenName":"_new"}]}}}),
    )?;
    assert_eq!(ok["moduleInterface"]["classExports"]["root"], "_new");
    assert_eq!(ok["summary"]["execution"]["outputCss"], "._new{color:red}");
    Ok(())
}

#[test]
fn ordered_imports_retain_the_transformed_body_and_original_asset_base() -> Result<(), OmenaError> {
    let mut inputs = sources(
        r#"@layer alpha,beta;
@import url("./sub/base.css") layer(alpha) screen, print;
@import url(./sub/base.css) layer(beta) supports(display:grid);
.foo{color:red}"#,
    );
    inputs[1].style_path = "/app/sub/base.css".into();
    inputs[1].style_source = r#".child{background:url("./tone.png")}"#.into();
    let w = OmenaSdkWorkspaceV0::open(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        inputs,
    )?;
    let plan = module(&w, "plan")?;
    assert_eq!(
        plan["inputPlan"]["stylesheetImports"],
        json!(["./sub/base.css", "./sub/base.css"])
    );
    assert!(
        build_module(&w, false).is_err(),
        "local imports need an occurrence-aware emission"
    );
    let output = build_module(&w, true)?;
    let css = output["summary"]["outputCss"].as_str().unwrap_or_default();
    let token = output["moduleInterface"]["classExports"]["foo"]
        .as_str()
        .unwrap_or_default();
    assert!(
        css.contains(&format!(".{token}")) && !css.contains(".foo{"),
        "{css}"
    );
    assert!(
        css.starts_with("@layer alpha,beta;")
            && css.contains("@media screen, print")
            && css.contains("@supports (display:grid)"),
        "{css}"
    );
    assert_eq!(css.matches("@layer").count(), 3, "{css}");
    assert_eq!(css.matches("./sub/tone.png").count(), 2, "{css}");
    assert!(
        !css.contains("@import")
            && css.find("@media") < css.find("@supports")
            && css.find("@supports") < css.find(&format!(".{token}")),
        "{css}"
    );
    Ok(())
}

#[test]
fn repeated_imports_scope_compositions_and_anonymous_layers_as_a_unit() -> Result<(), OmenaError> {
    let mut inputs = sources(
        r#"@import "./card.module.css" layer print;
@import "./card.module.css" layer screen;
.foo{display:block}"#,
    );
    inputs[1].style_source = ".base{padding:24px}".into();
    inputs.push(OmenaQueryStyleSourceInputV0 {
        style_path: "/app/card.module.css".into(),
        style_source: r#".card{composes:base from "./base.module.css";color:blue}"#.into(),
    });
    let w = OmenaSdkWorkspaceV0::open(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        inputs,
    )?;
    let output = build_module(&w, true)?;
    let summary = &output["summary"];
    let css = summary["outputCss"].as_str().unwrap_or_default();
    assert_eq!(css.matches("@layer {").count(), 2, "{css}");
    for media in ["print", "screen"] {
        let header = format!("@media {media} {{\n@layer {{");
        let body = css
            .split_once(&header)
            .and_then(|(_, tail)| tail.split_once("\n}"))
            .map(|(body, _)| body)
            .unwrap_or_default();
        assert!(
            body.contains("padding:24px")
                && body.contains("color:blue")
                && body.find("24px") < body.find("blue"),
            "{css}"
        );
    }
    assert_eq!(css.matches("padding:24px").count(), 2);
    assert_eq!(css.matches("color:blue").count(), 2);
    assert!(!css.contains("composes"));
    assert_eq!(
        summary["sourceMapV3"]["sources"].as_array().map(Vec::len),
        Some(3)
    );
    Ok(())
}

#[test]
fn empty_layer_and_conditional_descendant_keep_parent_position() -> Result<(), OmenaError> {
    for (condition, source, first) in [
        ("", "", "@layer alpha;"),
        (" screen", " ", "@media screen {\n@layer alpha;"),
        ("", r#"@import "./conditional.css" print;"#, "@layer alpha;"),
    ] {
        let mut inputs = sources(&format!(
            r#"@import "./base.module.css" layer(alpha){condition};
@layer beta,alpha;
.foo{{color:red}}"#
        ));
        inputs[1].style_source = source.to_string();
        if source.contains('@') {
            inputs.push(OmenaQueryStyleSourceInputV0 {
                style_path: "/app/conditional.css".into(),
                style_source: "div{color:green}".into(),
            });
        }
        let w = OmenaSdkWorkspaceV0::open(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: "/app".into(),
            },
            inputs,
        )?;
        let output = build_module(&w, true)?;
        let summary = &output["summary"];
        let css = summary["outputCss"].as_str().unwrap_or_default();
        assert!(
            css.starts_with(first) && css.contains("@layer beta,alpha;"),
            "{css}"
        );
        assert!(
            summary["sourceMapV3"]["sources"]
                .as_array()
                .is_some_and(|names| names.iter().any(|name| name == BUTTON)
                    && !names.iter().any(|name| name == BASE)),
            "{}",
            summary["sourceMapV3"]
        );
    }
    Ok(())
}

#[test]
fn module_pruning_requires_current_owner_and_complete_binding_reads() -> Result<(), OmenaError> {
    use crate::{
        OmenaWorkspaceSnapshotPublisherV0 as Publisher, OmenaWorkspaceSnapshotSourceV0 as Source,
        OmenaWorkspaceSnapshotTransferV0 as Transfer,
    };
    let mut publisher = Publisher::default();
    let mut previous = None;
    let mut open_current = |source: &str, complete: bool| {
        let styles = vec![OmenaQueryStyleSourceInputV0 {
            style_path: BUTTON.into(),
            style_source: ".button{color:red}.other{color:blue}".into(),
        }];
        let docs = vec![crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/app/main.js".into(),
            source_source: source.into(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        }];
        let langs = BTreeMap::from([(docs[0].source_path.clone(), "javascript".to_string())]);
        let transfer = Transfer {
            sources: vec![Source {
                source_path: docs[0].source_path.clone(),
                source_source: source.into(),
                language_id: "javascript".into(),
                provider_inputs: None,
            }],
            package_manifests: vec![],
            resolution_inputs: Default::default(),
            settings: Default::default(),
            source_corpus_complete: complete,
        };
        if let Some(previous) = &previous {
            publisher.begin_mutation(previous)?;
        }
        let binding = publisher.publish(
            crate::OmenaWorkspaceSnapshotInputsV0 {
                workspace_root: "/app",
                style_sources: &styles,
                source_documents: &docs,
                source_language_ids: &langs,
                source_provider_inputs: &BTreeMap::new(),
                package_manifests: &[],
                external_sifs: &[],
                external_sif_trust_records: &BTreeMap::new(),
                external_sif_resolution_edges: &[],
                resolution_inputs: &transfer.resolution_inputs,
                settings: &transfer.settings,
                source_corpus_complete: complete,
            },
            OmenaWorkspaceSnapshotIdV0::from_revision(IncrementalRevisionV0 { value: 1 }),
        )?;
        previous = Some(binding.clone());
        let w = OmenaSdkWorkspaceV0::open_owned_snapshot(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: "/app".into(),
            },
            styles,
            transfer,
            docs,
            vec![],
            BTreeMap::new(),
            vec![],
            binding.clone(),
            publisher.reader(),
        )?;
        Ok::<_, OmenaError>((w, binding))
    };
    let build = |w: &OmenaSdkWorkspaceV0,
                 binding: &crate::OmenaWorkspaceSnapshotBindingV0,
                 closed: bool| {
        read(
            w,
            "cssModuleBuild",
            json!({"stylePath":BUTTON,"view":"runtime","build":{"usageBinding":binding,"passIds":["tree-shake-class"],"linked":false,"context":{"closedStyleWorld":closed,"reachableClassNames":["other"]}}}),
        )
    };
    let source = "import {button as local, other} from './button.module.css'; local;";
    let (w, binding) = open_current(source, true)?;
    let css = |r: &Value| {
        r["summary"]["execution"]["outputCss"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let result = build(&w, &binding, true)?;
    assert_eq!(
        result["usage"]["reason"], "verifiedBindingReads",
        "{}",
        result["usage"]
    );
    assert_eq!(result["usage"]["retainedClasses"], json!(["button"]));
    assert_eq!(
        result["usage"]["removedClasses"],
        json!(["other"]),
        "{}",
        css(&result)
    );
    assert!(css(&result).contains("red") && !css(&result).contains("blue"));
    let bound = w
        .snapshot
        .bound_snapshot
        .as_deref()
        .ok_or_else(|| module_inputs::invalid("expected owner"))?;
    let description = OmenaSdkWorkspaceV0::open_source_snapshot(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        bound.styles.clone(),
        bound.transfer.clone(),
        &Default::default(),
    )?;
    let description_binding = description
        .snapshot_binding()
        .ok_or_else(|| module_inputs::invalid("description"))?;
    let described = build(&description, description_binding, true)?;
    assert_eq!(described["usage"]["reason"], "unverifiedOwner");
    assert!(css(&described).contains("blue") && css(&described).contains("red"));
    assert!(
        bound
            .reader
            .read_only()
            .clone()
            .with_current_write_binding(&binding, || ())
            .is_err()
    );
    let mut imported = Publisher::default();
    imported.import(&binding, bound.inputs("/app"))?;
    let replica = OmenaSdkWorkspaceV0::open_owned_snapshot(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        bound.styles.clone(),
        bound.transfer.clone(),
        bound.sources.clone(),
        vec![],
        BTreeMap::new(),
        vec![],
        binding.clone(),
        imported.reader(),
    )?;
    let rejected = build(&replica, &binding, true)?;
    assert_eq!(rejected["usage"]["reason"], "unverifiedOwner");
    assert!(css(&rejected).contains("blue"));
    let veto = build(&w, &binding, false)?;
    assert_eq!(veto["usage"]["reason"], "openStyleWorld");
    assert!(css(&veto).contains("blue"));
    let (changed, changed_binding) =
        open_current("import {other} from './button.module.css'; other;", true)?;
    assert!(build(&w, &binding, true).is_err());
    let old = build(&changed, &binding, true)?;
    assert_eq!(old["usage"]["reason"], "staleBinding");
    assert!(css(&old).contains("blue") && css(&old).contains("red"));
    let updated = build(&changed, &changed_binding, true)?;
    assert!(css(&updated).contains("blue") && !css(&updated).contains("red"));
    for source in [
        "import * as m from './button.module.css'; export const label=m.default.button;",
        "import {classExports as s} from './button.module.css'; element.className=s['button'];",
        "import styles from './button.module.css'; element.className=styles.button;",
        "import {button as b, other} from './button.module.css'; export const label=b;",
        "import * as m from './button.module.css'; element.className=m.button;",
    ] {
        let (workspace, binding) = open_current(source, true)?;
        let product = build(&workspace, &binding, true)?;
        assert_eq!(
            product["usage"]["retainedClasses"],
            json!(["button"]),
            "{source}: {}",
            product["usage"]
        );
        assert_eq!(product["usage"]["removedClasses"], json!(["other"]));
        assert!(css(&product).contains("red") && !css(&product).contains("blue"));
    }
    for (source, complete) in [
        (source, false),
        (
            "import * as m from './button.module.css'; m.default.button; export const escape=m.default;",
            true,
        ),
        (
            "import s from './button.module.css'; s.button; s[key];",
            true,
        ),
        (
            "import * as m from './button.module.css'; m.button; m.valueExports.ghost;",
            true,
        ),
        (
            "import * as m from './button.module.css'; m.classExports.button; const x=m;",
            true,
        ),
        (
            "import s from './button.module.css'; s.button; const s=another;",
            true,
        ),
        (
            "import s from './button.module.css'; s.button; export const leak=load(s);",
            true,
        ),
        ("import {button} from './wrong.module.css'; button;", true),
        (
            "import {button} from './button.module.css'; button; import(path);",
            true,
        ),
        (
            "import {button,ghost} from './button.module.css'; button;",
            true,
        ),
    ] {
        let (w, binding) = open_current(source, complete)?;
        let result = build(&w, &binding, true)?;
        assert_eq!(result["usage"]["removedClasses"], json!([]));
        assert!(css(&result).contains("blue") && css(&result).contains("red"));
    }
    Ok(())
}

#[test]
fn host_resolution_is_checked_before_replacing_the_snapshot() -> Result<(), OmenaError> {
    let mut workspace = open(BODY)?;
    let plan = workspace.plan_module(crate::OmenaBundlerHostPlanRequestV0 {
        style_path: BUTTON.into(),
        style_source: BODY.into(),
        preprocessed: false,
    })?;
    let request = &plan.requests.as_deref().unwrap_or_default()[0];
    let selected = "/app/selected.module.css";
    let valid = json!({
        "stylePath": BUTTON,
        "styleSources":[{"stylePath":BUTTON,"styleSource":BODY},{"stylePath":selected,"styleSource":".base{color:blue}"}],
        "environment":"client","conditions":["development"],"packageManifests":[],"preprocessedCssPaths":[],
        "decisions":[{"importer":BUTTON,"request":request,"target":selected,"targetStage":"provided","phase":"evaluation","watchPaths":[BASE],"missingCandidates":[BASE],"completeReads":true}]
    });
    let apply = |w: &mut OmenaSdkWorkspaceV0, v: &Value| {
        w.replace_module_inputs(
            serde_json::from_value(v.clone()).map_err(|e| module_inputs::invalid(e.to_string()))?,
        )
    };
    let revision = apply(&mut workspace, &valid)?.snapshot_id;
    assert_eq!(apply(&mut workspace, &valid)?.snapshot_id, revision);
    assert_eq!(
        read(
            &workspace,
            "semanticGraphOwnership",
            json!({"stylePath":selected,"className":"base"})
        )?["composingClasses"],
        json!([[BUTTON, "button"]])
    );
    assert!(
        read(
            &workspace,
            "renamePlan",
            json!({"stylePath":selected,"className":"base","newName":"moved"})
        )
        .is_err()
    );
    let actual = build_module(&workspace, true)?;
    assert!(
        actual["summary"]["outputCss"]
            .as_str()
            .is_some_and(|v| v.contains("blue") || v.contains("#00f"))
    );
    for (pointer, field) in [
        ("/decisions", json!([])),
        (
            "/decisions",
            json!([valid["decisions"][0], valid["decisions"][0]]),
        ),
        ("/decisions/0/importer", json!(selected)),
        ("/decisions/0/request/startByte", json!(999)),
        ("/decisions/0/request/ordinal", json!(901)),
        ("/decisions/0/request/specifier", json!("spoofed")),
        ("/decisions/0/target", json!(BASE)),
        ("/decisions/0/targetStage", json!("preprocessed")),
        ("/decisions/0/phase", json!("source")),
        ("/decisions/0/missingCandidates", json!([selected])),
        ("/environment", json!("")),
        ("/conditions", json!([""])),
    ] {
        let mut input = valid.clone();
        *input
            .pointer_mut(pointer)
            .ok_or_else(|| module_inputs::invalid(pointer))? = field;
        assert!(apply(&mut workspace, &input).is_err(), "{pointer}");
        assert_eq!(workspace.snapshot_id(), revision);
    }
    assert_eq!(actual, build_module(&workspace, true)?);
    let mut changed = valid;
    for (pointer, value) in [
        ("/conditions", json!(["production"])),
        ("/environment", json!("ssr")),
        ("/decisions/0/missingCandidates", json!([])),
        ("/decisions/0/targetStage", json!("source")),
    ] {
        let before = workspace.snapshot_id();
        *changed
            .pointer_mut(pointer)
            .ok_or_else(|| module_inputs::invalid(pointer))? = value;
        assert_ne!(apply(&mut workspace, &changed)?.snapshot_id, before);
    }
    Ok(())
}

#[test]
fn resident_projection_walks_only_selected_inputs_and_refreshes_negative_reads()
-> Result<(), OmenaError> {
    let mut inputs = sources(BODY);
    let base = inputs
        .pop()
        .ok_or_else(|| module_inputs::invalid("missing test input"))?;
    inputs.extend((0..512).map(|i| OmenaQueryStyleSourceInputV0 {
        style_path: format!("/app/unrelated/{i}.module.css"),
        style_source: format!(".bad{i} {{ color:"),
    }));
    let mut workspace = OmenaSdkWorkspaceV0::open(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: "/app".into(),
        },
        inputs.clone(),
    )?;
    let (first, cold) = count(|| module(&workspace, "runtime"));
    assert_eq!(first?["ready"], false);
    assert_eq!(cold.parse_invocation_count, 1);
    let stale = workspace.clone();
    inputs.push(base);
    workspace.replace_style_sources(inputs.clone())?;
    let (second, changed) = count(|| module(&workspace, "runtime"));
    let second = second?;
    assert_eq!(second["ready"], true);
    assert_eq!(changed.parse_invocation_count, 1);
    assert_eq!(second["composesEdges"][0]["moduleId"], BASE);
    assert_eq!(module(&stale, "runtime")?["ready"], false);
    let mut clean = module(&open(BODY)?, "runtime")?;
    clean["snapshotId"] = second["snapshotId"].clone();
    assert_eq!(clean, second);
    let emitted = build_module(&workspace, true)?;
    let direct = build_module(&open(BODY)?, true)?;
    assert_eq!(emitted["summary"], direct["summary"]);
    assert!(
        emitted["summary"]["outputCss"]
            .as_str()
            .is_some_and(|text| text.contains("red"))
    );
    inputs[1].style_source = ".another{color:purple}".into();
    workspace.replace_style_sources(inputs.clone())?;
    let (independent, warm) = count(|| module(&workspace, "runtime"));
    assert_eq!(warm.parse_invocation_count, 0);
    assert_eq!(independent?["classExports"], second["classExports"]);
    inputs.pop();
    workspace.replace_style_sources(inputs)?;
    assert_eq!(module(&workspace, "runtime")?["ready"], false);
    Ok(())
}

#[test]
fn graph_uses_selected_composes_target_and_immutable_snapshot() -> Result<(), OmenaError> {
    let shadow = "/app/shadow/base.module.css";
    let mut w = open(BODY)?;
    let with_shadow = |body: &str| {
        let mut inputs = sources(body);
        inputs.push(OmenaQueryStyleSourceInputV0 {
            style_path: shadow.into(),
            style_source: ".base {color:blue}".into(),
        });
        inputs
    };
    w.replace_style_sources(with_shadow(BODY))?;
    let owners = |w: &OmenaSdkWorkspaceV0, path: &str| -> Result<Value, OmenaError> {
        Ok(read(
            w,
            "semanticGraphOwnership",
            json!({"stylePath":path,"className":"base"}),
        )?["composingClasses"]
            .clone())
    };
    let (initial, cold) = count(|| owners(&w, BASE));
    assert_eq!(initial?, json!([[BUTTON, "button"]]));
    assert_eq!(cold.parse_invocation_count, 3);
    let (other, warm) = count(|| owners(&w, shadow));
    assert_eq!(other?, json!([]));
    assert_eq!(warm.parse_invocation_count, 0);
    let old = w.clone();
    w.replace_style_sources(with_shadow(&BODY.replace("./base", "./shadow/base")))?;
    assert_eq!(owners(&w, BASE)?, json!([]));
    assert_eq!(owners(&w, shadow)?, json!([[BUTTON, "button"]]));
    assert_eq!(owners(&old, BASE)?, json!([[BUTTON, "button"]]));
    Ok(())
}

#[test]
fn semantic_reference_offsets_are_bytes_of_the_bound_source() -> Result<(), OmenaError> {
    let w = open(BODY)?;
    let text =
        "import styles from './button.module.css';\r\n/* 버튼 💡 */ console.log(styles.button);";
    let source = crate::OmenaQuerySourceDocumentInputV0 {
        source_path: "/app/index.ts".into(),
        source_source: text.into(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    };
    let inputs = w.resident_style_inputs();
    let docs = inputs
        .iter()
        .map(|s| w.document(&s.style_path, &s.style_source))
        .collect::<Vec<_>>();
    let (graph, references, _) = crate::style::workspace_graph_from_documents(
        9,
        &docs,
        inputs,
        &[source],
        &[],
        w.resolution_inputs(),
        None,
    );
    assert_eq!(references.len(), 2);
    assert_eq!(references[0].uri, BUTTON);
    assert_eq!(references[1].uri, "/app/index.ts");
    let ids = graph.query_class_references_for_rename(&crate::fixture_module_id(BUTTON), "button");
    assert_eq!(ids.len(), 1);
    let omena_semantic::SemanticNodeV0::SourceClassSite {
        start_byte,
        end_byte,
        ..
    } = graph
        .node(ids[0])
        .map_err(|_| module_inputs::invalid("missing source site"))?
    else {
        return Err(module_inputs::invalid("expected a source reference"));
    };
    assert_eq!(&text[*start_byte..*end_byte], "button");
    assert_eq!(Some(*start_byte), text.rfind("button"));
    Ok(())
}

#[test]
fn composed_class_rename_edits_only_bound_sites_and_never_creates_a_use() -> Result<(), OmenaError>
{
    let w = open(".button{composes:base global(base) base from './base.module.css'}")?;
    let plan = read(
        &w,
        "renamePlan",
        json!({"stylePath":BASE,"className":"base","newName":"other"}),
    )?;
    assert_eq!(plan["editCount"], 3, "{plan}");
    let ownership = read(
        &w,
        "semanticGraphOwnership",
        json!({"stylePath":BASE,"className":"base"}),
    )?;
    assert_eq!(ownership["directSourceReferenceCount"], 0);
    assert_eq!(ownership["reachableViaGraph"], false);
    let positions = plan["edits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["uri"] == BUTTON)
        .map(|e| e["range"]["start"]["character"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        positions,
        json!([17, 35]).as_array().cloned().unwrap_or_default()
    );
    let w = open(r".a{}.\61 {}.b{}.c{}")?;
    for (key, name) in [("a", "new"), ("b", "c")] {
        let blocked = read(
            &w,
            "renamePlan",
            json!({"stylePath":BUTTON,"className":key,"newName":name}),
        )?;
        assert_eq!(blocked["editCount"], 0, "{blocked}");
    }
    Ok(())
}

#[test]
fn file_uri_composition_and_named_rename_preserve_imported_local_binding() {
    let mut styles = sources(BODY);
    for s in &mut styles {
        s.style_path = format!("file://{}", s.style_path);
    }
    let path = styles[1].style_path.as_str();
    let plan = |source: &str, new_name: &str| {
        crate::summarize_omena_query_rename_plan_for_workspace_class(
            "base",
            new_name,
            Some(path),
            &styles,
            &[crate::OmenaQuerySourceDocumentInputV0 {
                source_path: "file:///app/view.ts".into(),
                source_source: source.into(),
                source_syntax_index: None,
                has_unresolved_style_import: false,
            }],
            &[],
        )
    };
    let named = "import { base } from './base.module.css'; console.log(base); cx('base')";
    let res = plan(named, "primary");
    assert_eq!(res.edit_count, 3, "{res:?}");
    assert!(
        res.edits
            .iter()
            .any(|e| e.uri.ends_with("view.ts") && e.new_text == "primary as base")
    );
    let direct = "import s from './base.module.css'; console.log(s.base)";
    for name in ["btn-primary", "class", "a } .evil", "..name"] {
        assert_eq!(plan(direct, name).edit_count, 0);
        assert_eq!(plan(named, name).edit_count, 0);
    }
    let shorthand = plan(
        "import s from './base.module.css'; const {base}=s; console.log(base)",
        "btn-primary",
    );
    assert!(
        shorthand
            .edits
            .iter()
            .any(|e| e.new_text == "\"btn-primary\": base"),
        "{shorthand:?}"
    );
}
