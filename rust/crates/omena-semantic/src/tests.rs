use super::{
    CssModulesComposesEdgeFactV0, CssModulesCrossFileStyleFactsV0, CssModulesIcssExportEdgeFactV0,
    CssModulesIcssImportEdgeFactV0, CssModulesValueDefinitionEdgeFactV0,
    CssModulesValueImportEdgeFactV0, DesignTokenWorkspaceDeclarationFactV0,
    LayerBindingResolutionV0, ParserByteSpanV0, ParserPositionV0, ParserRangeV0,
    SassModuleConfigurableNamesResolverV0, SassModuleForwardConfigurationRequestV0,
    SassModuleGraphConfigurationResolverV0, SassModuleGraphEdgeFactV0,
    SassModuleUseConfigurationRequestV0, SassModuleVisibleSymbolsResolverV0, SassSymbolKeyV0,
    StyleImportReachabilityEdgeFactV0, TheoryObservationHarnessInput,
    collect_visible_sass_symbol_keys, derive_sass_forward_effective_variable_overrides,
    derive_sass_forward_export_prefix_at_ordinal, derive_sass_module_configurable_variable_names,
    derive_sass_module_forward_variable_overrides_at_ordinal,
    derive_sass_module_rule_variable_overrides_at_ordinal,
    filter_sass_forward_configurable_variable_names, layer_ordinal_for_byte_span,
    parse_style_module, resolve_sass_module_effective_variable_overrides,
    sass_module_configuration_variables_are_valid, summarize_css_modules_cross_file_closure,
    summarize_css_modules_cross_file_resolution, summarize_lossless_cst_contract,
    summarize_omena_parser_contract_facts,
    summarize_omena_parser_style_semantic_boundary_from_source, summarize_parser_contract_facts,
    summarize_sass_module_configuration_signature, summarize_sass_module_graph_closure,
    summarize_sass_module_graph_resolution, summarize_sass_module_instance_identity_key,
    summarize_selector_identity_engine, summarize_semantic_promotion_evidence,
    summarize_semantic_promotion_evidence_with_source_input, summarize_source_input_evidence,
    summarize_style_import_reachability, summarize_style_layer_order_from_source,
    summarize_style_runtime_index_facts_from_source, summarize_style_semantic_boundary,
    summarize_style_semantic_facts, summarize_style_semantic_graph,
    summarize_style_semantic_graph_for_path_with_workspace_declarations,
    summarize_style_semantic_graph_from_source, summarize_style_semantic_soa_tables,
    summarize_theory_observation_contract, summarize_theory_observation_harness,
};
use crate::design_tokens::DesignTokenDeclarationCandidateV0;
use engine_input_producers::{
    ClassExpressionInputV2, EngineInputV2, PositionV2, RangeV2, SourceAnalysisInputV2,
    SourceDocumentV2, StringTypeFactsV2, StyleAnalysisInputV2, StyleDocumentV2, StyleSelectorV2,
    TypeFactEntryV2,
};
use omena_syntax::ident::{AuthoredPropertyTextV0, PropertyNameV0};
use std::collections::{BTreeMap, BTreeSet};

fn identity_test_span() -> ParserByteSpanV0 {
    ParserByteSpanV0 { start: 0, end: 1 }
}

fn identity_test_range() -> ParserRangeV0 {
    ParserRangeV0 {
        start: ParserPositionV0 {
            line: 0,
            character: 0,
        },
        end: ParserPositionV0 {
            line: 0,
            character: 1,
        },
    }
}

#[test]
fn design_token_ranked_reference_identity_uses_custom_property_keys() {
    let reference = |name: &str| super::DesignTokenRankedReferenceV0 {
        reference_name: AuthoredPropertyTextV0::new(name),
        reference_source_order: 0,
        winner_declaration_source_order: 0,
        winner_declaration_file_path: None,
        winner_declaration_range: None,
        winner_import_graph_distance: None,
        winner_import_graph_order: None,
        winner_declaration_layer_rank: 0,
        winner_scope_proximity_status: "sameScope",
        winner_importance_status: "unknown",
        winner_source_order_status: "sameFile",
        winner_layer_resolution_status: "unlayered",
        winner_declaration_layer_name: None,
        shadowed_declaration_source_orders: Vec::new(),
        candidate_declaration_count: 1,
        winner_context_kind: "root",
        cross_file_candidate_declaration_count: 0,
        cross_file_shadowed_declaration_count: 0,
    };

    assert_eq!(reference(r"--f\6f o"), reference("--foo"));
    assert_ne!(reference("--foo"), reference("--FOO"));
}

#[test]
fn design_token_workspace_declaration_identity_uses_custom_property_keys() {
    let declaration = |name: &str| DesignTokenWorkspaceDeclarationFactV0 {
        file_path: "tokens.css".to_string(),
        name: AuthoredPropertyTextV0::new(name),
        value: "red".to_string(),
        source_order: 0,
        import_graph_distance: None,
        import_graph_order: None,
        byte_span: identity_test_span(),
        range: identity_test_range(),
        selector_contexts: Vec::new(),
        condition_context: Vec::new(),
        layer_names: Vec::new(),
        under_media: false,
        under_supports: false,
        under_layer: false,
        property_key: AuthoredPropertyTextV0::new(name).to_custom_key(),
    };

    assert_eq!(declaration(r"--f\6f o"), declaration("--foo"));
    assert_ne!(declaration("--foo"), declaration("--FOO"));
}

#[test]
fn design_token_declaration_candidate_identity_uses_custom_property_keys() {
    let candidate = |name: &str| DesignTokenDeclarationCandidateV0 {
        name: AuthoredPropertyTextV0::new(name),
        value: "red".to_string(),
        source_order: 0,
        file_path: "tokens.css".to_string(),
        range: identity_test_range(),
        selector_contexts: Vec::new(),
        condition_context: Vec::new(),
        layer_names: Vec::new(),
        under_media: false,
        under_supports: false,
        under_layer: false,
        candidate_scope: "sameFile",
        import_graph_distance: None,
        import_graph_order: None,
    };

    assert_eq!(candidate(r"--f\6f o"), candidate("--foo"));
    assert_ne!(candidate("--foo"), candidate("--FOO"));
}

#[test]
fn semantic_parser_custom_property_facts_identity_uses_custom_property_keys() {
    let facts = |name: &str| super::ParserIndexCustomPropertyFactsV0 {
        decl_names: vec![AuthoredPropertyTextV0::new(name)],
        ref_names: vec![AuthoredPropertyTextV0::new(name)],
        ..super::ParserIndexCustomPropertyFactsV0::default()
    };

    assert_eq!(facts(r"--f\6f o"), facts("--foo"));
    assert_ne!(facts("--foo"), facts("--FOO"));
}

#[test]
fn semantic_parser_custom_property_decl_fact_identity_uses_sealed_keys() {
    let fact = |name: &str| super::ParserIndexCustomPropertyDeclFactV0 {
        name: AuthoredPropertyTextV0::new(name),
        value: "red".to_string(),
        source_order: 0,
        byte_span: identity_test_span(),
        range: identity_test_range(),
        selector_contexts: Vec::new(),
        condition_context: Vec::new(),
        layer_names: Vec::new(),
        under_media: false,
        under_supports: false,
        under_layer: false,
        property_key: AuthoredPropertyTextV0::new(name).to_custom_key(),
    };

    assert_eq!(fact(r"--f\6f o"), fact("--foo"));
    assert_eq!(
        fact(r"--f\6f o").cmp(&fact("--foo")),
        std::cmp::Ordering::Equal
    );
    assert_ne!(fact("--foo"), fact("--FOO"));
}

#[test]
fn semantic_parser_custom_property_ref_fact_identity_uses_sealed_keys() {
    let fact = |name: &str| super::ParserIndexCustomPropertyRefFactV0 {
        name: AuthoredPropertyTextV0::new(name),
        source_order: 0,
        selector_contexts: Vec::new(),
        condition_context: Vec::new(),
        layer_names: Vec::new(),
        under_media: false,
        under_supports: false,
        under_layer: false,
        property_key: AuthoredPropertyTextV0::new(name).to_custom_key(),
    };

    assert_eq!(fact(r"--f\6f o"), fact("--foo"));
    assert_eq!(
        fact(r"--f\6f o").cmp(&fact("--foo")),
        std::cmp::Ordering::Equal
    );
    assert_ne!(fact("--foo"), fact("--FOO"));
}

#[test]
fn style_custom_property_semantic_facts_identity_uses_custom_property_keys() {
    let facts = |name: &str| super::StyleCustomPropertySemanticFactsV0 {
        decl_names: vec![AuthoredPropertyTextV0::new(name)],
        ref_names: vec![AuthoredPropertyTextV0::new(name)],
        resolved_ref_names: vec![AuthoredPropertyTextV0::new(name)],
        unresolved_ref_names: Vec::new(),
        selectors_with_refs_names: Vec::new(),
    };

    assert_eq!(facts(r"--f\6f o"), facts("--foo"));
    assert_ne!(facts("--foo"), facts("--FOO"));
}

#[test]
fn style_runtime_index_facts_identity_uses_custom_property_keys() {
    let facts = |name: &str| super::StyleRuntimeIndexFactsV0 {
        schema_version: "0",
        product: "test",
        style_path: "app.css".to_string(),
        language: "css",
        class_selector_names: Vec::new(),
        custom_property_names: vec![AuthoredPropertyTextV0::new(name)],
        custom_property_decl_names: vec![AuthoredPropertyTextV0::new(name)],
        custom_property_ref_names: vec![AuthoredPropertyTextV0::new(name)],
        keyframe_names: Vec::new(),
        animation_reference_names: Vec::new(),
        ready_surfaces: Vec::new(),
    };

    assert_eq!(facts(r"--f\6f o"), facts("--foo"));
    assert_ne!(facts("--foo"), facts("--FOO"));
}

#[test]
fn malformed_source_boundary_rejects_out_of_bounds_cst_spans() {
    let original_source = ".button { color: red; }";
    let parsed = omena_parser::parse(original_source, omena_parser::StyleDialect::Css);
    let cst = parsed.cst();
    let facts = omena_parser::facts_from_cst(original_source, &parsed);
    let truncated_source = ".button";
    let line_index = omena_syntax::OmenaLineIndexV0::new(truncated_source);
    let parser_facts = summarize_omena_parser_contract_facts(
        truncated_source,
        &line_index,
        parsed.token_count(),
        parsed.syntax().children().count(),
        parsed.errors().len(),
        &facts,
        &cst,
    );

    assert!(!parser_facts.lossless_cst.all_token_spans_within_source);
    assert!(!parser_facts.lossless_cst.all_node_spans_within_source);
    let contract = summarize_lossless_cst_contract(&parser_facts.lossless_cst);
    assert!(!contract.span_invariants.byte_span_contract_ready);
    assert!(!contract.consumer_readiness.precise_rename_base_ready);
    assert!(!contract.consumer_readiness.formatter_base_ready);
}

#[test]
fn semantic_boundary_materializes_parser_once_per_analysis() {
    let (_, instrumentation) = omena_parser::with_omena_parser_parse_instrumentation(|| {
        summarize_omena_parser_style_semantic_boundary_from_source(
            "Component.module.scss",
            r#"
@use "./tokens";
.button {
  --brand: red;
  color: var(--brand);
}
"#,
        )
    });

    assert_eq!(instrumentation.parse_invocation_count, 1);
}

#[test]
fn semantic_graph_materializes_parser_once_per_analysis() {
    let (_, instrumentation) = omena_parser::with_omena_parser_parse_instrumentation(|| {
        let graph = summarize_style_semantic_graph_from_source(
            "Component.module.scss",
            r#"
@value primary: red;
.button {
  composes: base from "./base.module.scss";
  color: primary;
}
"#,
            &sample_engine_input(),
        );
        assert!(graph.is_some());
    });

    assert_eq!(instrumentation.parse_invocation_count, 1);
}

#[test]
fn style_runtime_index_facts_surface_transform_hot_path_names() -> Result<(), String> {
    let index = summarize_style_runtime_index_facts_from_source(
        "Component.module.scss",
        r#"
@keyframes fade { to { opacity: 1; } }
.card {
  --brand: red;
  color: var(--brand);
  animation: fade 1s;
}
"#,
    )
    .ok_or_else(|| "expected style runtime index facts".to_string())?;

    assert_eq!(index.product, "omena-semantic.style-runtime-index-facts");
    assert_eq!(index.language, "scss");
    assert_eq!(index.class_selector_names, vec!["card"]);
    let brand_key = PropertyNameV0::canonical_custom_key("--brand");
    assert_eq!(
        index
            .custom_property_names
            .iter()
            .map(AuthoredPropertyTextV0::to_custom_key)
            .collect::<Vec<_>>(),
        vec![brand_key.clone()]
    );
    assert_eq!(
        index
            .custom_property_decl_names
            .iter()
            .map(AuthoredPropertyTextV0::to_custom_key)
            .collect::<Vec<_>>(),
        vec![brand_key.clone()]
    );
    assert_eq!(
        index
            .custom_property_ref_names
            .iter()
            .map(AuthoredPropertyTextV0::to_custom_key)
            .collect::<Vec<_>>(),
        vec![brand_key]
    );
    assert_eq!(index.keyframe_names, vec!["fade"]);
    assert_eq!(index.animation_reference_names, vec!["fade"]);
    assert!(index.ready_surfaces.contains(&"semanticRuntimeIndexFacts"));

    Ok(())
}

#[test]
fn css_modules_cross_file_closure_is_semantic_layer_owned() {
    let summary = summarize_css_modules_cross_file_closure(
        &[
            CssModulesCrossFileStyleFactsV0 {
                style_path: "/tmp/base.module.scss".to_string(),
                class_selector_names: vec!["foundation".to_string(), "base".to_string()],
                css_module_composes_edges: vec![CssModulesComposesEdgeFactV0 {
                    kind: "local",
                    owner_selector_names: vec!["base".to_string()],
                    target_names: vec!["foundation".to_string()],
                    import_source: None,
                }],
                css_module_value_definition_names: vec!["primary".to_string()],
                css_module_value_import_edges: Vec::new(),
                css_module_value_definition_edges: Vec::new(),
                icss_export_names: vec!["exported".to_string()],
                icss_import_edges: Vec::new(),
                icss_export_edges: Vec::new(),
            },
            CssModulesCrossFileStyleFactsV0 {
                style_path: "/tmp/app.module.scss".to_string(),
                class_selector_names: vec!["btn".to_string()],
                css_module_composes_edges: vec![CssModulesComposesEdgeFactV0 {
                    kind: "external",
                    owner_selector_names: vec!["btn".to_string()],
                    target_names: vec!["base".to_string()],
                    import_source: Some("./base.module.scss".to_string()),
                }],
                css_module_value_definition_names: vec!["accent".to_string()],
                css_module_value_import_edges: vec![CssModulesValueImportEdgeFactV0 {
                    remote_name: "primary".to_string(),
                    local_name: "accent".to_string(),
                    import_source: "./base.module.scss".to_string(),
                }],
                css_module_value_definition_edges: vec![CssModulesValueDefinitionEdgeFactV0 {
                    definition_name: "accent".to_string(),
                    reference_names: vec!["accent".to_string()],
                }],
                icss_export_names: vec!["forwarded".to_string()],
                icss_import_edges: vec![CssModulesIcssImportEdgeFactV0 {
                    local_name: "imported".to_string(),
                    remote_name: "exported".to_string(),
                    import_source: "./base.module.scss".to_string(),
                }],
                icss_export_edges: vec![CssModulesIcssExportEdgeFactV0 {
                    export_name: "forwarded".to_string(),
                    reference_names: vec!["imported".to_string()],
                }],
            },
        ],
        &[],
    );

    assert_eq!(
        summary.product,
        "omena-semantic.css-modules-cross-file-closure"
    );
    assert!(summary.capabilities.semantic_layer_owned);
    assert!(summary.capabilities.composes_closure_ready);
    assert!(summary.capabilities.value_graph_closure_ready);
    assert!(summary.capabilities.icss_export_import_closure_ready);
    assert!(summary.capabilities.cycle_detection_ready);
    assert!(summary.composes_closure_edges.iter().any(|edge| {
        edge.owner_selector_name == "btn"
            && edge.target_selector_name == "foundation"
            && edge.depth == 2
    }));
    assert!(summary.value_closure_edges.iter().any(|edge| {
        edge.value_name == "accent"
            && edge.target_style_path == "/tmp/base.module.scss"
            && edge.target_value_name == "primary"
    }));
    assert!(summary.icss_closure_edges.iter().any(|edge| {
        edge.name == "forwarded"
            && edge.target_style_path == "/tmp/base.module.scss"
            && edge.target_name == "exported"
    }));
}

#[test]
fn css_modules_cross_file_resolution_is_semantic_layer_owned() {
    let summary = summarize_css_modules_cross_file_resolution(
        &[
            CssModulesCrossFileStyleFactsV0 {
                style_path: "/tmp/base.module.scss".to_string(),
                class_selector_names: vec!["foundation".to_string(), "base".to_string()],
                css_module_composes_edges: vec![CssModulesComposesEdgeFactV0 {
                    kind: "local",
                    owner_selector_names: vec!["base".to_string()],
                    target_names: vec!["foundation".to_string()],
                    import_source: None,
                }],
                css_module_value_definition_names: vec!["primary".to_string()],
                css_module_value_import_edges: Vec::new(),
                css_module_value_definition_edges: Vec::new(),
                icss_export_names: vec!["exported".to_string()],
                icss_import_edges: Vec::new(),
                icss_export_edges: Vec::new(),
            },
            CssModulesCrossFileStyleFactsV0 {
                style_path: "/tmp/app.module.scss".to_string(),
                class_selector_names: vec!["btn".to_string()],
                css_module_composes_edges: vec![CssModulesComposesEdgeFactV0 {
                    kind: "external",
                    owner_selector_names: vec!["btn".to_string()],
                    target_names: vec!["base".to_string()],
                    import_source: Some("./base.module.scss".to_string()),
                }],
                css_module_value_definition_names: vec!["accent".to_string()],
                css_module_value_import_edges: vec![CssModulesValueImportEdgeFactV0 {
                    remote_name: "primary".to_string(),
                    local_name: "accent".to_string(),
                    import_source: "./base.module.scss".to_string(),
                }],
                css_module_value_definition_edges: vec![CssModulesValueDefinitionEdgeFactV0 {
                    definition_name: "accent".to_string(),
                    reference_names: vec!["accent".to_string()],
                }],
                icss_export_names: vec!["forwarded".to_string()],
                icss_import_edges: vec![CssModulesIcssImportEdgeFactV0 {
                    local_name: "imported".to_string(),
                    remote_name: "exported".to_string(),
                    import_source: "./base.module.scss".to_string(),
                }],
                icss_export_edges: vec![CssModulesIcssExportEdgeFactV0 {
                    export_name: "forwarded".to_string(),
                    reference_names: vec!["imported".to_string()],
                }],
            },
        ],
        &[StyleImportReachabilityEdgeFactV0 {
            from_style_path: "/tmp/app.module.scss".to_string(),
            target_style_path: "/tmp/base.module.scss".to_string(),
        }],
        &[],
    );

    assert_eq!(
        summary.product,
        "omena-semantic.css-modules-cross-file-resolution"
    );
    assert!(summary.capabilities.semantic_layer_owned);
    assert!(summary.capabilities.import_source_resolution_ready);
    assert!(summary.capabilities.composes_name_match_ready);
    assert!(summary.capabilities.value_graph_closure_ready);
    assert_eq!(summary.import_edge_count, 3);
    assert_eq!(summary.resolved_import_edge_count, 3);
    assert_eq!(summary.matched_name_count, 3);
    assert!(summary.edges.iter().any(|edge| {
        edge.import_kind == "composes"
            && edge.from_style_path == "/tmp/app.module.scss"
            && edge.resolved_style_path.as_deref() == Some("/tmp/base.module.scss")
            && edge.import_graph_distance == Some(1)
            && edge.import_graph_order == Some(0)
            && edge.matched_names == ["base"]
    }));
    assert!(summary.composes_closure_edges.iter().any(|edge| {
        edge.owner_selector_name == "btn"
            && edge.target_selector_name == "foundation"
            && edge.depth == 2
    }));
}

#[derive(Debug, Default)]
struct TestSassGraphConfigurationResolver;

impl SassModuleGraphConfigurationResolverV0 for TestSassGraphConfigurationResolver {
    fn use_variable_overrides(
        &self,
        _request: SassModuleUseConfigurationRequestV0<'_>,
    ) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn forward_effective_variable_overrides(
        &self,
        request: SassModuleForwardConfigurationRequestV0<'_>,
    ) -> BTreeMap<String, String> {
        let mut overrides = request.inherited_variable_overrides.clone();
        if request.rule_ordinal == 0 && request.configurable_names.contains("brand") {
            overrides.insert("brand".to_string(), "red".to_string());
        }
        overrides
    }

    fn configurable_names(&self, target_style_path: &str) -> BTreeSet<String> {
        if target_style_path == "/tmp/tokens.scss" {
            BTreeSet::from(["brand".to_string()])
        } else {
            BTreeSet::new()
        }
    }
}

#[derive(Debug, Default)]
struct TestSassModuleConfigurableNamesResolver {
    local_names_by_path: BTreeMap<String, BTreeSet<String>>,
    resolution_by_source: BTreeMap<(String, String), String>,
}

impl SassModuleConfigurableNamesResolverV0 for TestSassModuleConfigurableNamesResolver {
    fn local_configurable_names(&self, style_path: &str, _style_source: &str) -> BTreeSet<String> {
        self.local_names_by_path
            .get(style_path)
            .cloned()
            .unwrap_or_default()
    }

    fn resolve_module_source(
        &self,
        from_style_path: &str,
        source: &str,
        _available_style_paths: &BTreeSet<&str>,
    ) -> Option<String> {
        self.resolution_by_source
            .get(&(from_style_path.to_string(), source.to_string()))
            .cloned()
    }
}

#[derive(Debug, Default)]
struct TestSassModuleVisibleSymbolsResolver {
    declarations_by_path: BTreeMap<String, BTreeSet<(&'static str, String)>>,
}

impl SassModuleVisibleSymbolsResolverV0 for TestSassModuleVisibleSymbolsResolver {
    fn own_symbol_declaration_keys(&self, style_path: &str) -> BTreeSet<(&'static str, String)> {
        self.declarations_by_path
            .get(style_path)
            .cloned()
            .unwrap_or_default()
    }

    fn builtin_module_exports(&self, _source: &str) -> Option<BTreeSet<(&'static str, String)>> {
        None
    }

    fn external_module_exports(
        &self,
        _edge: &SassModuleGraphEdgeFactV0,
    ) -> BTreeSet<(&'static str, String)> {
        BTreeSet::new()
    }
}

#[test]
fn sass_module_graph_closure_is_semantic_layer_owned() {
    let summary = summarize_sass_module_graph_closure(
        &[
            SassModuleGraphEdgeFactV0 {
                from_style_path: "/tmp/app.scss".to_string(),
                edge_kind: "sassUse",
                source: "./theme".to_string(),
                rule_ordinal: 0,
                namespace_kind: Some("named"),
                namespace: Some("theme".to_string()),
                forward_prefix: None,
                visibility_filter_kind: None,
                visibility_filter_names: Vec::new(),
                resolved_style_path: Some("/tmp/theme.scss".to_string()),
                status: "resolved",
                configuration_signature: "with:none".to_string(),
                configuration_variable_count: 0,
                invalid_configuration_variable_names: Vec::new(),
                module_instance_identity_key: Some("path:/tmp/theme.scss|with:none".to_string()),
            },
            SassModuleGraphEdgeFactV0 {
                from_style_path: "/tmp/theme.scss".to_string(),
                edge_kind: "sassForward",
                source: "./tokens".to_string(),
                rule_ordinal: 0,
                namespace_kind: None,
                namespace: None,
                forward_prefix: None,
                visibility_filter_kind: Some("show"),
                visibility_filter_names: vec!["brand".to_string()],
                resolved_style_path: Some("/tmp/tokens.scss".to_string()),
                status: "resolved",
                configuration_signature: "with|brand=red".to_string(),
                configuration_variable_count: 1,
                invalid_configuration_variable_names: Vec::new(),
                module_instance_identity_key: Some(
                    "path:/tmp/tokens.scss|with|brand=red".to_string(),
                ),
            },
            SassModuleGraphEdgeFactV0 {
                from_style_path: "/tmp/tokens.scss".to_string(),
                edge_kind: "sassUse",
                source: "./app".to_string(),
                rule_ordinal: 0,
                namespace_kind: None,
                namespace: None,
                forward_prefix: None,
                visibility_filter_kind: None,
                visibility_filter_names: Vec::new(),
                resolved_style_path: Some("/tmp/app.scss".to_string()),
                status: "resolved",
                configuration_signature: "with:none".to_string(),
                configuration_variable_count: 0,
                invalid_configuration_variable_names: Vec::new(),
                module_instance_identity_key: Some("path:/tmp/app.scss|with:none".to_string()),
            },
        ],
        &TestSassGraphConfigurationResolver,
    );

    assert_eq!(summary.product, "omena-semantic.sass-module-graph-closure");
    assert!(summary.capabilities.semantic_layer_owned);
    assert!(summary.capabilities.graph_closure_ready);
    assert!(summary.capabilities.cycle_detection_ready);
    assert!(summary.capabilities.namespace_show_hide_filter_ready);
    assert!(
        summary
            .capabilities
            .configured_module_instance_identity_ready
    );
    assert!(summary.graph_closure_edges.iter().any(|edge| {
        edge.from_style_path == "/tmp/app.scss"
            && edge.target_style_path == "/tmp/tokens.scss"
            && edge.depth == 2
            && edge.configuration_signature == "with|5:brand=3:red"
            && edge.module_instance_identity_key.as_deref()
                == Some("path:16:/tmp/tokens.scss|with|5:brand=3:red")
    }));
    assert!(summary.cycles.iter().any(|cycle| {
        cycle.path
            == vec![
                "/tmp/app.scss".to_string(),
                "/tmp/theme.scss".to_string(),
                "/tmp/tokens.scss".to_string(),
                "/tmp/app.scss".to_string(),
            ]
    }));
}

#[test]
fn sass_module_graph_resolution_is_semantic_layer_owned() {
    let summary = summarize_sass_module_graph_resolution(
        3,
        &[
            SassModuleGraphEdgeFactV0 {
                from_style_path: "/tmp/app.scss".to_string(),
                edge_kind: "sassUse",
                source: "./theme".to_string(),
                rule_ordinal: 0,
                namespace_kind: Some("named"),
                namespace: Some("theme".to_string()),
                forward_prefix: None,
                visibility_filter_kind: None,
                visibility_filter_names: Vec::new(),
                resolved_style_path: Some("/tmp/theme.scss".to_string()),
                status: "resolved",
                configuration_signature: "with:none".to_string(),
                configuration_variable_count: 0,
                invalid_configuration_variable_names: Vec::new(),
                module_instance_identity_key: Some("path:/tmp/theme.scss|with:none".to_string()),
            },
            SassModuleGraphEdgeFactV0 {
                from_style_path: "/tmp/theme.scss".to_string(),
                edge_kind: "sassForward",
                source: "./tokens".to_string(),
                rule_ordinal: 0,
                namespace_kind: None,
                namespace: None,
                forward_prefix: None,
                visibility_filter_kind: Some("show"),
                visibility_filter_names: vec!["brand".to_string()],
                resolved_style_path: Some("/tmp/tokens.scss".to_string()),
                status: "resolved",
                configuration_signature: "with|brand=red".to_string(),
                configuration_variable_count: 1,
                invalid_configuration_variable_names: Vec::new(),
                module_instance_identity_key: Some(
                    "path:/tmp/tokens.scss|with|brand=red".to_string(),
                ),
            },
            SassModuleGraphEdgeFactV0 {
                from_style_path: "/tmp/app.scss".to_string(),
                edge_kind: "sassUse",
                source: "sass:color".to_string(),
                rule_ordinal: 1,
                namespace_kind: Some("named"),
                namespace: Some("color".to_string()),
                forward_prefix: None,
                visibility_filter_kind: None,
                visibility_filter_names: Vec::new(),
                resolved_style_path: None,
                status: "external",
                configuration_signature: "with:none".to_string(),
                configuration_variable_count: 0,
                invalid_configuration_variable_names: Vec::new(),
                module_instance_identity_key: None,
            },
        ],
        &TestSassGraphConfigurationResolver,
    );

    assert_eq!(
        summary.product,
        "omena-semantic.sass-module-graph-resolution"
    );
    assert!(summary.capabilities.semantic_layer_owned);
    assert!(summary.capabilities.edge_aggregation_ready);
    assert!(summary.capabilities.graph_closure_ready);
    assert_eq!(summary.style_count, 3);
    assert_eq!(summary.module_edge_count, 3);
    assert_eq!(summary.resolved_module_edge_count, 2);
    assert_eq!(summary.external_module_edge_count, 1);
    assert_eq!(summary.unresolved_module_edge_count, 0);
    assert_eq!(summary.configured_module_instance_count, 2);
    assert_eq!(summary.visibility_filter_count, 1);
    assert!(summary.graph_closure_edges.iter().any(|edge| {
        edge.from_style_path == "/tmp/app.scss"
            && edge.target_style_path == "/tmp/tokens.scss"
            && edge.depth == 2
    }));
}

#[test]
fn sass_module_identity_key_is_semantic_layer_owned() {
    let overrides = BTreeMap::from([("brand".to_string(), "red".to_string())]);

    assert_eq!(
        summarize_sass_module_configuration_signature(&overrides),
        "with|5:brand=3:red"
    );
    assert_eq!(
        summarize_sass_module_instance_identity_key("/tmp/tokens.scss", &overrides),
        "path:16:/tmp/tokens.scss|with|5:brand=3:red"
    );
    assert_eq!(
        summarize_sass_module_configuration_signature(&BTreeMap::new()),
        "with:none"
    );
}

#[test]
fn sass_module_effective_overrides_are_semantic_layer_owned() {
    let brand_red = BTreeMap::from([("brand".to_string(), "red".to_string())]);
    let brand_blue = BTreeMap::from([("brand".to_string(), "blue".to_string())]);
    let mut loaded = BTreeMap::new();

    assert_eq!(
        resolve_sass_module_effective_variable_overrides(
            "/tmp/tokens.scss",
            &brand_red,
            &mut loaded,
        ),
        Some(brand_red.clone())
    );
    assert_eq!(
        resolve_sass_module_effective_variable_overrides(
            "/tmp/tokens.scss",
            &BTreeMap::new(),
            &mut loaded,
        ),
        Some(brand_red.clone()),
    );
    assert_eq!(
        resolve_sass_module_effective_variable_overrides(
            "/tmp/tokens.scss",
            &brand_blue,
            &mut loaded,
        ),
        None,
    );
    assert!(sass_module_configuration_variables_are_valid(
        &brand_red,
        &BTreeSet::from(["brand".to_string()]),
    ));
    assert!(!sass_module_configuration_variables_are_valid(
        &brand_red,
        &BTreeSet::new(),
    ));
}

#[test]
fn sass_module_rule_configuration_parsing_is_semantic_layer_owned() {
    let source = r#"
@use "./tokens" with ($brand_color: red, $space: 1rem);
@forward "./theme" as theme-* show $theme-brand, $theme-space with (
  $brand_color: blue !default,
  $space: 2rem
);
"#;

    assert_eq!(
        derive_sass_module_rule_variable_overrides_at_ordinal(source, "@use", 0),
        BTreeMap::from([
            ("brand-color".to_string(), "red".to_string()),
            ("space".to_string(), "1rem".to_string()),
        ]),
    );
    let forward_overrides = derive_sass_module_forward_variable_overrides_at_ordinal(source, 0);
    assert_eq!(
        forward_overrides
            .get("brand-color")
            .map(|entry| (entry.value.as_str(), entry.is_default)),
        Some(("blue", true)),
    );
    assert_eq!(
        forward_overrides
            .get("space")
            .map(|entry| (entry.value.as_str(), entry.is_default)),
        Some(("2rem", false)),
    );
    assert_eq!(
        derive_sass_forward_export_prefix_at_ordinal(source, 0).as_deref(),
        Some("theme-*"),
    );

    let inherited = BTreeMap::from([
        ("theme-brand".to_string(), "green".to_string()),
        ("theme-space".to_string(), "3rem".to_string()),
        ("theme-hidden".to_string(), "nope".to_string()),
    ]);
    let effective = derive_sass_forward_effective_variable_overrides(
        &forward_overrides,
        &inherited,
        Some("theme-*"),
        Some("show"),
        &["theme-brand".to_string(), "theme-space".to_string()],
        &BTreeSet::from([
            "brand".to_string(),
            "space".to_string(),
            "brand-color".to_string(),
        ]),
    );
    assert_eq!(
        effective,
        BTreeMap::from([
            ("brand".to_string(), "green".to_string()),
            ("brand-color".to_string(), "blue".to_string()),
            ("space".to_string(), "2rem".to_string()),
        ]),
    );
    assert_eq!(
        filter_sass_forward_configurable_variable_names(
            BTreeSet::from([
                "brand".to_string(),
                "space".to_string(),
                "hidden".to_string()
            ]),
            Some("theme-*"),
            Some("show"),
            &["theme-brand".to_string(), "theme-space".to_string()],
        ),
        BTreeSet::from(["theme-brand".to_string(), "theme-space".to_string()]),
    );
}

#[test]
fn sass_module_configurable_names_follow_forward_visibility_and_configuration() {
    let app_source = r#"
$app: local !default;
@forward "./theme" as theme-* show $theme-brand, $theme-space, $theme-hidden with (
  $space: 2rem
);
"#;
    let theme_source = r#"
$brand: red !default;
$space: 1rem !default;
$hidden: none !default;
"#;
    let source_by_path = BTreeMap::from([
        ("/tmp/app.scss".to_string(), app_source.to_string()),
        ("/tmp/theme.scss".to_string(), theme_source.to_string()),
    ]);
    let available_style_paths = BTreeSet::from(["/tmp/app.scss", "/tmp/theme.scss"]);
    let resolver = TestSassModuleConfigurableNamesResolver {
        local_names_by_path: BTreeMap::from([
            (
                "/tmp/app.scss".to_string(),
                BTreeSet::from(["app".to_string()]),
            ),
            (
                "/tmp/theme.scss".to_string(),
                BTreeSet::from([
                    "brand".to_string(),
                    "space".to_string(),
                    "hidden".to_string(),
                ]),
            ),
        ]),
        resolution_by_source: BTreeMap::from([(
            ("/tmp/app.scss".to_string(), "./theme".to_string()),
            "/tmp/theme.scss".to_string(),
        )]),
    };

    assert_eq!(
        derive_sass_module_configurable_variable_names(
            "/tmp/app.scss",
            app_source,
            &available_style_paths,
            &source_by_path,
            &resolver,
        ),
        BTreeSet::from([
            "app".to_string(),
            "theme-brand".to_string(),
            "theme-hidden".to_string(),
        ]),
    );
}

#[test]
fn sass_module_visible_symbols_follow_use_namespace_and_forward_visibility() {
    let mut edges = vec![
        SassModuleGraphEdgeFactV0 {
            from_style_path: "/tmp/app.scss".to_string(),
            edge_kind: "sassUse",
            source: "./theme".to_string(),
            rule_ordinal: 0,
            namespace_kind: Some("alias"),
            namespace: Some("theme".to_string()),
            forward_prefix: None,
            visibility_filter_kind: None,
            visibility_filter_names: Vec::new(),
            resolved_style_path: Some("/tmp/theme.scss".to_string()),
            status: "resolved",
            configuration_signature: "with:none".to_string(),
            configuration_variable_count: 0,
            invalid_configuration_variable_names: Vec::new(),
            module_instance_identity_key: None,
        },
        SassModuleGraphEdgeFactV0 {
            from_style_path: "/tmp/theme.scss".to_string(),
            edge_kind: "sassForward",
            source: "./tokens".to_string(),
            rule_ordinal: 0,
            namespace_kind: None,
            namespace: None,
            forward_prefix: Some("token-*".to_string()),
            visibility_filter_kind: Some("show"),
            visibility_filter_names: vec!["$token-brand".to_string()],
            resolved_style_path: Some("/tmp/tokens.scss".to_string()),
            status: "resolved",
            configuration_signature: "with:none".to_string(),
            configuration_variable_count: 0,
            invalid_configuration_variable_names: Vec::new(),
            module_instance_identity_key: None,
        },
    ];
    let resolver = TestSassModuleVisibleSymbolsResolver {
        declarations_by_path: BTreeMap::from([
            (
                "/tmp/app.scss".to_string(),
                BTreeSet::from([("variable", "local".to_string())]),
            ),
            (
                "/tmp/tokens.scss".to_string(),
                BTreeSet::from([
                    ("variable", "brand".to_string()),
                    ("mixin", "brand".to_string()),
                    ("variable", "space".to_string()),
                ]),
            ),
        ]),
    };

    assert_eq!(
        collect_visible_sass_symbol_keys("/tmp/app.scss", &edges, &resolver),
        BTreeSet::from([
            SassSymbolKeyV0 {
                symbol_kind: "variable",
                namespace: None,
                name: "local".to_string(),
            },
            SassSymbolKeyV0 {
                symbol_kind: "variable",
                namespace: Some("theme".to_string()),
                name: "token-brand".to_string(),
            },
        ]),
    );
    // Sass show/hide distinguishes variable and callable families even
    // after adding a prefix and folding underscores.
    edges[1].visibility_filter_names = vec!["token_brand".to_string()];
    let visible = collect_visible_sass_symbol_keys("/tmp/app.scss", &edges, &resolver);
    assert!(visible.contains(&crate::sass_symbol_key(
        "mixin",
        Some("theme".to_string()),
        "token-brand".to_string()
    )));
    assert!(!visible.contains(&crate::sass_symbol_key(
        "variable",
        Some("theme".to_string()),
        "token-brand".to_string()
    )));
}

#[test]
fn style_import_reachability_is_semantic_layer_owned() {
    let summary = summarize_style_import_reachability(
        "/tmp/app.scss",
        &[
            StyleImportReachabilityEdgeFactV0 {
                from_style_path: "/tmp/app.scss".to_string(),
                target_style_path: "/tmp/theme.scss".to_string(),
            },
            StyleImportReachabilityEdgeFactV0 {
                from_style_path: "/tmp/theme.scss".to_string(),
                target_style_path: "/tmp/tokens.scss".to_string(),
            },
            StyleImportReachabilityEdgeFactV0 {
                from_style_path: "/tmp/tokens.scss".to_string(),
                target_style_path: "/tmp/unused.scss".to_string(),
            },
        ],
    );

    assert_eq!(summary.product, "omena-semantic.style-import-reachability");
    assert_eq!(summary.target_style_path, "/tmp/app.scss");
    assert_eq!(summary.edge_count, 3);
    assert!(summary.capabilities.semantic_layer_owned);
    assert!(summary.capabilities.transitive_reachability_ready);
    assert_eq!(
        summary
            .reachable_style_paths
            .iter()
            .map(|fact| (fact.style_path.as_str(), fact.distance, fact.order,))
            .collect::<Vec<_>>(),
        vec![
            ("/tmp/theme.scss", 1, 0),
            ("/tmp/tokens.scss", 2, 1),
            ("/tmp/unused.scss", 3, 2),
        ]
    );
}

#[test]
fn exposes_omena_parser_backed_semantic_boundary() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "Component.module.scss",
        r#"
@use "./tokens" as tokens;
$local: red;

@mixin tone($value) {
  color: $value;
}

.button {
  --brand: red;
  color: var(--brand);
  color: $local;
  @include tone(tokens.$accent);

  &__icon {
    animation: pulse 1s;
  }
}

@keyframes pulse {
  to { opacity: 1; }
}
"#,
    );

    assert_eq!(summary.schema_version, "0");
    assert_eq!(summary.language, "scss");
    assert_eq!(
        summary.parser_facts.selectors.names,
        vec!["button".to_string(), "button__icon".to_string()]
    );
    let brand_key = PropertyNameV0::canonical_custom_key("--brand");
    assert_eq!(
        summary.parser_facts.custom_properties.decl_names[0].to_custom_key(),
        brand_key
    );
    assert_eq!(
        summary.parser_facts.custom_properties.ref_names[0].to_custom_key(),
        brand_key
    );
    assert_eq!(
        summary.semantic_facts.custom_properties.resolved_ref_names[0].to_custom_key(),
        brand_key
    );
    assert_eq!(
        summary.parser_facts.sass.module_use_sources,
        vec!["./tokens".to_string()]
    );
    assert_eq!(
        summary.parser_facts.sass.mixin_include_names,
        vec!["tone".to_string()]
    );
    assert_eq!(
        summary.parser_facts.sass.variable_ref_names,
        vec![
            "accent".to_string(),
            "local".to_string(),
            "value".to_string()
        ]
    );
    assert_eq!(
        summary.parser_facts.keyframes.names,
        vec!["pulse".to_string()]
    );
    assert_eq!(summary.selector_identity_engine.canonical_id_count, 2);
    assert!(
        summary
            .lossless_cst_contract
            .span_invariants
            .byte_span_contract_ready
    );
}

#[test]
fn indexes_layer_container_and_scope_contexts_for_semantic_consumers() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "Component.module.css",
        r#"
@layer reset, components;
@layer components {
  @container card (inline-size > 40rem) {
    @scope (.card) to (.card__body) {
      .card { color: red; }
      .card__body { color: blue; }
    }
  }
}
"#,
    );
    let context_index = summary.semantic_facts.context_index;

    assert_eq!(context_index.product, "omena-semantic.style-context-index");
    assert!(
        context_index
            .ready_surfaces
            .contains(&"selectorContextMembership")
    );
    assert_eq!(
        context_index
            .layer_index
            .statement_layers
            .iter()
            .map(|layer| layer.name.as_str())
            .collect::<Vec<_>>(),
        vec!["reset", "components"]
    );
    assert_eq!(context_index.layer_index.named_layer_count, 2);
    assert_eq!(context_index.layer_index.block_layers.len(), 1);
    assert_eq!(
        context_index.layer_index.block_layers[0].name.as_deref(),
        Some("components")
    );
    assert_eq!(context_index.container_index.containers.len(), 1);
    assert_eq!(
        context_index.container_index.containers[0].name.as_deref(),
        Some("card")
    );
    assert_eq!(context_index.scope_index.scopes.len(), 1);
    assert_eq!(
        context_index.scope_index.ranges[0].root_selector.as_deref(),
        Some(".card")
    );
    assert_eq!(
        context_index.scope_index.ranges[0]
            .limit_selector
            .as_deref(),
        Some(".card__body")
    );
    assert_eq!(context_index.scope_index.unresolved_range_count, 0);
    assert_eq!(context_index.scope_index.scoped_selector_count, 2);
    assert!(
        context_index
            .scope_index
            .selector_memberships
            .iter()
            .any(|membership| membership.selector_name == "card")
    );
    assert!(
        context_index
            .container_index
            .selector_memberships
            .iter()
            .any(|membership| membership.selector_name == "card__body")
    );
}

#[test]
fn context_index_ignores_layer_tokens_inside_comments_strings_and_interpolation() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "Component.module.scss",
        r#"
/* @layer fakeComment; { */
.noise::before { content: "@layer fakeString; {"; }
.noise-#{"@layer fakeInterpolation; {"} { color: red; }

@layer reset, components;
@layer components {
  .card { content: "{"; color: red; }
  .card__body { color: blue; }
}
"#,
    );
    let context_index = summary.semantic_facts.context_index;

    assert_eq!(
        context_index
            .layer_index
            .statement_layers
            .iter()
            .map(|layer| layer.name.as_str())
            .collect::<Vec<_>>(),
        vec!["reset", "components"]
    );
    assert!(
        context_index
            .layer_index
            .statement_layers
            .iter()
            .all(|layer| {
                !matches!(
                    layer.name.as_str(),
                    "fakeComment" | "fakeString" | "fakeInterpolation"
                )
            })
    );
    assert_eq!(context_index.layer_index.block_layers.len(), 1);
    assert_eq!(
        context_index.layer_index.block_layers[0].name.as_deref(),
        Some("components")
    );
    assert!(
        context_index
            .layer_index
            .selector_memberships
            .iter()
            .any(|membership| membership.selector_name == "card")
    );
    assert!(
        context_index
            .layer_index
            .selector_memberships
            .iter()
            .any(|membership| membership.selector_name == "card__body")
    );
}

#[test]
fn resolves_nested_layer_order_from_statements_and_blocks() {
    let source = r#"
@layer framework {
  @layer reset, theme;
  @layer theme { .theme { color: blue; } }
  @layer reset { .reset { color: red; } }
  .direct { color: green; }
}
@layer utilities { .utility { color: black; } }
"#;
    let summary = summarize_omena_parser_style_semantic_boundary_from_source("layers.css", source);
    let layers = summary.semantic_facts.context_index.layer_index;

    assert!(layers.topology_complete);
    assert_eq!(layers.unresolved_topology_count, 0);
    assert_eq!(
        layers
            .order_nodes
            .iter()
            .map(|node| (node.canonical_name.as_str(), node.cascade_rank))
            .collect::<Vec<_>>(),
        vec![
            ("framework.reset", 0),
            ("framework.theme", 1),
            ("framework", 2),
            ("utilities", 3),
        ]
    );
    assert!(layers.block_bindings.iter().any(|binding| {
        binding.canonical_name == "framework.theme" && binding.nesting_depth == 1
    }));
    let selector_start = source.find(".theme").unwrap_or_default();
    // False if the static fixture no longer contains the measured selector;
    // the literal source above is the producer and can emit that edit.
    assert_eq!(
        source.get(selector_start..selector_start + ".theme".len()),
        Some(".theme")
    );
    // False if span resolution selects an outer block or a different ordinal;
    // the CST-backed block binding producer emits this nested span.
    assert_eq!(
        layer_ordinal_for_byte_span(&layers, selector_start, selector_start + ".theme".len()),
        LayerBindingResolutionV0::Resolved(omena_cascade::LayerOrdinal::new(1))
    );
}

#[test]
fn layer_order_without_layer_at_keyword_is_empty_and_complete() {
    let (layers, instrumentation) = omena_parser::with_omena_parser_parse_instrumentation(|| {
        summarize_style_layer_order_from_source(
            ".card { color: red; } @media (width > 1px) { .wide { color: blue; } }",
            omena_parser::StyleDialect::Css,
        )
    });

    assert_eq!(instrumentation.parse_invocation_count, 0);
    assert!(layers.topology_complete);
    assert!(layers.order_nodes.is_empty());
    assert!(layers.block_bindings.is_empty());
    assert_eq!(layers.unresolved_topology_count, 0);
}

#[test]
fn resolves_mixed_case_layer_keywords_from_statements_and_blocks() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "layers.css",
        "@LAYER reset, components; @LaYeR components { .card { color: red; } }",
    );
    let layers = summary.semantic_facts.context_index.layer_index;

    assert!(layers.topology_complete);
    assert_eq!(layers.unresolved_topology_count, 0);
    assert_eq!(
        layers
            .order_nodes
            .iter()
            .map(|node| node.canonical_name.as_str())
            .collect::<Vec<_>>(),
        vec!["reset", "components"]
    );
    assert!(
        layers
            .block_bindings
            .iter()
            .any(|binding| binding.canonical_name == "components")
    );
}

#[test]
fn resolves_decoded_non_ascii_layer_paths_from_parser_cst() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "layers.css",
        r"@layer \66 oo.하위 { .card { color: red; } }",
    );
    let layers = summary.semantic_facts.context_index.layer_index;

    assert!(layers.topology_complete);
    assert_eq!(layers.unresolved_topology_count, 0);
    assert_eq!(
        layers
            .order_nodes
            .iter()
            .map(|node| node.canonical_name.as_str())
            .collect::<Vec<_>>(),
        vec!["foo.하위", "foo"],
    );
    assert!(
        layers
            .block_bindings
            .iter()
            .any(|binding| binding.canonical_name == "foo.하위")
    );
}

#[test]
fn escaped_dot_layer_identity_stays_distinct_from_nested_layer_identity() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "layers.css",
        r"@layer foo\.bar, foo.bar;",
    );
    let names = summary
        .semantic_facts
        .context_index
        .layer_index
        .order_nodes
        .iter()
        .map(|node| node.canonical_name.as_str())
        .collect::<Vec<_>>();

    assert!(names.contains(&r"foo\00002ebar"));
    assert!(names.contains(&"foo.bar"));
    assert_eq!(names.iter().filter(|name| **name == "foo").count(), 1);
}

#[test]
fn layer_statement_order_is_a_load_bearing_rank_fact() {
    let ranks = |statement: &str| {
        summarize_omena_parser_style_semantic_boundary_from_source(
            "layers.css",
            format!(
                "@layer framework {{ @layer {statement}; @layer reset {{}} @layer theme {{}} }}"
            )
            .as_str(),
        )
        .semantic_facts
        .context_index
        .layer_index
        .order_nodes
        .into_iter()
        .map(|node| (node.canonical_name, node.cascade_rank))
        .collect::<std::collections::BTreeMap<_, _>>()
    };

    let reset_first = ranks("reset, theme");
    let theme_first = ranks("theme, reset");
    assert!(reset_first["framework.reset"] < reset_first["framework.theme"]);
    assert!(theme_first["framework.theme"] < theme_first["framework.reset"]);
    assert_eq!(reset_first["framework"], theme_first["framework"]);
}

#[test]
fn invalid_layer_path_separators_do_not_perturb_valid_layer_order() {
    let ranks = |poison: &str| {
        summarize_omena_parser_style_semantic_boundary_from_source(
            "layers.css",
            format!(
                "{poison}@layer theme, a.b; @layer theme {{ .theme {{}} }} @layer a.b {{ .nested {{}} }}"
            )
            .as_str(),
        )
        .semantic_facts
        .context_index
        .layer_index
        .order_nodes
        .into_iter()
        .map(|node| (node.canonical_name, node.cascade_rank))
        .collect::<std::collections::BTreeMap<_, _>>()
    };

    let expected = ranks("");
    assert_eq!(expected["theme"], 0);
    assert!(expected["a.b"] > expected["theme"]);
    for poison in ["@layer a b; ", "@layer a . b; ", "@layer a/* comment */b; "] {
        assert_eq!(ranks(poison), expected, "poison prelude: {poison}");
    }
}

#[test]
fn invalid_layer_block_is_discarded_across_topology_and_membership_planes() -> Result<(), String> {
    let clean = summarize_omena_parser_style_semantic_boundary_from_source(
        "layers.css",
        "@layer real { .real {} }",
    )
    .semantic_facts
    .context_index
    .layer_index;
    let poisoned_source = "@layer a b { @layer ghost; .ghost {} @layer child { .nested {} } } @layer real { .real {} }";
    let poisoned =
        summarize_omena_parser_style_semantic_boundary_from_source("layers.css", poisoned_source)
            .semantic_facts
            .context_index
            .layer_index;

    assert!(poisoned.topology_complete);
    assert_eq!(poisoned.unresolved_topology_count, 0);
    assert_eq!(poisoned.order_nodes, clean.order_nodes);
    assert!(poisoned.statement_layers.is_empty());
    assert_eq!(poisoned.block_bindings.len(), 1);
    assert_eq!(poisoned.block_bindings[0].canonical_name, "real");
    assert_eq!(poisoned.block_bindings[0].cascade_rank, 0);
    let discarded_selector_start = poisoned_source
        .find(".ghost")
        .ok_or_else(|| "discarded selector fixture missing".to_string())?;
    assert!(matches!(
        layer_ordinal_for_byte_span(
            &poisoned,
            discarded_selector_start,
            discarded_selector_start + ".ghost".len(),
        ),
        LayerBindingResolutionV0::DiscardedInvalidRule
    ));
    assert_eq!(
        poisoned
            .block_layers
            .iter()
            .filter_map(|block| block.name.as_deref())
            .collect::<Vec<_>>(),
        vec!["real"]
    );
    assert_eq!(
        poisoned
            .selector_memberships
            .iter()
            .map(|membership| membership.selector_name.as_str())
            .collect::<Vec<_>>(),
        vec!["real"]
    );
    Ok(())
}

#[test]
fn invalid_nested_layer_block_cannot_reattach_children_to_a_valid_ancestor() {
    let layers = summarize_omena_parser_style_semantic_boundary_from_source(
        "layers.css",
        "@layer outer { @layer a b { @layer inner { .ghost {} } } @layer valid { .valid {} } }",
    )
    .semantic_facts
    .context_index
    .layer_index;
    let names = layers
        .order_nodes
        .iter()
        .map(|node| node.canonical_name.as_str())
        .collect::<Vec<_>>();

    assert!(names.contains(&"outer"));
    assert!(names.contains(&"outer.valid"));
    assert!(!names.contains(&"outer.inner"));
    assert!(!names.contains(&"inner"));
}

#[test]
fn anonymous_layer_parent_keeps_nested_topology_unresolved() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "layers.css",
        "@layer { @layer nested { .item { color: red; } } }",
    );
    let layers = summary.semantic_facts.context_index.layer_index;

    assert!(!layers.topology_complete);
    assert_eq!(layers.anonymous_layer_block_count, 1);
    assert!(layers.unresolved_topology_count >= 2);
    assert!(layers.order_nodes.is_empty());
}

#[test]
fn layer_binding_resolution_discloses_incomplete_mixed_topology() {
    let source = "@layer stable { .item { color: red; } } @layer { .anonymous { color: blue; } }";
    let summary = summarize_omena_parser_style_semantic_boundary_from_source("layers.css", source);
    let layers = summary.semantic_facts.context_index.layer_index;
    let selector_start = source.find(".item").unwrap_or_default();
    // False if the static fixture no longer contains the measured selector;
    // the literal source above is the producer and can emit that edit.
    assert_eq!(
        source.get(selector_start..selector_start + ".item".len()),
        Some(".item")
    );
    // False if an incomplete tree is silently promoted to a resolved ordinal;
    // mixed named and anonymous blocks are a production-emittable topology.
    assert!(matches!(
        layer_ordinal_for_byte_span(&layers, selector_start, selector_start + ".item".len()),
        LayerBindingResolutionV0::TopologyIncomplete {
            unresolved_count: 1..
        }
    ));
}

#[test]
fn invalid_empty_layer_statement_is_discarded_without_poisoning_topology() {
    let summary =
        summarize_omena_parser_style_semantic_boundary_from_source("layers.css", "@layer ;");
    let layers = summary.semantic_facts.context_index.layer_index;

    assert!(layers.topology_complete);
    assert_eq!(layers.unresolved_topology_count, 0);
    assert!(layers.order_nodes.is_empty());
    assert!(layers.block_bindings.is_empty());
}

#[test]
fn exposes_semantic_soa_tables_with_typed_name_interners() {
    let boundary = summarize_omena_parser_style_semantic_boundary_from_source(
        "Component.module.scss",
        r#"
$local: red;

@mixin tone($value) {
  color: $value;
}

.button {
  --brand: red;
  color: var(--brand);
  color: $local;
  @include tone($local);

  &__icon {}
}
"#,
    );
    let db = salsa::DatabaseImpl::default();
    let tables = summarize_style_semantic_soa_tables(&boundary.semantic_facts, &db);

    assert_eq!(tables.schema_version, "0");
    assert_eq!(tables.product, "omena-semantic.soa-tables");
    assert!(tables.ready_surfaces.contains(&"semanticSoaTables"));
    assert!(tables.ready_surfaces.contains(&"semanticSoaNameTables"));
    assert_eq!(
        tables.selector_names.names,
        vec!["button".to_string(), "button__icon".to_string()]
    );
    assert_eq!(
        tables.custom_property_names.names,
        vec!["--brand".to_string()]
    );
    assert!(tables.sass_names.names.contains(&"local".to_string()));
    assert!(tables.sass_names.names.contains(&"tone".to_string()));
    assert_eq!(tables.total_row_count, tables.interned_row_count);
    assert_eq!(
        tables.total_row_count,
        tables.selector_names.row_indices.len()
            + tables.custom_property_names.row_indices.len()
            + tables.sass_names.row_indices.len()
    );
}

#[test]
fn keeps_omena_parser_nested_compound_selectors_rewrite_blocked() {
    let summary = summarize_omena_parser_style_semantic_boundary_from_source(
        "Component.module.scss",
        ".button { &.active { color: red; } }",
    );

    assert_eq!(
        summary.parser_facts.selectors.names,
        vec!["active".to_string(), "button".to_string()]
    );
    assert_eq!(
        summary.parser_facts.selectors.nested_unsafe_names,
        vec!["active".to_string()]
    );
    assert_eq!(
        summary
            .semantic_facts
            .selector_identity
            .nested_safety_counts
            .nested_unsafe,
        1
    );
    assert_eq!(
        summary
            .selector_identity_engine
            .rewrite_safety
            .blocked_canonical_ids,
        vec!["selector:active".to_string()]
    );
}

#[test]
fn exposes_semantic_summary_without_hiding_parser_contract_facts() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        r#"
@use "./tokens" as tokens;
$local: red;

@mixin tone($value) {
  color: $value;
}

.button {
  color: $local;
  @include tone(tokens.$accent);

  &__icon {
    animation: pulse 1s;
  }
}

@keyframes pulse {
  from { opacity: 0; }
  to { opacity: 1; }
}
"#,
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet);

    assert_eq!(summary.schema_version, "0");
    assert_eq!(summary.language, "scss");
    assert!(
        summary
            .parser_facts
            .lossless_cst
            .all_token_spans_within_source
    );
    assert!(
        summary
            .parser_facts
            .lossless_cst
            .all_node_spans_within_source
    );
    assert_eq!(
        summary.parser_facts.sass.module_use_sources,
        vec!["./tokens".to_string()]
    );
    assert_eq!(
        summary.semantic_facts.selector_identity.canonical_names,
        vec!["button".to_string(), "button__icon".to_string()]
    );
    assert_eq!(summary.selector_identity_engine.canonical_id_count, 2);
    assert_eq!(
        summary
            .selector_identity_engine
            .canonical_ids
            .iter()
            .map(|identity| identity.canonical_id())
            .collect::<Vec<_>>(),
        vec!["selector:button", "selector:button__icon"]
    );
    assert!(
        summary
            .selector_identity_engine
            .rewrite_safety
            .all_canonical_ids_rewrite_safe
    );
    assert_eq!(
        summary
            .semantic_facts
            .selector_identity
            .bem_suffix_safe_names,
        vec!["button__icon".to_string()]
    );
    assert_eq!(
        summary
            .semantic_facts
            .sass
            .selectors_with_resolved_variable_refs_names,
        vec!["button".to_string()]
    );
    assert_eq!(
        summary
            .semantic_facts
            .sass
            .selectors_with_resolved_mixin_includes_names,
        vec!["button".to_string()]
    );
    assert!(
        summary
            .lossless_cst_contract
            .span_invariants
            .byte_span_contract_ready
    );
    assert_eq!(
        summary.promotion_evidence.blocking_gaps,
        vec!["referenceSiteIdentity", "certaintyReason"]
    );
    Ok(())
}

#[test]
fn offers_narrow_semantic_and_parser_contract_accessors() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        r#"
$color: red;

.button {
  color: $color;
}
"#,
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;

    let parser_facts = summarize_parser_contract_facts(&sheet);
    let semantic_facts = summarize_style_semantic_facts(&sheet);

    assert_eq!(parser_facts.selectors.names, vec!["button".to_string()]);
    assert_eq!(
        parser_facts.sass.variable_decl_names,
        vec!["color".to_string()]
    );
    assert_eq!(
        semantic_facts
            .sass
            .selectors_with_resolved_variable_refs_names,
        vec!["button".to_string()]
    );
    assert!(
        semantic_facts
            .sass
            .selectors_with_unresolved_variable_refs_names
            .is_empty()
    );
    Ok(())
}

#[test]
fn exposes_selector_identity_as_dedicated_semantic_sub_engine() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        r#"
.button {
  &__icon {}
  &.active {}
}
"#,
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;

    let semantic_facts = summarize_style_semantic_facts(&sheet);
    let selector_identity = summarize_selector_identity_engine(&semantic_facts.selector_identity);

    assert_eq!(
        selector_identity.product,
        "omena-semantic.selector-identity"
    );
    assert_eq!(
        selector_identity
            .canonical_ids
            .iter()
            .map(|identity| {
                (
                    identity.canonical_id(),
                    identity.identity_kind(),
                    identity.rewrite_safety(),
                )
            })
            .collect::<Vec<_>>(),
        vec![
            ("selector:active", "localClass", "blocked"),
            ("selector:button", "localClass", "safe"),
            ("selector:button__icon", "bemSuffix", "safe")
        ]
    );
    assert_eq!(
        selector_identity.rewrite_safety.blocked_canonical_ids,
        vec!["selector:active".to_string()]
    );
    assert_eq!(
        selector_identity.rewrite_safety.blockers,
        vec!["nested-expansion"]
    );
    Ok(())
}

#[test]
fn selector_identity_projection_bytes_survive_the_authority_rekey() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        ".button { &__icon {} &.active {} }",
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let semantic_facts = summarize_style_semantic_facts(&sheet);
    let bytes = serde_json::to_string(&summarize_selector_identity_engine(
        &semantic_facts.selector_identity,
    ))
    .map_err(|error| error.to_string())?;

    assert_eq!(
        bytes,
        r#"{"schemaVersion":"0","product":"omena-semantic.selector-identity","canonicalIdCount":3,"canonicalIds":[{"canonicalId":"selector:active","localName":"active","identityKind":"localClass","rewriteSafety":"blocked","blockers":["nested-expansion"]},{"canonicalId":"selector:button","localName":"button","identityKind":"localClass","rewriteSafety":"safe","blockers":[]},{"canonicalId":"selector:button__icon","localName":"button__icon","identityKind":"bemSuffix","rewriteSafety":"safe","blockers":[]}],"rewriteSafety":{"allCanonicalIdsRewriteSafe":false,"safeCanonicalIds":["selector:button","selector:button__icon"],"blockedCanonicalIds":["selector:active"],"blockers":["nested-expansion"]}}"#,
    );
    Ok(())
}

#[test]
fn selector_identity_projection_refuses_a_missing_authority_binding() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        ".button { &__icon {} &.active {} }",
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let mut selector_identity = summarize_style_semantic_facts(&sheet).selector_identity;
    selector_identity.selector_asts.clear();

    let result = summarize_selector_identity_engine(&selector_identity);
    assert_eq!(result.canonical_id_count, 0);
    assert!(!result.rewrite_safety.all_canonical_ids_rewrite_safe);
    assert_eq!(
        result.rewrite_safety.blockers,
        vec!["authority-binding-missing"]
    );
    Ok(())
}

#[test]
fn selector_identity_projection_refuses_a_mismatched_authority_span() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".button {} .other {}")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let mut selector_identity = summarize_style_semantic_facts(&sheet).selector_identity;
    let other_span = selector_identity
        .selector_authority_definitions
        .iter()
        .find(|definition| definition.name == "other")
        .map(|definition| definition.byte_span)
        .ok_or_else(|| "other selector definition should exist".to_string())?;
    selector_identity
        .selector_authority_definitions
        .iter_mut()
        .find(|definition| definition.name == "button")
        .ok_or_else(|| "button selector definition should exist".to_string())?
        .byte_span = other_span;

    let result = summarize_selector_identity_engine(&selector_identity);
    assert_eq!(result.canonical_id_count, 1);
    assert_eq!(result.canonical_ids[0].canonical_id(), "selector:other");
    assert!(!result.rewrite_safety.all_canonical_ids_rewrite_safe);
    assert_eq!(
        result.rewrite_safety.blockers,
        vec!["authority-binding-missing"]
    );
    Ok(())
}

#[test]
fn combinator_leading_relative_selectors_preserve_identity_readiness() -> Result<(), String> {
    let summarize = |nested: &str| -> Result<_, String> {
        let source = format!(".zzz {{}} .panel {{ {nested} {{}} }} .yyy {{}}");
        let sheet = parse_style_module("Component.module.css", source.as_str())
            .ok_or_else(|| "CSS module path should parse".to_string())?;
        let graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());
        Ok((
            graph.selector_identity_engine.clone(),
            summarize_theory_observation_harness(&graph),
        ))
    };
    let (control, _) = summarize("& > .body")?;

    for nested in ["> .body", "+ .body", "~ .body", "|| .body"] {
        let (probe, observation) = summarize(nested)?;
        assert_eq!(probe, control, "relative selector probe: {nested}");
        assert_eq!(probe.canonical_id_count, 4);
        assert_eq!(observation.selector_identity.status, "ready");
        assert_eq!(observation.downstream_readiness.status, "ready");
        assert!(!observation.blocking_gaps.contains(&"selectorRewriteSafety"));
        assert!(!observation.blocking_gaps.contains(&"downstreamReadiness"));
        assert!(
            probe
                .canonical_ids
                .iter()
                .any(|identity| identity.canonical_id() == "selector:zzz")
        );
        assert!(
            probe
                .canonical_ids
                .iter()
                .any(|identity| identity.canonical_id() == "selector:yyy")
        );
    }
    Ok(())
}

#[test]
fn suffix_nested_selector_occurrences_remain_definite_and_ready() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".card { &-header { &-title {} } }")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());
    let observation = summarize_theory_observation_harness(&graph);
    assert_eq!(
        graph.semantic_facts.selector_identity.canonical_names.len(),
        3
    );
    assert_eq!(
        graph.semantic_facts.selector_identity.selector_asts.len(),
        3
    );
    assert_eq!(graph.selector_identity_engine.canonical_id_count, 3);
    assert_eq!(
        graph
            .selector_identity_engine
            .canonical_ids
            .iter()
            .map(|identity| identity.canonical_id())
            .collect::<Vec<_>>(),
        vec![
            "selector:card",
            "selector:card-header",
            "selector:card-header-title"
        ]
    );
    assert!(
        graph
            .selector_identity_engine
            .rewrite_safety
            .all_canonical_ids_rewrite_safe
    );
    assert_eq!(observation.selector_identity.status, "ready");
    assert_eq!(observation.downstream_readiness.status, "ready");
    assert!(observation.blocking_gaps.is_empty());

    let mut unrooted = graph.semantic_facts.selector_identity.clone();
    unrooted
        .selector_authority_definitions
        .retain(|definition| definition.name != "card");
    let unrooted_summary = summarize_selector_identity_engine(&unrooted);
    assert_eq!(unrooted_summary.canonical_id_count, 0);
    assert_eq!(
        unrooted_summary.rewrite_safety.blockers,
        vec!["authority-binding-missing"]
    );
    Ok(())
}

#[test]
fn bem_marker_parent_chains_remain_definite_and_ready() -> Result<(), String> {
    let fixtures = [
        (
            ".card { &__title { &--large {} } }",
            vec!["card", "card__title", "card__title--large"],
        ),
        (
            ".block { &__a { &__b { &__c {} } } }",
            vec!["block", "block__a", "block__a__b", "block__a__b__c"],
        ),
    ];

    for (source, expected_names) in fixtures {
        let sheet = parse_style_module("Component.module.scss", source)
            .ok_or_else(|| "SCSS module path should parse".to_string())?;
        let graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());
        let observation = summarize_theory_observation_harness(&graph);
        assert_eq!(
            graph
                .selector_identity_engine
                .canonical_ids
                .iter()
                .map(|identity| identity.local_name())
                .collect::<Vec<_>>(),
            expected_names,
            "BEM parent chain: {source}"
        );
        assert!(
            graph
                .selector_identity_engine
                .rewrite_safety
                .all_canonical_ids_rewrite_safe,
            "BEM parent chain must remain rewrite-safe: {source}"
        );
        assert_eq!(observation.selector_identity.status, "ready", "{source}");
        assert_eq!(observation.downstream_readiness.status, "ready", "{source}");
        assert!(observation.blocking_gaps.is_empty(), "{source}");
    }

    Ok(())
}

#[test]
fn selector_identity_observation_names_partial_authority_loss() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".button {} .other {}")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let mut graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());
    let mut selector_facts = graph.semantic_facts.selector_identity.clone();
    selector_facts
        .selector_authority_definitions
        .retain(|definition| definition.name != "button");
    graph.selector_identity_engine = summarize_selector_identity_engine(&selector_facts);

    let observation = summarize_theory_observation_harness(&graph);
    assert_eq!(graph.selector_identity_engine.canonical_id_count, 1);
    assert_eq!(
        graph.selector_identity_engine.rewrite_safety.blockers,
        vec!["authority-binding-missing"]
    );
    assert_eq!(observation.selector_identity.status, "partial");
    assert!(!observation.selector_identity.rename_safe);
    assert_eq!(
        observation.blocking_gaps,
        vec!["selectorRewriteSafety", "downstreamReadiness"]
    );

    let mut blocker_only = graph.clone();
    blocker_only
        .selector_identity_engine
        .rewrite_safety
        .all_canonical_ids_rewrite_safe = true;
    assert_eq!(
        summarize_theory_observation_harness(&blocker_only)
            .selector_identity
            .status,
        "partial"
    );

    let mut rewrite_flag_only = graph;
    rewrite_flag_only
        .selector_identity_engine
        .rewrite_safety
        .blockers
        .clear();
    assert_eq!(
        summarize_theory_observation_harness(&rewrite_flag_only)
            .selector_identity
            .status,
        "partial"
    );
    Ok(())
}

#[test]
fn exposes_promotion_evidence_gaps_without_hiding_ready_contracts() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        r#"
@use "./tokens" as tokens;

.button {
  color: tokens.$accent;
}
"#,
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;

    let parser_facts = summarize_parser_contract_facts(&sheet);
    let semantic_facts = summarize_style_semantic_facts(&sheet);
    let evidence = summarize_semantic_promotion_evidence(&parser_facts, &semantic_facts);

    assert_eq!(evidence.product, "omena-semantic.promotion-evidence");
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "selectorCanonicalId")
            .map(|item| item.status),
        Some("ready")
    );
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "sourceSpan")
            .map(|item| item.status),
        Some("ready")
    );
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "referenceSiteIdentity")
            .map(|item| item.status),
        Some("gap")
    );
    assert_eq!(
        evidence.next_priorities,
        vec!["referenceSiteIdentity", "certaintyReason", "bindingOrigin"]
    );
    Ok(())
}

#[test]
fn exposes_design_token_seed_promotion_evidence() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
:root {
  --color-gray-700: #767678;
}

.button {
  color: var(--color-gray-700);
  border-color: var(--missing);
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let parser_facts = summarize_parser_contract_facts(&sheet);
    let semantic_facts = summarize_style_semantic_facts(&sheet);
    let evidence = summarize_semantic_promotion_evidence(&parser_facts, &semantic_facts);
    let design_token_seed = evidence
        .items
        .iter()
        .find(|item| item.evidence == "designTokenSeed")
        .ok_or_else(|| "expected design token seed evidence".to_string())?;

    assert_eq!(design_token_seed.status, "ready");
    assert_eq!(
        design_token_seed.provider,
        "ParserIndexCustomPropertyFactsV0"
    );
    assert_eq!(design_token_seed.observed_count, 3);
    Ok(())
}

#[test]
fn exposes_design_token_semantic_readiness_surface() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
:root {
  --color-gray-700: #767678;
}

@media (min-width: 600px) {
  .button {
    color: var(--color-gray-700);
  }
}

.ghost {
  border-color: var(--missing);
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.product, "omena-semantic.design-token-semantics");
    assert_eq!(summary.status, "context-aware-resolution-seed");
    assert_eq!(summary.resolution_scope, "same-file");
    assert_eq!(summary.declaration_count, 1);
    assert_eq!(summary.reference_count, 2);
    assert_eq!(summary.resolved_reference_count, 1);
    assert_eq!(summary.unresolved_reference_count, 1);
    assert_eq!(summary.selectors_with_references_count, 2);
    assert_eq!(summary.context_signal.declaration_context_selector_count, 1);
    assert_eq!(summary.context_signal.declaration_wrapper_context_count, 0);
    assert_eq!(summary.context_signal.media_context_selector_count, 1);
    assert_eq!(summary.context_signal.wrapper_context_count, 1);
    assert_eq!(summary.resolution_signal.declaration_fact_count, 1);
    assert_eq!(summary.resolution_signal.reference_fact_count, 2);
    assert_eq!(
        summary.resolution_signal.source_ordered_declaration_count,
        1
    );
    assert_eq!(summary.resolution_signal.source_ordered_reference_count, 2);
    assert_eq!(
        summary
            .resolution_signal
            .occurrence_resolved_reference_count,
        1
    );
    assert_eq!(
        summary
            .resolution_signal
            .occurrence_unresolved_reference_count,
        1
    );
    assert_eq!(summary.resolution_signal.root_declaration_count, 1);
    assert_eq!(
        summary.resolution_signal.selector_scoped_declaration_count,
        0
    );
    assert_eq!(
        summary.resolution_signal.wrapper_scoped_declaration_count,
        0
    );
    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 1);
    assert_eq!(summary.cascade_ranking_signal.unranked_reference_count, 1);
    assert_eq!(
        summary
            .cascade_ranking_signal
            .source_order_winner_declaration_count,
        1
    );
    assert_eq!(
        summary
            .cascade_ranking_signal
            .source_order_shadowed_declaration_count,
        0
    );
    assert_eq!(
        summary
            .cascade_ranking_signal
            .repeated_name_declaration_count,
        0
    );
    assert!(summary.capabilities.same_file_resolution_ready);
    assert!(summary.capabilities.wrapper_context_signal_ready);
    assert!(summary.capabilities.source_order_signal_ready);
    assert!(summary.capabilities.source_order_cascade_ranking_ready);
    assert!(summary.capabilities.occurrence_resolution_signal_ready);
    assert!(summary.capabilities.selector_context_resolution_ready);
    assert!(summary.capabilities.theme_override_context_signal_ready);
    assert!(!summary.capabilities.cross_package_cascade_ranking_ready);
    assert!(!summary.capabilities.theme_override_context_ready);
    assert_eq!(
        summary.blocking_gaps,
        vec![
            "crossFileImportGraph",
            "crossPackageCascadeRanking",
            "themeOverrideContext",
            "unresolvedDesignTokenRefs"
        ]
    );
    assert_eq!(
        summary.next_priorities,
        vec![
            "crossFileImportGraph",
            "crossPackageCascadeRanking",
            "themeOverrideContext"
        ]
    );
    Ok(())
}

#[test]
fn exposes_design_token_occurrence_context_resolution_signal() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
:root {
  --surface: white;
}

.theme {
  --brand: #222;
}

.button {
  color: var(--brand);
  background: var(--surface);
}

.theme .button {
  border-color: var(--brand);
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.resolved_reference_count, 2);
    assert_eq!(summary.unresolved_reference_count, 1);
    assert_eq!(summary.resolution_signal.declaration_fact_count, 2);
    assert_eq!(summary.resolution_signal.reference_fact_count, 3);
    assert_eq!(
        summary.resolution_signal.source_ordered_declaration_count,
        2
    );
    assert_eq!(summary.resolution_signal.source_ordered_reference_count, 3);
    assert_eq!(
        summary
            .resolution_signal
            .occurrence_resolved_reference_count,
        2
    );
    assert_eq!(
        summary
            .resolution_signal
            .occurrence_unresolved_reference_count,
        1
    );
    assert_eq!(summary.resolution_signal.context_matched_reference_count, 2);
    assert_eq!(
        summary.resolution_signal.context_unmatched_reference_count,
        1
    );
    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 2);
    assert_eq!(summary.cascade_ranking_signal.unranked_reference_count, 1);
    assert_eq!(
        summary
            .cascade_ranking_signal
            .source_order_winner_declaration_count,
        2
    );
    assert_eq!(
        summary
            .cascade_ranking_signal
            .source_order_shadowed_declaration_count,
        0
    );
    assert_eq!(summary.resolution_signal.root_declaration_count, 1);
    assert_eq!(
        summary.resolution_signal.selector_scoped_declaration_count,
        1
    );
    assert!(summary.capabilities.occurrence_resolution_signal_ready);
    assert!(summary.capabilities.source_order_signal_ready);
    assert!(summary.capabilities.selector_context_resolution_ready);
    Ok(())
}

#[test]
fn exposes_design_token_source_order_cascade_ranking_signal() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
:root {
  --surface: white;
}

:root {
  --surface: black;
}

.theme {
  --surface: gray;
}

.button {
  color: var(--surface);
}

.theme .button {
  background: var(--surface);
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.status, "same-file-cascade-ranking-seed");
    assert_eq!(summary.declaration_count, 1);
    assert_eq!(summary.reference_count, 1);
    assert_eq!(summary.resolved_reference_count, 1);
    assert_eq!(summary.unresolved_reference_count, 0);
    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 2);
    assert_eq!(summary.cascade_ranking_signal.unranked_reference_count, 0);
    assert_eq!(
        summary
            .cascade_ranking_signal
            .source_order_winner_declaration_count,
        2
    );
    assert_eq!(
        summary
            .cascade_ranking_signal
            .source_order_shadowed_declaration_count,
        2
    );
    assert_eq!(
        summary
            .cascade_ranking_signal
            .repeated_name_declaration_count,
        3
    );
    assert_eq!(summary.cascade_ranking_signal.ranked_references.len(), 2);
    let first_ranked_reference = &summary.cascade_ranking_signal.ranked_references[0];
    assert_eq!(
        first_ranked_reference.reference_name.to_custom_key(),
        PropertyNameV0::canonical_custom_key("--surface")
    );
    assert_eq!(first_ranked_reference.reference_source_order, 0);
    assert_eq!(first_ranked_reference.winner_declaration_source_order, 1);
    assert_eq!(
        first_ranked_reference.shadowed_declaration_source_orders,
        vec![0]
    );
    assert_eq!(first_ranked_reference.candidate_declaration_count, 2);
    let second_ranked_reference = &summary.cascade_ranking_signal.ranked_references[1];
    assert_eq!(
        second_ranked_reference.reference_name.to_custom_key(),
        PropertyNameV0::canonical_custom_key("--surface")
    );
    assert_eq!(second_ranked_reference.reference_source_order, 1);
    assert_eq!(second_ranked_reference.winner_declaration_source_order, 2);
    assert_eq!(
        second_ranked_reference.shadowed_declaration_source_orders,
        vec![0, 1]
    );
    assert_eq!(second_ranked_reference.candidate_declaration_count, 3);
    assert!(summary.capabilities.source_order_cascade_ranking_ready);
    assert!(!summary.capabilities.cross_package_cascade_ranking_ready);
    Ok(())
}

#[test]
fn ranks_design_tokens_with_exact_conditional_context() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#":root { --surface: base; }
@media (min-width: 40rem) {
  :root { --surface: wide; }
  .button { color: var(--surface); }
}
@media (max-width: 20rem) {
  :root { --surface: narrow; }
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 1);
    let ranked_reference = &summary.cascade_ranking_signal.ranked_references[0];
    assert_eq!(
        ranked_reference.reference_name.to_custom_key(),
        PropertyNameV0::canonical_custom_key("--surface")
    );
    assert_eq!(ranked_reference.winner_declaration_source_order, 1);
    assert_eq!(ranked_reference.shadowed_declaration_source_orders, vec![0]);
    assert_eq!(ranked_reference.candidate_declaration_count, 2);
    Ok(())
}

#[test]
fn ranks_theme_context_declarations_ahead_of_later_root_tokens() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
:root {
  --surface: white;
}

[data-theme="dark"] {
  --surface: black;
}

:root {
  --surface: beige;
}

[data-theme="dark"] .button {
  color: var(--surface);
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.status, "same-file-cascade-ranking-seed");
    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 1);
    assert_eq!(
        summary
            .cascade_ranking_signal
            .theme_context_winner_reference_count,
        1
    );
    let ranked_reference = &summary.cascade_ranking_signal.ranked_references[0];
    assert_eq!(
        ranked_reference.reference_name.to_custom_key(),
        PropertyNameV0::canonical_custom_key("--surface")
    );
    assert_eq!(ranked_reference.winner_declaration_source_order, 1);
    assert_eq!(
        ranked_reference.shadowed_declaration_source_orders,
        vec![0, 2]
    );
    assert_eq!(ranked_reference.winner_context_kind, "selector");
    assert!(summary.capabilities.theme_override_context_ready);
    assert!(!summary.blocking_gaps.contains(&"themeOverrideContext"));
    assert!(!summary.next_priorities.contains(&"themeOverrideContext"));
    Ok(())
}

#[test]
fn ranks_unlayered_design_tokens_above_later_layered_tokens() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
.button {
  --surface: unlayered;
}

@layer components {
  .button {
    --surface: layered;
    color: var(--surface);
  }
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 1);
    let ranked_reference = &summary.cascade_ranking_signal.ranked_references[0];
    assert_eq!(
        ranked_reference.reference_name.to_custom_key(),
        PropertyNameV0::canonical_custom_key("--surface")
    );
    assert_eq!(ranked_reference.winner_declaration_source_order, 0);
    // Unlayered ranks are opaque ordering tokens, not layer-count magnitudes.
    assert_eq!(ranked_reference.winner_declaration_layer_rank, i32::MAX);
    assert_eq!(ranked_reference.winner_declaration_layer_name, None);
    assert_eq!(ranked_reference.winner_layer_resolution_status, "unlayered");
    assert_eq!(ranked_reference.shadowed_declaration_source_orders, vec![1]);
    Ok(())
}

#[test]
fn ranks_named_layer_order_above_later_layer_source_order() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        r#"
@layer reset, components;

@layer components {
  .button {
    --surface: components;
  }
}

@layer reset {
  .button {
    --surface: reset;
    color: var(--surface);
  }
}
"#,
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;

    let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;

    assert_eq!(summary.cascade_ranking_signal.ranked_reference_count, 1);
    let ranked_reference = &summary.cascade_ranking_signal.ranked_references[0];
    assert_eq!(
        ranked_reference.reference_name.to_custom_key(),
        PropertyNameV0::canonical_custom_key("--surface")
    );
    assert_eq!(ranked_reference.winner_declaration_source_order, 0);
    assert_eq!(ranked_reference.winner_declaration_layer_rank, 1);
    assert_eq!(
        ranked_reference.winner_declaration_layer_name.as_deref(),
        Some("components")
    );
    assert_eq!(
        ranked_reference.winner_layer_resolution_status,
        "resolvedLayer"
    );
    assert_eq!(ranked_reference.shadowed_declaration_source_orders, vec![1]);
    Ok(())
}

#[test]
fn discloses_unmodeled_design_token_importance_without_ranking_it() -> Result<(), String> {
    for source in [
        ".button { --surface: normal; --surface: important !important; color: var(--surface); }",
        ".button { --surface: important !important; --surface: normal; color: var(--surface); }",
    ] {
        let sheet = parse_style_module("Component.module.css", source)
            .ok_or_else(|| "CSS module path should parse".to_string())?;
        let summary = summarize_style_semantic_boundary(&sheet).design_token_semantics;
        let ranked_reference = &summary.cascade_ranking_signal.ranked_references[0];

        assert_eq!(
            ranked_reference.winner_declaration_source_order, 1,
            "reversion: threading source-text importance into the ranking key manufactures a definite importance model that the parser facts do not carry"
        );
        assert_eq!(
            ranked_reference.winner_importance_status,
            "importanceUnmodeled"
        );
        assert_eq!(
            ranked_reference.winner_source_order_status,
            "singleFileOrdinal"
        );
    }
    Ok(())
}

#[test]
fn design_token_workspace_provenance_is_permutation_invariant_and_load_bearing()
-> Result<(), String> {
    let sheet = parse_style_module("Component.module.css", ".button { color: var(--brand); }")
        .ok_or_else(|| "CSS module path should parse".to_string())?;
    let workspace_candidate = |file_path: &str, value: &str, import_graph_distance: usize| {
        DesignTokenWorkspaceDeclarationFactV0 {
            file_path: file_path.to_string(),
            name: AuthoredPropertyTextV0::new("--brand"),
            property_key: PropertyNameV0::canonical_custom_key("--brand"),
            value: value.to_string(),
            source_order: 0,
            import_graph_distance: Some(import_graph_distance),
            import_graph_order: Some(0),
            byte_span: ParserByteSpanV0::default(),
            range: ParserRangeV0::default(),
            selector_contexts: vec![".button".to_string()],
            condition_context: Vec::new(),
            layer_names: Vec::new(),
            under_media: false,
            under_supports: false,
            under_layer: false,
        }
    };
    let near = workspace_candidate("/tmp/a-near.css", "near", 1);
    let far = workspace_candidate("/tmp/z-far.css", "far", 2);

    // Both candidates intentionally tie on source_order. Without that
    // precondition CascadeKey::Ord decides before module provenance is read.
    for candidates in [
        vec![near.clone(), far.clone()],
        vec![far.clone(), near.clone()],
    ] {
        let summary = summarize_style_semantic_graph_for_path_with_workspace_declarations(
            &sheet,
            &sample_engine_input(),
            Some("/tmp/Component.module.css"),
            &candidates,
        );
        let ranked_reference = &summary
            .design_token_semantics
            .cascade_ranking_signal
            .ranked_references[0];
        assert_eq!(
            ranked_reference.winner_declaration_file_path.as_deref(),
            Some("/tmp/a-near.css"),
            "reversion: sorting candidates before selection hides the input-order dependency instead of fixing provenance ranking"
        );
        assert_eq!(ranked_reference.winner_import_graph_distance, Some(1));
    }

    let far_promoted = workspace_candidate("/tmp/z-far.css", "far", 0);
    let summary = summarize_style_semantic_graph_for_path_with_workspace_declarations(
        &sheet,
        &sample_engine_input(),
        Some("/tmp/Component.module.css"),
        &[near, far_promoted],
    );
    let ranked_reference = &summary
        .design_token_semantics
        .cascade_ranking_signal
        .ranked_references[0];
    assert_eq!(
        ranked_reference.winner_declaration_file_path.as_deref(),
        Some("/tmp/z-far.css"),
        "reversion: ignoring import_graph_distance leaves the near candidate selected"
    );
    assert_eq!(ranked_reference.winner_import_graph_distance, Some(0));
    Ok(())
}

#[test]
fn design_token_full_tie_pins_local_before_workspace_chain_order() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.css",
        ".button { --brand: local; color: var(--brand); }",
    )
    .ok_or_else(|| "CSS module path should parse".to_string())?;
    let workspace_candidate = DesignTokenWorkspaceDeclarationFactV0 {
        file_path: "/tmp/workspace.css".to_string(),
        name: AuthoredPropertyTextV0::new("--brand"),
        property_key: PropertyNameV0::canonical_custom_key("--brand"),
        value: "workspace".to_string(),
        source_order: 0,
        import_graph_distance: Some(0),
        import_graph_order: Some(0),
        byte_span: ParserByteSpanV0::default(),
        range: ParserRangeV0::default(),
        selector_contexts: vec![".button".to_string()],
        condition_context: Vec::new(),
        layer_names: Vec::new(),
        under_media: false,
        under_supports: false,
        under_layer: false,
    };

    let summary = summarize_style_semantic_graph_for_path_with_workspace_declarations(
        &sheet,
        &sample_engine_input(),
        Some("/tmp/Component.module.css"),
        &[workspace_candidate],
    );
    let ranked_reference = &summary
        .design_token_semantics
        .cascade_ranking_signal
        .ranked_references[0];

    assert_eq!(
        ranked_reference.winner_declaration_file_path, None,
        "the public API admits a full tie, so local-before-workspace chain order is structural"
    );
    Ok(())
}

#[test]
fn exposes_lossless_cst_contract_for_precise_consumers() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".button { color: red; }")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;

    let parser_facts = summarize_parser_contract_facts(&sheet);
    let contract = summarize_lossless_cst_contract(&parser_facts.lossless_cst);

    assert_eq!(contract.product, "omena-semantic.lossless-cst-contract");
    assert!(contract.span_invariants.byte_span_contract_ready);
    assert!(contract.consumer_readiness.precise_rename_base_ready);
    assert!(contract.consumer_readiness.formatter_base_ready);
    assert!(!contract.consumer_readiness.recovery_diagnostics_observed);
    Ok(())
}

#[test]
fn exposes_source_input_evidence_for_reference_identity_and_certainty_reasons() {
    let evidence = summarize_source_input_evidence(&sample_engine_input());

    assert_eq!(evidence.product, "omena-semantic.source-input-evidence");
    assert_eq!(evidence.reference_site_identity.status, "ready");
    assert_eq!(evidence.reference_site_identity.reference_site_count, 2);
    assert_eq!(
        evidence.reference_site_identity.direct_reference_site_count,
        1
    );
    assert_eq!(
        evidence
            .reference_site_identity
            .expanded_reference_site_count,
        1
    );
    assert_eq!(
        evidence.reference_site_identity.editable_direct_site_count,
        1
    );
    assert_eq!(evidence.certainty_reason.status, "ready");
    assert_eq!(evidence.certainty_reason.expression_count, 2);
    assert_eq!(evidence.certainty_reason.exact_count, 1);
    assert_eq!(evidence.certainty_reason.inferred_count, 1);
    assert_eq!(evidence.binding_origin.status, "ready");
    assert_eq!(evidence.binding_origin.expression_count, 2);
    assert_eq!(evidence.binding_origin.direct_class_name_count, 1);
    assert_eq!(evidence.binding_origin.root_binding_count, 1);
    assert_eq!(
        evidence
            .binding_origin
            .expression_kind_counts
            .get("literal"),
        Some(&1)
    );
    assert_eq!(evidence.style_module_edge.status, "ready");
    assert_eq!(evidence.style_module_edge.source_style_edge_count, 2);
    assert_eq!(evidence.style_module_edge.distinct_style_module_count, 1);
    assert_eq!(
        evidence.style_module_edge.missing_style_document_edge_count,
        0
    );
    assert_eq!(evidence.value_domain_explanation.status, "ready");
    assert_eq!(evidence.value_domain_explanation.expression_count, 2);
    assert_eq!(evidence.value_domain_explanation.exact_expression_count, 1);
    assert_eq!(
        evidence
            .value_domain_explanation
            .constrained_expression_count,
        1
    );
    assert_eq!(evidence.value_domain_explanation.finite_value_count, 1);
    assert_eq!(evidence.value_domain_explanation.derivation_count, 2);
    assert_eq!(evidence.value_domain_explanation.derivation_step_count, 2);
    assert_eq!(
        evidence
            .value_domain_explanation
            .derivation_product_counts
            .get("omena-abstract-value.reduced-class-value-derivation"),
        Some(&2)
    );
    assert_eq!(
        evidence
            .value_domain_explanation
            .derivation_reduced_kind_counts
            .get("exact"),
        Some(&1)
    );
    assert_eq!(
        evidence
            .value_domain_explanation
            .derivation_reduced_kind_counts
            .get("prefix"),
        Some(&1)
    );
    assert_eq!(
        evidence
            .value_domain_explanation
            .derivation_operation_counts
            .get("baseFromFacts"),
        Some(&2)
    );
    assert_eq!(
        evidence
            .certainty_reason
            .reason_counts
            .get("single selector matched"),
        Some(&1)
    );
    assert_eq!(
        evidence
            .certainty_reason
            .reason_counts
            .get("constrained runtime shape matched a bounded selector set"),
        Some(&1)
    );
}

#[test]
fn source_input_evidence_upgrades_promotion_evidence_gaps() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".button { color: red; }")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let parser_facts = summarize_parser_contract_facts(&sheet);
    let semantic_facts = summarize_style_semantic_facts(&sheet);
    let evidence = summarize_semantic_promotion_evidence_with_source_input(
        &parser_facts,
        &semantic_facts,
        &sample_engine_input(),
    );

    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "referenceSiteIdentity")
            .map(|item| item.status),
        Some("ready")
    );
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "bindingOrigin")
            .map(|item| item.status),
        Some("ready")
    );
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "styleModuleEdge")
            .map(|item| item.status),
        Some("ready")
    );
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "valueDomainExplanation")
            .map(|item| item.status),
        Some("ready")
    );
    assert_eq!(
        evidence
            .items
            .iter()
            .find(|item| item.evidence == "certaintyReason")
            .map(|item| item.status),
        Some("ready")
    );
    assert!(evidence.blocking_gaps.is_empty());
    assert!(evidence.next_priorities.is_empty());
    Ok(())
}

#[test]
fn exposes_style_semantic_graph_with_source_backed_promotion_evidence() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".button { color: red; }")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());

    assert_eq!(graph.product, "omena-semantic.style-semantic-graph");
    assert_eq!(graph.language, "scss");
    assert_eq!(
        graph.selector_reference_engine.product,
        "omena-semantic.selector-references"
    );
    assert_eq!(graph.selector_reference_engine.selector_count, 2);
    assert_eq!(graph.selector_reference_engine.referenced_selector_count, 2);
    assert_eq!(graph.selector_reference_engine.total_reference_sites, 2);
    assert_eq!(graph.source_input_evidence.binding_origin.status, "ready");
    assert_eq!(
        graph
            .promotion_evidence
            .items
            .iter()
            .filter(|item| item.status == "gap")
            .count(),
        0
    );
    assert!(graph.promotion_evidence.blocking_gaps.is_empty());
    assert!(
        graph
            .lossless_cst_contract
            .span_invariants
            .byte_span_contract_ready
    );
    Ok(())
}

#[test]
fn summarizes_style_semantic_graph_from_source_for_host_consumers() -> Result<(), String> {
    let graph = summarize_style_semantic_graph_from_source(
        "/tmp/Component.module.scss",
        ".button { color: red; }",
        &sample_engine_input(),
    )
    .ok_or_else(|| "expected style semantic graph".to_string())?;

    assert_eq!(graph.product, "omena-semantic.style-semantic-graph");
    assert_eq!(graph.language, "scss");
    assert_eq!(
        graph.selector_identity_engine.product,
        "omena-semantic.selector-identity"
    );
    assert_eq!(
        graph.selector_reference_engine.style_path,
        Some("/tmp/Component.module.scss".to_string())
    );
    assert_eq!(graph.selector_reference_engine.selector_count, 2);

    Ok(())
}

#[test]
fn style_semantic_graph_includes_css_modules_parser_fact_seed() -> Result<(), String> {
    let graph = summarize_style_semantic_graph_from_source(
            "/tmp/Component.module.scss",
            "@value primary: #fff; @value accent: primary; @value secondary as localSecondary from \"./tokens.module.scss\"; :export { primary: #fff; forwarded: imported; } :import(\"./tokens.css\") { imported: primary; } @keyframes fade { to { opacity: 1; } } .card { composes: base utility from \"./base.module.scss\"; animation: fade 1s; }",
            &sample_engine_input(),
        )
        .ok_or_else(|| "expected style semantic graph".to_string())?;

    let css_modules = graph.css_modules_semantics;
    assert_eq!(css_modules.product, "omena-semantic.css-modules-semantics");
    assert_eq!(css_modules.status, "parserFactSeed");
    assert_eq!(css_modules.resolution_scope, "perFileFactSummary");
    assert_eq!(css_modules.class_export_names, vec!["card"]);
    assert_eq!(css_modules.composes_edge_seed_count, 1);
    assert_eq!(css_modules.composes_external_edge_count, 1);
    assert_eq!(css_modules.composes_local_edge_count, 0);
    assert_eq!(css_modules.composes_global_edge_count, 0);
    assert_eq!(css_modules.composes_target_names, vec!["base", "utility"]);
    assert_eq!(
        css_modules.composes_import_sources,
        vec!["./base.module.scss"]
    );
    assert_eq!(
        css_modules.value_definition_names,
        vec!["accent", "localSecondary", "primary"]
    );
    assert_eq!(
        css_modules.value_reference_names,
        vec!["primary", "secondary"]
    );
    assert_eq!(
        css_modules.value_import_sources,
        vec!["./tokens.module.scss"]
    );
    assert_eq!(css_modules.value_import_edge_count, 1);
    assert_eq!(css_modules.value_definition_edge_count, 1);
    assert_eq!(css_modules.value_edge_seed_count, 2);
    assert_eq!(css_modules.icss_export_names, vec!["forwarded", "primary"]);
    assert_eq!(css_modules.icss_import_local_names, vec!["imported"]);
    assert_eq!(css_modules.icss_import_remote_names, vec!["primary"]);
    assert_eq!(css_modules.icss_import_sources, vec!["./tokens.css"]);
    assert_eq!(css_modules.icss_import_edge_count, 1);
    assert_eq!(css_modules.icss_export_edge_count, 1);
    assert_eq!(css_modules.icss_edge_seed_count, 2);
    assert_eq!(css_modules.keyframe_names, vec!["fade"]);
    assert_eq!(css_modules.animation_reference_names, vec!["fade"]);
    assert!(css_modules.capabilities.parser_fact_surface_ready);
    assert!(css_modules.capabilities.per_file_symbol_summary_ready);
    assert!(css_modules.capabilities.cross_file_resolution_ready);
    assert!(css_modules.capabilities.composes_closure_ready);
    assert!(css_modules.capabilities.value_graph_resolution_ready);
    assert!(css_modules.capabilities.cycle_detection_ready);
    assert!(css_modules.next_priorities.is_empty());

    Ok(())
}

#[test]
fn theory_observation_harness_reports_ready_semantic_graph() -> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        ".button { &__icon { color: red; } }",
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());
    let observation = summarize_theory_observation_harness(&graph);

    assert_eq!(
        observation.product,
        "omena-semantic.theory-observation-harness"
    );
    assert_eq!(
        observation.graph_product,
        "omena-semantic.style-semantic-graph"
    );
    assert_eq!(observation.selector_identity.status, "ready");
    assert_eq!(observation.selector_identity.observed_selector_count, 2);
    assert_eq!(
        observation.selector_identity.rewrite_blocked_selector_count,
        0
    );
    assert!(observation.selector_identity.rename_safe);
    assert_eq!(observation.source_evidence.status, "ready");
    assert_eq!(observation.source_evidence.reference_site_count, 2);
    assert_eq!(
        observation
            .source_evidence
            .certainty_reason_counts
            .get("single selector matched"),
        Some(&1)
    );
    assert_eq!(observation.downstream_readiness.status, "ready");
    assert!(observation.downstream_readiness.downstream_check_ready);
    assert!(observation.downstream_readiness.precise_rename_ready);
    assert_eq!(observation.coupling_boundary.generic_observation_count, 4);
    assert_eq!(
        observation.coupling_boundary.cme_coupled_observation_count,
        2
    );
    assert_eq!(
        observation.coupling_boundary.split_recommendation,
        "keep-integrated-observe-boundary"
    );
    assert!(observation.blocking_gaps.is_empty());
    assert_eq!(
        observation.next_priorities,
        vec!["externalCorpus", "traitDogfooding"]
    );

    let contract = summarize_theory_observation_contract(&graph);
    assert_eq!(
        contract.product,
        "omena-semantic.theory-observation-contract"
    );
    assert_eq!(
        contract.observation_product,
        "omena-semantic.theory-observation-harness"
    );
    assert!(contract.ready);
    assert!(contract.publish_ready);
    assert_eq!(contract.selector_identity_status, "ready");
    assert_eq!(contract.source_evidence_status, "ready");
    assert_eq!(contract.downstream_readiness_status, "ready");
    assert!(contract.blocking_gaps.is_empty());
    assert!(contract.publish_blocking_gaps.is_empty());
    assert!(contract.observation_gaps.is_empty());
    assert_eq!(contract, graph.summarize_theory_observation_contract());
    Ok(())
}

#[test]
fn theory_observation_harness_marks_rewrite_blockers_without_hiding_graph_readiness()
-> Result<(), String> {
    let sheet = parse_style_module(
        "Component.module.scss",
        r#"
.button {
  &.active {}
}
"#,
    )
    .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let graph = summarize_style_semantic_graph(&sheet, &sample_engine_input());
    let observation = summarize_theory_observation_harness(&graph);

    assert_eq!(observation.selector_identity.status, "partial");
    assert_eq!(
        observation.selector_identity.rewrite_blocked_selector_count,
        1
    );
    assert_eq!(
        observation.selector_identity.blockers,
        vec!["nested-expansion"]
    );
    assert!(observation.downstream_readiness.downstream_check_ready);
    assert!(!observation.downstream_readiness.precise_rename_ready);
    assert_eq!(observation.downstream_readiness.status, "partial");
    assert_eq!(
        observation.blocking_gaps,
        vec!["selectorRewriteSafety", "downstreamReadiness"]
    );

    let contract = graph.summarize_theory_observation_contract();
    assert!(!contract.ready);
    assert!(!contract.publish_ready);
    assert_eq!(
        contract.blocking_gaps,
        vec!["selectorRewriteSafety", "downstreamReadiness"]
    );
    assert_eq!(
        contract.publish_blocking_gaps,
        vec!["selectorRewriteSafety"]
    );
    assert_eq!(contract.observation_gaps, vec!["downstreamReadiness"]);
    Ok(())
}

#[test]
fn theory_observation_harness_exposes_cme_coupling_gaps() -> Result<(), String> {
    let sheet = parse_style_module("Component.module.scss", ".button { color: red; }")
        .ok_or_else(|| "SCSS module path should parse".to_string())?;
    let graph = summarize_style_semantic_graph(&sheet, &empty_engine_input());
    let observation = summarize_theory_observation_harness(&graph);

    assert_eq!(observation.selector_identity.status, "ready");
    assert_eq!(observation.source_evidence.status, "gap");
    assert_eq!(observation.source_evidence.reference_site_count, 0);
    assert_eq!(
        observation
            .source_evidence
            .explainable_certainty_reason_count,
        0
    );
    assert_eq!(observation.downstream_readiness.status, "gap");
    assert_eq!(
        observation.blocking_gaps,
        vec!["sourceEvidence", "downstreamReadiness"]
    );
    assert_eq!(
        observation.coupling_boundary.generic_surfaces,
        vec![
            "parserSemanticFacts",
            "designTokenSemantics",
            "selectorIdentity",
            "losslessCstContract"
        ]
    );
    assert_eq!(
        observation.coupling_boundary.cme_coupled_surfaces,
        vec!["sourceInputEvidence", "promotionEvidenceWithSourceInput"]
    );
    let contract = graph.summarize_theory_observation_contract();
    assert!(!contract.ready);
    assert!(contract.publish_ready);
    assert!(contract.publish_blocking_gaps.is_empty());
    assert_eq!(
        contract.observation_gaps,
        vec!["sourceEvidence", "downstreamReadiness"]
    );
    Ok(())
}

fn sample_engine_input() -> EngineInputV2 {
    EngineInputV2 {
        workspace: None,
        version: "2".to_string(),
        sources: vec![SourceAnalysisInputV2 {
            file_path: "/tmp/Component.tsx".to_string(),
            document: SourceDocumentV2 {
                file_path: None,
                style_imports: None,
                class_expressions: vec![
                    ClassExpressionInputV2 {
                        id: "expr-literal".to_string(),
                        kind: "literal".to_string(),
                        scss_module_path: "/tmp/Component.module.scss".to_string(),
                        range: range(4, 12, 4, 18),
                        class_name: Some("button".to_string()),
                        root_binding_decl_id: None,
                        access_path: None,
                    },
                    ClassExpressionInputV2 {
                        id: "expr-prefix".to_string(),
                        kind: "symbolRef".to_string(),
                        scss_module_path: "/tmp/Component.module.scss".to_string(),
                        range: range(5, 12, 5, 24),
                        class_name: None,
                        root_binding_decl_id: Some("decl-prefix".to_string()),
                        access_path: None,
                    },
                ],
            },
        }],
        styles: vec![StyleAnalysisInputV2 {
            file_path: "/tmp/Component.module.scss".to_string(),
            source: None,
            document: StyleDocumentV2 {
                file_path: None,
                selectors: vec![
                    StyleSelectorV2 {
                        name: "button".to_string(),
                        view_kind: "canonical".to_string(),
                        canonical_name: Some("button".to_string()),
                        range: range(0, 1, 0, 7),
                        nested_safety: Some("flat".to_string()),
                        composes: None,
                        bem_suffix: None,
                    },
                    StyleSelectorV2 {
                        name: "button--primary".to_string(),
                        view_kind: "canonical".to_string(),
                        canonical_name: Some("button--primary".to_string()),
                        range: range(1, 1, 1, 16),
                        nested_safety: Some("flat".to_string()),
                        composes: None,
                        bem_suffix: None,
                    },
                ],
            },
        }],
        type_facts: vec![
            TypeFactEntryV2 {
                file_path: "/tmp/Component.tsx".to_string(),
                expression_id: "expr-literal".to_string(),
                facts: StringTypeFactsV2 {
                    kind: "exact".to_string(),
                    constraint_kind: None,
                    values: Some(vec!["button".to_string()]),
                    prefix: None,
                    suffix: None,
                    min_len: None,
                    max_len: None,
                    char_must: None,
                    char_may: None,
                    may_include_other_chars: None,
                    provenance: None,
                },
                control_flow_graph: None,
            },
            TypeFactEntryV2 {
                file_path: "/tmp/Component.tsx".to_string(),
                expression_id: "expr-prefix".to_string(),
                facts: StringTypeFactsV2 {
                    kind: "constrained".to_string(),
                    constraint_kind: Some("prefix".to_string()),
                    values: None,
                    prefix: Some("button--".to_string()),
                    suffix: None,
                    min_len: None,
                    max_len: None,
                    char_must: None,
                    char_may: None,
                    may_include_other_chars: None,
                    provenance: None,
                },
                control_flow_graph: None,
            },
        ],
    }
}

fn empty_engine_input() -> EngineInputV2 {
    EngineInputV2 {
        workspace: None,
        version: "2".to_string(),
        sources: Vec::new(),
        styles: Vec::new(),
        type_facts: Vec::new(),
    }
}

fn range(
    start_line: usize,
    start_character: usize,
    end_line: usize,
    end_character: usize,
) -> RangeV2 {
    RangeV2 {
        start: PositionV2 {
            line: start_line,
            character: start_character,
        },
        end: PositionV2 {
            line: end_line,
            character: end_character,
        },
    }
}

#[test]
fn parser_position_uses_utf16_columns_for_non_ascii() {
    // Regression for the byte-offset-vs-UTF-16 column divergence (same bug class
    // as closed issue #40, tsgo position encoding): a multi-byte character before
    // the offset must count as its UTF-16 width, not its UTF-8 byte length.
    // "한글" = 2 chars, 3 UTF-8 bytes each (6 bytes), 1 UTF-16 code unit each.
    let pos = super::parser_position_for_byte_offset("한글x", 6);
    assert_eq!(pos.line, 0);
    assert_eq!(pos.character, 2, "two UTF-16 units, not six bytes");

    // Astral scalar U+1F600 is 4 UTF-8 bytes and 2 UTF-16 code units (surrogate pair).
    let astral = super::parser_position_for_byte_offset("😀y", 4);
    assert_eq!(astral.character, 2);

    // Column resets after a newline: 'b' sits one UTF-16 unit into line 1.
    let multiline = super::parser_position_for_byte_offset("a\n가b", 5);
    assert_eq!(multiline.line, 1);
    assert_eq!(multiline.character, 1);
}

#[test]
fn sass_layer_scope_keeps_an_empty_first_layer_and_rejects_unknown_topology() {
    let contract = |source| {
        summarize_omena_parser_style_semantic_boundary_from_source("layers.scss", source)
            .semantic_facts
            .context_index
            .layer_index
    };
    let source = "@layer a{@at-root (without: layer){@layer b{.k{top:0}}} .btn{color:red}} @layer b{.btn{color:green}}";
    let layers = contract(source);
    // Dart Sass emits an empty @layer a {} before b, even with no earlier declarations.
    assert!(layers.topology_complete);
    assert_eq!(
        layers
            .order_nodes
            .iter()
            .map(|n| n.canonical_name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    let variant = source.replace("without: layer", "without: $kind");
    let unknown = contract(&variant);
    assert!(!unknown.topology_complete);
    assert_eq!(unknown.unresolved_topology_count, 1);
    assert!(
        contract("@layer a{.box{margin:0}} .x{@at-root (without: $kind){.y{color:red}}}")
            .topology_complete
    );
}
