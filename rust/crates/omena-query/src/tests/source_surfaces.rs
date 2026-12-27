use crate::{
    OmenaQuerySourceImportedStyleBindingV0, OmenaQuerySourceMissingSelectorDiagnosticCandidateV0,
    OmenaQuerySourceSelectorCandidateV0, OmenaQuerySourceSelectorReferenceEditTargetV0,
    OmenaQuerySourceSelectorReferenceFactV0, OmenaQuerySourceSelectorReferenceMatchKindV0,
    OmenaQuerySourceSyntaxIndexV0, OmenaQuerySourceTypeFactProviderUnavailableFactV0,
    OmenaQueryStyleModuleDiskCandidateIdentityV0, OmenaQueryStyleResolutionInputsV0,
    OmenaQueryStyleSelectorDefinitionV0, OmenaQueryStyleSourceInputV0,
    OmenaQueryTsconfigPathMappingV0, ParserByteSpanV0, ParserPositionV0, ParserRangeV0,
    canonicalize_omena_query_source_selector_references, is_omena_query_sass_symbol_candidate_kind,
    is_omena_query_sass_symbol_reference_kind, omena_query_sass_symbol_kind_from_candidate_kind,
    omena_query_sass_symbol_target_matches, resolve_omena_query_sass_forward_sources,
    resolve_omena_query_sass_module_use_sources_for_candidate,
    resolve_omena_query_sass_symbol_declarations, resolve_omena_query_selector_rename_edits,
    resolve_omena_query_source_candidate_selector_names,
    resolve_omena_query_source_precision_for_source,
    resolve_omena_query_source_provider_candidates,
    resolve_omena_query_style_selector_definitions_for_source_candidate,
    resolve_omena_query_style_uri_for_specifier, summarize_omena_query_sass_module_sources,
    summarize_omena_query_source_diagnostics_for_file,
    summarize_omena_query_source_diagnostics_for_workspace_file,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_context_depth,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index,
    summarize_omena_query_source_import_declarations, summarize_omena_query_source_syntax_index,
    summarize_omena_query_style_hover_candidates,
};

#[test]
fn source_candidate_matching_normalizes_percent_encoded_file_uris() {
    let source_range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 0,
            character: 0,
        },
        end: ParserPositionV0 {
            line: 0,
            character: 4,
        },
    };
    let definition_range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 1,
            character: 1,
        },
        end: ParserPositionV0 {
            line: 1,
            character: 5,
        },
    };
    let candidate = OmenaQuerySourceSelectorCandidateV0 {
        kind: "sourceSelectorPrefixReference",
        name: "btn-".to_string(),
        range: source_range,
        source: "omenaQuerySourceSyntaxIndex",
        target_style_uri: Some(
            "file:///workspace/app/%28marketing%29/Button.module.scss".to_string(),
        ),
    };
    let definitions = vec![OmenaQueryStyleSelectorDefinitionV0 {
        uri: "file:///workspace/app/(marketing)/Button.module.scss".to_string(),
        name: "btn-primary".to_string(),
        range: definition_range,
    }];

    assert_eq!(
        resolve_omena_query_source_candidate_selector_names(
            &candidate,
            definitions.as_slice(),
            None,
        ),
        vec!["btn-primary".to_string()]
    );
}

#[test]
fn source_syntax_index_adapter_is_query_owned_without_changing_product() {
    let style_uri = resolve_omena_query_style_uri_for_specifier(
        "file:///workspace/src/Button.tsx",
        Some("file:///workspace"),
        "./Button.module.scss",
    );
    assert_eq!(
        style_uri.as_deref(),
        Some("file:///workspace/src/Button.module.scss")
    );
    let style_uri = style_uri.unwrap_or_default();
    assert_eq!(style_uri, "file:///workspace/src/Button.module.scss");

    let import_summary = summarize_omena_query_source_import_declarations(
        "import styles from './Button.module.scss';",
    );
    assert_eq!(import_summary.import_count, 1);
    assert_eq!(import_summary.imports[0].binding, "styles");

    let source = "import styles from './Button.module.scss';\nconst el = styles.root;\n";
    let mut index = summarize_omena_query_source_syntax_index(
        source,
        vec![import_summary.imports[0].style_resolution(style_uri.as_str())],
    );
    assert_eq!(index.product, "omena-bridge.source-syntax-index");
    assert_eq!(index.selector_references.len(), 1);
    let reference = &index.selector_references[0];
    assert_eq!(
        &source[reference.byte_span.start..reference.byte_span.end],
        "root"
    );

    canonicalize_omena_query_source_selector_references(&mut index.selector_references);
    assert_eq!(index.selector_references.len(), 1);
}

#[test]
fn source_diagnostics_for_file_are_query_owned() {
    let diagnostics = summarize_omena_query_source_diagnostics_for_file(
        "file:///workspace/src/App.tsx",
        &[OmenaQuerySourceMissingSelectorDiagnosticCandidateV0 {
            target_style_uri: "file:///workspace/src/App.module.scss".to_string(),
            target_style_source: ".root {\n}\n".to_string(),
            selector_name: "missing".to_string(),
            source_reference_range: ParserRangeV0 {
                start: ParserPositionV0 {
                    line: 2,
                    character: 18,
                },
                end: ParserPositionV0 {
                    line: 2,
                    character: 25,
                },
            },
        }],
    );

    assert_eq!(diagnostics.product, "omena-query.diagnostics-for-file");
    assert_eq!(diagnostics.file_kind, "source");
    assert_eq!(diagnostics.diagnostic_count, 1);
    assert_eq!(diagnostics.diagnostics[0].code, "missingSelector");
    assert_eq!(
        diagnostics.diagnostics[0].provenance.as_slice(),
        [
            "omena-query.source-syntax-index",
            "omena-query.style-selector-definitions",
            "omena-query-checker-orchestrator.product-diagnostic-gate",
            "omena-checker.rule-registry",
        ]
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"crossLanguageDiagnostics")
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"checkerProductDiagnosticGate")
    );
}

#[test]
fn source_diagnostics_for_workspace_file_are_query_owned() -> Result<(), String> {
    let source = r#"import bind from "classnames/bind";
import styles from "./App.module.scss";
import missing from "./Missing.module.scss";
const cx = bind.bind(styles);
const variant = Math.random() > 0.5 ? "chip" : "ghost";
const dynamicPrefix = "lost-" + suffix;
export function App({ suffix }) {
  return <div className={cx("ghost", variant, dynamicPrefix, `empty-${suffix}`)} data-x={styles.ghost} />;
}"#;
    let diagnostics = summarize_omena_query_source_diagnostics_for_workspace_file(
        "/workspace/src/App.tsx",
        source,
        &[OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/App.module.scss".to_string(),
            style_source: ".root {}\n.chip {}\n".to_string(),
        }],
        &[],
    );

    let codes = diagnostics
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect::<Vec<_>>();
    assert_eq!(diagnostics.product, "omena-query.diagnostics-for-file");
    assert_eq!(diagnostics.file_kind, "source");
    assert!(codes.contains(&"missing-module"));
    assert!(codes.contains(&"missingStaticClass"));
    assert!(codes.contains(&"missingResolvedClassValues"));
    assert!(codes.contains(&"missingResolvedClassDomain"));
    assert!(codes.contains(&"missingTemplatePrefix"));
    let checker_product_diagnostic_provenance = [
        "omena-query.source-syntax-index",
        "omena-query.style-selector-definitions",
        "omena-query-checker-orchestrator.product-diagnostic-gate",
        "omena-checker.rule-registry",
    ];
    for code in ["missingStaticClass", "missingTemplatePrefix"] {
        let diagnostic = diagnostics
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == code)
            .ok_or_else(|| format!("expected source selector diagnostic for {code}"))?;
        assert_eq!(
            diagnostic.provenance.as_slice(),
            checker_product_diagnostic_provenance.as_slice()
        );
        let precision = diagnostic
            .precision
            .as_ref()
            .ok_or_else(|| format!("{code} must carry source diagnostic precision"))?;
        assert_eq!(precision.product, "omena-query.analysis-precision");
        assert_eq!(
            precision.axes.value_domain(),
            crate::ValueDomainPrecisionV1::ClassValueResolution,
        );
        assert_eq!(
            precision.axes.revision(),
            crate::RevisionIdentityV1::QuerySourceDiagnosticsInput,
        );
    }
    let missing_module = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "missing-module")
        .ok_or_else(|| "expected missing-module diagnostic".to_string())?;
    assert_eq!(
        missing_module.provenance.as_slice(),
        [
            "omena-query.source-import-declarations",
            "omena-resolver.style-module-resolution",
            "omena-query-checker-orchestrator.product-diagnostic-gate",
            "omena-checker.rule-registry",
        ]
        .as_slice()
    );
    assert_eq!(
        missing_module.range,
        ParserRangeV0 {
            start: ParserPositionV0 {
                line: 2,
                character: 21,
            },
            end: ParserPositionV0 {
                line: 2,
                character: 42,
            },
        },
        "missing-module range must select the module specifier without quote delimiters"
    );
    let missing_module_precision = missing_module
        .precision
        .as_ref()
        .ok_or_else(|| "missing-module must carry precision".to_string())?;
    assert_eq!(
        missing_module_precision.axes.provider_completeness(),
        crate::ProviderCompletenessV1::Unresolved
    );
    assert_eq!(
        missing_module_precision.axes.world_assumption(),
        crate::WorldAssumptionV1::Open
    );
    assert_eq!(
        omena_query_core::fact_precision_from_analysis_precision(missing_module_precision),
        crate::FactPrecision::Unknown
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"sourceResolvedClassDiagnostics")
    );
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"checkerProductDiagnosticGate")
    );
    Ok(())
}

#[test]
fn source_precision_without_a_real_flow_capture_closes_the_precision_floor() {
    let reference = resolve_omena_query_source_precision_for_source(
        "/workspace/NoCapture.tsx",
        "export const unrelated = 'value';",
        Some("tsx"),
        "styles",
        0,
    );
    assert_eq!(reference.top_cause, Some("noFlowCapture"));
    assert_eq!(
        reference.precision.axes.provider_completeness(),
        crate::ProviderCompletenessV1::Unresolved
    );
    assert_eq!(
        reference.precision.axes.world_assumption(),
        crate::WorldAssumptionV1::Open
    );
    let effective = omena_query_core::fact_precision_from_analysis_precision(&reference.precision);
    assert_eq!(effective, crate::FactPrecision::Unknown);
    assert!(!effective.satisfies(crate::FactPrecision::Conservative));
}

#[test]
fn workspace_source_diagnostics_resolve_aliases_and_preserve_missing_targets() {
    let source_path = "/workspace/src/App.tsx";
    let style_path = "/workspace/src/styles/App.module.scss";
    let source = r#"import styles from "@styles/App.module.scss";
import missing from "@styles/Missing.module.scss";
export const app = <div className={styles.ghost} />;"#;
    let style_sources = [OmenaQueryStyleSourceInputV0 {
        style_path: style_path.to_string(),
        style_source: ".root {}\n".to_string(),
    }];
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0 {
        tsconfig_path_mappings: vec![OmenaQueryTsconfigPathMappingV0 {
            base_path: "/workspace".to_string(),
            pattern: "@styles/*".to_string(),
            target_patterns: vec!["src/styles/*".to_string()],
        }],
        disk_style_path_identities: vec![OmenaQueryStyleModuleDiskCandidateIdentityV0 {
            style_path: style_path.to_string(),
            canonical_style_path: None,
            metadata_identity: "fixture|app-module".to_string(),
        }],
        ..OmenaQueryStyleResolutionInputsV0::default()
    };

    let summary =
        summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
            source_path,
            source,
            &style_sources,
            &[],
            &resolution_inputs,
        );
    let missing_modules = summary
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missing-module")
        .collect::<Vec<_>>();

    assert_eq!(missing_modules.len(), 1, "{summary:?}");
    assert!(missing_modules[0].message.contains("Missing.module.scss"));
    assert!(
        missing_modules[0]
            .message
            .contains("The file does not exist.")
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "missingStaticClass"),
        "the resolved alias binding must feed selector diagnostics: {summary:?}"
    );
}

#[test]
fn workspace_source_diagnostics_do_not_claim_nonexistence_without_disk_evidence()
-> Result<(), &'static str> {
    let summary =
        summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
            "/workspace/src/App.tsx",
            r#"import missing from "@styles/Missing.module.scss";"#,
            &[],
            &[],
            &OmenaQueryStyleResolutionInputsV0 {
                tsconfig_path_mappings: vec![OmenaQueryTsconfigPathMappingV0 {
                    base_path: "/workspace".to_string(),
                    pattern: "@styles/*".to_string(),
                    target_patterns: vec!["src/styles/*".to_string()],
                }],
                ..OmenaQueryStyleResolutionInputsV0::default()
            },
        );
    let diagnostic = summary
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "missing-module")
        .ok_or("the unresolved module must remain diagnostic")?;

    assert!(diagnostic.message.contains("provided workspace inputs"));
    assert!(!diagnostic.message.contains("does not exist"));
    Ok(())
}

#[test]
fn legacy_workspace_source_diagnostics_delegate_neutrally_for_relative_imports() {
    let source_path = "/workspace/src/App.tsx";
    let source = r#"import styles from "./App.module.scss";
export const app = <div className={styles.ghost} />;"#;
    let style_sources = [OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.scss".to_string(),
        style_source: ".root {}\n".to_string(),
    }];

    let legacy = summarize_omena_query_source_diagnostics_for_workspace_file(
        source_path,
        source,
        &style_sources,
        &[],
    );
    let explicit =
        summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
            source_path,
            source,
            &style_sources,
            &[],
            &OmenaQueryStyleResolutionInputsV0::default(),
        );

    assert_eq!(legacy, explicit);
}

#[test]
fn source_diagnostics_missing_static_class_carries_query_owned_suggestion() -> Result<(), String> {
    let diagnostics = summarize_omena_query_source_diagnostics_for_workspace_file(
        "/workspace/src/App.tsx",
        r#"import styles from "./App.module.scss";
const value = styles.unknonw;
"#,
        &[OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/App.module.scss".to_string(),
            style_source: ".unknown {}\n".to_string(),
        }],
        &[],
    );

    let diagnostic = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "missingStaticClass")
        .ok_or_else(|| {
            format!(
                "the typo must be reported as a Rust-owned source diagnostic: {:?}",
                diagnostics.diagnostics
            )
        })?;
    assert_eq!(diagnostic.suggestion.as_deref(), Some("unknown"));
    assert!(
        diagnostic.message.contains("Did you mean 'unknown'?"),
        "query-owned message should carry the replacement hint: {}",
        diagnostic.message
    );
    let json = serde_json::to_value(diagnostic)
        .map_err(|error| format!("source diagnostic serializes: {error}"))?;
    assert_eq!(json["suggestion"], "unknown");
    Ok(())
}

#[test]
fn source_diagnostics_consume_precomputed_source_syntax_index() {
    let source_path = "/workspace/src/App.tsx";
    let source = "const view = styles.ghost;";
    assert!(source.contains("ghost"), "fixture should contain selector");
    let selector_start = source.find("ghost").unwrap_or_default();
    let style_uri = "/workspace/src/App.module.scss";
    let diagnostics =
        summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index(
            source_path,
            source,
            &OmenaQuerySourceSyntaxIndexV0 {
                schema_version: "0",
                module_accesses: Vec::new(),
                module_reads: None,
                product: "omena-bridge.source-syntax-index",
                imported_style_bindings: vec![OmenaQuerySourceImportedStyleBindingV0 {
                    binding: "styles".to_string(),
                    style_uri: style_uri.to_string(),
                }],
                class_string_literals: Vec::new(),
                style_property_accesses: Vec::new(),
                inline_style_declarations: Vec::new(),
                selector_references: vec![OmenaQuerySourceSelectorReferenceFactV0 {
                    syntax: Default::default(),
                    byte_span: ParserByteSpanV0 {
                        start: selector_start,
                        end: selector_start + "ghost".len(),
                    },
                    selector_name: Some("ghost".to_string()),
                    match_kind: OmenaQuerySourceSelectorReferenceMatchKindV0::Exact,
                    target_style_uri: Some(style_uri.to_string()),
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
            },
            &[OmenaQueryStyleSourceInputV0 {
                style_path: style_uri.to_string(),
                style_source: ".root {}".to_string(),
            }],
        );

    assert_eq!(diagnostics.product, "omena-query.diagnostics-for-file");
    assert!(
        diagnostics
            .ready_surfaces
            .contains(&"sourceIndexedSyntaxDiagnostics")
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "missingStaticClass"),
        "precomputed source syntax index should drive source diagnostics without reparsing imports: {:?}",
        diagnostics.diagnostics
    );
    assert!(
        diagnostics
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "missing-module"),
        "the precomputed-index path should not synthesize import-resolution diagnostics"
    );
}

#[test]
fn source_diagnostics_surface_variant_recipe_option_universe() {
    let diagnostics = summarize_omena_query_source_diagnostics_for_workspace_file(
        "/workspace/src/App.tsx",
        r#"import { cva } from "class-variance-authority";
const button = cva("btn", {
  variants: {
    intent: {
      primary: "btn-primary",
      secondary: "btn-secondary",
    },
  },
});
button({ intent: "primary" });
button({ intent: "ghost" });
"#,
        &[],
        &[],
    );

    let missing_options = diagnostics
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "missingClassValueOption")
        .collect::<Vec<_>>();
    assert_eq!(missing_options.len(), 1, "{diagnostics:?}");
    assert!(
        missing_options[0]
            .message
            .contains("Class value option 'ghost' is not defined for button.intent")
    );
    assert_eq!(
        missing_options[0].provenance,
        vec![
            "omena-bridge.class-value-universe-provider",
            "omena-query.source-domain-class-references"
        ]
    );
}

#[test]
fn source_diagnostics_tag_tsgo_unavailable_type_fact_as_unknown_precision()
-> Result<(), Box<dyn std::error::Error>> {
    let source_path = "/workspace/src/App.tsx";
    let source = "const className = cx(size);";
    let size_start = source.find("size").unwrap_or_default();
    let style_uri = "/workspace/src/App.module.scss";
    let diagnostics =
        summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index(
            source_path,
            source,
            &OmenaQuerySourceSyntaxIndexV0 {
                schema_version: "0",
                module_accesses: Vec::new(),
                module_reads: None,
                product: "omena-bridge.source-syntax-index",
                imported_style_bindings: vec![OmenaQuerySourceImportedStyleBindingV0 {
                    binding: "styles".to_string(),
                    style_uri: style_uri.to_string(),
                }],
                class_string_literals: Vec::new(),
                style_property_accesses: Vec::new(),
                inline_style_declarations: Vec::new(),
                selector_references: Vec::new(),
                type_fact_targets: Vec::new(),
                type_fact_target_skipped: Vec::new(),
                type_fact_target_skipped_count: 0,
                type_fact_provider_unavailable: vec![
                    OmenaQuerySourceTypeFactProviderUnavailableFactV0 {
                        byte_span: ParserByteSpanV0 {
                            start: size_start,
                            end: size_start + "size".len(),
                        },
                        expression_id: "expr-size".to_string(),
                        target_style_uri: Some(style_uri.to_string()),
                        provider_id: "tsgo",
                        reason: "unresolvable",
                    },
                ],
                class_value_universes: Vec::new(),
                domain_class_references: Vec::new(),
                source_elements: Vec::new(),
                element_parent_edges: Vec::new(),
            },
            &[OmenaQueryStyleSourceInputV0 {
                style_path: style_uri.to_string(),
                style_source: ".small {}".to_string(),
            }],
        );

    let diagnostic = diagnostics
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "unknownClassValueDomain")
        .ok_or_else(|| {
            std::io::Error::other(
                "tsgo-unavailable fact must produce an unknown precision diagnostic",
            )
        })?;
    let precision = diagnostic
        .precision
        .as_ref()
        .ok_or_else(|| std::io::Error::other("unknown provider diagnostic must carry precision"))?;
    assert_eq!(
        precision.axes.value_domain(),
        crate::ValueDomainPrecisionV1::Unknown,
    );
    assert_eq!(
        precision.axes.flow(),
        crate::FlowPrecisionV1::TypeOracleProviderUnavailable,
    );
    assert!(
        diagnostic
            .provenance
            .contains(&"tsgo-provider.unavailable->unknown-precision")
    );
    assert!(
        !diagnostic.message.contains("small"),
        "provider-unavailable diagnostic must not guess a concrete selector"
    );
    assert!(diagnostic.create_selector.is_none());
    // The open-string arm is a property of the CODE, so it carries the one
    // action that lifts it and stays at hint severity.
    assert_eq!(diagnostic.severity, "hint");
    assert!(
        diagnostic
            .suggestion
            .as_deref()
            .is_some_and(|suggestion| suggestion.contains("string-literal union")),
        "the open-type disclosure must carry the narrowing action"
    );
    Ok(())
}

#[test]
fn source_provider_candidate_resolution_is_query_owned() {
    let source_range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 0,
            character: 0,
        },
        end: ParserPositionV0 {
            line: 0,
            character: 4,
        },
    };
    let definition_range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 1,
            character: 1,
        },
        end: ParserPositionV0 {
            line: 1,
            character: 5,
        },
    };

    let resolution = resolve_omena_query_source_provider_candidates(
        vec![
            OmenaQuerySourceSelectorCandidateV0 {
                kind: "sourceSelectorReference",
                name: "root".to_string(),
                range: source_range,
                source: "omenaQuerySourceSyntaxIndex",
                target_style_uri: Some("file:///workspace/src/App.module.scss".to_string()),
            },
            OmenaQuerySourceSelectorCandidateV0 {
                kind: "sourceSelectorPrefixReference",
                name: "btn-".to_string(),
                range: source_range,
                source: "omenaQuerySourceSyntaxIndex",
                target_style_uri: Some("file:///workspace/src/App.module.scss".to_string()),
            },
            OmenaQuerySourceSelectorCandidateV0 {
                kind: "sourceSelectorReference",
                name: "ghost".to_string(),
                range: source_range,
                source: "omenaQuerySourceSyntaxIndex",
                target_style_uri: Some("file:///workspace/src/Other.module.scss".to_string()),
            },
        ],
        &[
            OmenaQueryStyleSelectorDefinitionV0 {
                uri: "file:///workspace/src/App.module.scss".to_string(),
                name: "root".to_string(),
                range: definition_range,
            },
            OmenaQueryStyleSelectorDefinitionV0 {
                uri: "file:///workspace/src/App.module.scss".to_string(),
                name: "btn-primary".to_string(),
                range: definition_range,
            },
        ],
    );

    assert_eq!(
        resolution
            .matched
            .iter()
            .map(|candidate| candidate.name.as_str())
            .collect::<Vec<_>>(),
        vec!["btn-", "root"]
    );
    assert_eq!(
        resolution
            .unresolved
            .iter()
            .map(|candidate| candidate.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ghost"]
    );

    let prefix_candidate = &resolution.matched[0];
    let definitions = vec![
        OmenaQueryStyleSelectorDefinitionV0 {
            uri: "file:///workspace/src/App.module.scss".to_string(),
            name: "root".to_string(),
            range: definition_range,
        },
        OmenaQueryStyleSelectorDefinitionV0 {
            uri: "file:///workspace/src/App.module.scss".to_string(),
            name: "btn-primary".to_string(),
            range: definition_range,
        },
    ];
    assert_eq!(
        resolve_omena_query_source_candidate_selector_names(
            prefix_candidate,
            definitions.as_slice(),
            None
        ),
        vec!["btn-primary".to_string()]
    );
    assert_eq!(
        resolve_omena_query_style_selector_definitions_for_source_candidate(
            prefix_candidate,
            definitions.as_slice(),
        )
        .into_iter()
        .map(|definition| definition.name)
        .collect::<Vec<_>>(),
        vec!["btn-primary".to_string()]
    );
}

#[test]
fn selector_rename_edit_planning_is_query_owned() {
    let source_range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 3,
            character: 16,
        },
        end: ParserPositionV0 {
            line: 3,
            character: 20,
        },
    };
    let definition_range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 0,
            character: 1,
        },
        end: ParserPositionV0 {
            line: 0,
            character: 5,
        },
    };

    let edits = resolve_omena_query_selector_rename_edits(
        "root",
        ".shell",
        Some("file:///workspace/src/App.module.scss"),
        &[OmenaQueryStyleSelectorDefinitionV0 {
            uri: "file:///workspace/src/App.module.scss".to_string(),
            name: "root".to_string(),
            range: definition_range,
        }],
        &[OmenaQuerySourceSelectorReferenceEditTargetV0 {
            syntax: Default::default(),
            uri: "file:///workspace/src/App.tsx".to_string(),
            name: "root".to_string(),
            range: source_range,
            target_style_uri: Some("file:///workspace/src/App.module.scss".to_string()),
        }],
    );

    assert_eq!(
        edits
            .iter()
            .map(|edit| (edit.uri.as_str(), edit.new_text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("file:///workspace/src/App.module.scss", "shell"),
            ("file:///workspace/src/App.tsx", "shell"),
        ]
    );
}

#[test]
fn selector_rename_matches_escaped_identity_across_style_and_tsx() {
    let range = ParserRangeV0 {
        start: ParserPositionV0 {
            line: 1,
            character: 2,
        },
        end: ParserPositionV0 {
            line: 1,
            character: 9,
        },
    };
    let edits = resolve_omena_query_selector_rename_edits(
        r"\6d d\:flex",
        ".renamed",
        Some("file:///workspace/src/App.module.css"),
        &[OmenaQueryStyleSelectorDefinitionV0 {
            uri: "file:///workspace/src/App.module.css".to_string(),
            name: "md:flex".to_string(),
            range,
        }],
        &[OmenaQuerySourceSelectorReferenceEditTargetV0 {
            syntax: Default::default(),
            uri: "file:///workspace/src/App.tsx".to_string(),
            name: "md:flex".to_string(),
            range,
            target_style_uri: Some("file:///workspace/src/App.module.css".to_string()),
        }],
    );

    assert_eq!(
        edits
            .iter()
            .map(|edit| (edit.uri.as_str(), edit.new_text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("file:///workspace/src/App.module.css", "renamed"),
            ("file:///workspace/src/App.tsx", "renamed"),
        ]
    );
}

#[test]
fn sass_symbol_matching_is_query_owned() {
    let source = "$accent: red;\n.button { color: $accent; }\n";
    let Some(candidates) =
        summarize_omena_query_style_hover_candidates("Component.module.scss", source)
    else {
        return;
    };

    assert!(is_omena_query_sass_symbol_candidate_kind(
        "sassVariableDeclaration"
    ));
    assert!(is_omena_query_sass_symbol_reference_kind(
        "sassVariableReference"
    ));
    assert_eq!(
        omena_query_sass_symbol_kind_from_candidate_kind("sassVariableReference"),
        Some("variable")
    );
    assert!(omena_query_sass_symbol_target_matches(
        "sassVariableReference",
        "accent",
        None,
        "sassVariableDeclaration",
        "accent",
        None,
    ));

    let declarations = resolve_omena_query_sass_symbol_declarations(
        candidates.candidates.as_slice(),
        "variable",
        "accent",
    );
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].kind, "sassVariableDeclaration");
}

#[test]
fn sass_module_sources_are_query_owned() {
    let sources = summarize_omena_query_sass_module_sources(
        "Component.module.scss",
        r#"
@use "./tokens" as tokens;
@use "./reset" as *;
@use "sass:map";
@import "./legacy";
@forward "./theme";
@forward "sass:color";
"#,
    );
    assert!(sources.is_some());
    let Some(sources) = sources else {
        return;
    };

    assert_eq!(sources.product, "omena-query.sass-module-sources");
    assert!(sources.module_use_edges.iter().any(|edge| {
        edge.source == "./tokens"
            && edge.namespace.as_deref() == Some("tokens")
            && edge.namespace_kind == "alias"
    }));
    assert!(sources.module_use_edges.iter().any(|edge| {
        edge.source == "./reset" && edge.namespace.is_none() && edge.namespace_kind == "wildcard"
    }));
    assert!(sources.module_use_edges.iter().any(|edge| {
        edge.source == "./legacy" && edge.namespace.is_none() && edge.namespace_kind == "wildcard"
    }));
    assert_eq!(
        resolve_omena_query_sass_module_use_sources_for_candidate(&sources, None),
        vec!["./legacy".to_string(), "./reset".to_string()]
    );
    assert_eq!(
        resolve_omena_query_sass_module_use_sources_for_candidate(&sources, Some("tokens"),),
        vec!["./tokens".to_string()]
    );
    assert_eq!(
        resolve_omena_query_sass_forward_sources(&sources),
        vec!["./theme".to_string()]
    );
}

/// Non-tautological mechanism-depth test on the REAL default workspace product
/// path (`summarize_omena_query_source_diagnostics_for_workspace_file`, the
/// function the napi/wasm/CLI consumers forward to).
///
/// The fixture has two dynamic className template projections that interpolate
/// the same `variant` binding: `btn-${variant}` (whose `btn-` prefix matches the
/// indexed `btn-primary` / `btn-secondary` selectors) and `xyz-${variant}`
/// (whose `xyz-` prefix matches no indexed selector). Both call sites are
/// harvested from the syntax index inside the default path and flowed through the
/// real k-limited (k-CFA) M-tier gate.
///
/// At the context-insensitive baseline `k = 0` the two call sites share the
/// `variant` callee and collapse into one `<root>` context: their `btn-` and
/// `xyz-` prefixes join to the longest-common-prefix `""`, i.e. `Top`, which
/// projects across the whole selector universe and never raises
/// `noUnknownDynamicClass`. At the context-sensitive default `k` the call sites
/// stay separate, so the `xyz-` projection narrows to the empty selector set and
/// the harvested default path raises `noUnknownDynamicClass` at the `xyz-`
/// reference range.
///
/// The load-bearing assertion is the differential between the default
/// (context-sensitive) path and the `k = 0` baseline. If `analyze_k_limited_call_site_flows`
/// were replaced by a constant/identity (always k = 0 collapse, or never
/// joining), both runs would emit the same diagnostic set and the differential
/// would fail — so this is not a tautology.
#[test]
fn workspace_source_diagnostics_harvest_context_sensitive_m_tier_flow() {
    let source_path = "/workspace/src/Button.tsx";
    let source = r#"import styles from "./Button.module.scss";
export function Button({ variant }) {
  return (
    <div>
      <span className={`btn-${variant}`} />
      <span className={`xyz-${variant}`} />
    </div>
  );
}"#;
    let style_sources = [OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/Button.module.scss".to_string(),
        style_source: ".btn-primary {}\n.btn-secondary {}\n".to_string(),
    }];

    let context_sensitive = summarize_omena_query_source_diagnostics_for_workspace_file(
        source_path,
        source,
        &style_sources,
        &[],
    );
    let context_insensitive =
        summarize_omena_query_source_diagnostics_for_workspace_file_with_context_depth(
            source_path,
            source,
            &style_sources,
            &[],
            0,
        );

    assert_eq!(context_sensitive.file_kind, "source");

    // The harvested M-tier diagnostics carry the k-limited flow provenance, so
    // they are demonstrably the real mechanism, not a hardcoded source warning.
    let context_sensitive_m_tier = context_sensitive
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic
                .provenance
                .contains(&"omena-abstract-value.k-limited-call-site-flow")
        })
        .collect::<Vec<_>>();
    assert!(
        !context_sensitive_m_tier.is_empty(),
        "default workspace path must emit harvested k-CFA M-tier diagnostics without an external producer"
    );

    // Context-sensitive default k: the `xyz-` site separates and trips
    // noUnknownDynamicClass; the context-insensitive baseline joins it into Top
    // and never does.
    let unknown_class_present = |summary: &crate::OmenaQuerySourceDiagnosticsForFileV0| {
        summary
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "noUnknownDynamicClass")
    };
    assert!(
        unknown_class_present(&context_sensitive),
        "context-sensitive flow must raise noUnknownDynamicClass for the unmatched xyz- projection"
    );
    assert!(
        !unknown_class_present(&context_insensitive),
        "context-insensitive (k=0) collapse joins the prefixes to Top and must NOT raise noUnknownDynamicClass"
    );

    // The differential: the emitted diagnostic set must change with the
    // context-depth bound, not just metadata.
    let context_sensitive_codes = context_sensitive
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.range.start.line))
        .collect::<Vec<_>>();
    let context_insensitive_codes = context_insensitive
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.range.start.line))
        .collect::<Vec<_>>();
    assert_ne!(
        context_sensitive_codes, context_insensitive_codes,
        "k-limiting must change which workspace M-tier diagnostics are emitted"
    );
}

/// Over-correction guard for the M8 k-CFA M-tier FP cleanup (WP7-a).
///
/// `no-imprecise-value` must NOT fire on harvested affix templates: an
/// interpolation is inherently imprecise, so a hint per template is
/// information-free noise. This asserts the demotion is real while the
/// load-bearing `no-unknown-dynamic-class` true positive on the unmatched `xyz-`
/// projection is still preserved (so the demotion did not also silence the real
/// finding).
#[test]
fn workspace_source_diagnostics_suppress_imprecise_value_noise_on_harvested_templates() {
    let source_path = "/workspace/src/Button.tsx";
    let source = r#"import styles from "./Button.module.scss";
export function Button({ variant }) {
  return (
    <div>
      <span className={`btn-${variant}`} />
      <span className={`xyz-${variant}`} />
    </div>
  );
}"#;
    let style_sources = [OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/Button.module.scss".to_string(),
        style_source: ".btn-primary {}\n.btn-secondary {}\n".to_string(),
    }];

    let summary = summarize_omena_query_source_diagnostics_for_workspace_file(
        source_path,
        source,
        &style_sources,
        &[],
    );

    // FP #2 gone: no information-free `noImpreciseValue` hint on either template.
    assert!(
        summary
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "noImpreciseValue"),
        "harvested affix templates must not emit information-free noImpreciseValue hints, got {:?}",
        summary
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>()
    );

    // True positive preserved: the unmatched `xyz-` projection still flags
    // noUnknownDynamicClass at its own reference range, and the matched `btn-`
    // projection (line 4) stays clean.
    let unknown_class = summary
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "noUnknownDynamicClass")
        .collect::<Vec<_>>();
    assert_eq!(
        unknown_class.len(),
        1,
        "exactly the unmatched xyz- projection must flag noUnknownDynamicClass"
    );
    assert_eq!(
        unknown_class[0].range.start.line, 5,
        "noUnknownDynamicClass must anchor to the unmatched xyz- template, not the matched btn- one"
    );
}

/// Over-correction guard for the SOUND module-scoping half of WP7-a.
///
/// A `cx(`btn-${variant}`)` call is bound (via `classnames/bind`) to a SPECIFIC
/// imported CSS Module, so the harvested type-fact target carries that module's
/// resolved `target_style_uri`. `no-unknown-dynamic-class` must therefore be
/// evaluated against ONLY the bound module's selectors, not the union of every
/// imported module:
///
/// - bound to a module that HAS `btn-*` selectors -> provably non-empty -> clean;
/// - bound to a module that has NO `btn-*` selectors -> provably empty ->
///   `no-unknown-dynamic-class` STILL fires, even though a DIFFERENT imported
///   module happens to define `btn-*` (the union would have masked the bug).
#[test]
fn workspace_source_diagnostics_scope_unknown_dynamic_class_to_bound_module() {
    let style_sources = [
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/A.module.scss".to_string(),
            style_source: ".btn-primary {}\n.btn-secondary {}\n".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/src/B.module.scss".to_string(),
            style_source: ".card {}\n.panel {}\n".to_string(),
        },
    ];

    let unknown_class_count = |bind_target: &str| {
        let source = format!(
            r#"import bind from "classnames/bind";
import a from "./A.module.scss";
import b from "./B.module.scss";
const cx = bind.bind({bind_target});
export function App({{ variant }}) {{
  return <div className={{cx(`btn-${{variant}}`)}} />;
}}"#
        );
        summarize_omena_query_source_diagnostics_for_workspace_file(
            "/workspace/src/App.tsx",
            &source,
            &style_sources,
            &[],
        )
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "noUnknownDynamicClass")
        .count()
    };

    // Bound to module A, which HAS btn-* selectors: scoped intersection is
    // non-empty -> NO false positive.
    assert_eq!(
        unknown_class_count("a"),
        0,
        "btn- bound to a module that HAS btn-* selectors must not flag noUnknownDynamicClass"
    );

    // Bound to module B, which has NO btn-* selectors: scoped intersection is
    // provably empty -> the genuine bug STILL fires, even though module A (a
    // different import) defines btn-* (the union universe would have masked it).
    assert_eq!(
        unknown_class_count("b"),
        1,
        "btn- bound to a module with NO btn-* selectors must still flag noUnknownDynamicClass \
         (scoped to the bound module, not cross-matched against the union)"
    );
}

#[test]
fn workspace_source_diagnostics_report_unmatched_finite_template_arms() {
    let source_path = "/workspace/src/App.tsx";
    let source = r#"import bind from "classnames/bind";
import styles from "./App.module.scss";
const cx = bind.bind(styles);
export function App({ active }: { active: boolean }) {
  return <div className={cx(`theme-${active ? "a" : "legacy"}`)} />;
}"#;
    let style_sources = [OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/src/App.module.scss".to_string(),
        style_source: ".theme-legacy {}\n".to_string(),
    }];

    let summary = summarize_omena_query_source_diagnostics_for_workspace_file(
        source_path,
        source,
        &style_sources,
        &[],
    );
    let unknown_dynamic_classes = summary
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "noUnknownDynamicClass")
        .collect::<Vec<_>>();

    assert_eq!(
        unknown_dynamic_classes.len(),
        1,
        "the unmatched theme-a arm should produce exactly one dynamic-class diagnostic"
    );
    assert_eq!(unknown_dynamic_classes[0].range.start.line, 4);
}

#[test]
fn import_requests_keep_resource_diagnostics_distinct_from_selector_authority() {
    let source = r#"import map from "./button.module.css";
import sheet from "./button.module.css" with {type:"css"};
import raw from "./button.module.css?raw";
import ghost from "./ghost.module.css" with {type:"css"};
import {missing} from "./other.module.css";
const later=import("./also-missing.module.css",{with:{type:"text"}});
map.actual; map.wrong; sheet.notAClass; raw.notAClass;"#;
    let styles = [crate::OmenaQueryStyleSourceInputV0 {
        style_path: "/workspace/button.module.css".into(),
        style_source: ".actual {}".into(),
    }];
    let diagnostics = crate::summarize_omena_query_source_diagnostics_for_workspace_file(
        "/workspace/main.ts",
        source,
        &styles,
        &[],
    )
    .diagnostics;
    let locations = diagnostics
        .iter()
        .map(|d| (d.range.start.line, d.code))
        .collect::<Vec<_>>();
    assert_eq!(
        locations,
        [
            (3, "missing-module"),
            (4, "missing-module"),
            (5, "missing-module"),
            (6, "missingStaticClass")
        ],
        "{diagnostics:?}"
    );
    assert!(diagnostics[0].message.contains("ghost.module.css"));
    assert!(diagnostics[3].message.contains("wrong"));
}

#[test]
fn import_requests_scope_opaque_reads_and_record_original_named_exports() {
    use crate::OmenaQueryCssModuleExportUsageStatusV0 as Status;
    let styles = [
        "button", "other", "literal", "dynamic", "side", "types", "base",
    ]
    .map(|id| crate::OmenaQueryStyleSourceInputV0 {
        style_path: format!("/workspace/{id}.module.css"),
        style_source: if id == "literal" {
            ".actual {composes:actual from './base.module.css'} .extra{}".into()
        } else {
            ".actual{} .extra{}".into()
        },
    });
    let source = r#"import {actual as alias} from "./button.module.css";
import other from "./other.module.css";
import sheet from "./literal.module.css" with {type:"css"};
import type T from "./types.module.css";
const dynamic=import("./dynamic.module.css",{with:{...options}});
import "./side.module.css";
console.log(other.actual,alias);"#;
    let mut document = crate::OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/main.ts".into(),
        source_source: source.into(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    };
    for indexed in [false, true] {
        if indexed {
            let analysis = crate::analyze_omena_query_source_with_resolver(
                &document.source_path,
                source,
                None,
                |r| {
                    r.imports
                        .imports
                        .iter()
                        .map(|i| i.style_resolution("/workspace/other.module.css"))
                        .collect()
                },
            );
            document.source_syntax_index = Some(analysis.syntax.source_syntax_index);
        }
        let report = crate::summarize_omena_query_css_modules_export_usage(
            &styles,
            std::slice::from_ref(&document),
            &[],
            None,
        );
        for (i, style) in styles.iter().enumerate() {
            let status = |name: &str| {
                report
                    .exports
                    .iter()
                    .find(|e| e.style_path == style.style_path && e.export_name == name)
                    .map(|e| e.status)
            };
            if i < 2 {
                assert_eq!(status("actual"), Some(Status::Used), "{indexed} {style:?}");
                assert_eq!(status("extra"), Some(Status::Unused));
            } else if i == 5 {
                assert_eq!(status("actual"), Some(Status::Unused));
            } else {
                assert_eq!(
                    status("extra"),
                    Some(Status::Skipped),
                    "{indexed} {style:?}"
                );
            }
        }
    }
}

#[test]
fn module_public_names_resolve_reads_and_rename_separately_from_lexical_aliases() {
    use crate::OmenaQueryCssModuleExportUsageStatusV0 as Status;
    let path = "/workspace/button.module.css";
    let styles = [crate::OmenaQueryStyleSourceInputV0 {
        style_path: path.into(),
        style_source: ".button{color:blue}.other{color:black}.both{}:export{brand:red;both:teal}"
            .into(),
    }];
    for (import, read, used, missing) in [
        ("* as m", "m.default.button", true, None),
        ("* as m", "m.classExports.button", true, None),
        ("* as m", "m['default']?.['button']", true, None),
        ("* as m", "m.valueExports.brand", false, None),
        ("* as m", "m.brand", false, None),
        ("* as m", "m.classExports.both", false, None),
        ("* as m", "m.valueExports.both", false, None),
        ("* as m", "m.both", false, Some("missingModuleExport")),
        (
            "* as m",
            "m.valueExports.button",
            false,
            Some("missingModuleValue"),
        ),
        (
            "{classExports as s}",
            "s.ghost",
            false,
            Some("missingStaticClass"),
        ),
        ("{brand as tone}", "tone", false, None),
        ("{button as b}", "", false, None),
        ("{button as b}", "function f(b){return b}", false, None),
        ("{button as b}", "b", true, None),
        ("{default as s}", "s.button", true, None),
        (
            "* as m",
            "m.classExports.ghost",
            false,
            Some("missingStaticClass"),
        ),
        ("{button}", "type T=typeof button", false, None),
    ] {
        let source = format!("import {import} from './button.module.css'; {read}");
        let document = crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/app.ts".into(),
            source_source: source.clone(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        };
        let diagnostics = crate::summarize_omena_query_source_diagnostics_for_workspace_file(
            &document.source_path,
            &source,
            &styles,
            &[],
        );
        assert_eq!(
            diagnostics
                .diagnostics
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            missing.into_iter().collect::<Vec<_>>(),
            "{source}"
        );
        let usage = crate::summarize_omena_query_css_modules_export_usage(
            &styles,
            std::slice::from_ref(&document),
            &[],
            None,
        );
        for export in usage.exports.iter().filter(|e| e.export_name != "both") {
            assert_eq!(
                export.status,
                if used && export.export_name == "button" {
                    Status::Used
                } else {
                    Status::Unused
                },
                "{source} {export:?}"
            );
        }
    }
    let document=crate::OmenaQuerySourceDocumentInputV0{
        source_path:"/workspace/view.ts".into(),source_source:"import {button as b} from './button.module.css'; import * as m from './button.module.css'; console.log(b, m.default.button, m.classExports.button, m.valueExports.brand);".into(),source_syntax_index:None,has_unresolved_style_import:false};
    let docs = &[document];
    let refs = crate::summarize_omena_query_refs_for_workspace_class(
        "button",
        Some(path),
        false,
        &styles,
        docs,
        &[],
    );
    assert_eq!(refs.locations.len(), 4, "{refs:?}");
    let rename = crate::summarize_omena_query_rename_plan_for_workspace_class(
        "button",
        "action",
        Some(path),
        &styles,
        docs,
        &[],
    );
    assert_eq!(rename.edits.len(), 4, "{rename:?}");
    for edit in rename.edits.iter().filter(|edit| edit.uri.ends_with(".ts")) {
        assert_eq!(
            docs[0]
                .source_source
                .get(edit.range.start.character..edit.range.end.character),
            Some("button")
        );
    }
}

#[test]
fn class_table_read_sites_share_one_symbol_projection() -> Result<(), String> {
    use crate::OmenaQueryCssModuleExportUsageStatusV0 as Status;
    let path = "/workspace/button.module.css";
    let styles = [crate::OmenaQueryStyleSourceInputV0 {
        style_path: path.to_string(),
        style_source: ".button{color:red}.other{color:blue}".into(),
    }];
    for (clause, access) in [
        ("s", "const {button}=s; element.className=button"),
        ("{default as s}", "const {button:b}=s; element.className=b"),
        ("{classExports as s}", "const a=s; const b=a; b.button"),
        ("* as s", "const alias=s.default; alias.button"),
        ("* as s", "const {classExports:{button}}=s; button"),
        ("s", "const key='button' as const; const k=key; s[k]"),
        ("s", "let k='button';s[k]"),
        (
            "s",
            "const alias=s; function f(alias){return alias.other} alias.button",
        ),
    ] {
        let text = format!("import {clause} from './button.module.css'; {access}");
        let mut doc = crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/view.ts".into(),
            source_source: text.clone(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        };
        for indexed in [false, true] {
            if indexed {
                doc.source_syntax_index = Some(
                    crate::analyze_omena_query_source_with_resolver(
                        &doc.source_path,
                        &text,
                        None,
                        |r| {
                            r.style_imports()
                                .map(|i| i.style_resolution(path))
                                .collect()
                        },
                    )
                    .syntax
                    .source_syntax_index,
                );
            }
            let docs = std::slice::from_ref(&doc);
            let report =
                crate::summarize_omena_query_css_modules_export_usage(&styles, docs, &[], None);
            assert_eq!(report.exports.len(), 2);
            for e in report.exports {
                assert_eq!(
                    e.status,
                    if e.export_name == "button" {
                        Status::Used
                    } else {
                        Status::Unused
                    },
                    "{text}"
                );
            }
            let edits = crate::summarize_omena_query_rename_plan_for_workspace_class(
                "button",
                "action",
                Some(path),
                &styles,
                docs,
                &[],
            )
            .edits;
            if access.starts_with("let k=") {
                // The read is proven but the key is a mutable expression.
                // It cannot be edited like the constant-key case below.
                assert!(edits.is_empty(), "{text} {edits:?}");
                continue;
            }
            assert_eq!(edits.len(), 2, "{text} {edits:?}");
            let edit = edits
                .iter()
                .find(|e| e.uri == doc.source_path)
                .ok_or_else(|| format!("source edit missing for {text}"))?;
            let span = &text[edit.range.start.character..edit.range.end.character];
            let (old, new) = if text.contains("s[k]") {
                ("k", "\"action\"")
            } else if text.contains("{button}") {
                ("button", "action: button")
            } else {
                ("button", "action")
            };
            assert_eq!((span, edit.new_text.as_str()), (old, new), "{text}");
        }
    }
    for body in [
        "s[k]",
        "let k='button'; if(flag)k=unknown;s[k]",
        "send(s)",
        "const {...rest}=s; send(rest)",
    ] {
        let doc = crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/view.ts".into(),
            source_source: format!("import s from './button.module.css'; {body}"),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        };
        let report =
            crate::summarize_omena_query_css_modules_export_usage(&styles, &[doc], &[], None);
        assert!(
            report.exports.iter().all(|e| e.status == Status::Skipped),
            "{body} {report:?}"
        );
    }
    let escaped = [crate::OmenaQueryStyleSourceInputV0 {
        style_path: path.into(),
        style_source: r".b\75 tton {color:red}".into(),
    }];
    for (key, missing) in [("button", true), (r"b\\75 tton", false)] {
        let diagnostics = crate::summarize_omena_query_source_diagnostics_for_workspace_file(
            "/workspace/view.ts",
            &format!("import s from './button.module.css';s['{key}']"),
            &escaped,
            &[],
        );
        assert_eq!(
            diagnostics
                .diagnostics
                .iter()
                .any(|d| d.code == "missingStaticClass"),
            missing,
            "{key}"
        );
    }
    Ok(())
}

#[test]
fn class_table_escape_through_exported_patterns_is_per_symbol() {
    use crate::OmenaQueryCssModuleExportUsageStatusV0 as Status;
    let path = "/workspace/button.module.css";
    let styles = [crate::OmenaQueryStyleSourceInputV0 {
        style_path: path.into(),
        style_source: ".button{color:red}.other{color:blue}:export{brand:red}".into(),
    }];
    for (body, unused) in [
        ("export const {default: styles}=m", 0),
        ("export const {classExports: styles}=m", 0),
        ("export const {default: styles}=m; styles.button", 0),
        ("export const styles=m.default", 0),
        ("const {default: styles}=m;export {styles}", 0),
        ("export const {classExports:{button:styles}}=m", 1),
        ("export const {button:styles}=m", 1),
        ("export const {valueExports:styles}=m", 2),
        ("const {classExports:styles}=m;styles.button", 1),
    ] {
        let text = format!("import * as m from './button.module.css';{body}");
        let doc = crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/barrel.ts".into(),
            source_source: text.clone(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        };
        let report =
            crate::summarize_omena_query_css_modules_export_usage(&styles, &[doc], &[], None);
        assert_eq!(
            report
                .exports
                .iter()
                .filter(|e| e.status == Status::Unused)
                .count(),
            unused,
            "{body}"
        );
    }
}

#[test]
fn rename_respects_the_actual_key_range_and_leaves_computed_values_alone() -> Result<(), String> {
    let style = "/workspace/button.module.css";
    let styles = [crate::OmenaQueryStyleSourceInputV0 {
        style_path: style.into(),
        style_source: ".button{color:red}".into(),
    }];
    let source = "/workspace/app.ts";
    for (body, expected) in [
        ("s['button']", Some("s['control-primary']")),
        ("s[`button`]", Some("s[`control-primary`]")),
        (
            "const {'button': b} = s; use(b)",
            Some("const {'control-primary': b} = s; use(b)"),
        ),
        (
            "const {button} = s; use(button)",
            Some("const {\"control-primary\": button} = s; use(button)"),
        ),
        (
            "const k='button';use(k,s[k])",
            Some("const k='button';use(k,s[\"control-primary\"])"),
        ),
        ("s.button", None),
        ("s['button']; s.button", None),
        ("import {button as b} from './button.module.css'; b", None),
        (
            "import * as m from './button.module.css'; m['button']",
            None,
        ),
        (
            "import * as m from './button.module.css'; const k='button'; m[k]",
            None,
        ),
    ] {
        let prefix = "import s from './button.module.css'; ";
        let text = format!("{prefix}{body}");
        let doc = crate::OmenaQuerySourceDocumentInputV0 {
            source_path: source.into(),
            source_source: text.clone(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        };
        let plan = crate::summarize_omena_query_rename_plan_for_workspace_class(
            "button",
            "control-primary",
            Some(style),
            &styles,
            &[doc],
            &[],
        );
        if let Some(expected) = expected {
            assert_eq!(plan.edits.len(), 2, "{body} {plan:?}");
            let key = plan
                .edits
                .iter()
                .find(|e| e.uri == source)
                .ok_or("source edit")?;
            let mut output = text;
            output.replace_range(
                key.range.start.character..key.range.end.character,
                &key.new_text,
            );
            assert_eq!(output, format!("{prefix}{expected}"));
        } else {
            assert!(
                plan.edits.is_empty(),
                "invalid partial rename {body} {plan:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn rename_limits_follow_nonliteral_reads_without_inventing_references() {
    let a = "/workspace/a.module.css";
    let b = "/workspace/b.module.css";
    let styles = [a, b].map(|style| crate::OmenaQueryStyleSourceInputV0 {
        style_path: style.into(),
        style_source: ".btn-primary{color:red}.plain{color:blue}".into(),
    });
    for (expression, plain_blocked) in [
        ("cx(`btn-${variant}`)", false),
        ("styles[`btn-${variant}`]", true),
        ("styles[variant]", true),
        ("export const exposed = styles", true),
    ] {
        let doc = crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/app.tsx".into(),
            source_source: format!(
                "import styles from './a.module.css'; import bind from 'classnames/bind'; const cx = bind.bind(styles); declare const variant:string; styles.plain; {expression};"
            ),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        };
        let plan = |path, old, new| {
            crate::summarize_omena_query_rename_plan_for_workspace_class(
                old,
                new,
                Some(path),
                &styles,
                std::slice::from_ref(&doc),
                &[],
            )
        };
        assert_eq!(
            plan(a, "btn-primary", "action").edits.len(),
            0,
            "{expression}"
        );
        assert_eq!(plan(a, "plain", "btn-new").edits.len(), 0, "{expression}");
        assert_eq!(
            plan(b, "btn-primary", "action").edits.len(),
            1,
            "{expression}"
        );
        let direct = plan(a, "plain", "action");
        assert_eq!(
            direct.edits.len(),
            if plain_blocked { 0 } else { 2 },
            "{expression} {direct:?}"
        );
    }
    let values = crate::OmenaQuerySourceDocumentInputV0 {
        source_path: "/workspace/tokens.ts".into(),
        source_source:
            "import {valueExports as v} from './a.module.css'; declare const name: string; v[name];"
                .into(),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    };
    let plan = crate::summarize_omena_query_rename_plan_for_workspace_class(
        "btn-primary",
        "renamed",
        Some(a),
        &styles,
        &[values],
        &[],
    );
    assert_eq!(
        plan.edits.len(),
        1,
        "value namespace must not close class edits {plan:?}"
    );
}
