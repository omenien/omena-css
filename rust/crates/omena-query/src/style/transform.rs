use super::*;
use omena_cascade::SupportsTargetCapabilityV0;
use omena_parser::{
    ClosedWorldBundleBuildErrorV0, ClosedWorldBundleV0, ClosedWorldComposesScanStateV0,
    ClosedWorldModuleMetadataV0, ClosedWorldSourcePrecisionSummaryV0, OpenWorldSnapshotV0,
};
#[cfg(test)]
use omena_query_transform_runner::{
    BundleResolutionAuthorityV0, TransformBundleModuleInputV0, link_omena_transform_bundle_modules,
    link_resolved_bundle, materialize_omena_transform_bundle_linked_stylesheet,
};
use omena_query_transform_runner::{
    CssModuleTokenOwnershipCensusV0, TransformClassNameRewriteV0,
    TransformCssModuleComposesResolutionV0, TransformModuleCssModuleContextV0,
    transform_pass_requires_closed_world_bundle, transform_pass_sort_ordinal,
};
#[allow(deprecated)]
use omena_query_transform_runner::{
    EmissionOrderingPolicyV0, InstanceReachabilityDerivationV0, LinkedEmissionArtifactV0,
    LinkedEmissionSegmentV0, LinkedStylesheetWithEmissionItemsV0,
    TransformBundleDependencyResolutionV0, TransformBundleEdgeKind,
    TransformBundleEmissionAdmissionV0, TransformBundleEmissionItemProjectionV0,
    TransformBundleInstanceReachabilityInputV0, TransformBundleLinkErrorV0,
    TransformBundleLinkOptionsV0, TransformBundleLinkerProjectionV0,
    TransformBundleParsedModuleInputV0, TransformBundleReachabilityAnalysisV0,
    TransformBundleReachabilityUnanalyzedCauseV0, TransformBundleResolvedDependencyV0,
    TransformBundleSemanticReachabilityInputV0, TransformBundleTransformedModuleV0,
    TransformModuleQualifiedExecutionErrorV0, bundle_edge_is_module_dependency,
    classify_transform_reachability_precision,
    evaluate_omena_transform_bundle_projection_emission_admission_with_resolved_dependencies_and_options,
    execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle_and_retained_class_names,
    link_omena_transform_bundle_projection_with_resolved_dependencies_and_options,
    normalize_omena_transform_bundle_path,
    project_omena_transform_bundle_linker_and_emission_items_from_parsed_modules_with_instance_reachability,
    project_omena_transform_bundle_linker_inputs_from_parsed_modules,
    rewrite_omena_transform_bundle_asset_urls_in_source,
};
use omena_sif::normalize_omena_sif_location_spelling_v1;
use std::path::{Path, PathBuf};

use super::parser_facade::{
    lex_omena_query_omena_parser_style_source, omena_parser_dialect_for_style_path,
    parse_omena_query_omena_parser_style_source,
};

#[cfg(test)]
mod carrier_hygiene_assertions;
mod context;
mod module_build;
mod usage_evidence;
pub(crate) use module_build::{build_resident_module, verify_projected_tokens};
mod css_modules;
mod token_integrity;
pub(super) use css_modules::{
    derive_class_name_rewrites_for_module_instance, module_instance_key_relative_to_root,
    style_path_is_css_module_path,
};
mod design_tokens;
mod imports;
mod static_stylesheet;

use context::TransformResolutionContext;
pub use context::{
    derive_omena_query_module_reachability_from_engine_input,
    summarize_omena_query_transform_context_from_engine_input,
};

use context::{
    css_identifier_names_match, dedupe_custom_property_names,
    derive_omena_query_transform_context_from_engine_input, find_target_style_source,
    merge_target_options_transform_context, merge_transform_context,
    summarize_omena_query_transform_context_from_sources_with_resolution_context,
};
use imports::resolve_import_inline_replacement_for_transform_context;
use static_stylesheet::derive_static_scss_module_configurable_variable_names_for_transform_context;

pub(super) struct StaticScssModuleResolutionConfigurationEvidence {
    pub(super) configuration_signature: String,
    pub(super) configuration_variable_count: usize,
    pub(super) configuration_variable_names: Vec<String>,
    pub(super) module_instance_identity_key: Option<String>,
}

pub(super) fn derive_static_scss_module_resolution_configuration_evidence(
    style_source: &str,
    edge_kind: &str,
    rule_ordinal: usize,
    resolved_style_path: Option<&str>,
) -> StaticScssModuleResolutionConfigurationEvidence {
    let at_keyword = match edge_kind {
        "sassUse" => Some("@use"),
        "sassForward" => Some("@forward"),
        _ => None,
    };
    let variable_overrides = match at_keyword {
        Some("@forward") => {
            omena_semantic::derive_sass_module_forward_variable_override_values_at_ordinal(
                style_source,
                rule_ordinal,
            )
        }
        Some(at_keyword) => omena_semantic::derive_sass_module_rule_variable_overrides_at_ordinal(
            style_source,
            at_keyword,
            rule_ordinal,
        ),
        None => BTreeMap::new(),
    };
    let module_instance_identity_key =
        at_keyword
            .and(resolved_style_path)
            .map(|resolved_style_path| {
                omena_semantic::summarize_sass_module_instance_identity_key(
                    resolved_style_path,
                    &variable_overrides,
                )
            });

    StaticScssModuleResolutionConfigurationEvidence {
        configuration_signature: omena_semantic::summarize_sass_module_configuration_signature(
            &variable_overrides,
        ),
        configuration_variable_count: variable_overrides.len(),
        configuration_variable_names: variable_overrides.keys().cloned().collect(),
        module_instance_identity_key,
    }
}

pub(super) fn derive_static_scss_module_configurable_variable_names_for_resolution(
    style_path: &str,
    style_source: &str,
    context: &super::QuerySassModuleGraphConfigurationResolver<'_>,
) -> BTreeSet<String> {
    derive_static_scss_module_configurable_variable_names_for_transform_context(
        style_path,
        style_source,
        context.available_style_paths,
        context.source_by_path,
        TransformResolutionContext {
            sass_load_paths: context.sass_load_paths,
            selected: None,
            preprocessed_css_paths: &[],
            package_manifests: context.package_manifests,
            bundler_path_mappings: context.bundler_path_mappings,
            tsconfig_path_mappings: context.tsconfig_path_mappings,
            disk_style_path_identities: &[],
            resolver_identity_index: None,
        },
    )
}

pub fn summarize_omena_query_transform_plan_from_source(
    style_path: &str,
    style_source: &str,
    target_label: &str,
    target_support: OmenaQueryTargetFeatureSupportV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    print_options: OmenaQueryTransformPrintOptionsV0,
) -> OmenaQueryTransformPlanSummaryV0 {
    summarize_omena_query_transform_plan_from_source_with_context(
        style_path,
        style_source,
        target_label,
        target_support,
        target_options,
        print_options,
        &TransformExecutionContextV0::default(),
    )
}

pub fn summarize_omena_query_transform_plan_from_source_with_context(
    style_path: &str,
    style_source: &str,
    target_label: &str,
    target_support: OmenaQueryTargetFeatureSupportV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    print_options: OmenaQueryTransformPrintOptionsV0,
    context: &TransformExecutionContextV0,
) -> OmenaQueryTransformPlanSummaryV0 {
    let dialect = context_dialect(style_path, context);
    let bundle = summarize_omena_transform_bundle_from_source(style_path, style_source, dialect);
    let target = plan_target_transforms(target_label, target_support, target_options);
    let mut execution_context = merge_target_options_transform_context(
        &preview_transform_context(style_path, context).without_usage_authority(),
        target_options,
    );
    execution_context.supports_target_capability = Some(
        supports_target_capability_from_feature_support(target_support),
    );
    summarize_omena_query_transform_plan_from_parts(TransformPlanPartsV0 {
        style_path,
        style_source,
        dialect,
        bundle,
        target,
        target_query: None,
        print_options,
        context: &execution_context,
    })
}

pub fn summarize_omena_query_transform_plan_from_target_query(
    style_path: &str,
    style_source: &str,
    target_query: &str,
    target_options: OmenaQueryTargetTransformOptionsV0,
    print_options: OmenaQueryTransformPrintOptionsV0,
) -> OmenaQueryTransformPlanSummaryV0 {
    summarize_omena_query_transform_plan_from_target_query_with_context(
        style_path,
        style_source,
        target_query,
        target_options,
        print_options,
        &TransformExecutionContextV0::default(),
    )
}

pub fn summarize_omena_query_transform_plan_from_target_query_with_context(
    style_path: &str,
    style_source: &str,
    target_query: &str,
    target_options: OmenaQueryTargetTransformOptionsV0,
    print_options: OmenaQueryTransformPrintOptionsV0,
    context: &TransformExecutionContextV0,
) -> OmenaQueryTransformPlanSummaryV0 {
    let dialect = context_dialect(style_path, context);
    let bundle = summarize_omena_transform_bundle_from_source(style_path, style_source, dialect);
    let target_query_plan = plan_target_transforms_from_query(target_query, target_options);
    let target = target_query_plan.transform_plan.clone();
    let mut execution_context = merge_target_options_transform_context(
        &preview_transform_context(style_path, context).without_usage_authority(),
        target_options,
    );
    apply_target_evidence(&target_query_plan, &mut execution_context);
    summarize_omena_query_transform_plan_from_parts(TransformPlanPartsV0 {
        style_path,
        style_source,
        dialect,
        bundle,
        target,
        target_query: Some(target_query_plan),
        print_options,
        context: &execution_context,
    })
}

struct TransformPlanPartsV0<'a> {
    style_path: &'a str,
    style_source: &'a str,
    dialect: OmenaParserStyleDialect,
    bundle: TransformBundleSourceSummaryV0,
    target: TransformTargetPlanV0,
    target_query: Option<OmenaQueryTransformTargetQueryPlanV0>,
    print_options: OmenaQueryTransformPrintOptionsV0,
    context: &'a TransformExecutionContextV0,
}

pub struct OmenaQueryBundlePlanInputV0<'a> {
    pub target_style_path: &'a str,
    pub style_sources: &'a [OmenaQueryStyleSourceInputV0],
    pub source_map_sources: &'a [OmenaQueryStyleSourceInputV0],
    pub requested_pass_ids: &'a [String],
    pub context: &'a TransformExecutionContextV0,
    pub resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
    pub asset_rewrites: Vec<TransformBundleAssetUrlRewriteSummaryV0>,
    pub bundle_entry_style_paths: &'a [String],
}

/// One selection for preview, snapshot identity and product execution.
/// Feature support is target-wide. An automatic lowering is relevant to a
/// particular CSS input only if its syntax is present. Explicit requests
/// are always checked, including conflicting pairs.
fn select_combined_passes(
    source: &str,
    dialect: OmenaParserStyleDialect,
    inputs: &TransformExecutionContextV0,
    bundle: &TransformBundleSourceSummaryV0,
    target: &TransformTargetPlanV0,
    egg: &omena_query_transform_runner::TransformEggPlanV0,
    additional: &[String],
) -> Vec<TransformPassKind> {
    let mut passes = Vec::new();
    extend_passes_from_ids(&bundle.required_pass_ids, &mut passes);
    extend_passes_from_ids(&target.required_pass_ids, &mut passes);
    extend_passes_from_ids(&egg.requested_pass_ids, &mut passes);
    let (mix, function) = (
        TransformPassKind::ColorMixLowering,
        TransformPassKind::ColorFunctionLowering,
    );
    let choose_colors = passes.contains(&mix) && passes.contains(&function);
    let prefixes = inputs
        .resolved_target_syntax
        .as_deref()
        .filter(|s| !s.broad_prefix_fallback && !s.required_prefixes.is_empty());
    if choose_colors || prefixes.is_some() {
        // Only remove an automatic stage after inspecting every input that
        // can supply CSS before the lowering stage. The context here has
        // already been derived for this target, including its import closure.
        let mut features = (false, false);
        let mut needs_prefix = false;
        let mut scan = |text: &str, dialect| {
            let lexed = lex_omena_query_omena_parser_style_source(text, dialect);
            if let Some(syntax) = prefixes {
                needs_prefix |= lexed.tokens().iter().any(|token| {
                    if token.kind != omena_syntax::SyntaxKind::Ident {
                        return false;
                    }
                    let name = omena_syntax::ident::decode_css_identifier_escapes(&token.text);
                    syntax.required_prefixes.iter().any(|prefixed| {
                        prefixed
                            .splitn(3, '-')
                            .nth(2)
                            .is_some_and(|p| p.eq_ignore_ascii_case(&name))
                    })
                });
            }
            for pair in lexed.tokens().windows(2) {
                if pair[1].kind != omena_syntax::SyntaxKind::LeftParen {
                    continue;
                }
                let name = omena_syntax::ident::decode_css_identifier_escapes(&pair[0].text);
                features.0 |= name.eq_ignore_ascii_case("color-mix");
                features.1 |= name.eq_ignore_ascii_case("color");
            }
            lexed.errors().is_empty()
        };
        let css = OmenaParserStyleDialect::Css;
        let mut complete = true;
        if let Some(product) = inputs
            .prepared_stylesheet
            .as_ref()
            .and_then(|p| p.evaluation().native_edit_output.as_deref())
        {
            complete &= scan(product, css);
        } else {
            complete &= scan(source, dialect);
            for entry in &inputs.import_inlines {
                complete &= scan(&entry.replacement_css, css);
            }
        }
        for value in &inputs.css_module_value_resolutions {
            complete &= scan(&value.resolved_value, css);
        }
        if passes.contains(&TransformPassKind::DesignTokenRouting)
            || additional
                .iter()
                .any(|id| id == TransformPassKind::DesignTokenRouting.id())
        {
            for route in &inputs.design_token_routes {
                complete &= scan(&route.routed_value, css);
            }
        }
        if prefixes.is_some() && (needs_prefix || !complete) {
            passes.push(TransformPassKind::VendorPrefixing);
        }
        if complete && choose_colors {
            passes.retain(|pass| (*pass != mix || features.0) && (*pass != function || features.1));
        }
    }
    passes.push(TransformPassKind::PrintCss);
    passes.sort_by_key(|pass| transform_pass_sort_ordinal(*pass));
    passes.dedup();
    passes
}

fn select_target_pass_ids(
    path: &str,
    source: &str,
    dialect: OmenaParserStyleDialect,
    inputs: &TransformExecutionContextV0,
    target: &TransformTargetPlanV0,
    additional: &[String],
) -> Vec<String> {
    let bundle = summarize_omena_transform_bundle_from_source(path, source, dialect);
    let egg = plan_egg_rewrite_passes_for_source(source);
    let passes = select_combined_passes(source, dialect, inputs, &bundle, target, &egg, additional);
    let mut ids = passes
        .iter()
        .map(|pass| pass.id().to_owned())
        .collect::<Vec<_>>();
    extend_unique_pass_ids(&mut ids, additional);
    ids
}

/// Identity computation has no authority to read a live filesystem. Project
/// only inputs carried by the snapshot. The live caller must independently
/// check the resolver-bound plan before using its output.
pub(crate) fn snapshot_target_pass_ids(
    input: &crate::OmenaQueryBuildSnapshotIdentityInputV0,
    source: &str,
    stage_paths: Vec<String>,
    plan: &OmenaQueryTransformTargetQueryPlanV0,
) -> Vec<String> {
    let target = &plan.transform_plan;
    let mut context = TransformExecutionContextV0 {
        preprocessed_css_paths: Some(stage_paths),
        ..Default::default()
    };
    apply_target_evidence(plan, &mut context);
    let routing = input
        .pass_ids
        .iter()
        .any(|id| id == TransformPassKind::DesignTokenRouting.id());
    if routing
        && let Some(routes) = input
            .adapter_environment
            .pointer("/context/designTokenRoutes")
        && let Ok(parsed) = serde_json::from_value(routes.clone())
    {
        context.design_token_routes = parsed;
    }
    let dialect = context_dialect(&input.target_path, &context);
    if (plan
        .syntax_evidence
        .as_ref()
        .is_some_and(|p| !p.broad_prefix_fallback && !p.required_prefixes.is_empty())
        || (target
            .required_pass_ids
            .contains(&TransformPassKind::ColorMixLowering.id())
            && target
                .required_pass_ids
                .contains(&TransformPassKind::ColorFunctionLowering.id())))
        && (dialect != OmenaParserStyleDialect::Css || input.style_sources.len() > 1 || routing)
    {
        let resolution = OmenaQueryStyleResolutionInputsV0 {
            package_manifests: input.package_manifests.clone(),
            ..Default::default()
        };
        context = merge_workspace_transform_context(
            &input.target_path,
            &input.style_sources,
            &context,
            TransformResolutionContext::from_resolution_inputs(&resolution),
        );
    }
    select_target_pass_ids(
        &input.target_path,
        source,
        dialect,
        &context,
        target,
        &input.pass_ids,
    )
}

fn apply_target_evidence(
    target: &OmenaQueryTransformTargetQueryPlanV0,
    context: &mut TransformExecutionContextV0,
) {
    context.vendor_prefix_policy = target.vendor_prefix_policy;
    context.resolved_target_syntax = target.syntax_evidence.clone().map(std::sync::Arc::new);
    context.supports_target_capability = Some(supports_target_capability_from_feature_support(
        target.support,
    ));
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryTargetCheckV0 {
    pub target_query: OmenaQueryTransformTargetQueryPlanV0,
    pub conditions: Vec<omena_query_transform_runner::StaticSupportsProofCandidateV0>,
}

/// Observe author guards without executing lowering, CSS Modules or side effects.
/// No preprocessor fallback or disk reread is permitted on an in-memory document.
pub fn check_omena_query_style_target(
    path: &str,
    source: &str,
    query: &str,
) -> Result<OmenaQueryTargetCheckV0, String> {
    let dialect = omena_parser_dialect_for_style_path(path);
    if dialect != OmenaParserStyleDialect::Css {
        return Err("target inspection needs current CSS after preprocessing".into());
    }
    let target_query = plan_target_transforms_from_query(
        query,
        OmenaQueryTargetTransformOptionsV0 {
            enable_supports_static_eval: true,
            ..Default::default()
        },
    );
    let mut context = TransformExecutionContextV0::default();
    apply_target_evidence(&target_query, &mut context);
    let conditions =
        omena_query_transform_runner::check_static_supports_conditions(source, dialect, &context);
    Ok(OmenaQueryTargetCheckV0 {
        target_query,
        conditions,
    })
}

fn target_request(
    path: &str,
    source: &str,
    query: &str,
    options: OmenaQueryTargetTransformOptionsV0,
    context: &TransformExecutionContextV0,
    additional: &[String],
) -> (
    OmenaQueryTransformTargetQueryPlanV0,
    Vec<String>,
    TransformExecutionContextV0,
) {
    let target = plan_target_transforms_from_query(query, options);
    let mut execution = merge_target_options_transform_context(context, options);
    apply_target_evidence(&target, &mut execution);
    let ids = select_target_pass_ids(
        path,
        source,
        context_dialect(path, context),
        &execution,
        &target.transform_plan,
        additional,
    );
    (target, ids, execution)
}

fn summarize_omena_query_transform_plan_from_parts(
    parts: TransformPlanPartsV0<'_>,
) -> OmenaQueryTransformPlanSummaryV0 {
    let egg = plan_egg_rewrite_passes_for_source(parts.style_source);
    let custom_property_fixed_point = summarize_static_css_custom_property_fixed_point_from_source(
        parts.style_source,
        parts.dialect,
    );

    let combined_passes = select_combined_passes(
        parts.style_source,
        parts.dialect,
        parts.context,
        &parts.bundle,
        &parts.target,
        &egg,
        &[],
    );
    let semantic_signature = format!(
        "omena-query-transform:{}:{:?}:{}",
        parts.style_path,
        parts.dialect,
        omena_sif::compute_omena_sif_leaf_hash_v1(parts.style_source.as_bytes()).as_str()
    );
    let execution = execute_transform_passes_on_source_with_dialect_and_context(
        parts.style_source,
        parts.dialect,
        &combined_passes,
        parts.context,
    );
    let combined_plan = execution.pass_plan.clone();
    let print = print_transform_execution_artifact_with_dialect_and_source(
        parts.style_path,
        parts.style_source,
        parts.dialect,
        semantic_signature,
        &combined_passes,
        parts.print_options,
        &execution,
    );
    let combined_pass_ids = combined_plan.ordered_pass_ids.clone();
    let egg_witnesses = execute_egg_rewrite_witnesses_for_css_source(
        parts.style_source,
        parts.dialect,
        &execution.output_css,
        &combined_pass_ids,
    );
    let semantic_removal_count = execution.semantic_removals.len();
    let combined_violated_dag_edge_count = combined_plan.violated_dag_edge_count;

    OmenaQueryTransformPlanSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-plan",
        style_path: parts.style_path.to_string(),
        dialect: omena_parser_style_dialect_label(parts.dialect),
        bundle: parts.bundle,
        target: parts.target,
        target_query: parts.target_query,
        egg,
        egg_witnesses,
        custom_property_fixed_point,
        print,
        execution,
        semantic_removal_count,
        combined_plan,
        combined_pass_ids,
        combined_violated_dag_edge_count,
        ready_surfaces: vec![
            "transformBundlePlan",
            "transformTargetPlan",
            "transformEggPlan",
            "transformEggExecutionWitnesses",
            "customPropertyLeastFixedPoint",
            "transformPrintArtifact",
            "transformExecutionRuntime",
            "cascadeProofObligations",
            "combinedTransformPassPlan",
        ],
    }
}

pub fn run_omena_query_bundle(
    input: OmenaQueryBundlePlanInputV0<'_>,
) -> Result<OmenaQueryBundleArtifactV0, String> {
    run_omena_query_bundle_with_semantic_inputs(input, &[]).map(|result| result.artifact)
}

pub fn run_omena_query_bundle_with_semantic_inputs(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
) -> Result<OmenaQueryBundleResultV0, String> {
    run_omena_query_bundle_with_semantic_inputs_and_options(
        input,
        external_sifs,
        &OmenaQueryConsumerBuildOptionsV0::default(),
    )
}

pub fn run_omena_query_bundle_with_semantic_inputs_and_options(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryBundleResultV0, String> {
    run_omena_query_bundle_with_execution_scope_evidence_and_options(input, external_sifs, options)
        .map(|result| result.bundle_result)
}

pub fn run_omena_query_bundle_with_token_ownership_census_and_options(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryBundleTokenOwnershipResultV0, String> {
    let run = run_omena_query_bundle_with_optional_module_reachability(
        input,
        external_sifs,
        options,
        &[],
        None,
        None,
        None,
    )?;
    Ok(OmenaQueryBundleTokenOwnershipResultV0::new(
        run.bundle_result,
        run.css_module_token_ownership_census,
    ))
}

pub fn run_omena_query_bundle_with_execution_scope_evidence_and_options(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryBundleExecutionScopeResultV0, String> {
    let run = run_omena_query_bundle_with_optional_module_reachability(
        input,
        external_sifs,
        options,
        &[],
        None,
        None,
        None,
    )?;
    Ok(OmenaQueryBundleExecutionScopeResultV0 {
        bundle_result: run.bundle_result,
        execution_scope: run.execution_scope,
        reachability_attribution: None,
    })
}

pub fn run_omena_query_bundle_with_module_css_module_contexts_and_options(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
    workspace_root: &str,
    module_css_module_contexts: &[TransformModuleCssModuleContextV0],
) -> Result<OmenaQueryBundleExecutionScopeResultV0, String> {
    let run = run_omena_query_bundle_with_optional_module_reachability(
        input,
        external_sifs,
        options,
        module_css_module_contexts,
        Some(workspace_root),
        None,
        None,
    )?;
    Ok(OmenaQueryBundleExecutionScopeResultV0 {
        bundle_result: run.bundle_result,
        execution_scope: run.execution_scope,
        reachability_attribution: None,
    })
}

pub fn run_omena_query_bundle_with_module_reachability_and_options(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
    module_reachability: &OmenaQueryEngineInputModuleReachabilityV0,
) -> Result<OmenaQueryModuleAttributedBundleResultV0, String> {
    let result =
        run_omena_query_bundle_with_module_reachability_and_execution_scope_evidence_and_options(
            input,
            external_sifs,
            options,
            module_reachability,
        )?;
    let attribution = result.reachability_attribution.ok_or_else(|| {
        "module reachability run did not retain its attribution report".to_string()
    })?;
    Ok(OmenaQueryModuleAttributedBundleResultV0::new(
        result.bundle_result,
        attribution,
    ))
}

pub fn run_omena_query_bundle_with_module_reachability_and_execution_scope_evidence_and_options(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
    module_reachability: &OmenaQueryEngineInputModuleReachabilityV0,
) -> Result<OmenaQueryBundleExecutionScopeResultV0, String> {
    if find_target_style_source(input.target_style_path, input.style_sources).is_none() {
        return Err(format!(
            "module-attributed bundle target style path {:?} was not found in workspace style sources",
            input.target_style_path
        ));
    }
    let mut flat_context =
        merge_transform_context(input.context.clone(), module_reachability.context());
    flat_context
        .reachable_class_names
        .extend(module_reachability.projected_class_names().iter().cloned());
    flat_context.reachable_class_names.sort();
    flat_context.reachable_class_names.dedup();
    let style_paths = input
        .style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<Vec<_>>();
    let flat_class_names = module_reachability.flat_class_names_for_style_paths(
        style_paths.iter().copied(),
        flat_context.reachable_class_names.as_slice(),
    );
    let attribution_report = OmenaQueryModuleReachabilityAttributionReportV0::from_style_paths(
        module_reachability,
        style_paths.iter().copied(),
        flat_class_names.as_slice(),
    );
    let run = run_omena_query_bundle_with_optional_module_reachability(
        input,
        external_sifs,
        options,
        &[],
        None,
        Some((module_reachability, &attribution_report)),
        None,
    )?;
    Ok(OmenaQueryBundleExecutionScopeResultV0 {
        bundle_result: run.bundle_result,
        execution_scope: run.execution_scope,
        reachability_attribution: Some(attribution_report),
    })
}

struct OmenaQueryBundleExecutionRunV0 {
    bundle_result: OmenaQueryBundleResultV0,
    execution_scope: Option<OmenaQueryBundleExecutionScopeEvidenceV0>,
    css_module_token_ownership_census: CssModuleTokenOwnershipCensusV0,
}

#[allow(deprecated)]
fn run_omena_query_bundle_with_optional_module_reachability(
    input: OmenaQueryBundlePlanInputV0<'_>,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
    module_css_module_contexts: &[TransformModuleCssModuleContextV0],
    module_identity_root: Option<&str>,
    module_reachability: Option<(
        &OmenaQueryEngineInputModuleReachabilityV0,
        &OmenaQueryModuleReachabilityAttributionReportV0,
    )>,
    resident: Option<module_build::ModuleInputs<'_>>,
) -> Result<OmenaQueryBundleExecutionRunV0, String> {
    let OmenaQueryBundlePlanInputV0 {
        target_style_path,
        style_sources,
        source_map_sources,
        requested_pass_ids,
        context,
        resolution_inputs,
        asset_rewrites: initial_asset_rewrites,
        bundle_entry_style_paths,
    } = input;
    let mut asset_rewrites: Vec<TransformBundleAssetUrlRewriteSummaryV0> = initial_asset_rewrites;
    validate_build_input_stages(style_sources, context, requested_pass_ids)?;
    let Some(target_index) = style_sources
        .iter()
        .position(|source| source.style_path == target_style_path)
    else {
        return Err(format!(
            "target style path {target_style_path:?} was not found in workspace style sources"
        ));
    };
    let mut supplied_context = transform_request_options(context, true).without_usage_authority();
    let module_reachability =
        module_reachability.filter(|(usage, _)| usage.admits_transform(style_sources, context));
    if let Some((usage, _)) = module_reachability {
        usage.protect_public_names(&mut supplied_context);
    }
    let supplied_context = &supplied_context;
    let attributed_context = module_reachability.map(|(reachability, _)| {
        merge_transform_context(supplied_context.clone(), reachability.context())
    });
    let base_context = attributed_context.as_ref().unwrap_or(supplied_context);
    let staged = staged_inputs(base_context);
    let owned_documents;
    let documents = if let Some(inputs) = &resident {
        inputs.documents
    } else {
        owned_documents = style_sources
            .iter()
            .map(|source| {
                let path = &source.style_path;
                std::sync::Arc::new(ResidentStyleV0::new(
                    path,
                    &source.style_source,
                    input_dialect(path, staged),
                ))
            })
            .collect::<Vec<_>>();
        owned_documents.as_slice()
    };
    let style_fact_entries = documents
        .iter()
        .map(|doc| doc.entry().clone())
        .collect::<Vec<_>>();
    let resolution_context = TransformResolutionContext::from_resolution_inputs(resolution_inputs)
        .with_inputs(staged)
        .with_selected(resident.as_ref().and_then(|inputs| inputs.selected));
    let workspace = context::TransformWorkspace::new(&style_fact_entries, resolution_context)
        .with_documents(documents)
        .with_module_values(resident.as_ref().map(|inputs| inputs.values));
    // A module-bearing bundle has one semantic executor. A legacy caller
    // can request the old report, never a different transform or token table.
    let module_bundle = resident.is_some()
        || style_sources
            .iter()
            .any(|s| css_modules::style_path_is_css_module_path(&s.style_path));
    let compatibility =
        options.bundle_emission_path == OmenaQueryBundleEmissionPathV0::ImportInlineLegacy;
    let context = merge_transform_context(
        workspace
            .derive_for_emission(target_style_path, !compatibility || module_bundle)
            .context,
        base_context,
    );
    let reachability_context = if module_reachability.is_some() {
        supplied_context
    } else {
        &context
    };
    let attribution_report = module_reachability.map(|(_, report)| report);
    let effective_pass_ids = consumer_build_pass_set(requested_pass_ids).effective;
    let mut bundle = omena_query_transform_runner::summarize_omena_transform_bundle_from_document(
        target_style_path,
        &documents[target_index].document,
    );
    let parsed_modules = style_sources
        .iter()
        .zip(documents)
        .map(|(source, document)| {
            TransformBundleParsedModuleInputV0::from_document(
                &source.style_path,
                &document.document,
            )
        })
        .collect::<Vec<_>>();
    if style_sources.len() > 1 {
        populate_workspace_bundle_edges_for_admission_witness(&mut bundle, &parsed_modules);
    }
    let provisional =
        project_omena_transform_bundle_linker_inputs_from_parsed_modules(&parsed_modules, &[]);
    let source_map_sources = if source_map_sources.is_empty() {
        style_sources
    } else {
        source_map_sources
    };
    let code_split_outputs = split_plan_from_projection(
        target_style_path,
        bundle_entry_style_paths,
        style_sources,
        resolution_context,
        &parsed_modules,
        &provisional,
    )?
    .outputs;
    let link_options = TransformBundleLinkOptionsV0::default()
        .with_emission_ordering_policy(EmissionOrderingPolicyV0::ImportOrderPreserving);
    let (legacy_open_decision, linked_result) = link_parsed_stylesheet(
        ClosedWorldStylesheetRequestV0 {
            target_style_path,
            style_sources,
            requested_pass_ids: &effective_pass_ids,
            context: &context,
            reachability_context,
            attribution_report,
            resolution_inputs,
            external_sifs,
            source_set_closed: true,
        },
        resolution_context,
        link_options,
        parsed_modules,
        provisional,
    )
    .into_parts();
    let closed_world_outcome = closed_world_outcome_from_link_result(
        linked_result.clone().map(|linked| linked.linked_stylesheet),
        &effective_pass_ids,
    );
    let closed_world_decision_parity = OmenaQueryClosedWorldDecisionParityV0 {
        legacy_open_decision,
        typed_outcome_open: closed_world_outcome.is_open(),
        equivalent: legacy_open_decision == closed_world_outcome.is_open(),
    };
    validate_omena_query_closed_world_decision_parity(&closed_world_decision_parity)?;

    let emission_path = options.bundle_emission_path;
    let use_linked = !compatibility
        || resident.is_some()
        || linked_result.as_ref().is_ok_and(|linked| {
            linked
                .linked_stylesheet
                .module_instances
                .iter()
                .any(|instance| {
                    css_modules::style_path_is_css_module_path(instance.module().as_str())
                })
        });
    let (
        execution,
        linked_materialization,
        mut execution_scope,
        linked_module_executions,
        linked_segment_plan,
    ) = if use_linked {
        let linked = linked_result
            .as_ref()
            .map_err(|error| format!("linked bundle emission failed: {error:?}"))?;
        let linked_options = OmenaQueryConsumerBuildOptionsV0 {
            bundle_emission_path: OmenaQueryBundleEmissionPathV0::LinkedOrder,
            verification_profile: options.verification_profile,
        };
        let run = execute_linked_bundle_modules_with_ownership_reference(
            linked,
            target_style_path,
            &workspace,
            &effective_pass_ids,
            base_context,
            module_css_module_contexts,
            module_identity_root,
            asset_rewrites.as_slice(),
            &linked_options,
        )?;
        asset_rewrites.extend_from_slice(&run.asset_rewrites);
        let scope = (!compatibility)
            .then(|| summarize_linked_bundle_execution_scope(&run))
            .transpose()?;
        (
            run.execution,
            Some(run.materialization),
            scope,
            Some(run.module_executions),
            run.segment_plan,
        )
    } else {
        // Plain, non-module imports retain the explicit legacy inliner.
        let summary = execute_with_workspace(
            target_style_path,
            style_sources,
            requested_pass_ids,
            &context,
            resolution_inputs,
            options,
            Some(&workspace),
        )?;
        (summary.execution, None, None, None, None)
    };
    let source_map_v3 = if let (Some(materialization), Some(module_executions)) = (
        linked_materialization.as_ref(),
        linked_module_executions.as_deref(),
    ) {
        let (source_map, dispositions) = summarize_omena_query_linked_bundle_source_map_v3(
            target_style_path,
            source_map_sources,
            &execution,
            materialization,
            module_executions,
            linked_segment_plan.as_deref(),
        )?;
        if let Some(scope) = execution_scope.as_mut() {
            scope.source_map_dispositions = dispositions;
        }
        source_map
    } else {
        build_source_map_for_inputs(
            target_style_path,
            source_map_sources,
            &execution,
            resolution_inputs,
            staged_inputs(&context),
        )
    };

    let candidate = token_integrity::emitted_selectors(&execution.output_css);
    let ownership = linked_module_executions.as_deref().map(|modules| {
        token_integrity::TokenOwners::linked(modules, |key| {
            workspace.documents.get(key.module().as_str()).copied()
        })
    });
    if let Some(inputs) = &resident {
        let modules = linked_module_executions
            .as_deref()
            .ok_or("Missing linked execution")?;
        let owners = ownership
            .as_ref()
            .ok_or("Missing linked ownership")?
            .as_ref()
            .map_err(Clone::clone)?;
        let mut removals = BTreeSet::new();
        for item in modules {
            let path = item.module_instance.module().as_str();
            let doc = workspace
                .documents
                .get(path)
                .ok_or_else(|| format!("Unattested module {path}"))?;
            module_build::verify_step(path, doc, &item.execution, &mut removals)?;
        }
        module_build::verify_candidate(inputs.module, &candidate, &removals, None, owners)?;
    }
    let mut css_module_token_ownership_census = match linked_result.as_ref() {
        Ok(linked) => token_integrity::summarize_css_module_token_ownership(
            target_style_path,
            style_fact_entries.as_slice(),
            linked,
            &context,
            linked_module_executions.as_deref(),
            module_identity_root,
            if use_linked {
                OmenaQueryBundleEmissionPathV0::LinkedOrder
            } else {
                emission_path
            },
            &candidate.names,
        )
        .unwrap_or_else(|error| {
            token_integrity::unavailable_css_module_token_ownership_census(emission_path, error)
        }),
        Err(error) => token_integrity::unavailable_css_module_token_ownership_census(
            emission_path,
            format!(
                "CSS Modules emitted-token integrity could not attribute the emission plan: {error:?}"
            ),
        ),
    };
    if let (Some(owners), Some(artifact)) = (ownership, linked_materialization.as_ref()) {
        token_integrity::TokenOwners::attest_census(
            owners,
            &mut css_module_token_ownership_census,
            &candidate,
            artifact,
        );
    }
    if resident.is_some()
        && (!css_module_token_ownership_census
            .module_token_collisions
            .is_empty()
            || !css_module_token_ownership_census
                .interface_mismatches
                .is_empty()
            || !css_module_token_ownership_census
                .unavailable_reasons
                .is_empty())
    {
        return Err("CSS Modules emitted token ownership could not be established".into());
    }
    if options.verification_profile == OmenaQueryBuildVerificationProfileV0::Strict {
        token_integrity::validate_css_module_token_integrity(&css_module_token_ownership_census)?;
    }

    let artifact = OmenaQueryBundleArtifactV0 {
        schema_version: "0",
        product: "omena-query.bundle-artifact",
        style_path: target_style_path.to_string(),
        emission_path,
        output_css: execution.output_css.clone(),
        bundle,
        source_map_v3,
        code_split_outputs,
        asset_rewrites,
        per_pass_provenance: execution.outcomes.clone(),
        execution,
        ready_surfaces: vec![
            "bundleOperationFacade",
            "transformBundlePlan",
            "transformExecutionRuntime",
            "sourceMapV3Serializer",
            "bundleCodeSplitPlan",
            "transformPassOutcomeContract",
        ],
    };
    Ok(OmenaQueryBundleExecutionRunV0 {
        bundle_result: OmenaQueryBundleResultV0 {
            artifact,
            closed_world_outcome,
            closed_world_decision_parity,
        },
        execution_scope,
        css_module_token_ownership_census,
    })
}

fn populate_workspace_bundle_edges_for_admission_witness(
    bundle: &mut TransformBundleSourceSummaryV0,
    modules: &[TransformBundleParsedModuleInputV0],
) {
    let mut edges = Vec::new();
    for module in modules {
        for edge in module.bundle_edges() {
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
    }
    bundle.bundle_edges = edges;
}

pub fn run_omena_query_bundle_for_style_sources_with_context(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundle_entry_style_paths: &[String],
) -> Result<OmenaQueryBundleArtifactV0, String> {
    run_omena_query_bundle_with_evidence_for_style_sources_with_context(
        target_style_path,
        style_sources,
        requested_pass_ids,
        context,
        package_manifests,
        bundle_entry_style_paths,
    )
    .map(|bundle| bundle.artifact)
}

pub fn run_omena_query_bundle_with_evidence_for_style_sources_with_context(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundle_entry_style_paths: &[String],
) -> Result<OmenaQueryBundleWithEvidenceV0, String> {
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        target_style_path,
        style_sources,
        package_manifests,
    );
    let result = run_omena_query_bundle_with_semantic_inputs(
        OmenaQueryBundlePlanInputV0 {
            target_style_path,
            style_sources,
            source_map_sources: style_sources,
            requested_pass_ids,
            context,
            resolution_inputs: &resolution_inputs,
            asset_rewrites: Vec::new(),
            bundle_entry_style_paths,
        },
        &[],
    )?;
    let evidence = summarize_omena_query_bundle_evidence(&result);
    Ok(OmenaQueryBundleWithEvidenceV0 {
        artifact: result.artifact,
        closed_world_outcome: result.closed_world_outcome,
        closed_world_decision_parity: result.closed_world_decision_parity,
        evidence,
    })
}

pub fn run_omena_query_bundle_with_execution_scope_for_style_sources_with_context_and_options(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundle_entry_style_paths: &[String],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryBundleExecutionScopeResultV0, String> {
    if let Some(root) = context.bundle_workspace_root.as_deref() {
        return run_omena_query_bundle_with_module_css_module_contexts_for_style_sources_with_context_and_options(
            root, target_style_path, style_sources, requested_pass_ids, context,
            package_manifests, bundle_entry_style_paths, &[], options,
        );
    }
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        target_style_path,
        style_sources,
        package_manifests,
    );
    run_omena_query_bundle_with_execution_scope_evidence_and_options(
        OmenaQueryBundlePlanInputV0 {
            target_style_path,
            style_sources,
            source_map_sources: style_sources,
            requested_pass_ids,
            context,
            resolution_inputs: &resolution_inputs,
            asset_rewrites: Vec::new(),
            bundle_entry_style_paths,
        },
        &[],
        options,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_omena_query_bundle_with_module_css_module_contexts_for_style_sources_with_context_and_options(
    workspace_root: &str,
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    bundle_entry_style_paths: &[String],
    module_css_module_contexts: &[TransformModuleCssModuleContextV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryBundleExecutionScopeResultV0, String> {
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        target_style_path,
        style_sources,
        package_manifests,
    );
    run_omena_query_bundle_with_module_css_module_contexts_and_options(
        OmenaQueryBundlePlanInputV0 {
            target_style_path,
            style_sources,
            source_map_sources: style_sources,
            requested_pass_ids,
            context,
            resolution_inputs: &resolution_inputs,
            asset_rewrites: Vec::new(),
            bundle_entry_style_paths,
        },
        &[],
        options,
        workspace_root,
        module_css_module_contexts,
    )
}

pub fn summarize_omena_query_bundle_evidence(
    result: &OmenaQueryBundleResultV0,
) -> OmenaQueryBundleEvidenceManifestV0 {
    let artifact = &result.artifact;
    let (outcome_status, reachability, blockers, interface_hashes, source_precision) = match &result
        .closed_world_outcome
    {
        OmenaQueryClosedWorldOutcomeV0::Closed { bundle } => (
            "closed",
            Some(OmenaQueryBundleReachabilityEvidenceV0 {
                guarantee: omena_evidence_graph::GuaranteeKindV0::NotClaimedExactTraversal,
                interpretation: "resolved-world exact BFS reachability; world incompleteness is represented by blockers",
                module_instances: bundle.reachability().module_instances().to_vec(),
                closure_hash: bundle.closure_hash().to_string(),
            }),
            Vec::new(),
            bundle.interface_hashes().entries().to_vec(),
            bundle.source_precision(),
        ),
        OmenaQueryClosedWorldOutcomeV0::Open { blockers } => {
            ("open", None, blockers.clone(), Vec::new(), None)
        }
    };
    OmenaQueryBundleEvidenceManifestV0 {
        schema_version: "0",
        product: "omena-query.bundle-evidence",
        style_path: artifact.style_path.clone(),
        outcome_status,
        reachability,
        gates: vec![
            OmenaQueryBundleEvidenceGateV0 {
                name: "resolvedWorldLink",
                passed: outcome_status == "closed",
            },
            OmenaQueryBundleEvidenceGateV0 {
                name: "closedWorldAdmission",
                passed: outcome_status == "closed" && blockers.is_empty(),
            },
            OmenaQueryBundleEvidenceGateV0 {
                name: "closedWorldDecisionParity",
                passed: result.closed_world_decision_parity.equivalent,
            },
        ],
        blockers,
        interface_hashes,
        source_precision,
    }
}

pub fn validate_omena_query_closed_world_decision_parity(
    parity: &OmenaQueryClosedWorldDecisionParityV0,
) -> Result<(), String> {
    if parity.equivalent && parity.legacy_open_decision == parity.typed_outcome_open {
        return Ok(());
    }
    Err(format!(
        "closed-world decision parity mismatch: legacyOpen={}, typedOutcomeOpen={}",
        parity.legacy_open_decision, parity.typed_outcome_open
    ))
}

pub fn execute_omena_query_transform_passes_from_source(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
) -> OmenaQueryTransformExecuteSummaryV0 {
    execute_omena_query_transform_passes_from_source_with_context(
        style_path,
        style_source,
        requested_pass_ids,
        &TransformExecutionContextV0::default(),
    )
}

pub fn summarize_omena_query_consumer_check_style_source(
    style_path: &str,
    style_source: &str,
) -> OmenaQueryConsumerCheckSummaryV0 {
    let dialect = omena_parser_dialect_for_style_path(style_path);
    let parsed = parse_omena_query_omena_parser_style_source(style_source, dialect);
    let (facts, bindings) = omena_parser::bound_facts_from_cst(style_source, &parsed);
    let facts =
        summarize_omena_query_omena_parser_style_facts_from_facts(facts, dialect, &bindings);
    let index = semantic_runtime_index_from_query_style_facts(style_path, &facts);
    consumer_check_from_facts(
        style_path,
        dialect,
        parsed.token_count(),
        parsed.errors().len(),
        &facts,
        index.as_ref(),
    )
}

pub(super) fn consumer_check_from_facts(
    style_path: &str,
    dialect: OmenaParserStyleDialect,
    token_count: usize,
    parser_error_count: usize,
    facts: &OmenaQueryOmenaParserStyleFactsV0,
    index: Option<&omena_semantic::StyleRuntimeIndexFactsV0>,
) -> OmenaQueryConsumerCheckSummaryV0 {
    let (classes, properties, keyframes, index_ready_surface) = if let Some(index) = index {
        (
            index.class_selector_names.len(),
            index.custom_property_names.len(),
            index.keyframe_names.len(),
            "semanticRuntimeIndexFacts",
        )
    } else {
        (
            facts.class_selector_names.len(),
            facts.custom_property_names.len(),
            facts.keyframe_names.len(),
            "parserFactSummary",
        )
    };
    OmenaQueryConsumerCheckSummaryV0 {
        schema_version: "0",
        product: "omena-query.consumer-check-style-source",
        style_path: style_path.to_string(),
        dialect: omena_parser_style_dialect_label(dialect),
        token_count,
        parser_error_count,
        class_selector_count: classes,
        custom_property_count: properties,
        keyframe_count: keyframes,
        ready_surfaces: vec![
            "consumerCheckFacade",
            index_ready_surface,
            "styleDocumentDiagnostics",
        ],
    }
}

pub fn execute_omena_query_consumer_build_style_source(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_with_context_and_options(
        style_path,
        style_source,
        requested_pass_ids,
        &TransformExecutionContextV0::default(),
        &OmenaQueryConsumerBuildOptionsV0::default(),
    )
}

pub fn execute_omena_query_consumer_build_style_source_with_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_with_context_and_options(
        style_path,
        style_source,
        requested_pass_ids,
        context,
        &OmenaQueryConsumerBuildOptionsV0::default(),
    )
}

pub fn execute_omena_query_consumer_build_style_source_with_context_and_options(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_with_context_and_reachability_precision(
        style_path,
        style_source,
        requested_pass_ids,
        &merge_single_source_transform_context(style_path, style_source, context)
            .without_usage_authority(),
        &[],
        false,
        options,
    )
}

fn execute_omena_query_consumer_build_style_source_with_context_and_reachability_precision(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    reachability_precisions: &[AnalysisPrecisionV1],
    closed_set_enumeration_candidate: bool,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    let context = context.clone();
    let pass_set = consumer_build_pass_set(requested_pass_ids);
    let closed_world_outcome =
        pass_ids_require_closed_world_bundle(&pass_set.effective).then(|| {
            build_closed_world_outcome_for_single_style_source_context(
                style_path,
                style_source,
                &pass_set.effective,
                &context,
            )
        });
    if let Some(closed_world_bundle) = closed_world_outcome
        .as_ref()
        .and_then(OmenaQueryClosedWorldOutcomeV0::bundle)
    {
        let reachability_precision = closed_world_bound_reachability_precision(
            &context,
            closed_world_bundle,
            reachability_precisions,
            closed_set_enumeration_candidate,
        );
        return execute_omena_query_consumer_build_style_source_with_context_and_closed_world_bundle(
            style_path,
            style_source,
            &pass_set,
            &context,
            closed_world_bundle,
            reachability_precision,
            options,
        );
    }

    execute_omena_query_consumer_build_style_source_with_open_world_context(
        style_path,
        style_source,
        &pass_set,
        &context,
        options,
    )
}

struct ConsumerBuildPassSetV0 {
    requested: Vec<String>,
    effective: Vec<String>,
}

impl OmenaQueryBundleEmissionPathV0 {
    /// Only the plain legacy inliner expects URLs resolved in advance.
    /// Every module bundle is emitted through the linked executor.
    pub fn requires_pre_rebased_urls(self, sources: &[OmenaQueryStyleSourceInputV0]) -> bool {
        #[allow(deprecated)]
        let compatibility = self == Self::ImportInlineLegacy;
        compatibility
            && !sources
                .iter()
                .any(|source| css_modules::style_path_is_css_module_path(&source.style_path))
    }
}

impl OmenaQueryBundleArtifactV0 {
    /// Project the already executed entry into the compatibility report.
    /// No second resolution or transform can contribute to this result.
    pub fn consumer_summary(
        &self,
        pass_ids: &[String],
        context: &TransformExecutionContextV0,
    ) -> OmenaQueryConsumerBuildSummaryV0 {
        let pass_set = consumer_build_pass_set(pass_ids);
        let (_, unknown_pass_ids) = requested_transform_passes_from_ids(&pass_set.effective);
        OmenaQueryConsumerBuildSummaryV0 {
            schema_version: "0",
            product: "omena-query.consumer-build-style-source",
            style_path: self.style_path.clone(),
            dialect: omena_parser_style_dialect_label(context_dialect(&self.style_path, context)),
            requested_pass_ids: pass_set.requested,
            effective_pass_ids: pass_set.effective,
            target_query: None,
            unknown_pass_ids,
            semantic_removal_count: self.execution.semantic_removals.len(),
            execution: self.execution.clone(),
            bundle: Some(self.bundle.clone()),
            bundle_emission_path: Some(self.emission_path),
            source_map_v3: None,
            open_world_snapshot: None,
            ready_surfaces: vec![
                "transformBundlePlan",
                "transformExecutionRuntime",
                "transformPassOutcomeContract",
                "bundleOperationFacade",
            ],
        }
    }
}

fn needs_cascade_peers(set: &ConsumerBuildPassSetV0) -> bool {
    set.effective.iter().any(|id| {
        id == TransformPassKind::LayerFlatten.id()
            || id == TransformPassKind::ScopeFlatten.id()
            || id == TransformPassKind::StaticVarSubstitution.id()
    })
}

fn consumer_build_pass_set(requested_pass_ids: &[String]) -> ConsumerBuildPassSetV0 {
    ConsumerBuildPassSetV0 {
        requested: requested_pass_ids.to_vec(),
        effective: compute_effective_pass_ids(requested_pass_ids),
    }
}

pub(crate) fn compute_effective_pass_ids(requested_pass_ids: &[String]) -> Vec<String> {
    if !requested_pass_ids.is_empty() {
        return requested_pass_ids.to_vec();
    }

    all_transform_pass_kinds()
        .into_iter()
        .filter(|pass| {
            *pass != TransformPassKind::NativeCssStaticEval
                && *pass != TransformPassKind::ColorFunctionLowering
                && !transform_pass_requires_closed_world_bundle(*pass)
        })
        .map(|pass| pass.id().to_string())
        .collect()
}

fn execution_policy_for_build_options(
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> TransformExecutionPolicyV0 {
    match options.verification_profile {
        OmenaQueryBuildVerificationProfileV0::Descriptive => TransformExecutionPolicyV0::default(),
        OmenaQueryBuildVerificationProfileV0::Strict => TransformExecutionPolicyV0::for_profile(
            omena_query_transform_runner::STRICT_VERIFICATION_BUILD_PROFILE_ID_V0,
        )
        .unwrap_or_default(),
    }
}

fn execute_omena_query_consumer_build_style_source_with_open_world_context(
    style_path: &str,
    style_source: &str,
    pass_set: &ConsumerBuildPassSetV0,
    context: &TransformExecutionContextV0,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    let execution_summary =
        execute_omena_query_transform_passes_from_source_with_open_world_context(
            style_path,
            style_source,
            &pass_set.effective,
            context,
            &execution_policy_for_build_options(options),
        );
    let open_world_snapshot = open_world_snapshot_for_closed_world_passes(&pass_set.effective);
    let ready_surfaces = consumer_build_ready_surfaces_with_open_world_snapshot(
        open_world_snapshot.as_ref(),
        vec![
            "consumerBuildFacade",
            "singleSourceTransformContextProducer",
            "transformExecutionRuntime",
            "transformPassOutcomeContract",
        ],
    );

    OmenaQueryConsumerBuildSummaryV0 {
        schema_version: "0",
        product: "omena-query.consumer-build-style-source",
        style_path: style_path.to_string(),
        dialect: omena_parser_style_dialect_label(context_dialect(style_path, context)),
        requested_pass_ids: pass_set.requested.clone(),
        effective_pass_ids: pass_set.effective.clone(),
        target_query: None,
        unknown_pass_ids: execution_summary.unknown_pass_ids,
        semantic_removal_count: execution_summary.semantic_removal_count,
        execution: execution_summary.execution,
        bundle: None,
        bundle_emission_path: None,
        source_map_v3: None,
        open_world_snapshot,
        ready_surfaces,
    }
}

fn execute_omena_query_consumer_build_style_source_with_context_and_closed_world_bundle(
    style_path: &str,
    style_source: &str,
    pass_set: &ConsumerBuildPassSetV0,
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    reachability_precision: FactPrecision,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    let execution_summary =
        execute_omena_query_transform_passes_from_source_with_context_and_closed_world_bundle(
            style_path,
            style_source,
            &pass_set.effective,
            context,
            closed_world_bundle,
            reachability_precision,
            &execution_policy_for_build_options(options),
        );

    OmenaQueryConsumerBuildSummaryV0 {
        schema_version: "0",
        product: "omena-query.consumer-build-style-source",
        style_path: style_path.to_string(),
        dialect: omena_parser_style_dialect_label(context_dialect(style_path, context)),
        requested_pass_ids: pass_set.requested.clone(),
        effective_pass_ids: pass_set.effective.clone(),
        target_query: None,
        unknown_pass_ids: execution_summary.unknown_pass_ids,
        semantic_removal_count: execution_summary.semantic_removal_count,
        execution: execution_summary.execution,
        bundle: None,
        bundle_emission_path: None,
        source_map_v3: None,
        open_world_snapshot: None,
        ready_surfaces: vec![
            "consumerBuildFacade",
            "singleSourceTransformContextProducer",
            "closedWorldBundle",
            "transformExecutionRuntime",
            "transformPassOutcomeContract",
        ],
    }
}

struct ModuleQualifiedExecutionInputsV0<'a> {
    closed_world_bundle: &'a ClosedWorldBundleV0,
    module_instance: &'a omena_parser::ModuleInstanceKeyV0,
    ownership_module_instance: &'a omena_parser::ModuleInstanceKeyV0,
    reachability_precision: FactPrecision,
    retained_class_names: &'a [String],
    token_ownership_census: Option<&'a CssModuleTokenOwnershipCensusV0>,
}

fn execute_omena_query_consumer_build_style_module_with_context_and_closed_world_bundle(
    style_path: &str,
    style_source: &str,
    pass_set: &ConsumerBuildPassSetV0,
    context: &TransformExecutionContextV0,
    execution_inputs: ModuleQualifiedExecutionInputsV0<'_>,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    let execution_policy = execution_policy_for_build_options(options);
    let execution_summary =
        execute_omena_query_transform_passes_from_module_with_context_and_closed_world_bundle(
            style_path,
            style_source,
            &pass_set.effective,
            context,
            execution_inputs,
            &execution_policy,
        )
        .map_err(|error| format!("module-qualified transform execution failed: {error:?}"))?;

    Ok(OmenaQueryConsumerBuildSummaryV0 {
        schema_version: "0",
        product: "omena-query.consumer-build-style-source",
        style_path: style_path.to_string(),
        dialect: omena_parser_style_dialect_label(context_dialect(style_path, context)),
        requested_pass_ids: pass_set.requested.clone(),
        effective_pass_ids: pass_set.effective.clone(),
        target_query: None,
        unknown_pass_ids: execution_summary.unknown_pass_ids,
        semantic_removal_count: execution_summary.semantic_removal_count,
        execution: execution_summary.execution,
        bundle: None,
        bundle_emission_path: None,
        source_map_v3: None,
        open_world_snapshot: None,
        ready_surfaces: vec![
            "consumerBuildFacade",
            "singleSourceTransformContextProducer",
            "closedWorldBundle",
            "moduleQualifiedReachability",
            "transformExecutionRuntime",
            "transformPassOutcomeContract",
        ],
    })
}

impl OmenaQueryEngineInputModuleReachabilityV0 {
    fn admits_transform(
        &self,
        sources: &[OmenaQueryStyleSourceInputV0],
        context: &TransformExecutionContextV0,
    ) -> bool {
        self.covers_bundle(sources)
            && context.closed_style_world != Some(false)
            && staged_inputs(context).is_empty()
            && context.class_name_rewrites.is_empty()
            && context.import_inlines.is_empty()
            && context.css_module_composes_resolutions.is_empty()
            && context.css_module_value_resolutions.is_empty()
            && context.scss_module_evaluation.is_none()
            && context.less_module_evaluation.is_none()
    }

    /// Global CSS has no separate JS object per stylesheet. All declarations
    /// of a global name are live if it is read anywhere in the program.
    fn protect_public_names(&self, context: &mut TransformExecutionContextV0) {
        if let Some(admitted) = self.admitted() {
            context
                .reachable_value_names
                .extend(admitted.public_values.iter().cloned());
            context
                .reachable_class_names
                .extend(admitted.shared_classes.iter().cloned());
        }
    }

    /// Select only this module's roots, including reverse composition uses.
    /// Correlating a previously flattened context with a different split
    /// would give names in the entry authority over unrelated siblings.
    pub fn execute_style(
        &self,
        target: &str,
        sources: &[OmenaQueryStyleSourceInputV0],
        passes: &[String],
        context: &TransformExecutionContextV0,
        resolution: &OmenaQueryStyleResolutionInputsV0,
        options: &OmenaQueryConsumerBuildOptionsV0,
    ) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
        let mut local = context.clone().without_usage_authority();
        if self.admits_transform(sources, context)
            && find_target_style_source(target, sources).is_some()
        {
            local.reachable_class_names = self.module_attribution(target).class_names().to_vec();
            self.protect_public_names(&mut local);
        }
        execute_with_workspace(target, sources, passes, &local, resolution, options, None)
    }
}

pub fn execute_omena_query_consumer_build_style_source_with_engine_input_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    input: &EngineInputV2,
    closed_world_requested: bool,
) -> OmenaQueryConsumerBuildSummaryV0 {
    build_from_engine_input(
        style_path,
        style_source,
        requested_pass_ids,
        input,
        closed_world_requested,
    )
    .0
}

impl OmenaQueryConsumerBuildSummaryV0 {
    /// Strict writers must have a checked source and closed execution. An
    /// advisory summary or one of its presentation strings cannot grant this.
    pub fn from_closed_engine_input(
        style_path: &str,
        style_source: &str,
        requested_pass_ids: &[String],
        input: &EngineInputV2,
    ) -> Option<Self> {
        let (summary, verified) =
            build_from_engine_input(style_path, style_source, requested_pass_ids, input, true);
        (verified && summary.open_world_snapshot.is_none()).then_some(summary)
    }
}

fn build_from_engine_input(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    input: &EngineInputV2,
    closed_world_requested: bool,
) -> (OmenaQueryConsumerBuildSummaryV0, bool) {
    let context_derivation = derive_omena_query_transform_context_from_engine_input(
        input,
        style_path,
        closed_world_requested,
    );
    let usage = &context_derivation.module_reachability;
    let verified = usage.covers_style(style_path, style_source);
    // A rejected heuristic remains useful as the diagnostic ceiling. No
    // precision strong enough for mutation can survive a mismatched input.
    let precision = &context_derivation.reachability_precisions;
    let below_floor = precision.iter().any(|p| {
        matches!(
            omena_query_core::fact_precision_from_precision_axes(p),
            FactPrecision::Heuristic | FactPrecision::Unknown
        )
    });
    // Only an exact engine-input source owns the resolver products. A
    // mismatched or omitted body cannot donate an import or evaluation.
    let mut matching = input
        .styles
        .iter()
        .filter(|entry| entry.file_path == style_path);
    let mut context = if matching
        .next()
        .is_some_and(|entry| entry.source.as_deref() == Some(style_source))
        && matching.next().is_none()
    {
        usage.context().clone()
    } else {
        let mut fallback = merge_single_source_transform_context(
            style_path,
            style_source,
            &TransformExecutionContextV0::default(),
        );
        fallback
            .reachable_class_names
            .clone_from(&usage.context().reachable_class_names);
        fallback
    };
    if verified {
        usage.protect_public_names(&mut context);
    } else if !below_floor {
        context = context.without_usage_authority();
    }
    let mut summary =
        execute_omena_query_consumer_build_style_source_with_context_and_reachability_precision(
            style_path,
            style_source,
            requested_pass_ids,
            &context,
            if verified || below_floor {
                precision.as_slice()
            } else {
                &[]
            },
            verified && context_derivation.closed_set_enumeration_candidate,
            &OmenaQueryConsumerBuildOptionsV0::default(),
        );
    summary
        .ready_surfaces
        .push("semanticReachabilityTransformContext");
    summary
        .ready_surfaces
        .push("expressionDomainSelectorProjection");
    (summary, verified)
}

fn closed_world_bound_reachability_precision(
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    open_world_precisions: &[AnalysisPrecisionV1],
    closed_set_enumeration_candidate: bool,
) -> FactPrecision {
    let fallback = open_world_precisions
        .iter()
        .map(omena_query_core::fact_precision_from_precision_axes)
        .reduce(FactPrecision::bounded_by)
        .unwrap_or(FactPrecision::Unknown);
    if !closed_set_enumeration_candidate || context.reachable_class_names.is_empty() {
        return fallback;
    }

    let closed_world_class_names = closed_world_bundle
        .reachability()
        .class_names()
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let enumerated_class_names = context
        .reachable_class_names
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    if enumerated_class_names
        .iter()
        .any(|name| !closed_world_class_names.contains(name.as_str()))
    {
        return fallback;
    }

    let Some(value) = closed_reachability_class_value(enumerated_class_names) else {
        return fallback;
    };
    let witness = OmenaAbstractValuePrecisionWitnessV0 {
        direction: OmenaAbstractValueCoverageDirectionV0::SupersetOfProducible,
        basis: OmenaAbstractValuePrecisionBasisV0::ClosedSetEnumeration,
        authority_digest: Some(closed_world_bundle.closure_hash().to_string()),
    };
    let Some(witnessed) = closed_world_precision_witness_from_class_value(&value, Some(&witness))
    else {
        return fallback;
    };
    open_world_precisions
        .iter()
        .map(|precision| {
            omena_query_core::fact_precision_from_precision_axes(&witnessed.apply_to(*precision))
        })
        .reduce(FactPrecision::bounded_by)
        .unwrap_or(fallback)
}

fn closed_reachability_class_value(
    class_names: impl IntoIterator<Item = String>,
) -> Option<AbstractClassValueV0> {
    let class_names = class_names.into_iter().collect::<BTreeSet<_>>();
    match class_names.len() {
        0 => None,
        _ => Some(AbstractClassValueV0::FiniteSet {
            values: class_names.into_iter().collect(),
        }),
    }
}

#[cfg(test)]
pub(crate) fn precision_floor_closed_set_observations() -> Result<[FactPrecision; 4], String> {
    let style_path = "Workspace.module.css";
    let style_source = ".card {} .panel {} .toolbar {} .dead {}";
    let reachable_class_names = vec![
        "card".to_string(),
        "panel".to_string(),
        "toolbar".to_string(),
    ];
    let context = TransformExecutionContextV0 {
        reachable_class_names: reachable_class_names.clone(),
        ..TransformExecutionContextV0::default()
    };
    let requested_pass_ids = vec!["tree-shake-class".to_string()];
    let bundle = build_closed_world_bundle_for_single_style_source_context(
        style_path,
        style_source,
        &requested_pass_ids,
        &context,
    )
    .ok_or_else(|| "the precision-floor fixture must produce a sealed bundle".to_string())?;
    let finite_value = AbstractClassValueV0::FiniteSet {
        values: reachable_class_names,
    };
    let open_world_axes = analysis_precision_from_class_value(&finite_value);
    let missing_member_context = TransformExecutionContextV0 {
        reachable_class_names: vec!["card".to_string(), "outside-bundle".to_string()],
        ..TransformExecutionContextV0::default()
    };

    Ok([
        omena_query_core::fact_precision_from_precision_axes(&open_world_axes),
        closed_world_bound_reachability_precision(&context, &bundle, &[open_world_axes], false),
        closed_world_bound_reachability_precision(
            &missing_member_context,
            &bundle,
            &[open_world_axes],
            true,
        ),
        closed_world_bound_reachability_precision(&context, &bundle, &[], true),
    ])
}

pub fn execute_omena_query_consumer_build_style_sources_with_context(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_omena_query_consumer_build_style_sources_with_context_and_options(
        target_style_path,
        style_sources,
        requested_pass_ids,
        context,
        package_manifests,
        &OmenaQueryConsumerBuildOptionsV0::default(),
    )
}

pub fn execute_omena_query_consumer_build_style_sources_with_context_and_options(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        target_style_path,
        style_sources,
        package_manifests,
    );
    execute_omena_query_consumer_build_style_sources_with_context_resolution_inputs_and_options(
        target_style_path,
        style_sources,
        requested_pass_ids,
        context,
        &resolution_inputs,
        options,
    )
}

pub fn execute_omena_query_consumer_build_style_sources_with_context_and_resolution_inputs(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_omena_query_consumer_build_style_sources_with_context_resolution_inputs_and_options(
        target_style_path,
        style_sources,
        requested_pass_ids,
        context,
        resolution_inputs,
        &OmenaQueryConsumerBuildOptionsV0::default(),
    )
}

pub fn execute_omena_query_consumer_build_style_sources_with_context_resolution_inputs_and_options(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_with_workspace(
        target_style_path,
        style_sources,
        requested_pass_ids,
        &context.clone().without_usage_authority(),
        resolution_inputs,
        options,
        None,
    )
}

fn resolved_build_context(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    context: &TransformExecutionContextV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    workspace: Option<&context::TransformWorkspace<'_>>,
) -> TransformExecutionContextV0 {
    if let Some(workspace) = workspace {
        merge_transform_context(
            workspace.derive(target_style_path).context,
            &transform_request_options(context, false),
        )
    } else {
        merge_workspace_transform_context(
            target_style_path,
            style_sources,
            context,
            TransformResolutionContext::from_resolution_inputs(resolution_inputs),
        )
    }
}

fn execute_with_workspace(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    options: &OmenaQueryConsumerBuildOptionsV0,
    workspace: Option<&context::TransformWorkspace<'_>>,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    validate_build_input_stages(style_sources, context, requested_pass_ids)?;
    let Some(target_source) = find_target_style_source(target_style_path, style_sources) else {
        return Err(format!(
            "target style path {target_style_path:?} was not found in workspace style sources"
        ));
    };
    let merged = resolved_build_context(
        target_style_path,
        style_sources,
        context,
        resolution_inputs,
        workspace,
    );
    execute_resolved_build(
        target_style_path,
        target_source,
        style_sources,
        requested_pass_ids,
        merged,
        resolution_inputs,
        options,
    )
}

fn execute_resolved_build(
    target_style_path: &str,
    target_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    mut merged: TransformExecutionContextV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    let pass_set = consumer_build_pass_set(requested_pass_ids);
    if style_sources.len() > 1 && needs_cascade_peers(&pass_set) {
        let docs = style_sources
            .iter()
            .map(|s| {
                omena_parser::ParsedStyleDocumentV0::new(
                    &s.style_source,
                    context_dialect(&s.style_path, &merged),
                )
            })
            .collect::<Vec<_>>();
        let owner = style_sources
            .iter()
            .position(|s| s.style_path == target_style_path)
            .unwrap_or(docs.len());
        merged.cascade_peers = Some(
            omena_query_transform_runner::CascadePeerSetV0::from_documents(&docs).for_index(owner),
        );
    }
    let context = &merged;
    let closed_world_outcome =
        pass_ids_require_closed_world_bundle(&pass_set.effective).then(|| {
            build_closed_world_outcome_for_style_sources(ClosedWorldStylesheetRequestV0 {
                target_style_path,
                style_sources,
                requested_pass_ids: &pass_set.effective,
                context,
                reachability_context: context,
                attribution_report: None,
                resolution_inputs,
                external_sifs: &[],
                source_set_closed: false,
            })
        });
    let mut summary = if let Some(closed_world_bundle) = closed_world_outcome
        .as_ref()
        .and_then(OmenaQueryClosedWorldOutcomeV0::bundle)
    {
        execute_omena_query_consumer_build_style_source_with_context_and_closed_world_bundle(
            target_style_path,
            target_source,
            &pass_set,
            context,
            closed_world_bundle,
            closed_world_bundle_reachability_precision(context, closed_world_bundle),
            options,
        )
    } else {
        execute_omena_query_consumer_build_style_source_with_open_world_context(
            target_style_path,
            target_source,
            &pass_set,
            context,
            options,
        )
    };
    summary
        .ready_surfaces
        .push("multiSourceTransformContextProducer");
    Ok(summary)
}

pub fn execute_omena_query_consumer_build_style_sources(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &[String],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_omena_query_consumer_build_style_sources_with_context(
        target_style_path,
        style_sources,
        requested_pass_ids,
        &TransformExecutionContextV0::default(),
        package_manifests,
    )
}

pub fn execute_omena_query_consumer_build_style_source_for_target_query(
    style_path: &str,
    style_source: &str,
    target_query: &str,
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_for_target_query_with_options(
        style_path,
        style_source,
        target_query,
        conservative_omena_query_target_options(),
    )
}

pub fn execute_omena_query_consumer_build_style_source_for_target_query_with_options(
    style_path: &str,
    style_source: &str,
    target_query: &str,
    target_options: OmenaQueryTargetTransformOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options(
        style_path,
        style_source,
        target_query,
        &TransformExecutionContextV0::default(),
        target_options,
    )
}

pub fn execute_omena_query_consumer_build_style_source_for_target_query_with_context_and_options(
    style_path: &str,
    style_source: &str,
    target_query: &str,
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
        style_path,
        style_source,
        target_query,
        context,
        target_options,
        &[],
    )
}

pub fn execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
    style_path: &str,
    style_source: &str,
    target_query: &str,
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    additional_pass_ids: &[String],
) -> OmenaQueryConsumerBuildSummaryV0 {
    execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_additional_passes_and_build_options(
        style_path,
        style_source,
        target_query,
        context,
        target_options,
        additional_pass_ids,
        &OmenaQueryConsumerBuildOptionsV0::default(),
    )
}

pub fn execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_additional_passes_and_build_options(
    style_path: &str,
    style_source: &str,
    target_query: &str,
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    additional_pass_ids: &[String],
    build_options: &OmenaQueryConsumerBuildOptionsV0,
) -> OmenaQueryConsumerBuildSummaryV0 {
    let prepared = merge_single_source_transform_context(style_path, style_source, context)
        .without_usage_authority();
    let (target, requested_pass_ids, execution_context) = target_request(
        style_path,
        style_source,
        target_query,
        target_options,
        &prepared,
        additional_pass_ids,
    );
    let execution_summary =
        execute_omena_query_consumer_build_style_source_with_context_and_reachability_precision(
            style_path,
            style_source,
            &requested_pass_ids,
            &execution_context,
            &[],
            false,
            build_options,
        );
    let ready_surfaces = extend_ready_surfaces(
        execution_summary.ready_surfaces.clone(),
        ["targetQueryBuildFacade"],
    );
    let ready_surfaces = consumer_build_ready_surfaces_with_open_world_snapshot(
        execution_summary.open_world_snapshot.as_ref(),
        ready_surfaces,
    );

    OmenaQueryConsumerBuildSummaryV0 {
        schema_version: "0",
        product: "omena-query.consumer-build-style-source",
        style_path: execution_summary.style_path,
        dialect: execution_summary.dialect,
        requested_pass_ids,
        effective_pass_ids: execution_summary.effective_pass_ids,
        target_query: Some(target),
        unknown_pass_ids: execution_summary.unknown_pass_ids,
        semantic_removal_count: execution_summary.semantic_removal_count,
        execution: execution_summary.execution,
        bundle: None,
        bundle_emission_path: None,
        source_map_v3: None,
        open_world_snapshot: execution_summary.open_world_snapshot,
        ready_surfaces,
    }
}

pub fn execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_query: &str,
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        target_style_path,
        style_sources,
        package_manifests,
    );
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options_and_resolution_inputs(
        target_style_path,
        style_sources,
        target_query,
        context,
        target_options,
        &resolution_inputs,
    )
}

pub fn execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options_and_resolution_inputs(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_query: &str,
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_options_additional_passes_and_resolution_inputs(
        target_style_path,
        style_sources,
        target_query,
        context,
        target_options,
        &[],
        resolution_inputs,
    )
}

pub fn execute_omena_query_consumer_build_style_sources_for_target_query_with_context_options_additional_passes_and_resolution_inputs(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_query: &str,
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
    additional_pass_ids: &[String],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    let build_options = OmenaQueryConsumerBuildOptionsV0::default();
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_build_inputs(
        target_style_path,
        style_sources,
        target_query,
        context,
        OmenaQueryTargetConsumerBuildInputsV0 {
            target_options,
            additional_pass_ids,
            resolution_inputs,
            build_options: &build_options,
        },
    )
}

#[derive(Debug, Clone, Copy)]
pub struct OmenaQueryTargetConsumerBuildInputsV0<'a> {
    pub target_options: OmenaQueryTargetTransformOptionsV0,
    pub additional_pass_ids: &'a [String],
    pub resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
    pub build_options: &'a OmenaQueryConsumerBuildOptionsV0,
}

pub fn execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_build_inputs(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_query: &str,
    context: &TransformExecutionContextV0,
    inputs: OmenaQueryTargetConsumerBuildInputsV0<'_>,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_target_with_workspace(
        target_style_path,
        style_sources,
        target_query,
        &context.clone().without_usage_authority(),
        inputs,
        None,
    )
}

fn execute_target_with_workspace(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_query: &str,
    context: &TransformExecutionContextV0,
    inputs: OmenaQueryTargetConsumerBuildInputsV0<'_>,
    workspace: Option<&context::TransformWorkspace<'_>>,
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    let OmenaQueryTargetConsumerBuildInputsV0 {
        target_options,
        additional_pass_ids,
        resolution_inputs,
        build_options,
    } = inputs;
    validate_build_input_stages(style_sources, context, additional_pass_ids)?;
    let Some(target_source) = find_target_style_source(target_style_path, style_sources) else {
        return Err(format!(
            "target style path {target_style_path:?} was not found in workspace style sources"
        ));
    };
    let prepared = resolved_build_context(
        target_style_path,
        style_sources,
        context,
        resolution_inputs,
        workspace,
    );
    let (target, requested_pass_ids, execution_context) = target_request(
        target_style_path,
        target_source,
        target_query,
        target_options,
        &prepared,
        additional_pass_ids,
    );
    // Legacy target summaries represent an incompatible automatic plan
    // as a refusal with the original CSS and no committed prefix. The SDK
    // build surface must instead refuse before publishing a module pair.
    if workspace.is_some() || !additional_pass_ids.is_empty() {
        module_build::check_plan(&requested_pass_ids)?;
    }
    let execution_summary = execute_resolved_build(
        target_style_path,
        target_source,
        style_sources,
        &requested_pass_ids,
        execution_context,
        resolution_inputs,
        build_options,
    )?;
    let ready_surfaces = extend_ready_surfaces(
        execution_summary.ready_surfaces.clone(),
        [
            "targetQueryBuildFacade",
            "multiSourceTransformContextProducer",
        ],
    );
    let ready_surfaces = consumer_build_ready_surfaces_with_open_world_snapshot(
        execution_summary.open_world_snapshot.as_ref(),
        ready_surfaces,
    );

    Ok(OmenaQueryConsumerBuildSummaryV0 {
        schema_version: "0",
        product: "omena-query.consumer-build-style-source",
        style_path: execution_summary.style_path,
        dialect: execution_summary.dialect,
        requested_pass_ids,
        effective_pass_ids: execution_summary.effective_pass_ids,
        target_query: Some(target),
        unknown_pass_ids: execution_summary.unknown_pass_ids,
        semantic_removal_count: execution_summary.semantic_removal_count,
        execution: execution_summary.execution,
        bundle: None,
        bundle_emission_path: None,
        source_map_v3: None,
        open_world_snapshot: execution_summary.open_world_snapshot,
        ready_surfaces,
    })
}

fn extend_unique_pass_ids(target: &mut Vec<String>, additional: &[String]) {
    for pass_id in additional {
        if !target.contains(pass_id) {
            target.push(pass_id.clone());
        }
    }
}

fn supports_target_capability_from_feature_support(
    support: OmenaQueryTargetFeatureSupportV0,
) -> SupportsTargetCapabilityV0 {
    SupportsTargetCapabilityV0 {
        supports_light_dark: support.supports_light_dark,
        supports_color_mix: support.supports_color_mix,
        supports_oklch_oklab: support.supports_oklch_oklab,
        supports_color_function: support.supports_color_function,
        supports_relative_color: support.supports_relative_color,
        supports_logical_properties: support.supports_logical_properties,
        supports_css_nesting: support.supports_css_nesting,
        supports_css_scope: support.supports_css_scope,
        supports_cascade_layers: support.supports_cascade_layers,
    }
}

pub fn execute_omena_query_consumer_build_style_sources_for_target_query_with_options(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_query: &str,
    target_options: OmenaQueryTargetTransformOptionsV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
    execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options(
        target_style_path,
        style_sources,
        target_query,
        &TransformExecutionContextV0::default(),
        target_options,
        package_manifests,
    )
}

fn consumer_input_dialect(summary: &OmenaQueryConsumerBuildSummaryV0) -> OmenaParserStyleDialect {
    if summary.dialect == "css" {
        OmenaParserStyleDialect::Css
    } else {
        omena_parser_dialect_for_style_path(&summary.style_path)
    }
}

pub fn attach_omena_query_consumer_build_bundle_summary(
    summary: &mut OmenaQueryConsumerBuildSummaryV0,
    style_source: &str,
) {
    let bundle = summarize_omena_transform_bundle_from_source(
        &summary.style_path,
        style_source,
        consumer_input_dialect(summary),
    );
    summary.bundle = Some(bundle);
    if !summary.ready_surfaces.contains(&"bundleAssetUrlResolution") {
        summary.ready_surfaces.push("bundleAssetUrlResolution");
    }
    if summary
        .bundle
        .as_ref()
        .is_some_and(|bundle| bundle.code_splitting_required)
        && !summary.ready_surfaces.contains(&"bundleCodeSplitPlan")
    {
        summary.ready_surfaces.push("bundleCodeSplitPlan");
    }
}

pub fn summarize_omena_query_bundle_code_split_workspace_plan(
    primary_entry_style_path: &str,
    bundle_entry_style_paths: &[String],
    style_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Result<OmenaQueryBundleCodeSplitWorkspacePlanV0, String> {
    let modules = style_sources_to_transform_bundle_modules(style_sources, &[]);
    let projection =
        project_omena_transform_bundle_linker_inputs_from_parsed_modules(&modules, &[]);
    split_plan_from_projection(
        primary_entry_style_path,
        bundle_entry_style_paths,
        style_sources,
        TransformResolutionContext::from_resolution_inputs(resolution_inputs),
        &modules,
        &projection,
    )
}

fn split_plan_from_projection(
    primary_entry_style_path: &str,
    bundle_entry_style_paths: &[String],
    style_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_context: TransformResolutionContext<'_>,
    modules: &[TransformBundleParsedModuleInputV0],
    projection: &TransformBundleLinkerProjectionV0,
) -> Result<OmenaQueryBundleCodeSplitWorkspacePlanV0, String> {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let dependency_specifiers_by_path = collect_omena_query_bundle_code_split_dependency_specifiers(
        style_sources,
        modules,
        projection,
    );
    let mut entry_style_paths = vec![primary_entry_style_path.to_string()];
    for configured_entry in bundle_entry_style_paths {
        if configured_entry != primary_entry_style_path
            && !entry_style_paths.contains(configured_entry)
        {
            entry_style_paths.push(configured_entry.clone());
        }
    }
    for entry_style_path in &entry_style_paths {
        if !available_style_paths.contains(entry_style_path.as_str()) {
            return Err(format!(
                "bundle entry source is not loaded: {entry_style_path}"
            ));
        }
    }

    let entry_style_path_set = entry_style_paths.iter().cloned().collect::<BTreeSet<_>>();
    let entry_reachability = collect_omena_query_bundle_code_split_entry_reachability(
        entry_style_paths.as_slice(),
        &dependency_specifiers_by_path,
        &available_style_paths,
        resolution_context,
    );

    let mut outputs = Vec::new();
    for (style_path, reachable_from_entries) in entry_reachability {
        let split_boundary = omena_query_bundle_code_split_boundary(
            style_path.as_str(),
            primary_entry_style_path,
            &entry_style_path_set,
            reachable_from_entries.len(),
        );
        outputs.push(OmenaQueryBundleCodeSplitWorkspacePlanOutputV0 {
            is_entry: entry_style_path_set.contains(style_path.as_str()),
            source_path: style_path,
            split_boundary,
            reachable_from_entries: reachable_from_entries.into_iter().collect(),
        });
    }
    let configured_entry_count = outputs
        .iter()
        .filter(|output| output.split_boundary == "entryConfig")
        .count();
    let shared_boundary_count = outputs
        .iter()
        .filter(|output| output.split_boundary == "shared")
        .count();
    let mut ready_surfaces = vec!["bundleCodeSplitPlan", "bundleCodeSplitBoundaryPlan"];
    if configured_entry_count > 0 {
        ready_surfaces.push("bundleCodeSplitEntryConfig");
    }
    if shared_boundary_count > 0 {
        ready_surfaces.push("bundleCodeSplitSharedChunkPlan");
    }

    Ok(OmenaQueryBundleCodeSplitWorkspacePlanV0 {
        schema_version: "0",
        product: "omena-query.bundle-code-split-workspace-plan",
        primary_entry_style_path: primary_entry_style_path.to_string(),
        configured_entry_count,
        output_count: outputs.len(),
        shared_boundary_count,
        outputs,
        ready_surfaces,
    })
}

fn collect_omena_query_bundle_code_split_dependency_specifiers<'a>(
    style_sources: &'a [OmenaQueryStyleSourceInputV0],
    modules: &[TransformBundleParsedModuleInputV0],
    projection: &TransformBundleLinkerProjectionV0,
) -> BTreeMap<&'a str, Vec<String>> {
    let projection_path_by_source_path = projection_path_by_source_path(modules, style_sources);
    let dependency_specifiers_by_projection_path = projection
        .inputs()
        .iter()
        .map(|input| {
            let specifiers = input
                .dependency_edges
                .iter()
                .filter(|edge| bundle_edge_is_module_dependency(edge.kind))
                .map(|edge| edge.import_source.clone())
                .collect::<Vec<_>>();
            (input.source_path.as_str(), specifiers)
        })
        .collect::<BTreeMap<_, _>>();

    style_sources
        .iter()
        .map(|source| {
            let specifiers = projection_path_by_source_path
                .get(source.style_path.as_str())
                .and_then(|projection_path| {
                    dependency_specifiers_by_projection_path.get(projection_path.as_str())
                })
                .cloned()
                .unwrap_or_default();
            (source.style_path.as_str(), specifiers)
        })
        .collect()
}

fn collect_omena_query_bundle_code_split_entry_reachability(
    entry_style_paths: &[String],
    dependency_specifiers_by_path: &BTreeMap<&str, Vec<String>>,
    available_style_paths: &BTreeSet<&str>,
    resolution_context: TransformResolutionContext<'_>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut reachability = BTreeMap::<String, BTreeSet<String>>::new();

    for entry_style_path in entry_style_paths {
        let mut visited = BTreeSet::new();
        let mut stack = vec![entry_style_path.clone()];

        while let Some(style_path) = stack.pop() {
            if !visited.insert(style_path.clone()) {
                continue;
            }
            let Some(import_sources) = dependency_specifiers_by_path.get(style_path.as_str())
            else {
                continue;
            };
            reachability
                .entry(style_path.clone())
                .or_default()
                .insert(entry_style_path.clone());
            for import_source in import_sources {
                let Some(target_path) = resolution_context.resolve_style_module_source(
                    style_path.as_str(),
                    import_source,
                    available_style_paths,
                ) else {
                    continue;
                };
                if dependency_specifiers_by_path.contains_key(target_path.as_str()) {
                    stack.push(target_path);
                }
            }
        }
    }

    reachability
}

fn omena_query_bundle_code_split_boundary(
    style_path: &str,
    primary_entry_style_path: &str,
    entry_style_paths: &BTreeSet<String>,
    reachable_entry_count: usize,
) -> &'static str {
    if style_path == primary_entry_style_path {
        return "entry";
    }
    if entry_style_paths.contains(style_path) {
        return "entryConfig";
    }
    if reachable_entry_count > 1 {
        return "shared";
    }
    "styleDependency"
}

pub fn attach_omena_query_consumer_build_source_map_v3(
    summary: &mut OmenaQueryConsumerBuildSummaryV0,
    style_source: &str,
) {
    let style_source = OmenaQueryStyleSourceInputV0 {
        style_path: summary.style_path.clone(),
        style_source: style_source.to_string(),
    };
    attach_omena_query_consumer_build_source_map_v3_with_sources(summary, &[style_source], &[]);
}

pub fn attach_omena_query_consumer_build_source_map_v3_with_sources(
    summary: &mut OmenaQueryConsumerBuildSummaryV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) {
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        summary.style_path.as_str(),
        style_sources,
        package_manifests,
    );
    attach_omena_query_consumer_build_source_map_v3_with_sources_and_resolution_inputs(
        summary,
        style_sources,
        &resolution_inputs,
    );
}

pub fn attach_omena_query_consumer_build_source_map_v3_with_sources_and_resolution_inputs(
    summary: &mut OmenaQueryConsumerBuildSummaryV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) {
    let stage_path = summary.style_path.clone();
    let staged = if summary.dialect == "css"
        && omena_parser_dialect_for_style_path(&summary.style_path) != OmenaParserStyleDialect::Css
    {
        std::slice::from_ref(&stage_path)
    } else {
        &[]
    };
    attach_source_map_for_inputs(summary, style_sources, resolution_inputs, staged);
}

fn attach_source_map_for_inputs(
    summary: &mut OmenaQueryConsumerBuildSummaryV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    staged: &[String],
) {
    let source_map = build_source_map_for_inputs(
        &summary.style_path,
        style_sources,
        &summary.execution,
        resolution_inputs,
        staged,
    );
    summary.source_map_v3 = Some(source_map);
    if !summary.ready_surfaces.contains(&"sourceMapV3Serializer") {
        summary.ready_surfaces.push("sourceMapV3Serializer");
    }
    if summary
        .source_map_v3
        .as_ref()
        .is_some_and(|source_map| source_map.sources.len() > 1)
        && !summary
            .ready_surfaces
            .contains(&"bundleSourceMapOriginChain")
    {
        summary.ready_surfaces.push("bundleSourceMapOriginChain");
    }
}

pub fn summarize_omena_query_consumer_build_source_map_v3(
    style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    execution: &TransformExecutionSummaryV0,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryTransformSourceMapV3V0 {
    let resolution_inputs =
        resolution_inputs_for_transform_style_sources(style_path, style_sources, package_manifests);
    summarize_omena_query_consumer_build_source_map_v3_with_resolution_inputs(
        style_path,
        style_sources,
        execution,
        &resolution_inputs,
    )
}

pub fn summarize_omena_query_consumer_build_source_map_v3_with_resolution_inputs(
    style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    execution: &TransformExecutionSummaryV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryTransformSourceMapV3V0 {
    build_source_map_for_inputs(style_path, style_sources, execution, resolution_inputs, &[])
}

fn build_source_map_for_inputs(
    style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    execution: &TransformExecutionSummaryV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    staged: &[String],
) -> OmenaQueryTransformSourceMapV3V0 {
    let source_by_path = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<BTreeMap<_, _>>();
    let style_source = source_by_path.get(style_path).copied().unwrap_or_default();
    let dialect = input_dialect(style_path, staged);
    let available_style_paths = source_by_path.keys().copied().collect::<BTreeSet<_>>();
    let imports = import_inline_source_map_segments(
        style_path,
        execution,
        &source_by_path,
        &available_style_paths,
        TransformResolutionContext::from_resolution_inputs(resolution_inputs).with_inputs(staged),
    );
    let source_contents = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    // Mutation envelopes belong to intermediate inputs. Their starts are
    // not necessarily the surviving rule or declaration in the final CSS.
    // Only bypass the general printer when the entire token order is proven
    // and no other module or structural pass could own the generated bytes.
    if imports.is_empty()
        && execution.provenance_preserved
        && execution.css_import_inlines.is_empty()
        && execution
            .executed_pass_ids
            .iter()
            .all(|id| matches!(*id, "print-css" | "whitespace-strip" | "comment-strip"))
        && let Some(segments) =
            aligned_token_segments(style_path, style_source, &execution.output_css, dialect)
    {
        let mut map = serialize_transform_source_map_v3_with_source_contents(
            style_path,
            &execution.output_css,
            style_path,
            &source_contents,
            &segments,
        );
        map.x_omena_pass_ids = execution
            .provenance_derivation_forest
            .nodes
            .iter()
            .map(|node| node.pass_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        return map;
    }
    let artifact = print_transform_execution_artifact_with_dialect_and_source(
        style_path,
        style_source,
        dialect,
        format!(
            "omena-query-consumer-build-source-map-v3:{}:{}",
            style_path,
            style_source.len()
        ),
        &[TransformPassKind::PrintCss],
        default_omena_query_transform_print_options(),
        execution,
    );
    let mut segments = artifact.source_map_segments;
    segments.extend(imports);
    serialize_transform_source_map_v3_with_source_contents(
        style_path,
        &execution.output_css,
        style_path,
        &source_contents,
        &segments,
    )
}

fn summarize_omena_query_linked_bundle_source_map_v3(
    style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    execution: &TransformExecutionSummaryV0,
    materialization: &LinkedEmissionArtifactV0,
    module_executions: &[LinkedModuleExecutionV0],
    segment_plan: Option<&[LinkedEmissionSegmentV0]>,
) -> Result<
    (
        OmenaQueryTransformSourceMapV3V0,
        Vec<OmenaQueryLinkedSourceMapDispositionV0>,
    ),
    String,
> {
    let (segments, dispositions) = linked_bundle_source_map_segments(
        style_sources,
        execution.output_css.as_str(),
        materialization,
        module_executions,
        segment_plan,
    )?;
    let source_contents = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let mut source_map = serialize_transform_source_map_v3_with_source_contents(
        style_path,
        execution.output_css.as_str(),
        style_path,
        source_contents.as_slice(),
        segments.as_slice(),
    );
    source_map.x_omena_pass_ids = linked_bundle_source_map_pass_ids(
        module_executions,
        source_map.x_omena_pass_ids.as_slice(),
    );
    Ok((source_map, dispositions))
}

fn linked_bundle_source_map_pass_ids(
    module_executions: &[LinkedModuleExecutionV0],
    emission_pass_ids: &[&'static str],
) -> Vec<&'static str> {
    module_executions
        .iter()
        .flat_map(|module| module.execution.executed_pass_ids.iter().copied())
        .chain(emission_pass_ids.iter().copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn linked_bundle_source_map_segments(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    generated_css: &str,
    materialization: &LinkedEmissionArtifactV0,
    module_executions: &[LinkedModuleExecutionV0],
    segment_plan: Option<&[LinkedEmissionSegmentV0]>,
) -> Result<
    (
        Vec<TransformSourceMapSegmentV0>,
        Vec<OmenaQueryLinkedSourceMapDispositionV0>,
    ),
    String,
> {
    let source_by_path = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<BTreeMap<_, _>>();
    let execution_by_instance = module_executions
        .iter()
        .map(|module| (&module.module_instance, &module.execution))
        .collect::<BTreeMap<_, _>>();
    let mut segments = Vec::new();
    let mut dispositions = Vec::new();
    if segment_plan.is_some_and(|plan| plan.len() > materialization.module_regions.len()) {
        return Err("linked source map has fewer regions than emission steps".to_owned());
    }
    let print_cst_anchor_segments = |source_path: &str, slice: &str, label: String| {
        print_omena_query_transform_source_with_pretty_options(
            source_path,
            slice,
            transform_print_dialect_for_style_path(source_path),
            label,
            &[],
            default_omena_query_transform_print_options(),
            OmenaQueryPrettyFormatOptionsV0 {
                line_width: 100,
                indent_width: 2,
            },
        )
        .source_map_segments
    };
    for (region_index, region) in materialization.module_regions.iter().enumerate() {
        let source_path = region.module_instance.module().as_str();
        let source = source_by_path.get(source_path).copied().ok_or_else(|| {
            format!("linked source-map module {source_path:?} has no source document")
        })?;
        let module_execution = execution_by_instance
            .get(&region.module_instance)
            .copied()
            .ok_or_else(|| {
                format!(
                    "linked source-map module {:?} has no retained execution",
                    region.module_instance
                )
            })?;
        if region.generated_start > region.generated_end
            || region.generated_end > generated_css.len()
        {
            return Err(format!(
                "linked source-map region for {source_path:?} is outside generated CSS: {}..{} of {}",
                region.generated_start,
                region.generated_end,
                generated_css.len()
            ));
        }

        if let Some(plan) = segment_plan {
            let Some(plan_segment) = plan.get(region_index) else {
                // Empty modules retain a terminal zero-length region. They
                // must not invalidate otherwise exact segment coordinates.
                if region.generated_start != region.generated_end {
                    return Err(format!("missing linked segment for {source_path}"));
                }
                continue;
            };
            if plan_segment.module_instance != region.module_instance
                || plan_segment.generated_start != region.generated_start
                || plan_segment.generated_end != region.generated_end
            {
                return Err(format!(
                    "linked segment does not match the materialized region for {source_path}"
                ));
            }
            let (body_start, body_end) = plan_segment.body_generated_range();
            if body_start == body_end {
                // Synthetic layer boundaries are output, never an invented
                // location at offset zero in the target stylesheet.
                continue;
            }
            let clamped_body_start = body_start
                .max(region.generated_start)
                .min(region.generated_end);
            let clamped_body_end = body_end.max(clamped_body_start).min(region.generated_end);
            let raw_orig_start = plan_segment.source_range_start.min(source.len());
            let raw_orig_end = plan_segment
                .source_range_end
                .max(raw_orig_start)
                .min(source.len());
            let raw_orig_slice = source
                .get(raw_orig_start..raw_orig_end)
                .ok_or_else(|| format!("Invalid original linked segment for {source_path}"))?;
            let leading_ws = raw_orig_slice.len() - raw_orig_slice.trim_start().len();
            let trimmed_orig_slice = raw_orig_slice.trim();
            let orig_start = (raw_orig_start + leading_ws).min(raw_orig_end);
            let body_css = generated_css
                .get(clamped_body_start..clamped_body_end)
                .ok_or_else(|| format!("Invalid generated linked segment for {source_path}"))?;

            let segment_start = segments.len();
            // Coordinates for a transformed slice must not be copied from
            // its pre-transform print. Project a CST anchor only when the
            // original and emitted token streams supply both endpoints.
            let aligned =
                aligned_segment_anchors(source_path, trimmed_orig_slice, body_css, || {
                    print_cst_anchor_segments(
                        source_path,
                        trimmed_orig_slice,
                        format!("linked-segment-source-map:{source_path}:{region_index}"),
                    )
                });
            let (mut seg_entries, granularity, fallback_reason) = if let Some(entries) = aligned {
                (
                    entries,
                    OmenaQueryLinkedSourceMapGranularityV0::CstAnchors,
                    None,
                )
            } else {
                let (seg, reason) =
                    linked_whole_module_fallback_segment(source_path, trimmed_orig_slice, body_css);
                validate_linked_source_map_original_segment(
                    source_path,
                    trimmed_orig_slice,
                    body_css,
                    &seg,
                    OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
                    Some(reason),
                )?;
                (
                    vec![seg],
                    OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
                    Some(reason),
                )
            };
            for seg in &mut seg_entries {
                seg.original_start += orig_start;
                seg.original_end += orig_start;
                seg.generated_start += clamped_body_start;
                seg.generated_end += clamped_body_start;
                seg.original_start_point = transform_source_map_point(source, seg.original_start);
                seg.original_end_point = transform_source_map_point(source, seg.original_end);
                seg.generated_start_point =
                    transform_source_map_point(generated_css, seg.generated_start);
                seg.generated_end_point =
                    transform_source_map_point(generated_css, seg.generated_end);
                seg.pass_id = "linked-order-emission";
            }
            segments.extend(seg_entries);
            dispositions.push(OmenaQueryLinkedSourceMapDispositionV0 {
                module_instance: region.module_instance.clone(),
                granularity,
                fallback_reason,
                segment_count: segments.len() - segment_start,
            });
            continue;
        }
        let region_css = generated_css
            .get(region.generated_start..region.generated_end)
            .unwrap_or(module_execution.output_css.as_str());
        let effective_generated_module_css =
            if region_css.len() != module_execution.output_css.len() {
                region_css
            } else {
                module_execution.output_css.as_str()
            };
        let (mut module_segments, granularity, fallback_reason) =
            if source == effective_generated_module_css {
                let raw_segments = print_cst_anchor_segments(
                    source_path,
                    source,
                    format!("linked-module-source-map:{source_path}"),
                );
                (
                    raw_segments,
                    OmenaQueryLinkedSourceMapGranularityV0::CstAnchors,
                    None,
                )
            } else {
                let (segment, fallback_reason) = linked_whole_module_fallback_segment(
                    source_path,
                    source,
                    effective_generated_module_css,
                );
                (
                    vec![segment],
                    OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
                    Some(fallback_reason),
                )
            };
        for segment in &module_segments {
            validate_linked_source_map_original_segment(
                source_path,
                source,
                effective_generated_module_css,
                segment,
                granularity,
                fallback_reason,
            )?;
        }
        let segment_start = segments.len();
        for segment in &mut module_segments {
            segment.generated_start += region.generated_start;
            segment.generated_end += region.generated_start;
            if segment.generated_start < region.generated_start
                || segment.generated_end > region.generated_end
            {
                return Err(format!(
                    "linked source-map segment for {source_path:?} is outside its materialized region: {}..{} not within {}..{}",
                    segment.generated_start,
                    segment.generated_end,
                    region.generated_start,
                    region.generated_end
                ));
            }
            segment.generated_start_point =
                transform_source_map_point(generated_css, segment.generated_start);
            segment.generated_end_point =
                transform_source_map_point(generated_css, segment.generated_end);
            segment.pass_id = "linked-order-emission";
        }
        segments.extend(module_segments);
        dispositions.push(OmenaQueryLinkedSourceMapDispositionV0 {
            module_instance: region.module_instance.clone(),
            granularity,
            fallback_reason,
            segment_count: segments.len() - segment_start,
        });
    }
    Ok((segments, dispositions))
}

pub(crate) const LINKED_FALLBACK_EXACT_TOKEN_REASON: &str =
    "module output differs; fallback anchors a unique surviving token sequence";
pub(crate) const LINKED_FALLBACK_AMBIGUOUS_TOKEN_REASON: &str = "module output differs; fallback uses source-start convention because the surviving token sequence is ambiguous";
pub(crate) const LINKED_FALLBACK_SOURCE_START_REASON: &str =
    "module output differs; fallback uses source-start convention without token correspondence";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkedFallbackSourceTokenRangeV0 {
    NoMatch,
    Unique { start: usize, end: usize },
    Ambiguous,
}

// The same parser and ordered correspondence are used for linked slices
// and direct output. Matching text elsewhere in a file is never evidence.
type TokenSpanPair = (std::ops::Range<usize>, std::ops::Range<usize>);

fn aligned_token_ranges(
    source: &str,
    generated: &str,
    dialect: OmenaParserStyleDialect,
) -> Option<Vec<TokenSpanPair>> {
    let original = lex_omena_query_omena_parser_style_source(source, dialect);
    if !original.errors().is_empty() {
        return None;
    }
    let left = canonical_map_tokens(original.tokens());
    if left.is_empty() {
        return None;
    }
    let span = |t: &omena_parser::LexedToken| transform_token_start(t)..transform_token_end(t);
    if source == generated {
        return Some(left.into_iter().map(|t| (span(t), span(t))).collect());
    }
    let output = lex_omena_query_omena_parser_style_source(generated, dialect);
    if !output.errors().is_empty() {
        return None;
    }
    let right = canonical_map_tokens(output.tokens());
    if left.len() != right.len() {
        return None;
    }
    left.into_iter()
        .zip(right)
        .map(|(a, b)| (a.kind == b.kind && a.text == b.text).then(|| (span(a), span(b))))
        .collect()
}

fn aligned_token_segments(
    path: &str,
    source: &str,
    generated: &str,
    dialect: OmenaParserStyleDialect,
) -> Option<Vec<TransformSourceMapSegmentV0>> {
    // Both token streams are monotone. Visit each byte once even for a
    // single very long minified line, retaining byte and UTF-16 offsets.
    fn cursor(
        text: &str,
    ) -> impl FnMut(usize) -> Option<omena_query_transform_runner::TransformSourceMapPointV0> + '_
    {
        let mut point = transform_source_map_point(text, 0);
        move |end| {
            for c in text.get(point.byte_offset..end)?.chars() {
                if c == '\n' {
                    point.line += 1;
                    point.utf8_column = 0;
                    point.utf16_column = 0;
                } else {
                    point.utf8_column += c.len_utf8();
                    point.utf16_column += c.len_utf16();
                }
            }
            point.byte_offset = end;
            Some(point.clone())
        }
    }
    let mut original_point = cursor(source);
    let mut generated_point = cursor(generated);
    aligned_token_ranges(source, generated, dialect)?
        .into_iter()
        .map(|(a, b)| {
            Some(TransformSourceMapSegmentV0 {
                source_path: path.to_owned(),
                original_start: a.start,
                original_end: a.end,
                generated_start: b.start,
                generated_end: b.end,
                original_start_point: original_point(a.start)?,
                original_end_point: original_point(a.end)?,
                generated_start_point: generated_point(b.start)?,
                generated_end_point: generated_point(b.end)?,
                pass_id: TransformPassKind::PrintCss.id(),
            })
        })
        .collect()
}

fn aligned_segment_anchors(
    path: &str,
    source: &str,
    generated: &str,
    anchors: impl FnOnce() -> Vec<TransformSourceMapSegmentV0>,
) -> Option<Vec<TransformSourceMapSegmentV0>> {
    if source.is_empty() || generated.is_empty() {
        return None;
    }
    if source == generated {
        let mut entries = anchors();
        for segment in &mut entries {
            segment.generated_start = segment.original_start;
            segment.generated_end = segment.original_end;
        }
        return (!entries.is_empty()).then_some(entries);
    }
    let dialect = omena_parser_dialect_for_style_path(path);
    let mut starts = BTreeMap::new();
    let mut ends = BTreeMap::new();
    for (a, b) in aligned_token_ranges(source, generated, dialect)? {
        starts.insert(a.start, b.start);
        ends.insert(a.end, b.end);
    }
    let mut entries = anchors();
    entries.retain_mut(|seg| {
        let (Some(&start), Some(&end)) =
            (starts.get(&seg.original_start), ends.get(&seg.original_end))
        else {
            return false;
        };
        seg.generated_start = start;
        seg.generated_end = end;
        start < end
    });
    (!entries.is_empty()).then_some(entries)
}

fn linked_whole_module_fallback_segment(
    source_path: &str,
    source: &str,
    generated_module_css: &str,
) -> (TransformSourceMapSegmentV0, &'static str) {
    let token_range =
        linked_fallback_exact_source_token_range(source_path, source, generated_module_css);
    let (original_start, original_end, reason) = match token_range {
        LinkedFallbackSourceTokenRangeV0::Unique { start, end } => {
            (start, end, LINKED_FALLBACK_EXACT_TOKEN_REASON)
        }
        LinkedFallbackSourceTokenRangeV0::Ambiguous => (
            linked_fallback_source_start(source_path, source),
            source.len(),
            LINKED_FALLBACK_AMBIGUOUS_TOKEN_REASON,
        ),
        LinkedFallbackSourceTokenRangeV0::NoMatch => (
            linked_fallback_source_start(source_path, source),
            source.len(),
            LINKED_FALLBACK_SOURCE_START_REASON,
        ),
    };
    (
        TransformSourceMapSegmentV0 {
            source_path: source_path.to_string(),
            original_start,
            original_end,
            generated_start: 0,
            generated_end: generated_module_css.len(),
            original_start_point: transform_source_map_point(source, original_start),
            original_end_point: transform_source_map_point(source, original_end),
            generated_start_point: transform_source_map_point(generated_module_css, 0),
            generated_end_point: transform_source_map_point(
                generated_module_css,
                generated_module_css.len(),
            ),
            pass_id: "linked-order-emission",
        },
        reason,
    )
}

fn linked_fallback_exact_source_token_range(
    source_path: &str,
    source: &str,
    generated_module_css: &str,
) -> LinkedFallbackSourceTokenRangeV0 {
    let dialect = omena_parser_dialect_for_style_path(source_path);
    let source_lexed = lex_omena_query_omena_parser_style_source(source, dialect);
    let generated_lexed = lex_omena_query_omena_parser_style_source(generated_module_css, dialect);
    if !source_lexed.errors().is_empty() || !generated_lexed.errors().is_empty() {
        return LinkedFallbackSourceTokenRangeV0::NoMatch;
    }
    let source_tokens = canonical_map_tokens(source_lexed.tokens());
    let generated_tokens = canonical_map_tokens(generated_lexed.tokens());
    if generated_tokens.is_empty() || source_tokens.len() < generated_tokens.len() {
        return LinkedFallbackSourceTokenRangeV0::NoMatch;
    }
    let mut matching_ranges = source_tokens
        .windows(generated_tokens.len())
        .filter(|window| {
            window
                .iter()
                .zip(&generated_tokens)
                .all(|(source_token, generated_token)| {
                    source_token.kind == generated_token.kind
                        && source_token.text == generated_token.text
                })
        })
        .filter_map(|window| {
            let first = window.first()?;
            let last = window.last()?;
            Some((
                u32::from(first.range.start()) as usize,
                u32::from(last.range.end()) as usize,
            ))
        });
    let Some((start, end)) = matching_ranges.next() else {
        return LinkedFallbackSourceTokenRangeV0::NoMatch;
    };
    if matching_ranges.next().is_some() {
        LinkedFallbackSourceTokenRangeV0::Ambiguous
    } else {
        LinkedFallbackSourceTokenRangeV0::Unique { start, end }
    }
}

fn linked_fallback_source_start(source_path: &str, source: &str) -> usize {
    let dialect = omena_parser_dialect_for_style_path(source_path);
    let lexed = lex_omena_query_omena_parser_style_source(source, dialect);
    if !lexed.errors().is_empty() {
        return source.len();
    }
    let tokens = lexed
        .tokens()
        .iter()
        .filter(|token| !token.kind.is_trivia())
        .collect::<Vec<_>>();
    let mut cursor = 0;
    while tokens.get(cursor).is_some_and(|token| {
        token.kind == omena_syntax::SyntaxKind::AtKeyword
            && token.text.eq_ignore_ascii_case("@import")
    }) {
        let Some(relative_end) = tokens[cursor..]
            .iter()
            .position(|token| token.kind == omena_syntax::SyntaxKind::Semicolon)
        else {
            return source.len();
        };
        cursor += relative_end + 1;
    }
    tokens.get(cursor).map_or(source.len(), |token| {
        u32::from(token.range.start()) as usize
    })
}

fn canonical_map_tokens(tokens: &[omena_parser::LexedToken]) -> Vec<&omena_parser::LexedToken> {
    let non_trivia = tokens
        .iter()
        .filter(|token| !token.kind.is_trivia())
        .collect::<Vec<_>>();
    non_trivia
        .iter()
        .enumerate()
        .filter_map(|(index, token)| {
            let optional_terminal_semicolon = token.kind == omena_syntax::SyntaxKind::Semicolon
                && non_trivia
                    .get(index + 1)
                    .is_some_and(|next| next.kind == omena_syntax::SyntaxKind::RightBrace);
            (!optional_terminal_semicolon).then_some(*token)
        })
        .collect()
}

fn validate_linked_source_map_original_segment(
    source_path: &str,
    source: &str,
    generated_module_css: &str,
    segment: &TransformSourceMapSegmentV0,
    granularity: OmenaQueryLinkedSourceMapGranularityV0,
    fallback_reason: Option<&str>,
) -> Result<(), String> {
    if segment.source_path != source_path
        || segment.original_start > segment.original_end
        || segment.original_end > source.len()
        || !source.is_char_boundary(segment.original_start)
        || !source.is_char_boundary(segment.original_end)
    {
        return Err(format!(
            "linked source-map segment for {source_path:?} has invalid original range {}..{} of {}",
            segment.original_start,
            segment.original_end,
            source.len()
        ));
    }
    let expected_start_point = transform_source_map_point(source, segment.original_start);
    let expected_end_point = transform_source_map_point(source, segment.original_end);
    if segment.original_start_point != expected_start_point
        || segment.original_end_point != expected_end_point
    {
        return Err(format!(
            "linked source-map segment for {source_path:?} has original points inconsistent with {}..{}",
            segment.original_start, segment.original_end
        ));
    }
    if granularity == OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback {
        let token_range =
            linked_fallback_exact_source_token_range(source_path, source, generated_module_css);
        let expected_source_start = linked_fallback_source_start(source_path, source);
        match fallback_reason {
            Some(LINKED_FALLBACK_EXACT_TOKEN_REASON)
                if token_range
                    != (LinkedFallbackSourceTokenRangeV0::Unique {
                        start: segment.original_start,
                        end: segment.original_end,
                    }) =>
            {
                return Err(format!(
                    "linked source-map fallback for {source_path:?} claims correspondence without one unique matching token window"
                ));
            }
            Some(LINKED_FALLBACK_AMBIGUOUS_TOKEN_REASON) => {
                if token_range != LinkedFallbackSourceTokenRangeV0::Ambiguous
                    || segment.original_start != expected_source_start
                    || segment.original_end != source.len()
                {
                    return Err(format!(
                        "linked source-map fallback for {source_path:?} has a dishonest ambiguous-token convention"
                    ));
                }
            }
            Some(LINKED_FALLBACK_SOURCE_START_REASON) => {
                if token_range != LinkedFallbackSourceTokenRangeV0::NoMatch
                    || segment.original_start != expected_source_start
                    || segment.original_end != source.len()
                {
                    return Err(format!(
                        "linked source-map fallback for {source_path:?} has a dishonest source-start convention"
                    ));
                }
            }
            Some(LINKED_FALLBACK_EXACT_TOKEN_REASON) => {}
            _ => {
                return Err(format!(
                    "linked source-map fallback for {source_path:?} has no recognized anchor disclosure"
                ));
            }
        }
    }
    Ok(())
}

fn transform_print_dialect_for_style_path(style_path: &str) -> OmenaQueryTransformStyleDialect {
    if style_path.ends_with(".sass") {
        OmenaQueryTransformStyleDialect::Sass
    } else if style_path.ends_with(".scss") {
        OmenaQueryTransformStyleDialect::Scss
    } else if style_path.ends_with(".less") {
        OmenaQueryTransformStyleDialect::Less
    } else {
        OmenaQueryTransformStyleDialect::Css
    }
}

pub fn summarize_omena_query_bundle_code_split_source_map_v3(
    output_file_name: &str,
    generated_css: &str,
    source_path: &str,
    source_content: &str,
) -> OmenaQueryTransformSourceMapV3V0 {
    let segment = TransformSourceMapSegmentV0 {
        source_path: source_path.to_string(),
        original_start: 0,
        original_end: source_content.len(),
        generated_start: 0,
        generated_end: generated_css.len(),
        original_start_point: transform_source_map_point(source_content, 0),
        original_end_point: transform_source_map_point(source_content, source_content.len()),
        generated_start_point: transform_source_map_point(generated_css, 0),
        generated_end_point: transform_source_map_point(generated_css, generated_css.len()),
        pass_id: "code-split-emission",
    };
    serialize_transform_source_map_v3_with_source_contents(
        output_file_name,
        generated_css,
        source_path,
        &[(source_path, source_content)],
        &[segment],
    )
}

fn import_inline_source_map_segments(
    style_path: &str,
    execution: &TransformExecutionSummaryV0,
    source_by_path: &BTreeMap<&str, &str>,
    available_style_paths: &BTreeSet<&str>,
    resolution_context: TransformResolutionContext<'_>,
) -> Vec<TransformSourceMapSegmentV0> {
    // A single input has no other source to attribute an import to.
    if source_by_path.len() < 2 && execution.css_import_inlines.is_empty() {
        return Vec::new();
    }
    let mut segments = Vec::new();
    let mut seen_segments = BTreeSet::new();
    extend_import_graph_source_map_segments(
        &mut segments,
        &mut seen_segments,
        style_path,
        execution,
        source_by_path,
        available_style_paths,
        resolution_context,
    );
    let mut search_start = 0;
    for inline in &execution.css_import_inlines {
        if inline.replacement_css.is_empty() || search_start > execution.output_css.len() {
            continue;
        }
        let Some(resolved_style_path) = resolution_context.resolve_style_module_source(
            style_path,
            inline.import_source.as_str(),
            available_style_paths,
        ) else {
            continue;
        };
        let Some(imported_source) = source_by_path.get(resolved_style_path.as_str()).copied()
        else {
            continue;
        };
        let Some((generated_start, generated_end, _exact_match)) =
            find_import_origin_generated_range(
                execution.output_css.as_str(),
                search_start..execution.output_css.len(),
                &inline.replacement_css,
                resolved_style_path.as_str(),
                imported_source,
            )
        else {
            continue;
        };
        push_unique_import_origin_segment(
            &mut segments,
            &mut seen_segments,
            resolved_style_path,
            imported_source,
            execution.output_css.as_str(),
            generated_start,
            generated_end,
        );
        search_start = generated_end;
    }
    segments
}

fn extend_import_graph_source_map_segments(
    segments: &mut Vec<TransformSourceMapSegmentV0>,
    seen_segments: &mut BTreeSet<(String, usize, usize, &'static str)>,
    style_path: &str,
    execution: &TransformExecutionSummaryV0,
    source_by_path: &BTreeMap<&str, &str>,
    available_style_paths: &BTreeSet<&str>,
    resolution_context: TransformResolutionContext<'_>,
) {
    let style_sources = source_by_path
        .iter()
        .map(|(style_path, style_source)| (*style_path, *style_source))
        .collect::<Vec<_>>();
    let style_fact_entries =
        collect_style_facts_for_inputs(&style_sources, resolution_context.preprocessed_css_paths);
    let entries_by_path = style_fact_entries
        .iter()
        .map(|entry| (entry.style_path.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let owned_source_by_path = source_by_path
        .iter()
        .map(|(style_path, style_source)| ((*style_path).to_string(), (*style_source).to_string()))
        .collect::<BTreeMap<_, _>>();
    let mut visiting = BTreeSet::new();
    let context = ImportGraphSourceMapSegmentContext {
        output_css: execution.output_css.as_str(),
        entries_by_path: &entries_by_path,
        owned_source_by_path: &owned_source_by_path,
        source_by_path,
        available_style_paths,
        resolution_context,
    };
    collect_import_graph_source_map_segments(
        segments,
        seen_segments,
        style_path,
        0,
        execution.output_css.len(),
        &context,
        &mut visiting,
    );
}

struct ImportGraphSourceMapSegmentContext<'a> {
    output_css: &'a str,
    entries_by_path: &'a BTreeMap<&'a str, &'a OmenaQueryStyleFactEntry>,
    owned_source_by_path: &'a BTreeMap<String, String>,
    source_by_path: &'a BTreeMap<&'a str, &'a str>,
    available_style_paths: &'a BTreeSet<&'a str>,
    resolution_context: TransformResolutionContext<'a>,
}

fn collect_import_graph_source_map_segments(
    segments: &mut Vec<TransformSourceMapSegmentV0>,
    seen_segments: &mut BTreeSet<(String, usize, usize, &'static str)>,
    importer_style_path: &str,
    generated_start_bound: usize,
    generated_end_bound: usize,
    context: &ImportGraphSourceMapSegmentContext<'_>,
    visiting: &mut BTreeSet<String>,
) {
    if !visiting.insert(importer_style_path.to_string()) {
        return;
    }
    let Some(entry) = context.entries_by_path.get(importer_style_path) else {
        visiting.remove(importer_style_path);
        return;
    };

    for edge in entry
        .facts
        .sass_module_edges
        .iter()
        .filter(|edge| edge.kind == "sassImport")
    {
        let Some(resolved_style_path) = context.resolution_context.resolve_style_module_source(
            importer_style_path,
            edge.source.as_str(),
            context.available_style_paths,
        ) else {
            continue;
        };
        let Some(imported_source) = context
            .source_by_path
            .get(resolved_style_path.as_str())
            .copied()
        else {
            continue;
        };
        // This is an optional map refinement, never a transform authorization.
        // An unavailable evaluation cannot contribute a guessed span.
        let Ok(Some(replacement_css)) = resolve_import_inline_replacement_for_transform_context(
            resolved_style_path.as_str(),
            context.entries_by_path,
            context.available_style_paths,
            context.owned_source_by_path,
            context.resolution_context,
            &mut BTreeSet::new(),
        ) else {
            continue;
        };
        if replacement_css.is_empty() || generated_start_bound > generated_end_bound {
            continue;
        }
        let Some((generated_start, generated_end, exact_match)) =
            find_import_origin_generated_range(
                context.output_css,
                generated_start_bound..generated_end_bound,
                replacement_css.as_str(),
                resolved_style_path.as_str(),
                imported_source,
            )
        else {
            continue;
        };
        push_unique_import_origin_segment(
            segments,
            seen_segments,
            resolved_style_path.clone(),
            imported_source,
            context.output_css,
            generated_start,
            generated_end,
        );
        collect_import_graph_source_map_segments(
            segments,
            seen_segments,
            resolved_style_path.as_str(),
            if exact_match {
                generated_start
            } else {
                generated_start_bound
            },
            if exact_match {
                generated_end
            } else {
                generated_end_bound
            },
            context,
            visiting,
        );
    }

    visiting.remove(importer_style_path);
}

fn find_import_origin_generated_range(
    output_css: &str,
    search_range: std::ops::Range<usize>,
    replacement_css: &str,
    source_path: &str,
    source: &str,
) -> Option<(usize, usize, bool)> {
    if search_range.start > search_range.end || search_range.end > output_css.len() {
        return None;
    }
    if let Some(relative_start) = output_css[search_range.clone()].find(replacement_css) {
        let generated_start = search_range.start + relative_start;
        return Some((
            generated_start,
            generated_start + replacement_css.len(),
            true,
        ));
    }

    let runtime_index =
        omena_semantic::summarize_style_runtime_index_facts_from_source(source_path, source);
    let mut candidate_needles = Vec::new();
    if let Some(runtime_index) = runtime_index {
        candidate_needles.extend(
            runtime_index
                .class_selector_names
                .iter()
                .map(|name| format!(".{name}")),
        );
        candidate_needles.extend(runtime_index.custom_property_names.iter().map(|name| {
            let mut rendered = String::new();
            let _ = omena_syntax::ident::render_authored(name, &mut rendered);
            rendered
        }));
        candidate_needles.extend(
            runtime_index
                .keyframe_names
                .iter()
                .map(|name| format!("@keyframes {name}")),
        );
    } else {
        let facts = summarize_omena_query_omena_parser_style_facts(
            source,
            omena_parser_dialect_for_style_path(source_path),
        );
        candidate_needles.extend(
            facts
                .class_selector_names
                .iter()
                .map(|name| format!(".{name}")),
        );
        candidate_needles.extend(facts.custom_property_names.iter().map(|name| {
            let mut rendered = String::new();
            let _ = omena_syntax::ident::render_authored(name, &mut rendered);
            rendered
        }));
        candidate_needles.extend(
            facts
                .keyframe_names
                .iter()
                .map(|name| format!("@keyframes {name}")),
        );
    }

    let mut generated_start = None;
    let mut generated_end = None;
    for needle in candidate_needles {
        if needle.is_empty() {
            continue;
        }
        let Some(relative_start) = output_css[search_range.clone()].find(needle.as_str()) else {
            continue;
        };
        let start = search_range.start + relative_start;
        let end = start + needle.len();
        generated_start = Some(generated_start.map_or(start, |current: usize| current.min(start)));
        generated_end = Some(generated_end.map_or(end, |current: usize| current.max(end)));
    }

    match (generated_start, generated_end) {
        (Some(start), Some(end)) if start < end => Some((start, end, false)),
        _ => None,
    }
}

fn push_unique_import_origin_segment(
    segments: &mut Vec<TransformSourceMapSegmentV0>,
    seen_segments: &mut BTreeSet<(String, usize, usize, &'static str)>,
    source_path: String,
    source: &str,
    output_css: &str,
    generated_start: usize,
    generated_end: usize,
) {
    let pass_id = TransformPassKind::ImportInline.id();
    if !seen_segments.insert((source_path.clone(), generated_start, generated_end, pass_id)) {
        return;
    }
    segments.push(TransformSourceMapSegmentV0 {
        source_path,
        original_start: 0,
        original_end: source.len(),
        generated_start,
        generated_end,
        original_start_point: transform_source_map_point(source, 0),
        original_end_point: transform_source_map_point(source, source.len()),
        generated_start_point: transform_source_map_point(output_css, generated_start),
        generated_end_point: transform_source_map_point(output_css, generated_end),
        pass_id,
    });
}

fn validate_build_input_stages(
    sources: &[OmenaQueryStyleSourceInputV0],
    context: &TransformExecutionContextV0,
    passes: &[String],
) -> Result<(), String> {
    let staged = staged_inputs(context);
    validate_preprocessed_inputs(sources, staged)?;
    if staged.is_empty() {
        return Ok(());
    }
    for (pass, dialects) in [
        (
            "scss-module-evaluate",
            &[OmenaParserStyleDialect::Scss, OmenaParserStyleDialect::Sass][..],
        ),
        ("less-module-evaluate", &[OmenaParserStyleDialect::Less][..]),
    ] {
        if passes.iter().any(|p| p == pass)
            && !sources
                .iter()
                .any(|s| dialects.contains(&input_dialect(&s.style_path, staged)))
        {
            return Err(format!(
                "Preprocessed CSS cannot be evaluated again with {pass}."
            ));
        }
    }
    Ok(())
}

fn staged_inputs(context: &TransformExecutionContextV0) -> &[String] {
    context
        .preprocessed_css_paths
        .as_deref()
        .unwrap_or_default()
}

fn context_dialect(path: &str, context: &TransformExecutionContextV0) -> OmenaParserStyleDialect {
    input_dialect(path, staged_inputs(context))
}

fn resolution_inputs_for_transform_style_sources(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryStyleResolutionInputsV0 {
    let workspace_uri = infer_transform_workspace_uri(target_style_path, style_sources);
    load_omena_query_workspace_style_resolution_inputs(workspace_uri.as_deref(), package_manifests)
}

fn infer_transform_workspace_uri(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> Option<String> {
    let target_path = path_from_transform_style_path(target_style_path);
    let target_parent = target_path.as_deref().and_then(Path::parent);
    if let Some(root) = target_parent.and_then(discover_transform_workspace_root) {
        return Some(transform_path_to_file_uri(root));
    }

    style_sources
        .iter()
        .filter_map(|source| path_from_transform_style_path(source.style_path.as_str()))
        .filter_map(|path| {
            path.parent()
                .and_then(discover_transform_workspace_root)
                .map(transform_path_to_file_uri)
        })
        .next()
}

fn path_from_transform_style_path(style_path: &str) -> Option<PathBuf> {
    if let Some(path) = style_path.strip_prefix("file://") {
        return Some(PathBuf::from(path));
    }
    if style_path.starts_with('/') {
        return Some(PathBuf::from(style_path));
    }
    None
}

fn discover_transform_workspace_root(path: &Path) -> Option<&Path> {
    path.ancestors().find(|candidate| {
        [
            "tsconfig.json",
            "tsconfig.base.json",
            "jsconfig.json",
            "package.json",
            "vite.config.ts",
            "vite.config.mts",
            "vite.config.cts",
            "vite.config.js",
            "vite.config.mjs",
            "vite.config.cjs",
            "webpack.config.ts",
            "webpack.config.mts",
            "webpack.config.cts",
            "webpack.config.js",
            "webpack.config.mjs",
            "webpack.config.cjs",
            "next.config.ts",
            "next.config.mts",
            "next.config.cts",
            "next.config.js",
            "next.config.mjs",
            "next.config.cjs",
        ]
        .iter()
        .any(|marker| candidate.join(marker).is_file())
    })
}

fn transform_path_to_file_uri(path: &Path) -> String {
    format!("file://{}", path.to_string_lossy())
}

/// Resolver and evaluator products are scoped to the current owner. A DTO
/// cannot replace selected imports or transplant an earlier preparation.
/// The executor can still validate explicit scalar bindings on one input.
fn transform_request_options(
    context: &TransformExecutionContextV0,
    bundle: bool,
) -> TransformExecutionContextV0 {
    let mut request = context.clone();
    request.prepared_stylesheet = None;
    request.cascade_peers = None;
    request.import_inlines.clear();
    request.css_module_value_resolutions.clear();
    request.css_module_composes_resolutions.clear();
    if bundle {
        request.scss_module_evaluation = None;
        request.less_module_evaluation = None;
    }
    request
}

/// The V0 standalone preview can take authored CSS replacements as inputs.
/// They do not establish the contents of a resolved file or authorize a build.
/// Only transform-plan and transform-execute use these hypothetical inputs.
fn preview_transform_context(
    path: &str,
    options: &TransformExecutionContextV0,
) -> TransformExecutionContextV0 {
    let mut preview = transform_request_options(options, false);
    if context_dialect(path, options) == OmenaParserStyleDialect::Css {
        preview
            .css_module_composes_resolutions
            .clone_from(&options.css_module_composes_resolutions);
        preview
            .css_module_value_resolutions
            .clone_from(&options.css_module_value_resolutions);
        let mut seen = std::collections::BTreeMap::new();
        for item in &options.import_inlines {
            seen.entry(&item.import_source)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(item));
        }
        for item in seen.into_values().flatten() {
            if omena_parser::parse_only(&item.replacement_css, OmenaParserStyleDialect::Css)
                .errors()
                .is_empty()
            {
                preview.import_inlines.push(item.clone());
            }
        }
    }
    preview
}

fn merge_single_source_transform_context(
    style_path: &str,
    style_source: &str,
    context: &TransformExecutionContextV0,
) -> TransformExecutionContextV0 {
    merge_transform_context(
        summarize_omena_query_transform_context_from_sources_with_resolution_context(
            style_path,
            [(style_path, style_source)],
            TransformResolutionContext::from_resolution_inputs(
                &OmenaQueryStyleResolutionInputsV0::default(),
            )
            .with_inputs(staged_inputs(context)),
        )
        .context,
        &transform_request_options(context, false),
    )
}

fn merge_workspace_transform_context(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    context: &TransformExecutionContextV0,
    resolution_context: TransformResolutionContext<'_>,
) -> TransformExecutionContextV0 {
    let style_refs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let derived = summarize_omena_query_transform_context_from_sources_with_resolution_context(
        target_style_path,
        style_refs,
        resolution_context.with_inputs(staged_inputs(context)),
    )
    .context;
    merge_transform_context(derived, &transform_request_options(context, false))
}

pub fn list_omena_query_transform_pass_summaries() -> Vec<OmenaQueryTransformPassSummaryV0> {
    all_transform_pass_kinds()
        .into_iter()
        .map(|kind| OmenaQueryTransformPassSummaryV0 {
            id: kind.id(),
            title: kind.title(),
            reads_semantic_graph: kind.reads_semantic_graph(),
            reads_cascade_model: kind.reads_cascade_model(),
            explicit_opt_in_required: kind.explicit_opt_in_required(),
            dialect_restriction: kind.dialect_restriction(),
            spec_snapshot: kind.spec_snapshot(),
            opt_in_policy: kind.opt_in_policy(),
        })
        .collect()
}

pub fn execute_omena_query_transform_passes_from_source_with_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
) -> OmenaQueryTransformExecuteSummaryV0 {
    execute_transform_passes_for_analyzed_context(
        style_path,
        style_source,
        requested_pass_ids,
        &context.clone().without_usage_authority(),
    )
}

fn execute_transform_passes_for_analyzed_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
) -> OmenaQueryTransformExecuteSummaryV0 {
    let preview = preview_transform_context(style_path, context);
    let context = merge_single_source_transform_context(style_path, style_source, context);
    let context = merge_transform_context(context, &preview);
    if pass_ids_require_closed_world_bundle(requested_pass_ids)
        && let Some(closed_world_bundle) = build_closed_world_bundle_for_single_style_source_context(
            style_path,
            style_source,
            requested_pass_ids,
            &context,
        )
    {
        return execute_omena_query_transform_passes_from_source_with_context_and_closed_world_bundle(
            style_path,
            style_source,
            requested_pass_ids,
            &context,
            &closed_world_bundle,
            closed_world_bundle_reachability_precision(&context, &closed_world_bundle),
            &TransformExecutionPolicyV0::default(),
        );
    }

    execute_omena_query_transform_passes_from_source_with_open_world_context(
        style_path,
        style_source,
        requested_pass_ids,
        &context,
        &TransformExecutionPolicyV0::default(),
    )
}

fn execute_omena_query_transform_passes_from_source_with_open_world_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    execution_policy: &TransformExecutionPolicyV0,
) -> OmenaQueryTransformExecuteSummaryV0 {
    let (requested_passes, unknown_pass_ids) =
        requested_transform_passes_from_ids(requested_pass_ids);

    let (admitted_passes, preflight_refusals) = strict_query_preflight(
        requested_pass_ids,
        requested_passes,
        execution_policy,
        false,
    );
    let expected_decision_count = admitted_passes.len();

    let dialect = context_dialect(style_path, context);
    let mut execution = execute_transform_passes_on_source_with_dialect_context_and_policy(
        style_source,
        dialect,
        &admitted_passes,
        context,
        execution_policy,
    );
    merge_strict_preflight_refusals(&mut execution, preflight_refusals);
    enforce_strict_decision_coverage(&mut execution, execution_policy, expected_decision_count);
    let semantic_removal_count = execution.semantic_removals.len();
    let open_world_snapshot = open_world_snapshot_for_closed_world_passes(requested_pass_ids);
    let ready_surfaces = transform_execute_ready_surfaces_with_open_world_snapshot(
        open_world_snapshot.as_ref(),
        vec!["transformExecutionRuntime", "transformPassOutcomeContract"],
    );

    OmenaQueryTransformExecuteSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-execute",
        style_path: style_path.to_string(),
        requested_pass_ids: requested_pass_ids.to_vec(),
        unknown_pass_ids,
        execution,
        semantic_removal_count,
        open_world_snapshot,
        ready_surfaces,
    }
}

fn execute_omena_query_transform_passes_from_source_with_context_and_closed_world_bundle(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    reachability_precision: FactPrecision,
    execution_policy: &TransformExecutionPolicyV0,
) -> OmenaQueryTransformExecuteSummaryV0 {
    let (requested_passes, unknown_pass_ids) =
        requested_transform_passes_from_ids(requested_pass_ids);

    let (admitted_passes, preflight_refusals) =
        strict_query_preflight(requested_pass_ids, requested_passes, execution_policy, true);
    let expected_decision_count = admitted_passes.len();

    let dialect = context_dialect(style_path, context);
    let mut execution = execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_precision_and_policy(
            style_source,
            dialect,
            &admitted_passes,
            context,
            closed_world_bundle,
            reachability_precision,
            execution_policy,
        );
    merge_strict_preflight_refusals(&mut execution, preflight_refusals);
    enforce_strict_decision_coverage(&mut execution, execution_policy, expected_decision_count);
    let semantic_removal_count = execution.semantic_removals.len();

    OmenaQueryTransformExecuteSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-execute",
        style_path: style_path.to_string(),
        requested_pass_ids: requested_pass_ids.to_vec(),
        unknown_pass_ids,
        execution,
        semantic_removal_count,
        open_world_snapshot: None,
        ready_surfaces: vec![
            "transformExecutionRuntime",
            "transformPassOutcomeContract",
            "closedWorldBundle",
        ],
    }
}

fn execute_omena_query_transform_passes_from_module_with_context_and_closed_world_bundle(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
    execution_inputs: ModuleQualifiedExecutionInputsV0<'_>,
    execution_policy: &TransformExecutionPolicyV0,
) -> Result<OmenaQueryTransformExecuteSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
    let (requested_passes, unknown_pass_ids) =
        requested_transform_passes_from_ids(requested_pass_ids);
    let (admitted_passes, preflight_refusals) =
        strict_query_preflight(requested_pass_ids, requested_passes, execution_policy, true);
    let expected_decision_count = admitted_passes.len();

    let dialect = context_dialect(style_path, context);
    let mut execution = if let Some(token_ownership_census) =
        execution_inputs.token_ownership_census
    {
        token_ownership_census
            .execute_module_transform_passes_with_ownership_admission_for_identity(
                style_source,
                dialect,
                &admitted_passes,
                context,
                execution_inputs.closed_world_bundle,
                execution_inputs.module_instance,
                execution_inputs.ownership_module_instance,
                execution_inputs.reachability_precision,
                execution_policy,
                execution_inputs.retained_class_names,
            )?
    } else {
        execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle_and_retained_class_names(
            style_source,
            dialect,
            &admitted_passes,
            context,
            execution_inputs.closed_world_bundle,
            execution_inputs.module_instance,
            execution_inputs.reachability_precision,
            execution_policy,
            execution_inputs.retained_class_names,
        )?
    };
    merge_strict_preflight_refusals(&mut execution, preflight_refusals);
    enforce_strict_decision_coverage(&mut execution, execution_policy, expected_decision_count);
    let semantic_removal_count = execution.semantic_removals.len();

    Ok(OmenaQueryTransformExecuteSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-execute",
        style_path: style_path.to_string(),
        requested_pass_ids: requested_pass_ids.to_vec(),
        unknown_pass_ids,
        execution,
        semantic_removal_count,
        open_world_snapshot: None,
        ready_surfaces: vec![
            "transformExecutionRuntime",
            "transformPassOutcomeContract",
            "closedWorldBundle",
            "moduleQualifiedReachability",
        ],
    })
}

fn strict_query_preflight(
    requested_pass_ids: &[String],
    requested_passes: Vec<TransformPassKind>,
    execution_policy: &TransformExecutionPolicyV0,
    has_closed_world_bundle: bool,
) -> (Vec<TransformPassKind>, Vec<TransformStrictPolicyEventV0>) {
    let Some(policy) = execution_policy.strict_policy.as_ref() else {
        return (requested_passes, Vec::new());
    };
    let requirements = OmenaQueryBuildAdmissionRequirementsV0 {
        refuse_unknown_pass_ids: policy.refuse_unknown_pass_ids,
        require_closed_world_evidence: policy.require_closed_world_evidence,
        require_complete_decisions: policy.require_complete_decisions,
    };
    let refusals = summarize_omena_query_build_preflight_refusals(
        requested_pass_ids,
        has_closed_world_bundle,
        requirements,
    );
    let refused_pass_ids = refusals
        .iter()
        .map(|event| event.pass_id.as_str())
        .collect::<BTreeSet<_>>();
    let admitted_passes = requested_passes
        .into_iter()
        .filter(|pass| !refused_pass_ids.contains(pass.id()))
        .collect();
    (admitted_passes, refusals)
}

pub fn summarize_omena_query_build_preflight_refusals(
    pass_ids: &[String],
    has_closed_world_bundle: bool,
    requirements: OmenaQueryBuildAdmissionRequirementsV0,
) -> Vec<TransformStrictPolicyEventV0> {
    let mut seen = BTreeSet::new();
    pass_ids
        .iter()
        .filter(|pass_id| seen.insert(pass_id.as_str()))
        .filter_map(|pass_id| match transform_pass_kind_from_id(pass_id) {
            None if requirements.refuse_unknown_pass_ids => Some(TransformStrictPolicyEventV0 {
                pass_id: pass_id.clone(),
                reasons: vec![TransformStrictPolicyReasonV0::UnknownPass],
            }),
            Some(pass)
                if requirements.require_closed_world_evidence
                    && transform_pass_requires_closed_world_bundle(pass)
                    && !has_closed_world_bundle =>
            {
                Some(TransformStrictPolicyEventV0 {
                    pass_id: pass_id.clone(),
                    reasons: vec![TransformStrictPolicyReasonV0::ClosedWorldEvidenceUnavailable],
                })
            }
            _ => None,
        })
        .collect()
}

pub fn summarize_omena_query_build_decision_coverage_refusal(
    decision_coverage_complete: bool,
    requirements: OmenaQueryBuildAdmissionRequirementsV0,
) -> Option<TransformStrictPolicyEventV0> {
    (requirements.require_complete_decisions && !decision_coverage_complete).then(|| {
        TransformStrictPolicyEventV0 {
            pass_id: "execution-plan".to_string(),
            reasons: vec![TransformStrictPolicyReasonV0::DecisionCoverageIncomplete],
        }
    })
}

fn merge_strict_preflight_refusals(
    execution: &mut TransformExecutionSummaryV0,
    refusals: Vec<TransformStrictPolicyEventV0>,
) {
    for refusal in refusals {
        execution
            .strict_policy
            .record_refusal(refusal.pass_id, refusal.reasons);
    }
}

fn enforce_strict_decision_coverage(
    execution: &mut TransformExecutionSummaryV0,
    execution_policy: &TransformExecutionPolicyV0,
    expected_decision_count: usize,
) {
    let requirements = execution_policy
        .strict_policy
        .as_ref()
        .map(|policy| OmenaQueryBuildAdmissionRequirementsV0 {
            refuse_unknown_pass_ids: policy.refuse_unknown_pass_ids,
            require_closed_world_evidence: policy.require_closed_world_evidence,
            require_complete_decisions: policy.require_complete_decisions,
        })
        .unwrap_or_default();
    if let Some(refusal) = summarize_omena_query_build_decision_coverage_refusal(
        execution.decisions.len() == expected_decision_count,
        requirements,
    ) {
        execution
            .strict_policy
            .record_refusal(refusal.pass_id, refusal.reasons);
    }
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
pub fn execute_omena_query_transform_passes_from_source_with_transform_catalog_trace(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
) -> OmenaQueryTransformCatalogTransformExecuteSummaryV0 {
    let execution = execute_omena_query_transform_passes_from_source(
        style_path,
        style_source,
        requested_pass_ids,
    );
    let requested_passes = requested_pass_ids
        .iter()
        .filter_map(|pass_id| transform_pass_kind_from_id(pass_id))
        .collect::<Vec<_>>();
    let dialect = omena_parser_dialect_for_style_path(style_path);
    let (_traced_execution, transform_catalog_trace) =
        execute_transform_passes_on_source_with_transform_catalog_trace_and_dialect(
            style_source,
            dialect,
            requested_passes.as_slice(),
        );
    let parallel_plan =
        plan_transform_passes_parallel_transform_catalog_layers(requested_passes.as_slice());
    let mut reorderability_certificates = Vec::new();
    let mut differential_witnesses = Vec::new();

    if let Some((left, right)) = requested_passes.first().zip(requested_passes.get(1)) {
        let (certificate, witness) =
            evaluate_transform_catalog_reorderability_with_differential_corpus(
                *left,
                *right,
                &[style_source],
            );
        reorderability_certificates.push(certificate);
        differential_witnesses.push(witness);
    }

    build_transform_catalog_execute_summary_v0(
        execution,
        transform_catalog_trace,
        parallel_plan,
        reorderability_certificates,
        differential_witnesses,
    )
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
fn build_transform_catalog_execute_summary_v0(
    execution: OmenaQueryTransformExecuteSummaryV0,
    transform_catalog_trace: OmenaQueryTransformCatalogModelTraceV0,
    parallel_plan: OmenaQueryTransformCatalogTransformPassParallelPlanV0,
    reorderability_certificates: Vec<OmenaQueryTransformCatalogReorderabilityCertificateV0>,
    differential_witnesses: Vec<OmenaQueryTransformCatalogDifferentialCommutativityWitnessV0>,
) -> OmenaQueryTransformCatalogTransformExecuteSummaryV0 {
    build_transform_catalog_execute_summary_with_legacy_field_v0(
        execution,
        transform_catalog_trace,
        parallel_plan,
        reorderability_certificates,
        differential_witnesses,
    )
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "constructs a retained serialized field; owned by omena-query maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn build_transform_catalog_execute_summary_with_legacy_field_v0(
    execution: OmenaQueryTransformExecuteSummaryV0,
    transform_catalog_trace: OmenaQueryTransformCatalogModelTraceV0,
    parallel_plan: OmenaQueryTransformCatalogTransformPassParallelPlanV0,
    reorderability_certificates: Vec<OmenaQueryTransformCatalogReorderabilityCertificateV0>,
    differential_witnesses: Vec<OmenaQueryTransformCatalogDifferentialCommutativityWitnessV0>,
) -> OmenaQueryTransformCatalogTransformExecuteSummaryV0 {
    OmenaQueryTransformCatalogTransformExecuteSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-execute-transform-catalog-trace",
        product_scope: "explicitOptInTransformCatalogTraceProductLane",
        default_product_mechanism: false,
        global_transform_theorem_claimed: false,
        execution,
        lawvere_trace: transform_catalog_trace,
        parallel_plan,
        reorderability_certificates,
        differential_witnesses,
        ready_surfaces: vec![
            "queryTransformExecutionHandoff",
            "transformCatalogModelTrace",
            "transformCatalogParallelPlanTrace",
            "transformCatalogDifferentialReorderabilityCertificate",
        ],
    }
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use execute_omena_query_transform_passes_from_source_with_transform_catalog_trace; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn execute_omena_query_transform_passes_from_source_with_lawvere_trace(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
) -> OmenaQueryLawvereTransformExecuteSummaryV0 {
    let execution = execute_omena_query_transform_passes_from_source(
        style_path,
        style_source,
        requested_pass_ids,
    );
    let requested_passes = requested_pass_ids
        .iter()
        .filter_map(|pass_id| transform_pass_kind_from_id(pass_id))
        .collect::<Vec<_>>();
    let dialect = omena_parser_dialect_for_style_path(style_path);
    let (_traced_execution, lawvere_trace) =
        omena_query_transform_runner::execute_transform_passes_on_source_with_lawvere_trace_and_dialect(
            style_source,
            dialect,
            requested_passes.as_slice(),
        );
    let parallel_plan = omena_query_transform_runner::plan_transform_passes_parallel_lawvere_layers(
        requested_passes.as_slice(),
    );
    let mut reorderability_certificates = Vec::new();
    let mut differential_witnesses = Vec::new();
    if let Some((left, right)) = requested_passes.first().zip(requested_passes.get(1)) {
        let (certificate, witness) =
            omena_query_transform_runner::evaluate_lawvere_reorderability_with_differential_corpus(
                *left,
                *right,
                &[style_source],
            );
        reorderability_certificates.push(certificate);
        differential_witnesses.push(witness);
    }

    OmenaQueryLawvereTransformExecuteSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-execute-lawvere-trace",
        product_scope: "explicitOptInLawvereTraceProductLane",
        default_product_mechanism: false,
        global_transform_theorem_claimed: false,
        execution,
        lawvere_trace,
        parallel_plan,
        reorderability_certificates,
        differential_witnesses,
        ready_surfaces: vec![
            "queryTransformExecutionHandoff",
            "lawvereModelTrace",
            "lawvereParallelPlanTrace",
            "lawvereDifferentialReorderabilityCertificate",
        ],
    }
}

pub fn summarize_omena_query_transform_context_from_sources<'a>(
    target_style_path: &str,
    styles: impl IntoIterator<Item = (&'a str, &'a str)>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryTransformContextFromSourcesSummaryV0 {
    let styles = styles.into_iter().collect::<Vec<_>>();
    let style_sources = styles
        .iter()
        .map(|(style_path, style_source)| OmenaQueryStyleSourceInputV0 {
            style_path: (*style_path).to_string(),
            style_source: (*style_source).to_string(),
        })
        .collect::<Vec<_>>();
    let resolution_inputs = resolution_inputs_for_transform_style_sources(
        target_style_path,
        style_sources.as_slice(),
        package_manifests,
    );
    summarize_omena_query_transform_context_from_sources_with_resolution_context(
        target_style_path,
        styles,
        TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
    )
}

pub fn summarize_omena_query_transform_context_from_sources_with_resolution_inputs<'a>(
    target_style_path: &str,
    styles: impl IntoIterator<Item = (&'a str, &'a str)>,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryTransformContextFromSourcesSummaryV0 {
    summarize_omena_query_transform_context_from_sources_with_resolution_context(
        target_style_path,
        styles,
        TransformResolutionContext::from_resolution_inputs(resolution_inputs),
    )
}

fn apply_transform_source_replacements(
    source: &str,
    mut replacements: Vec<(usize, usize, String)>,
) -> (String, usize) {
    if replacements.is_empty() {
        return (source.to_string(), 0);
    }
    replacements.sort_by_key(|replacement| replacement.0);
    let mut output = source.to_string();
    let mut mutation_count = 0usize;
    for (start, end, replacement) in replacements.into_iter().rev() {
        if start > end || end > output.len() {
            continue;
        }
        output.replace_range(start..end, replacement.as_str());
        mutation_count += 1;
    }
    (output, mutation_count)
}

fn transform_token_start(token: &omena_parser::LexedToken) -> usize {
    let start: u32 = token.range.start().into();
    start as usize
}

fn transform_token_end(token: &omena_parser::LexedToken) -> usize {
    let end: u32 = token.range.end().into();
    end as usize
}

fn extend_passes_from_ids(ids: &[&'static str], passes: &mut Vec<TransformPassKind>) {
    for candidate in all_transform_pass_kinds() {
        if ids.contains(&candidate.id()) && !passes.contains(&candidate) {
            passes.push(candidate);
        }
    }
}

fn requested_transform_passes_from_ids(
    requested_pass_ids: &[String],
) -> (Vec<TransformPassKind>, Vec<String>) {
    let mut requested_passes = Vec::new();
    let mut unknown_pass_ids = Vec::new();

    for pass_id in requested_pass_ids {
        match transform_pass_kind_from_id(pass_id) {
            Some(pass) => requested_passes.push(pass),
            None => unknown_pass_ids.push(pass_id.clone()),
        }
    }

    (requested_passes, unknown_pass_ids)
}

fn pass_ids_require_closed_world_bundle(pass_ids: &[String]) -> bool {
    pass_ids
        .iter()
        .filter_map(|pass_id| transform_pass_kind_from_id(pass_id))
        .any(transform_pass_requires_closed_world_bundle)
}

fn open_world_snapshot_for_closed_world_passes(pass_ids: &[String]) -> Option<OpenWorldSnapshotV0> {
    if !pass_ids_require_closed_world_bundle(pass_ids) {
        return None;
    }

    Some(OpenWorldSnapshotV0::new(format!(
        "closed-world bundle unavailable for requested passes: {}",
        pass_ids.join(", ")
    )))
}

fn consumer_build_ready_surfaces_with_open_world_snapshot(
    snapshot: Option<&OpenWorldSnapshotV0>,
    mut ready_surfaces: Vec<&'static str>,
) -> Vec<&'static str> {
    if snapshot.is_some() && !ready_surfaces.contains(&"openWorldSnapshot") {
        ready_surfaces.push("openWorldSnapshot");
    }
    ready_surfaces
}

fn extend_ready_surfaces(
    mut ready_surfaces: Vec<&'static str>,
    additions: impl IntoIterator<Item = &'static str>,
) -> Vec<&'static str> {
    for surface in additions {
        if !ready_surfaces.contains(&surface) {
            ready_surfaces.push(surface);
        }
    }
    ready_surfaces
}

fn transform_execute_ready_surfaces_with_open_world_snapshot(
    snapshot: Option<&OpenWorldSnapshotV0>,
    ready_surfaces: Vec<&'static str>,
) -> Vec<&'static str> {
    consumer_build_ready_surfaces_with_open_world_snapshot(snapshot, ready_surfaces)
}

fn requested_pass_ids_include_tree_shake(requested_pass_ids: &[String]) -> bool {
    requested_pass_ids
        .iter()
        .filter_map(|pass_id| transform_pass_kind_from_id(pass_id))
        .any(|pass| {
            matches!(
                pass,
                TransformPassKind::TreeShakeClass
                    | TransformPassKind::TreeShakeKeyframes
                    | TransformPassKind::TreeShakeValue
                    | TransformPassKind::TreeShakeCustomProperty
            )
        })
}

#[derive(Clone, Copy)]
struct ClosedWorldStylesheetRequestV0<'a> {
    target_style_path: &'a str,
    style_sources: &'a [OmenaQueryStyleSourceInputV0],
    requested_pass_ids: &'a [String],
    context: &'a TransformExecutionContextV0,
    reachability_context: &'a TransformExecutionContextV0,
    attribution_report: Option<&'a OmenaQueryModuleReachabilityAttributionReportV0>,
    resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
    external_sifs: &'a [OmenaQueryExternalSifInputV0],
    source_set_closed: bool,
}

fn build_closed_world_outcome_for_style_sources(
    request: ClosedWorldStylesheetRequestV0<'_>,
) -> OmenaQueryClosedWorldOutcomeV0 {
    closed_world_outcome_from_link_result(
        link_closed_world_stylesheet_for_style_sources(
            request,
            TransformBundleLinkOptionsV0::default(),
        )
        .into_requested_policy_result()
        .map(|linked| linked.linked_stylesheet),
        request.requested_pass_ids,
    )
}

fn link_closed_world_stylesheet_for_style_sources(
    request: ClosedWorldStylesheetRequestV0<'_>,
    link_options: TransformBundleLinkOptionsV0,
) -> TransformBundleEmissionAdmissionV0 {
    let modules = style_sources_to_transform_bundle_modules(
        request.style_sources,
        staged_inputs(request.context),
    );
    let projection =
        project_omena_transform_bundle_linker_inputs_from_parsed_modules(&modules, &[]);
    let resolution = TransformResolutionContext::from_resolution_inputs(request.resolution_inputs)
        .with_inputs(staged_inputs(request.context));
    link_parsed_stylesheet(request, resolution, link_options, modules, projection)
}

fn link_parsed_stylesheet(
    request: ClosedWorldStylesheetRequestV0<'_>,
    resolution: TransformResolutionContext<'_>,
    link_options: TransformBundleLinkOptionsV0,
    modules: Vec<TransformBundleParsedModuleInputV0>,
    projection: TransformBundleLinkerProjectionV0,
) -> TransformBundleEmissionAdmissionV0 {
    let reachability_inputs = if requested_pass_ids_include_tree_shake(request.requested_pass_ids) {
        request
            .style_sources
            .iter()
            .map(|source| {
                transform_bundle_semantic_reachability_input_from_context_and_attribution(
                    source.style_path.as_str(),
                    request.reachability_context,
                    request.attribution_report,
                )
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let prepared = configure_linker_projection(
        &[request.target_style_path],
        request.style_sources,
        reachability_inputs.as_slice(),
        resolution,
        modules,
        projection,
    );
    let module_metadata = style_sources_to_closed_world_metadata(
        &prepared.projection,
        request.context,
        request.external_sifs,
        request.source_set_closed,
    );
    evaluate_omena_transform_bundle_projection_emission_admission_with_resolved_dependencies_and_options(
        &[request.target_style_path],
        &prepared.projection,
        &prepared.emission_item_projection,
        prepared.resolved_dependencies.as_slice(),
        &module_metadata,
        link_options,
    )
}

struct PreparedTransformBundleLinkerProjectionV0 {
    projection: TransformBundleLinkerProjectionV0,
    emission_item_projection: TransformBundleEmissionItemProjectionV0,
    resolved_dependencies: Vec<TransformBundleResolvedDependencyV0>,
    #[cfg(test)]
    expected_instance_reachability_count: usize,
    #[cfg(test)]
    emitted_instance_reachability_count: usize,
}

struct TransformBundleDependencyResolutionTemplateV0 {
    source_path: String,
    edge_kind: TransformBundleEdgeKind,
    import_source: String,
    import_ordinal: Option<u32>,
    policy_step_keys: Vec<&'static str>,
    resolution_kind: &'static str,
    candidate_count: usize,
    target_source_path: Option<String>,
    target_configuration: omena_parser::ConfigurationHashV0,
}

#[allow(deprecated)]
fn fan_out_reachability_to_instances(
    modules: &[TransformBundleParsedModuleInputV0],
    reachability_inputs: &[TransformBundleSemanticReachabilityInputV0],
    configurations_by_source_path: &BTreeMap<String, BTreeSet<omena_parser::ConfigurationHashV0>>,
) -> (Vec<TransformBundleInstanceReachabilityInputV0>, usize) {
    let mut reachability_by_path =
        BTreeMap::<String, TransformBundleSemanticReachabilityInputV0>::new();
    for input in reachability_inputs {
        let source_path = normalize_omena_transform_bundle_path(&input.source_path);
        let merged = reachability_by_path
            .entry(source_path.clone())
            .or_insert_with(|| TransformBundleSemanticReachabilityInputV0::new(source_path));
        merged.analysis = merge_query_reachability_analysis(merged.analysis, input.analysis);
        merged.class_names.extend(input.class_names.iter().cloned());
        merged
            .keyframe_names
            .extend(input.keyframe_names.iter().cloned());
        merged.value_names.extend(input.value_names.iter().cloned());
        merged
            .custom_property_names
            .extend(input.custom_property_names.iter().cloned());
        merged.class_names.sort();
        merged.class_names.dedup();
        merged.keyframe_names.sort();
        merged.keyframe_names.dedup();
        merged.value_names.sort();
        merged.value_names.dedup();
        merged.custom_property_names =
            dedupe_custom_property_names(merged.custom_property_names.drain(..));
    }

    let expected_instance_reachability_count = reachability_by_path
        .keys()
        .filter_map(|source_path| configurations_by_source_path.get(source_path))
        .map(BTreeSet::len)
        .sum();
    let admitted = modules
        .iter()
        .filter_map(|entry| {
            let instance = entry.module_instance_keys().into_iter().next()?;
            Some((
                instance.module().as_str().to_owned(),
                instance.module().clone(),
            ))
        })
        .collect::<BTreeMap<_, _>>();
    let instance_reachability_inputs = reachability_by_path
        .into_iter()
        .flat_map(|(source_path, reachability)| {
            let module = admitted.get(&source_path);
            configurations_by_source_path
                .get(&source_path)
                .into_iter()
                .flatten()
                .filter_map(move |configuration| {
                    let module = module?.clone();
                    let mut input = TransformBundleInstanceReachabilityInputV0::new(
                        omena_parser::ModuleInstanceKeyV0::new(module, configuration.clone()),
                        InstanceReachabilityDerivationV0::PathUnionNoInstanceDiscriminator,
                    );
                    input.class_names.clone_from(&reachability.class_names);
                    input
                        .keyframe_names
                        .clone_from(&reachability.keyframe_names);
                    input.value_names.clone_from(&reachability.value_names);
                    input
                        .custom_property_names
                        .clone_from(&reachability.custom_property_names);
                    input.analysis = reachability.analysis;
                    Some(input)
                })
        })
        .collect::<Vec<_>>();

    (
        instance_reachability_inputs,
        expected_instance_reachability_count,
    )
}

fn merge_query_reachability_analysis(
    current: TransformBundleReachabilityAnalysisV0,
    incoming: TransformBundleReachabilityAnalysisV0,
) -> TransformBundleReachabilityAnalysisV0 {
    match (current, incoming) {
        (TransformBundleReachabilityAnalysisV0::Analyzed, next) => next,
        (unavailable @ TransformBundleReachabilityAnalysisV0::Unanalyzed { .. }, _) => unavailable,
        _ => TransformBundleReachabilityAnalysisV0::Unanalyzed {
            cause: TransformBundleReachabilityUnanalyzedCauseV0::AnalysisResultUnavailable,
        },
    }
}

#[allow(deprecated)]
fn prepare_transform_bundle_linker_projection(
    entrypoint_paths: &[&str],
    style_sources: &[OmenaQueryStyleSourceInputV0],
    reachability_inputs: &[TransformBundleSemanticReachabilityInputV0],
    resolution_context: TransformResolutionContext<'_>,
) -> PreparedTransformBundleLinkerProjectionV0 {
    let modules = style_sources_to_transform_bundle_modules(
        style_sources,
        resolution_context.preprocessed_css_paths,
    );
    let provisional_projection =
        project_omena_transform_bundle_linker_inputs_from_parsed_modules(&modules, &[]);
    configure_linker_projection(
        entrypoint_paths,
        style_sources,
        reachability_inputs,
        resolution_context,
        modules,
        provisional_projection,
    )
}

#[allow(deprecated)]
fn configure_linker_projection(
    entrypoint_paths: &[&str],
    style_sources: &[OmenaQueryStyleSourceInputV0],
    reachability_inputs: &[TransformBundleSemanticReachabilityInputV0],
    resolution_context: TransformResolutionContext<'_>,
    mut modules: Vec<TransformBundleParsedModuleInputV0>,
    provisional_projection: TransformBundleLinkerProjectionV0,
) -> PreparedTransformBundleLinkerProjectionV0 {
    if !resolution_context.package_manifests.is_empty() {
        let manifests =
            super::semantic_package_manifests_for_query(resolution_context.package_manifests);
        modules = modules
            .into_iter()
            .map(|module| module.with_package_manifests(&manifests))
            .collect();
    }
    let (templates, mut configurations_by_source_path) =
        resolve_transform_bundle_projection_dependency_templates(
            &provisional_projection,
            modules.as_slice(),
            style_sources,
            resolution_context,
        );
    let projection_path_by_source_path =
        projection_path_by_source_path(modules.as_slice(), style_sources);
    for entrypoint_path in entrypoint_paths {
        if let Some(projection_path) = projection_path_by_source_path.get(*entrypoint_path) {
            configurations_by_source_path
                .entry(projection_path.clone())
                .or_default()
                .insert(omena_parser::ConfigurationHashV0::none());
        }
    }
    for configurations in configurations_by_source_path.values_mut() {
        if configurations.is_empty() {
            configurations.insert(omena_parser::ConfigurationHashV0::none());
        }
    }
    let (instance_reachability_inputs, expected_instance_reachability_count) =
        fan_out_reachability_to_instances(
            &modules,
            reachability_inputs,
            &configurations_by_source_path,
        );
    let emitted_instance_reachability_count = instance_reachability_inputs.len();
    #[cfg(not(test))]
    let _ = (
        expected_instance_reachability_count,
        emitted_instance_reachability_count,
    );

    modules = modules
        .into_iter()
        .map(|module| {
            let projection_path = module
                .module_instance_keys()
                .into_iter()
                .next()
                .map(|instance| instance.module().as_str().to_string())
                .unwrap_or_else(|| module.source_path().to_string());
            let configurations = configurations_by_source_path
                .remove(&projection_path)
                .unwrap_or_else(|| BTreeSet::from([omena_parser::ConfigurationHashV0::none()]))
                .into_iter()
                .collect();
            module.with_configuration_hashes(configurations)
        })
        .collect();

    let projections =
        project_omena_transform_bundle_linker_and_emission_items_from_parsed_modules_with_instance_reachability(
            modules.as_slice(),
            instance_reachability_inputs.as_slice(),
        );
    let mut projection = projections.linker_projection().clone();
    // These roots were instantiated with the default configuration above.
    // Selecting one is justified by the request, never by its path alone.
    let roots = entrypoint_paths
        .iter()
        .filter_map(|path| {
            projection_path_by_source_path
                .get(*path)
                .map(String::as_str)
        })
        .collect::<BTreeSet<_>>();
    projection.select_default_entries(&roots);
    let resolved_dependencies =
        materialize_transform_bundle_resolved_dependencies(&projection, templates);
    PreparedTransformBundleLinkerProjectionV0 {
        projection,
        emission_item_projection: projections.emission_item_projection().clone(),
        resolved_dependencies,
        #[cfg(test)]
        expected_instance_reachability_count,
        #[cfg(test)]
        emitted_instance_reachability_count,
    }
}

fn resolve_transform_bundle_projection_dependency_templates(
    projection: &TransformBundleLinkerProjectionV0,
    modules: &[TransformBundleParsedModuleInputV0],
    style_sources: &[OmenaQueryStyleSourceInputV0],
    resolution_context: TransformResolutionContext<'_>,
) -> (
    Vec<TransformBundleDependencyResolutionTemplateV0>,
    BTreeMap<String, BTreeSet<omena_parser::ConfigurationHashV0>>,
) {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let projection_path_by_source_path = projection_path_by_source_path(modules, style_sources);
    let source_by_projection_path = modules
        .iter()
        .zip(style_sources)
        .filter_map(|(module, source)| {
            module
                .module_instance_keys()
                .into_iter()
                .next()
                .map(|instance| {
                    (
                        instance.module().as_str().to_string(),
                        source.style_source.as_str(),
                    )
                })
        })
        .collect::<BTreeMap<_, _>>();
    let mut configurations_by_source_path = projection
        .inputs()
        .iter()
        .map(|input| (input.source_path.clone(), BTreeSet::new()))
        .collect::<BTreeMap<_, _>>();
    let policy_step_keys = if resolution_context
        .selected
        .is_some_and(|table| table.host_selected)
    {
        vec!["hostSelected"]
    } else {
        summarize_omena_query_style_resolution_policy_v0()
            .steps
            .into_iter()
            .map(|step| step.key)
            .collect::<Vec<_>>()
    };
    let mut templates = Vec::new();
    for input in projection.inputs() {
        let source = source_by_projection_path
            .get(input.source_path.as_str())
            .copied()
            .unwrap_or_default();
        let mut sass_use_ordinal = 0usize;
        let mut sass_forward_ordinal = 0usize;
        for edge in &input.dependency_edges {
            let target_configuration = match edge.kind {
                TransformBundleEdgeKind::SassUse => {
                    let overrides =
                        omena_semantic::derive_sass_module_rule_variable_overrides_at_ordinal(
                            source,
                            "@use",
                            sass_use_ordinal,
                        );
                    sass_use_ordinal += 1;
                    omena_parser::ConfigurationHashV0::new(
                        omena_semantic::summarize_sass_module_configuration_signature(&overrides),
                    )
                }
                TransformBundleEdgeKind::SassForward => {
                    let overrides =
                        omena_semantic::derive_sass_module_forward_variable_override_values_at_ordinal(
                            source,
                            sass_forward_ordinal,
                        );
                    sass_forward_ordinal += 1;
                    omena_parser::ConfigurationHashV0::new(
                        omena_semantic::summarize_sass_module_configuration_signature(&overrides),
                    )
                }
                _ => omena_parser::ConfigurationHashV0::none(),
            };
            let resolution = resolution_context.resolve_style_module(
                input.source_path.as_str(),
                edge.import_source.as_str(),
                &available_style_paths,
            );
            let target_source_path = resolution
                .resolved_style_path
                .as_deref()
                .and_then(|path| projection_path_by_source_path.get(path))
                .cloned();
            if let Some(target_source_path) = target_source_path.as_ref() {
                configurations_by_source_path
                    .entry(target_source_path.clone())
                    .or_default()
                    .insert(target_configuration.clone());
            }
            templates.push(TransformBundleDependencyResolutionTemplateV0 {
                source_path: input.source_path.clone(),
                edge_kind: edge.kind,
                import_source: edge.import_source.clone(),
                import_ordinal: edge.import_ordinal,
                policy_step_keys: policy_step_keys.clone(),
                resolution_kind: resolution.resolution_kind,
                candidate_count: resolution.candidate_count,
                target_source_path,
                target_configuration,
            });
        }
    }
    (templates, configurations_by_source_path)
}

fn projection_path_by_source_path(
    modules: &[TransformBundleParsedModuleInputV0],
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> BTreeMap<String, String> {
    let mut projection_path_by_source_path = BTreeMap::new();
    for (module, source) in modules.iter().zip(style_sources) {
        let Some(instance) = module.module_instance_keys().into_iter().next() else {
            continue;
        };
        let projection_path = instance.module().as_str().to_string();
        projection_path_by_source_path.insert(source.style_path.clone(), projection_path.clone());
        projection_path_by_source_path.insert(projection_path.clone(), projection_path);
    }
    projection_path_by_source_path
}

fn materialize_transform_bundle_resolved_dependencies(
    projection: &TransformBundleLinkerProjectionV0,
    templates: Vec<TransformBundleDependencyResolutionTemplateV0>,
) -> Vec<TransformBundleResolvedDependencyV0> {
    let instance_by_path_and_configuration = projection
        .inputs()
        .iter()
        .map(|input| {
            (
                (
                    input.source_path.as_str(),
                    input.instance.configuration().as_str(),
                ),
                input.instance.clone(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let source_instances_by_path = projection.inputs().iter().fold(
        BTreeMap::<&str, Vec<omena_parser::ModuleInstanceKeyV0>>::new(),
        |mut by_path, input| {
            by_path
                .entry(input.source_path.as_str())
                .or_default()
                .push(input.instance.clone());
            by_path
        },
    );
    let mut resolved_dependencies = Vec::new();
    for template in templates {
        let target_instance = template.target_source_path.as_deref().and_then(|path| {
            instance_by_path_and_configuration
                .get(&(path, template.target_configuration.as_str()))
                .cloned()
        });
        let Some(source_instances) = source_instances_by_path.get(template.source_path.as_str())
        else {
            continue;
        };
        for source_instance in source_instances {
            resolved_dependencies.push(TransformBundleResolvedDependencyV0::new(
                source_instance.clone(),
                template.edge_kind,
                template.import_source.as_str(),
                template.import_ordinal,
                TransformBundleDependencyResolutionV0::attempted(
                    template.policy_step_keys.clone(),
                    template.resolution_kind,
                    template.candidate_count,
                    target_instance.clone(),
                ),
            ));
        }
    }
    resolved_dependencies
}

#[allow(clippy::too_many_arguments)]
fn execute_linked_bundle_modules(
    linked: &LinkedStylesheetWithEmissionItemsV0,
    target_style_path: &str,
    module_inputs: &[LinkedModuleExecutionInputV0<'_>],
    retained_class_names_by_module: &BTreeMap<omena_parser::ModuleInstanceKeyV0, Vec<String>>,
    pass_set: &ConsumerBuildPassSetV0,
    token_ownership_census: Option<&CssModuleTokenOwnershipCensusV0>,
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<LinkedBundleExecutionV0, String> {
    let linked_stylesheet = &linked.linked_stylesheet;
    let target_instance = linked_stylesheet
        .entrypoints
        .first()
        .ok_or_else(|| format!("linked bundle has no entrypoint for {target_style_path:?}"))?;
    let mut transformed_modules = Vec::with_capacity(linked_stylesheet.module_instances.len());
    let mut module_executions = Vec::with_capacity(linked_stylesheet.module_instances.len());

    for module_input in module_inputs {
        let module_instance = module_input.module_instance;
        let style_path = module_instance.module().as_str();
        let class_name_rewrites = if pass_set
            .effective
            .iter()
            .any(|pass_id| TransformPassKind::HashCssModuleClassNames.id() == pass_id)
        {
            module_input.context.class_name_rewrites.clone()
        } else {
            Vec::new()
        };
        let retained_class_names = retained_class_names_by_module
            .get(module_instance)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let execution_inputs = ModuleQualifiedExecutionInputsV0 {
            closed_world_bundle: &linked_stylesheet.closed_world_bundle,
            module_instance,
            ownership_module_instance: &module_input.ownership_module_instance,
            reachability_precision: closed_world_bundle_reachability_precision(
                &module_input.context,
                &linked_stylesheet.closed_world_bundle,
            ),
            retained_class_names,
            token_ownership_census,
        };
        let summary =
            execute_omena_query_consumer_build_style_module_with_context_and_closed_world_bundle(
                style_path,
                module_input.style_source.as_str(),
                pass_set,
                &module_input.context,
                execution_inputs,
                options,
            )?;
        let execution = summary.execution;
        let non_empty_import_replacement_count = execution
            .css_import_inlines
            .iter()
            .filter(|inline| !inline.replacement_css.is_empty())
            .count();
        transformed_modules.push(
            TransformBundleTransformedModuleV0::new(
                module_instance.clone(),
                execution.output_css.clone(),
            )
            .with_non_empty_import_replacement_count(non_empty_import_replacement_count),
        );
        module_executions.push(LinkedModuleExecutionV0 {
            module_instance: module_instance.clone(),
            execution,
            class_name_rewrites,
        });
    }

    let docs = module_inputs
        .iter()
        .map(|input| (input.module_instance.clone(), input.document.as_ref()))
        .collect::<BTreeMap<_, _>>();
    let (materialized, segment_plan) = linked
        .materialize_ordered(target_instance, &docs, &transformed_modules)
        .map_err(|error| format!("linked bundle materialization failed: {error:?}"))?;
    let Some(entry_execution) = module_executions
        .iter()
        .find(|module| &module.module_instance == target_instance)
        .map(|module| module.execution.clone())
    else {
        return Err(format!(
            "linked entrypoint {target_style_path:?} was not transformed"
        ));
    };
    #[allow(deprecated)]
    let execution =
        project_linked_bundle_execution(entry_execution, materialized.output_css.as_str());
    Ok(LinkedBundleExecutionV0 {
        execution,
        entry_module_instance: target_instance.clone(),
        module_executions,
        materialization: materialized,
        segment_plan,
        asset_rewrites: Vec::new(),
    })
}

#[allow(clippy::too_many_arguments)]
fn execute_linked_bundle_modules_with_ownership_reference(
    linked: &LinkedStylesheetWithEmissionItemsV0,
    target_style_path: &str,
    workspace: &context::TransformWorkspace<'_>,
    effective_pass_ids: &[String],
    base_context: &TransformExecutionContextV0,
    module_css_module_contexts: &[TransformModuleCssModuleContextV0],
    module_identity_root: Option<&str>,
    pre_rewritten_asset_sources: &[TransformBundleAssetUrlRewriteSummaryV0],
    options: &OmenaQueryConsumerBuildOptionsV0,
) -> Result<LinkedBundleExecutionV0, String> {
    let linked_stylesheet = &linked.linked_stylesheet;
    let pass_set = consumer_build_pass_set(effective_pass_ids);
    let style_fact_entries = workspace.entries;
    let normalized_module_css_module_contexts = module_css_module_contexts
        .iter()
        .map(|context| {
            let mut context = context.clone();
            if let Some(root) = module_identity_root {
                context.module_instance = css_modules::module_instance_key_relative_to_root(
                    &context.module_instance,
                    root,
                )?;
            }
            Ok(context)
        })
        .collect::<Result<Vec<_>, String>>()?;

    let mut module_inputs = Vec::with_capacity(linked_stylesheet.module_instances.len());
    let mut asset_rewrites = Vec::new();
    for module_instance in &linked_stylesheet.module_instances {
        let style_path = module_instance.module().as_str();
        let Some(module_fact_entry) = workspace.by_path.get(style_path).copied() else {
            return Err(format!(
                "linked module {style_path:?} was not found in workspace style sources"
            ));
        };
        let style_source = module_fact_entry.style_source.as_str();
        let mut module_context = merge_transform_context(
            workspace.derive_for_emission(style_path, true).context,
            base_context,
        );
        if let Some(values) = workspace.paired {
            if let Some(reason) = values.failures.get(style_path) {
                return Err(reason.clone());
            }
            // Never inherit an identically named import from the entry point.
            module_context.css_module_value_resolutions = values.replacements(style_path, true);
        }
        if !css_modules::style_path_is_css_module_path(style_path) {
            module_context.emit_module_css = None;
        }
        let token_module_instance = module_identity_root.map_or_else(
            || Ok(module_instance.clone()),
            |root| css_modules::module_instance_key_relative_to_root(module_instance, root),
        )?;
        module_context.class_name_rewrites = derive_class_name_rewrites_for_module_instance(
            module_fact_entry,
            &token_module_instance,
        );
        let derived_module_context =
            TransformModuleCssModuleContextV0::new(token_module_instance.clone())
                .with_class_name_rewrites(module_context.class_name_rewrites.clone())
                .with_composes_resolutions(module_context.css_module_composes_resolutions.clone());
        let selected_module_contexts = context::merge_module_css_module_contexts_first_witness(
            &normalized_module_css_module_contexts,
            &[derived_module_context],
        );
        if let Some(selected) = selected_module_contexts
            .iter()
            .find(|selected| selected.module_instance == token_module_instance)
        {
            module_context.class_name_rewrites = selected.class_name_rewrites.clone();
            module_context.css_module_composes_resolutions = selected.composes_resolutions.clone();
        }
        context::normalize_execution_tables(&mut module_context);
        for inline in &mut module_context.import_inlines {
            inline.replacement_css.clear();
        }
        let source_was_pre_rewritten = pre_rewritten_asset_sources.iter().any(|rewrite| {
            normalize_omena_transform_bundle_path(rewrite.source_path.as_str())
                == normalize_omena_transform_bundle_path(style_path)
        });
        let execution_source = if source_was_pre_rewritten {
            style_source.to_string()
        } else {
            let rewrite = if let Some(document) = workspace.documents.get(style_path) {
                omena_query_transform_runner::rewrite_bundle_asset_urls_from_document(
                    style_path,
                    document,
                    base_context
                        .bundle_workspace_root
                        .as_ref()
                        .map(|_| target_style_path),
                )
            } else if base_context.bundle_workspace_root.is_some() {
                omena_query_transform_runner::rebase_bundle_asset_urls_to_entry(
                    style_path,
                    style_source,
                    target_style_path,
                )
            } else {
                rewrite_omena_transform_bundle_asset_urls_in_source(style_path, style_source)
            };
            let output_css = rewrite.output_css.clone();
            asset_rewrites.push(rewrite);
            output_css
        };
        let document = workspace
            .documents
            .get(style_path)
            .copied()
            .map(LinkedDocument::Borrowed)
            .unwrap_or_else(|| {
                let dialect = input_dialect(style_path, staged_inputs(base_context));
                let document = if css_modules::style_path_is_css_module_path(style_path) {
                    omena_parser::ParsedStyleDocumentV0::for_css_module(style_source, dialect)
                } else {
                    omena_parser::ParsedStyleDocumentV0::new(style_source, dialect)
                };
                LinkedDocument::Owned(Box::new(document))
            });
        module_inputs.push(LinkedModuleExecutionInputV0 {
            document,
            module_instance,
            ownership_module_instance: token_module_instance,
            style_source: execution_source,
            context: module_context,
        });
    }
    if module_inputs.len() > 1 && needs_cascade_peers(&pass_set) {
        // Inventory the actual inputs, including any URL rebasing. Reuse
        // resident parses whenever the execution bytes are unchanged.
        let replacements = module_inputs
            .iter()
            .map(|m| {
                let doc = m.document.as_ref();
                (doc.text() != m.style_source).then(|| {
                    omena_parser::ParsedStyleDocumentV0::new(&m.style_source, doc.dialect())
                })
            })
            .collect::<Vec<_>>();
        let peers = omena_query_transform_runner::CascadePeerSetV0::from_linked_documents(
            module_inputs
                .iter()
                .zip(&replacements)
                .map(|(m, replacement)| {
                    (
                        m.module_instance,
                        replacement.as_ref().unwrap_or_else(|| m.document.as_ref()),
                    )
                }),
        );
        for (i, input) in module_inputs.iter_mut().enumerate() {
            input.context.cascade_peers = Some(peers.for_index(i));
        }
    }
    let retained_class_names_by_module = retained_class_names_for_live_linked_emission_tokens(
        &linked_stylesheet.closed_world_bundle,
        module_inputs.as_slice(),
    );

    let ownership_reference = if pass_set
        .effective
        .iter()
        .any(|pass_id| pass_id_is_fact_consuming(pass_id))
    {
        let reference_pass_ids = pass_set
            .effective
            .iter()
            .filter(|pass_id| !pass_id_is_fact_consuming(pass_id))
            .cloned()
            .collect::<Vec<_>>();
        let reference_pass_set = ConsumerBuildPassSetV0 {
            requested: reference_pass_ids.clone(),
            effective: reference_pass_ids,
        };
        let reference_execution = execute_linked_bundle_modules(
            linked,
            target_style_path,
            module_inputs.as_slice(),
            &retained_class_names_by_module,
            &reference_pass_set,
            None,
            options,
        )?;
        let candidate =
            token_integrity::emitted_selectors(&reference_execution.execution.output_css);
        let mut census = token_integrity::summarize_css_module_token_ownership(
            target_style_path,
            style_fact_entries,
            linked,
            base_context,
            Some(reference_execution.module_executions.as_slice()),
            module_identity_root,
            options.bundle_emission_path,
            &candidate.names,
        )
        .unwrap_or_else(|error| {
            token_integrity::unavailable_css_module_token_ownership_census(
                options.bundle_emission_path,
                error,
            )
        });
        // A linked plain stylesheet still has real, global class sites. It
        // must go through the same region check as a mixed module bundle.
        {
            let by_instance = module_inputs
                .iter()
                .map(|m| (m.module_instance, m.document.as_ref()))
                .collect::<BTreeMap<_, _>>();
            token_integrity::TokenOwners::attest_census(
                token_integrity::TokenOwners::linked(
                    &reference_execution.module_executions,
                    |module| by_instance.get(module).copied(),
                ),
                &mut census,
                &candidate,
                &reference_execution.materialization,
            );
        }
        Some(census)
    } else {
        None
    };

    let mut execution = execute_linked_bundle_modules(
        linked,
        target_style_path,
        module_inputs.as_slice(),
        &retained_class_names_by_module,
        &pass_set,
        ownership_reference.as_ref(),
        options,
    )?;
    execution.asset_rewrites = asset_rewrites;
    Ok(execution)
}

fn pass_id_is_fact_consuming(pass_id: &str) -> bool {
    [
        TransformPassKind::TreeShakeClass,
        TransformPassKind::TreeShakeKeyframes,
        TransformPassKind::TreeShakeValue,
        TransformPassKind::TreeShakeCustomProperty,
    ]
    .into_iter()
    .any(|pass| pass.id() == pass_id)
}

#[deprecated(
    note = "use BundleExecutionSummaryV0 from linked bundle execution-scope evidence; the compatibility projection remains wire-stable until a future major release"
)]
fn project_linked_bundle_execution(
    mut execution: TransformExecutionSummaryV0,
    materialized_output_css: &str,
) -> TransformExecutionSummaryV0 {
    execution.output_byte_len = materialized_output_css.len();
    execution.output_css = materialized_output_css.to_string();
    execution
}

#[derive(Clone)]
struct LinkedModuleExecutionV0 {
    module_instance: omena_parser::ModuleInstanceKeyV0,
    execution: TransformExecutionSummaryV0,
    class_name_rewrites: Vec<TransformClassNameRewriteV0>,
}

enum LinkedDocument<'a> {
    Borrowed(&'a omena_parser::ParsedStyleDocumentV0),
    Owned(Box<omena_parser::ParsedStyleDocumentV0>),
}
impl AsRef<omena_parser::ParsedStyleDocumentV0> for LinkedDocument<'_> {
    fn as_ref(&self) -> &omena_parser::ParsedStyleDocumentV0 {
        match self {
            Self::Borrowed(doc) => doc,
            Self::Owned(doc) => doc,
        }
    }
}

struct LinkedModuleExecutionInputV0<'a> {
    document: LinkedDocument<'a>,
    module_instance: &'a omena_parser::ModuleInstanceKeyV0,
    ownership_module_instance: omena_parser::ModuleInstanceKeyV0,
    style_source: String,
    context: TransformExecutionContextV0,
}

fn retained_class_names_for_live_linked_emission_tokens(
    closed_world_bundle: &ClosedWorldBundleV0,
    module_inputs: &[LinkedModuleExecutionInputV0<'_>],
) -> BTreeMap<omena_parser::ModuleInstanceKeyV0, Vec<String>> {
    // This compatibility guard is active only when distinct module owners still
    // map to an equal emitted token. Module-qualified token derivation makes the
    // ordinary population empty; an injected equal-token carrier remains its
    // fail-closed reachability witness.
    let mut live_emitted_tokens = BTreeSet::new();
    for module_input in module_inputs {
        let Some(symbols) = closed_world_bundle
            .reachability()
            .symbols_for_module(module_input.module_instance)
        else {
            continue;
        };
        for class_name in symbols.class_names() {
            let emitted_token = module_input
                .context
                .class_name_rewrites
                .iter()
                .find(|rewrite| {
                    css_identifier_names_match(rewrite.original_name.as_str(), class_name)
                })
                .map_or(class_name.as_str(), |rewrite| {
                    rewrite.rewritten_name.as_str()
                });
            live_emitted_tokens.insert(emitted_token.to_string());
        }
    }

    module_inputs
        .iter()
        .map(|module_input| {
            let own_reachable = closed_world_bundle
                .reachability()
                .symbols_for_module(module_input.module_instance)
                .map(|symbols| symbols.class_names())
                .unwrap_or_default();
            let retained = if css_modules::style_path_is_css_module_path(
                module_input.module_instance.module().as_str(),
            ) {
                module_input
                    .context
                    .class_name_rewrites
                    .iter()
                    .filter(|rewrite| live_emitted_tokens.contains(&rewrite.rewritten_name))
                    .map(|rewrite| rewrite.original_name.clone())
                    .collect::<BTreeSet<_>>()
            } else {
                live_emitted_tokens.clone()
            }
            .into_iter()
            .filter(|name| {
                !own_reachable
                    .iter()
                    .any(|own| css_identifier_names_match(own, name))
            })
            .collect::<Vec<_>>();
            (module_input.module_instance.clone(), retained)
        })
        .collect()
}

#[derive(Clone)]
struct LinkedBundleExecutionV0 {
    execution: TransformExecutionSummaryV0,
    entry_module_instance: omena_parser::ModuleInstanceKeyV0,
    module_executions: Vec<LinkedModuleExecutionV0>,
    materialization: LinkedEmissionArtifactV0,
    segment_plan: Option<Vec<LinkedEmissionSegmentV0>>,
    asset_rewrites: Vec<TransformBundleAssetUrlRewriteSummaryV0>,
}

fn summarize_bundle_execution(linked: &LinkedBundleExecutionV0) -> BundleExecutionSummaryV0 {
    let mut aggregate_executed_pass_ids = Vec::new();
    let mut seen_executed_pass_ids = BTreeSet::new();
    for pass_id in linked
        .module_executions
        .iter()
        .flat_map(|module| module.execution.executed_pass_ids.iter().copied())
    {
        if seen_executed_pass_ids.insert(pass_id) {
            aggregate_executed_pass_ids.push(pass_id);
        }
    }

    BundleExecutionSummaryV0 {
        schema_version: "0",
        product: "omena-query.bundle-execution",
        entry_module_instance: linked.entry_module_instance.clone(),
        module_executions: linked
            .module_executions
            .iter()
            .map(|module| BundleModuleExecutionV0 {
                module_instance: module.module_instance.clone(),
                execution: module.execution.clone(),
            })
            .collect(),
        emission_execution: BundleEmissionExecutionV0 {
            module_regions: linked.materialization.module_regions.clone(),
            order_entry_regions: linked.materialization.order_entry_regions.clone(),
            emitted_module_count: linked.materialization.emitted_module_count,
            global_order_entry_count: linked.materialization.global_order_entry_count,
        },
        aggregate_mutation_count: linked
            .module_executions
            .iter()
            .map(|module| module.execution.mutation_count)
            .sum(),
        aggregate_executed_pass_ids,
        aggregate_semantic_removal_count: linked
            .module_executions
            .iter()
            .map(|module| module.execution.semantic_removals.len())
            .sum(),
        aggregate_closed_world_refusal_count: linked
            .module_executions
            .iter()
            .map(|module| module.execution.closed_world_admission.refused_count)
            .sum(),
    }
}

fn summarize_linked_bundle_execution_scope(
    linked: &LinkedBundleExecutionV0,
) -> Result<OmenaQueryBundleExecutionScopeEvidenceV0, String> {
    let segmented_active = linked.segment_plan.is_some();
    let mut by_module = BTreeMap::new();
    for region in &linked.materialization.module_regions {
        let (_, total) = by_module
            .entry(&region.module_instance)
            .or_insert((region, 0usize));
        *total += region.generated_end.saturating_sub(region.generated_start);
    }
    let mut module_executions = Vec::with_capacity(linked.module_executions.len());
    for module in &linked.module_executions {
        let &(region, generated_len) = by_module.get(&module.module_instance).ok_or_else(|| {
            format!(
                "linked execution evidence has no materialized region for {:?}",
                module.module_instance
            )
        })?;
        if !segmented_active && generated_len != module.execution.output_byte_len {
            return Err(format!(
                "linked execution evidence byte mismatch for {:?}: execution={}, materialized={generated_len}",
                module.module_instance, module.execution.output_byte_len
            ));
        }
        module_executions.push(OmenaQueryBundleModuleExecutionByteFactsV0 {
            module_instance: module.module_instance.clone(),
            input_byte_len: module.execution.input_byte_len,
            output_byte_len: if segmented_active {
                generated_len
            } else {
                module.execution.output_byte_len
            },
            generated_start: region.generated_start,
            generated_end: region.generated_end,
        });
    }

    if !segmented_active && module_executions.len() != linked.materialization.module_regions.len() {
        return Err(format!(
            "linked execution evidence cardinality mismatch: executions={}, regions={}",
            module_executions.len(),
            linked.materialization.module_regions.len()
        ));
    }
    let summed_module_input_byte_len = module_executions
        .iter()
        .map(|module| module.input_byte_len)
        .sum();
    let summed_module_output_byte_len = module_executions
        .iter()
        .map(|module| module.output_byte_len)
        .sum::<usize>();
    let materialized_output_byte_len = linked.materialization.output_css.len();
    let inter_module_separator_byte_len =
        linked_materialization_separator_byte_len(&linked.materialization)?;
    if summed_module_output_byte_len + inter_module_separator_byte_len
        != materialized_output_byte_len
    {
        return Err(
            "linked execution evidence could not account for bundle output bytes".to_string(),
        );
    }

    Ok(OmenaQueryBundleExecutionScopeEvidenceV0 {
        schema_version: "0",
        product: "omena-query.bundle-execution-scope",
        entry_module_instance: linked.entry_module_instance.clone(),
        field_scopes: bundle_execution_field_scopes(),
        bundle_composite: OmenaQueryBundleCompositeExecutionByteFactsV0 {
            module_count: module_executions.len(),
            summed_module_input_byte_len,
            summed_module_output_byte_len,
            inter_module_separator_byte_len,
            materialized_output_byte_len,
        },
        bundle_execution: summarize_bundle_execution(linked),
        module_executions,
        source_map_dispositions: Vec::new(),
    })
}

fn linked_materialization_separator_byte_len(
    materialization: &LinkedEmissionArtifactV0,
) -> Result<usize, String> {
    let mut cursor = 0usize;
    let mut separator_byte_len = 0usize;
    for region in &materialization.module_regions {
        if region.generated_start < cursor
            || region.generated_start > region.generated_end
            || region.generated_end > materialization.output_css.len()
        {
            return Err(format!(
                "linked execution evidence has invalid materialized region {}..{} after {cursor}",
                region.generated_start, region.generated_end
            ));
        }
        separator_byte_len += region.generated_start - cursor;
        cursor = region.generated_end;
    }
    separator_byte_len += materialization.output_css.len() - cursor;
    Ok(separator_byte_len)
}

fn bundle_execution_field_scopes() -> Vec<OmenaQueryExecutionFieldScopeV0> {
    use OmenaQueryExecutionEvidenceScopeV0::{Bundle, Entry};

    vec![
        execution_field_scope("schemaVersion", Entry, "retained entry execution schema"),
        execution_field_scope("product", Entry, "retained entry execution product"),
        execution_field_scope("inputByteLen", Entry, "retained entry source byte length"),
        execution_field_scope(
            "outputByteLen",
            Bundle,
            "materialized linked bundle output byte length",
        ),
        execution_field_scope(
            "requestedPassIds",
            Entry,
            "retained entry requested pass identifiers",
        ),
        execution_field_scope(
            "orderedPassIds",
            Entry,
            "retained entry ordered pass identifiers",
        ),
        execution_field_scope(
            "executedPassIds",
            Entry,
            "retained entry executed pass identifiers",
        ),
        execution_field_scope(
            "plannedOnlyPassIds",
            Entry,
            "retained entry planned-only pass identifiers",
        ),
        execution_field_scope("mutationCount", Entry, "retained entry mutation count"),
        execution_field_scope(
            "provenancePreserved",
            Entry,
            "retained entry provenance status",
        ),
        execution_field_scope("outputCss", Bundle, "materialized linked bundle CSS"),
        execution_field_scope(
            "cssModuleEvaluation",
            Entry,
            "retained entry CSS module evaluation",
        ),
        execution_field_scope(
            "cssImportInlines",
            Entry,
            "retained entry import-inline outcomes",
        ),
        execution_field_scope(
            "cssModuleComposesExports",
            Entry,
            "retained entry composes exports",
        ),
        execution_field_scope(
            "designTokenRoutes",
            Entry,
            "retained entry design-token routes",
        ),
        execution_field_scope(
            "semanticRemovals",
            Entry,
            "retained entry semantic removals",
        ),
        execution_field_scope(
            "moduleQualifiedShake",
            Entry,
            "retained entry module-qualified shake summary",
        ),
        execution_field_scope(
            "cascadeProofObligations",
            Entry,
            "retained entry cascade proof obligations",
        ),
        execution_field_scope(
            "winnerEqualityObligations",
            Entry,
            "retained entry winner-equality obligations",
        ),
        execution_field_scope(
            "provenanceDerivationForest",
            Entry,
            "retained entry provenance derivation forest",
        ),
        execution_field_scope(
            "structuralIrTransactionTelemetry",
            Entry,
            "retained entry structural transaction telemetry",
        ),
        execution_field_scope(
            "semanticPreservationTelemetry",
            Entry,
            "retained entry semantic preservation telemetry",
        ),
        execution_field_scope(
            "dischargeLedgerTelemetry",
            Entry,
            "retained entry discharge ledger telemetry",
        ),
        execution_field_scope(
            "strictPolicy",
            Entry,
            "retained entry strict-policy summary",
        ),
        execution_field_scope(
            "closedWorldAdmission",
            Entry,
            "retained entry closed-world admission summary",
        ),
        execution_field_scope("decisions", Entry, "retained entry transform decisions"),
        execution_field_scope("outcomes", Entry, "retained entry pass outcomes"),
        execution_field_scope("passPlan", Entry, "retained entry transform pass plan"),
    ]
}

const fn execution_field_scope(
    field_name: &'static str,
    scope: OmenaQueryExecutionEvidenceScopeV0,
    derivation: &'static str,
) -> OmenaQueryExecutionFieldScopeV0 {
    OmenaQueryExecutionFieldScopeV0 {
        field_name,
        scope,
        derivation,
    }
}

pub(crate) fn build_closed_world_bundle_for_single_style_source_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
) -> Option<ClosedWorldBundleV0> {
    build_closed_world_outcome_for_single_style_source_context(
        style_path,
        style_source,
        requested_pass_ids,
        context,
    )
    .bundle()
    .cloned()
}

pub fn summarize_omena_query_closed_world_outcome_for_style_source(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
) -> OmenaQueryClosedWorldOutcomeV0 {
    let context = merge_single_source_transform_context(style_path, style_source, context);
    build_closed_world_outcome_for_single_style_source_context(
        style_path,
        style_source,
        requested_pass_ids,
        &context,
    )
}

#[allow(deprecated)]
fn build_closed_world_outcome_for_single_style_source_context(
    style_path: &str,
    style_source: &str,
    requested_pass_ids: &[String],
    context: &TransformExecutionContextV0,
) -> OmenaQueryClosedWorldOutcomeV0 {
    // One document is not a census of author sheets. Even a complete JS
    // usage graph for class pruning cannot certify absence of external rules.
    if requested_pass_ids
        .iter()
        .any(|id| id == TransformPassKind::LayerFlatten.id())
    {
        return OmenaQueryClosedWorldOutcomeV0::Open {
            blockers: vec![OmenaQueryClosedWorldBlockerV0::ClosedWorldPassUnavailable {
                requested_pass_ids: vec![TransformPassKind::LayerFlatten.id().to_string()],
            }],
        };
    }
    let source = OmenaQueryStyleSourceInputV0 {
        style_path: style_path.to_string(),
        style_source: style_source.to_string(),
    };
    let sources = std::slice::from_ref(&source);
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let reachability_input =
        transform_bundle_semantic_reachability_input_from_context(style_path, context);
    let reachability_inputs = std::slice::from_ref(&reachability_input);
    let prepared = prepare_transform_bundle_linker_projection(
        &[style_path],
        sources,
        reachability_inputs,
        TransformResolutionContext::from_resolution_inputs(&resolution_inputs)
            .with_inputs(staged_inputs(context)),
    );
    let module_metadata =
        style_sources_to_closed_world_metadata(&prepared.projection, context, &[], false);
    if !reachability_input.analysis.is_analyzed() {
        if requested_pass_ids_include_tree_shake(requested_pass_ids) {
            return OmenaQueryClosedWorldOutcomeV0::Open {
                blockers: vec![OmenaQueryClosedWorldBlockerV0::ClosedWorldPassUnavailable {
                    requested_pass_ids: requested_pass_ids.to_vec(),
                }],
            };
        }
        return closed_world_outcome_from_link_result(
            link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
                &[style_path],
                &prepared.projection,
                prepared.resolved_dependencies.as_slice(),
                &module_metadata,
                TransformBundleLinkOptionsV0::default(),
            ),
            requested_pass_ids,
        );
    }

    closed_world_outcome_from_link_result(
        link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
            &[style_path],
            &prepared.projection,
            prepared.resolved_dependencies.as_slice(),
            &module_metadata,
            TransformBundleLinkOptionsV0::default(),
        ),
        requested_pass_ids,
    )
}

fn style_sources_to_transform_bundle_modules(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    staged: &[String],
) -> Vec<TransformBundleParsedModuleInputV0> {
    style_sources
        .iter()
        .map(|source| {
            let dialect = input_dialect(&source.style_path, staged);
            let document = omena_parser::ParsedStyleDocumentV0::new(&source.style_source, dialect);
            TransformBundleParsedModuleInputV0::from_document(&source.style_path, &document)
        })
        .collect()
}

fn style_sources_to_closed_world_metadata(
    projection: &TransformBundleLinkerProjectionV0,
    context: &TransformExecutionContextV0,
    external_sifs: &[OmenaQueryExternalSifInputV0],
    source_set_closed: bool,
) -> Vec<ClosedWorldModuleMetadataV0> {
    projection
        .inputs()
        .iter()
        .map(|input| {
            let source_precision = if projection
                .module_reachability_analysis(&input.instance)
                .is_analyzed()
            {
                ClosedWorldSourcePrecisionSummaryV0 {
                    conservative_source_count: 1,
                    ..ClosedWorldSourcePrecisionSummaryV0::default()
                }
            } else {
                closed_world_source_precision_summary(context)
            };
            let mut metadata = ClosedWorldModuleMetadataV0::new(input.instance.clone())
                .with_interface_hash(linker_input_interface_hash(
                    input.source_path.as_str(),
                    input.class_names.as_slice(),
                    input.keyframe_names.as_slice(),
                    input.value_names.as_slice(),
                    input.custom_property_names.as_slice(),
                ))
                .with_source_precision(source_precision)
                .with_composes_scan_state(if source_set_closed {
                    ClosedWorldComposesScanStateV0::ScannedClosed
                } else {
                    ClosedWorldComposesScanStateV0::SourceSetOpen
                });
            if let Some(interface_hash) = external_sifs.iter().find_map(|external_sif| {
                sif_matches_style_path(external_sif, input.source_path.as_str()).then(|| {
                    external_sif
                        .sif
                        .fingerprints
                        .interface_hash
                        .as_str()
                        .to_string()
                })
            }) {
                metadata = metadata.with_interface_hash(interface_hash);
            }
            metadata
        })
        .collect()
}

fn linker_input_interface_hash(
    source_path: &str,
    class_names: &[String],
    keyframe_names: &[String],
    value_names: &[String],
    custom_property_names: &[AuthoredPropertyTextV0],
) -> String {
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    hash_linker_interface_piece(&mut digest, source_path);
    for domain in [class_names, keyframe_names, value_names] {
        for value in domain {
            hash_linker_interface_piece(&mut digest, value);
        }
        digest ^= 0xff;
        digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for value in custom_property_names {
        hash_linker_interface_piece(&mut digest, value.to_custom_key().as_str());
    }
    digest ^= 0xff;
    digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
    format!("local-interface-fnv1a64:{digest:016x}")
}

fn hash_linker_interface_piece(digest: &mut u64, value: &str) {
    for byte in value.as_bytes().iter().copied().chain([0]) {
        *digest ^= u64::from(byte);
        *digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn closed_world_source_precision_summary(
    context: &TransformExecutionContextV0,
) -> ClosedWorldSourcePrecisionSummaryV0 {
    let precision = if context.reachable_class_names.is_empty()
        && context.reachable_keyframe_names.is_empty()
        && context.reachable_value_names.is_empty()
        && context.reachable_custom_property_names.is_empty()
    {
        FactPrecision::Unknown
    } else {
        FactPrecision::Conservative
    };
    let mut summary = ClosedWorldSourcePrecisionSummaryV0::default();
    match precision {
        FactPrecision::Exact => summary.exact_source_count = 1,
        FactPrecision::Conservative => summary.conservative_source_count = 1,
        FactPrecision::Heuristic => summary.heuristic_source_count = 1,
        FactPrecision::Unknown => summary.unknown_source_count = 1,
    }
    summary
}

fn closed_world_bundle_reachability_precision(
    context: &TransformExecutionContextV0,
    bundle: &ClosedWorldBundleV0,
) -> FactPrecision {
    let precision_ceiling = bundle.source_precision().and_then(|precision| {
        if precision.unknown_source_count > 0 {
            Some(FactPrecision::Unknown)
        } else if precision.heuristic_source_count > 0 {
            Some(FactPrecision::Heuristic)
        } else if precision.conservative_source_count > 0 {
            Some(FactPrecision::Conservative)
        } else if precision.exact_source_count > 0 {
            Some(FactPrecision::Exact)
        } else {
            None
        }
    });
    classify_transform_reachability_precision(context, true, precision_ceiling)
}

fn sif_matches_style_path(external_sif: &OmenaQueryExternalSifInputV0, style_path: &str) -> bool {
    let style_path = normalize_omena_sif_location_spelling_v1(style_path);
    [
        external_sif.canonical_url.as_str(),
        external_sif.sif.canonical_url.as_str(),
    ]
    .into_iter()
    .map(normalize_omena_sif_location_spelling_v1)
    .any(|candidate| candidate == style_path)
}

fn closed_world_outcome_from_link_result(
    result: Result<omena_query_transform_runner::LinkedStylesheetV0, TransformBundleLinkErrorV0>,
    requested_pass_ids: &[String],
) -> OmenaQueryClosedWorldOutcomeV0 {
    match result {
        Ok(linked) => OmenaQueryClosedWorldOutcomeV0::Closed {
            bundle: Box::new(linked.closed_world_bundle),
        },
        Err(error) => OmenaQueryClosedWorldOutcomeV0::Open {
            blockers: vec![closed_world_blocker_from_link_error(
                error,
                requested_pass_ids,
            )],
        },
    }
}

fn closed_world_blocker_from_link_error(
    error: TransformBundleLinkErrorV0,
    requested_pass_ids: &[String],
) -> OmenaQueryClosedWorldBlockerV0 {
    match error {
        TransformBundleLinkErrorV0::MissingEntrypoint { source_path } => {
            OmenaQueryClosedWorldBlockerV0::MissingEntrypoint { source_path }
        }
        TransformBundleLinkErrorV0::AmbiguousModulePath { source_path } => {
            OmenaQueryClosedWorldBlockerV0::AmbiguousModulePath { source_path }
        }
        TransformBundleLinkErrorV0::MissingDependency {
            source_path,
            import_source,
        }
        | TransformBundleLinkErrorV0::UnresolvedDependencyEdge {
            source_path,
            import_source,
            ..
        } => OmenaQueryClosedWorldBlockerV0::MissingDependency {
            source_path,
            import_source,
        },
        TransformBundleLinkErrorV0::ClosedWorldBundle { error } => match error {
            ClosedWorldBundleBuildErrorV0::EmptyEntrypoints => {
                OmenaQueryClosedWorldBlockerV0::EmptyEntrypoints
            }
            ClosedWorldBundleBuildErrorV0::MissingEntrypoint { module } => {
                OmenaQueryClosedWorldBlockerV0::MissingModuleInstance { module }
            }
            ClosedWorldBundleBuildErrorV0::MissingDependency { module, dependency } => {
                OmenaQueryClosedWorldBlockerV0::MissingModuleDependency { module, dependency }
            }
        },
        TransformBundleLinkErrorV0::UnsupportedDialectEmissionCycle {
            dialect,
            class,
            edge_kinds,
        } => OmenaQueryClosedWorldBlockerV0::UnsupportedDialectEmissionCycle {
            dialect,
            class,
            edge_kinds,
        },
        TransformBundleLinkErrorV0::InvalidEmissionPlan { .. }
        | TransformBundleLinkErrorV0::UnsupportedEmissionCycle { .. } => {
            OmenaQueryClosedWorldBlockerV0::ClosedWorldPassUnavailable {
                requested_pass_ids: requested_pass_ids.to_vec(),
            }
        }
    }
}

#[allow(deprecated)]
fn transform_bundle_semantic_reachability_input_from_context(
    style_path: &str,
    context: &TransformExecutionContextV0,
) -> TransformBundleSemanticReachabilityInputV0 {
    transform_bundle_semantic_reachability_input_from_context_and_attribution(
        style_path, context, None,
    )
}

#[allow(deprecated)]
fn transform_bundle_semantic_reachability_input_from_context_and_attribution(
    style_path: &str,
    context: &TransformExecutionContextV0,
    attribution_report: Option<&OmenaQueryModuleReachabilityAttributionReportV0>,
) -> TransformBundleSemanticReachabilityInputV0 {
    let mut class_names = context.reachable_class_names.clone();
    let attribution = attribution_report.and_then(|report| report.entry_for_style_path(style_path));
    if let Some(attribution) = attribution {
        class_names.extend(attribution.class_names().iter().cloned());
    }
    class_names.sort();
    class_names.dedup();
    let has_explicit_symbols = !class_names.is_empty()
        || !context.reachable_keyframe_names.is_empty()
        || !context.reachable_value_names.is_empty()
        || !context.reachable_custom_property_names.is_empty();
    let analysis = if has_explicit_symbols || attribution.is_some_and(|entry| entry.was_attempted())
    {
        TransformBundleReachabilityAnalysisV0::Analyzed
    } else if attribution_report.is_none() {
        TransformBundleReachabilityAnalysisV0::Unanalyzed {
            cause: TransformBundleReachabilityUnanalyzedCauseV0::InputNotProvided,
        }
    } else if attribution.is_some() {
        TransformBundleReachabilityAnalysisV0::Unanalyzed {
            cause: TransformBundleReachabilityUnanalyzedCauseV0::AnalysisNotAttempted,
        }
    } else {
        TransformBundleReachabilityAnalysisV0::Unanalyzed {
            cause: TransformBundleReachabilityUnanalyzedCauseV0::AnalysisResultUnavailable,
        }
    };
    let mut input = match analysis {
        TransformBundleReachabilityAnalysisV0::Analyzed => {
            TransformBundleSemanticReachabilityInputV0::new(style_path)
        }
        TransformBundleReachabilityAnalysisV0::Unanalyzed { cause } => {
            TransformBundleSemanticReachabilityInputV0::unanalyzed(style_path, cause)
        }
        _ => TransformBundleSemanticReachabilityInputV0::unanalyzed(
            style_path,
            TransformBundleReachabilityUnanalyzedCauseV0::AnalysisResultUnavailable,
        ),
    };
    input.class_names = class_names;
    input.keyframe_names = context.reachable_keyframe_names.clone();
    input.value_names = context.reachable_value_names.clone();
    input.custom_property_names = context.reachable_custom_property_names.clone();
    input
}

fn transform_pass_kind_from_id(pass_id: &str) -> Option<TransformPassKind> {
    all_transform_pass_kinds()
        .into_iter()
        .find(|candidate| candidate.id() == pass_id)
}

#[cfg(test)]
mod linked_source_map_tests {
    use super::*;
    use omena_query_transform_runner::{
        LinkedEmissionModuleRegionV0, LinkedEmissionOrderEntryRegionV0,
    };

    #[test]
    fn ordered_source_map_sites_preserve_duplicate_properties_and_utf16() -> Result<(), String> {
        let source = "/* 👋 */\r\n.📘 { color: red; /* 😀 */ color: blue; }";
        let output = ".📘{color:red;color:blue}";
        let css = OmenaParserStyleDialect::Css;
        let aligned = aligned_token_segments("A.css", source, output, css).ok_or("alignment")?;
        let sites = aligned
            .iter()
            .filter(|s| &output[s.generated_start..s.generated_end] == "color")
            .map(|s| (s.original_start, s.generated_start))
            .collect::<Vec<_>>();
        let expected = source
            .match_indices("color")
            .zip(output.match_indices("color"))
            .map(|((a, _), (b, _))| (a, b))
            .collect::<Vec<_>>();
        assert_eq!(sites, expected);
        for s in &aligned {
            assert_eq!(
                s.original_start_point,
                transform_source_map_point(source, s.original_start)
            );
            assert_eq!(
                s.generated_start_point,
                transform_source_map_point(output, s.generated_start)
            );
            assert_eq!(
                s.original_end_point,
                transform_source_map_point(source, s.original_end)
            );
            assert_eq!(
                s.generated_end_point,
                transform_source_map_point(output, s.generated_end)
            );
        }
        for other in [
            ".📘{color:blue;color:red}",
            ".📘{color:red}",
            ".other{color:red;color:blue}",
        ] {
            assert!(
                aligned_token_segments("A.css", source, other, css).is_none(),
                "{other}"
            );
        }
        Ok(())
    }

    #[test]
    fn equal_injected_tokens_activate_cross_module_retention_guard() -> Result<(), String> {
        let entry = omena_parser::ModuleInstanceKeyV0::unconfigured(crate::fixture_module_id(
            "src/entry.module.css",
        ));
        let dependency = omena_parser::ModuleInstanceKeyV0::unconfigured(crate::fixture_module_id(
            "src/dependency.module.css",
        ));
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: entry.module().as_str().to_string(),
                style_source:
                    ".entry { composes: live from './dependency.module.css'; color: red; }"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: dependency.module().as_str().to_string(),
                style_source: ".live { color: blue; } .shared { color: green; }".to_string(),
            },
        ];
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let prepared = prepare_transform_bundle_linker_projection(
            &[entry.module().as_str()],
            &sources,
            &[],
            TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
        );
        let linked = link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
            &[entry.module().as_str()],
            &prepared.projection,
            prepared.resolved_dependencies.as_slice(),
            &[],
            TransformBundleLinkOptionsV0::default(),
        )
        .map_err(|error| format!("{error:?}"))?;
        let bundle = linked.closed_world_bundle;
        let entry_context = TransformExecutionContextV0 {
            class_name_rewrites: vec![TransformClassNameRewriteV0 {
                original_name: "entry".to_string(),
                rewritten_name: "_forced_shared".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };
        let dependency_context = TransformExecutionContextV0 {
            class_name_rewrites: vec![TransformClassNameRewriteV0 {
                original_name: "injected".to_string(),
                rewritten_name: "_forced_shared".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };
        let inputs = vec![
            LinkedModuleExecutionInputV0 {
                module_instance: &entry,
                document: LinkedDocument::Owned(Box::new(
                    omena_parser::ParsedStyleDocumentV0::new(
                        ".entry { color: red; }",
                        omena_parser::StyleDialect::Css,
                    ),
                )),
                ownership_module_instance: entry.clone(),
                style_source: ".entry { color: red; }".to_string(),
                context: entry_context,
            },
            LinkedModuleExecutionInputV0 {
                module_instance: &dependency,
                document: LinkedDocument::Owned(Box::new(
                    omena_parser::ParsedStyleDocumentV0::new(
                        ".live { color: blue; } .shared { color: green; }",
                        omena_parser::StyleDialect::Css,
                    ),
                )),
                ownership_module_instance: dependency.clone(),
                style_source: ".live { color: blue; } .shared { color: green; }".to_string(),
                context: dependency_context,
            },
        ];

        let retained = retained_class_names_for_live_linked_emission_tokens(&bundle, &inputs);
        assert_eq!(retained.get(&entry), Some(&Vec::<String>::new()));
        assert_eq!(
            retained.get(&dependency),
            Some(&vec!["injected".to_string()])
        );
        Ok(())
    }

    #[derive(Debug)]
    pub(super) struct DecodedSourceMapSegment {
        pub(super) generated_line: usize,
        pub(super) generated_column: usize,
        pub(super) source_index: usize,
        pub(super) original_line: usize,
        pub(super) original_column: usize,
    }

    pub(super) fn decode_source_map_mappings(
        mappings: &str,
    ) -> Result<Vec<DecodedSourceMapSegment>, String> {
        let mut decoded = Vec::new();
        let mut previous_source_index = 0isize;
        let mut previous_original_line = 0isize;
        let mut previous_original_column = 0isize;
        for (generated_line, line) in mappings.split(';').enumerate() {
            let mut previous_generated_column = 0isize;
            for segment in line.split(',').filter(|segment| !segment.is_empty()) {
                let values = decode_source_map_vlq_values(segment)?;
                if values.len() < 4 {
                    return Err(format!(
                        "source-map segment has too few fields: {segment:?}"
                    ));
                }
                previous_generated_column += values[0];
                previous_source_index += values[1];
                previous_original_line += values[2];
                previous_original_column += values[3];
                if previous_generated_column < 0
                    || previous_source_index < 0
                    || previous_original_line < 0
                    || previous_original_column < 0
                {
                    return Err(format!("source-map segment underflowed: {segment:?}"));
                }
                decoded.push(DecodedSourceMapSegment {
                    generated_line,
                    generated_column: previous_generated_column as usize,
                    source_index: previous_source_index as usize,
                    original_line: previous_original_line as usize,
                    original_column: previous_original_column as usize,
                });
            }
        }
        Ok(decoded)
    }

    fn decode_source_map_vlq_values(segment: &str) -> Result<Vec<isize>, String> {
        const BASE64: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut values = Vec::new();
        let mut value = 0usize;
        let mut shift = 0usize;
        for character in segment.chars() {
            let digit = BASE64
                .find(character)
                .ok_or_else(|| format!("invalid source-map digit {character:?}"))?;
            value |= (digit & 31) << shift;
            if digit & 32 == 0 {
                let magnitude = (value >> 1) as isize;
                values.push(if value & 1 == 0 {
                    magnitude
                } else {
                    -magnitude
                });
                value = 0;
                shift = 0;
            } else {
                shift += 5;
            }
        }
        if shift != 0 {
            return Err("unterminated source-map VLQ value".to_string());
        }
        Ok(values)
    }

    #[test]
    fn linked_bundle_retains_each_module_execution_before_bundle_projection() -> Result<(), String>
    {
        let style_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/app.module.css".to_string(),
                style_source:
                    ".app { composes: token from \"./tokens.module.css\"; color: green; }\n"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/tokens.module.css".to_string(),
                style_source:
                    "@import \"./base.css\";\n.token { color: blue; }\n.dead { color: black; }\n"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/base.css".to_string(),
                style_source: ".base { color: red; }\n".to_string(),
            },
        ];
        let pass_ids = vec![
            "import-inline".to_string(),
            "tree-shake-class".to_string(),
            "print-css".to_string(),
        ];
        let context = OmenaQueryTransformExecutionContextV0 {
            reachable_class_names: vec!["app".to_string(), "base".to_string(), "token".to_string()],
            ..OmenaQueryTransformExecutionContextV0::default()
        };
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let link_options = TransformBundleLinkOptionsV0::default()
            .with_emission_ordering_policy(EmissionOrderingPolicyV0::ImportOrderPreserving);
        let admission = link_closed_world_stylesheet_for_style_sources(
            ClosedWorldStylesheetRequestV0 {
                target_style_path: "src/app.module.css",
                style_sources: &style_sources,
                requested_pass_ids: &pass_ids,
                context: &context,
                reachability_context: &context,
                attribution_report: None,
                resolution_inputs: &resolution_inputs,
                external_sifs: &[],
                source_set_closed: true,
            },
            link_options,
        );
        let linked = admission
            .into_requested_policy_result()
            .map_err(|error| format!("retention fixture should link: {error:?}"))?;
        let style_fact_entries = style_sources
            .iter()
            .map(|source| {
                collect_omena_query_style_fact_entry(
                    source.style_path.as_str(),
                    source.style_source.as_str(),
                )
            })
            .collect::<Vec<_>>();
        let execution = execute_linked_bundle_modules_with_ownership_reference(
            &linked,
            "src/app.module.css",
            &context::TransformWorkspace::new(
                &style_fact_entries,
                TransformResolutionContext::from_resolution_inputs(&resolution_inputs)
                    .with_inputs(staged_inputs(&context)),
            ),
            &pass_ids,
            &context,
            &[],
            None,
            &[],
            &OmenaQueryConsumerBuildOptionsV0 {
                bundle_emission_path: OmenaQueryBundleEmissionPathV0::LinkedOrder,
                ..OmenaQueryConsumerBuildOptionsV0::default()
            },
        )?;

        assert_eq!(
            execution.module_executions.len(),
            linked.linked_stylesheet.module_instances.len()
        );
        let retained_keys = execution
            .module_executions
            .iter()
            .map(|module| module.module_instance.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(retained_keys.len(), execution.module_executions.len());

        let target_instance = linked
            .linked_stylesheet
            .entrypoints
            .first()
            .ok_or_else(|| "retention fixture should have an entrypoint".to_string())?;
        let retained_entry = execution
            .module_executions
            .iter()
            .find(|module| &module.module_instance == target_instance)
            .ok_or_else(|| "entry execution should be retained".to_string())?;
        let mutating_dependency = execution
            .module_executions
            .iter()
            .find(|module| module.module_instance.module().as_str() == "src/tokens.module.css")
            .ok_or_else(|| "mutating dependency execution should be retained".to_string())?;
        // FALSIFIER: making the entry mutate destroys the entry/dependency asymmetry that
        // distinguishes the compatibility projection from a bundle aggregate.
        assert_eq!(
            (
                retained_entry.execution.mutation_count,
                retained_entry.execution.semantic_removals.len(),
                retained_entry
                    .execution
                    .executed_pass_ids
                    .contains(&"import-inline"),
                mutating_dependency.execution.mutation_count,
                mutating_dependency.execution.semantic_removals.len(),
                mutating_dependency
                    .execution
                    .executed_pass_ids
                    .contains(&"import-inline"),
                execution.execution.mutation_count,
            ),
            (0, 0, false, 2, 1, true, 0)
        );
        // FALSIFIER: retaining the dead dependency rule or changing module order changes
        // the exact linked product bytes while the entry-only projection still reports zero.
        assert_eq!(
            execution.materialization.output_css,
            ".base { color: red; }\n\n.token { color: blue; }\n\n.app { composes: token from \"./tokens.module.css\"; color: green; }\n"
        );
        let scope_evidence = summarize_linked_bundle_execution_scope(&execution)?;
        // FALSIFIER: replacing bundle folds with the retained entry values makes
        // the mutation, executed-pass, and removal observations below diverge.
        assert_eq!(
            (
                scope_evidence.bundle_execution.aggregate_mutation_count,
                scope_evidence
                    .bundle_execution
                    .aggregate_executed_pass_ids
                    .as_slice(),
                scope_evidence
                    .bundle_execution
                    .aggregate_semantic_removal_count,
                scope_evidence
                    .bundle_execution
                    .aggregate_closed_world_refusal_count,
            ),
            (
                2,
                ["tree-shake-class", "print-css", "import-inline"].as_slice(),
                1,
                0,
            )
        );
        // FALSIFIER: dropping a retained module execution or a materialized
        // region makes the independently produced cardinalities disagree.
        assert_eq!(
            (
                scope_evidence.bundle_execution.module_executions.len(),
                scope_evidence
                    .bundle_execution
                    .emission_execution
                    .module_regions
                    .len(),
                scope_evidence
                    .bundle_execution
                    .emission_execution
                    .emitted_module_count,
            ),
            (3, 3, 3)
        );
        assert_eq!(scope_evidence.field_scopes.len(), 28);
        assert_eq!(scope_evidence.module_executions.len(), 3);
        assert_eq!(
            scope_evidence.bundle_composite.module_count,
            scope_evidence.module_executions.len()
        );
        assert_eq!(
            scope_evidence
                .module_executions
                .iter()
                .map(|module| module.input_byte_len)
                .sum::<usize>(),
            scope_evidence.bundle_composite.summed_module_input_byte_len
        );
        assert_eq!(
            scope_evidence
                .module_executions
                .iter()
                .map(|module| module.output_byte_len)
                .sum::<usize>(),
            scope_evidence
                .bundle_composite
                .summed_module_output_byte_len
        );
        assert_eq!(
            scope_evidence
                .bundle_composite
                .summed_module_output_byte_len
                + scope_evidence
                    .bundle_composite
                    .inter_module_separator_byte_len,
            scope_evidence.bundle_composite.materialized_output_byte_len
        );

        let retained_json =
            serde_json::to_value(&retained_entry.execution).map_err(|error| error.to_string())?;
        let projected_json =
            serde_json::to_value(&execution.execution).map_err(|error| error.to_string())?;
        let conditionally_serialized_fields = scope_evidence
            .field_scopes
            .iter()
            .filter(|field| {
                retained_json.get(field.field_name).is_none()
                    && projected_json.get(field.field_name).is_none()
            })
            .map(|field| field.field_name)
            .collect::<BTreeSet<_>>();
        for field in &scope_evidence.field_scopes {
            let projected_value = projected_json.get(field.field_name);
            match field.scope {
                OmenaQueryExecutionEvidenceScopeV0::Entry => {
                    let retained_value = retained_json.get(field.field_name);
                    if !conditionally_serialized_fields.contains(field.field_name) {
                        // A required entry key can be made absent by a serde rename,
                        // and this production serializer emits every such key here.
                        assert!(
                            projected_value.is_some() && retained_value.is_some(),
                            "required entry-scoped field {} must be present on both executions",
                            field.field_name
                        );
                    }
                    assert_eq!(
                        projected_value.is_some(),
                        retained_value.is_some(),
                        "entry-scoped field {} must have symmetric presence",
                        field.field_name
                    );
                    assert_eq!(
                        projected_value, retained_value,
                        "entry-scoped field {}",
                        field.field_name
                    );
                }
                OmenaQueryExecutionEvidenceScopeV0::Bundle => match field.field_name {
                    "outputByteLen" => assert_eq!(
                        projected_value,
                        Some(&serde_json::json!(
                            execution.materialization.output_css.len()
                        ))
                    ),
                    "outputCss" => assert_eq!(
                        projected_value,
                        Some(&serde_json::json!(execution.materialization.output_css))
                    ),
                    field_name => {
                        return Err(format!("field {field_name} has no bundle-scope derivation"));
                    }
                },
            }
        }

        let mut expected_projected_json = retained_json;
        let expected_object = expected_projected_json
            .as_object_mut()
            .ok_or_else(|| "retained execution should serialize as an object".to_string())?;
        expected_object.insert(
            "outputByteLen".to_string(),
            serde_json::json!(execution.materialization.output_css.len()),
        );
        expected_object.insert(
            "outputCss".to_string(),
            serde_json::json!(execution.materialization.output_css),
        );
        assert_eq!(expected_projected_json, projected_json);

        let retained_bundle_module = scope_evidence
            .bundle_execution
            .module_executions
            .first()
            .ok_or_else(|| "bundle execution should retain a module sample".to_string())?;
        let serialized_bundle_module = serde_json::to_value(retained_bundle_module)
            .map_err(|error| format!("bundle module execution should serialize: {error}"))?;
        let serialized_object = serialized_bundle_module
            .as_object()
            .ok_or_else(|| "bundle module execution should serialize as an object".to_string())?;
        let mut serialized_keys = serialized_object.keys().cloned().collect::<Vec<_>>();
        serialized_keys.sort();
        let serialized_wire_types = serialized_keys
            .iter()
            .map(|key| {
                let wire_type = match serialized_object.get(key) {
                    Some(serde_json::Value::Object(_)) => "object",
                    Some(value) => {
                        return Err(format!(
                            "bundle module execution field {key} has unexpected value {value:?}"
                        ));
                    }
                    None => return Err(format!("bundle module execution is missing {key}")),
                };
                Ok((key.clone(), wire_type))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        let actual_wire_key_sample = serde_json::json!({
            "interfaceName": "OmenaBundleModuleExecutionV0",
            "keys": serialized_keys,
            "product": "omena-query.bundle-execution-wire-key-sample",
            "sampleName": "product-run",
            "schemaVersion": "0",
            "wireTypes": serialized_wire_types,
        });
        let expected_wire_key_sample: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/bundle-module-execution-wire-keys.json"
        ))
        .map_err(|error| error.to_string())?;
        // FALSIFIER: a serde rename or field addition changes the product
        // serializer key set without changing this independently authored file.
        assert_eq!(actual_wire_key_sample, expected_wire_key_sample);
        Ok(())
    }

    #[test]
    fn linked_bundle_retains_module_admission_refusals_before_bundle_projection()
    -> Result<(), String> {
        let style_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/app.module.css".to_string(),
                style_source:
                    ".app { composes: token from \"./tokens.module.css\"; color: green; }\n"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/tokens.module.css".to_string(),
                style_source:
                    "@import \"./base.css\";\n.token { color: blue; }\n.dead { color: black; }\n"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/base.css".to_string(),
                style_source: ".base { color: red; }\n".to_string(),
            },
        ];
        let pass_ids = vec![
            "import-inline".to_string(),
            "tree-shake-class".to_string(),
            "print-css".to_string(),
        ];
        let context = OmenaQueryTransformExecutionContextV0::default();
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let link_options = TransformBundleLinkOptionsV0::default()
            .with_emission_ordering_policy(EmissionOrderingPolicyV0::ImportOrderPreserving);
        let admission = link_closed_world_stylesheet_for_style_sources(
            ClosedWorldStylesheetRequestV0 {
                target_style_path: "src/app.module.css",
                style_sources: &style_sources,
                requested_pass_ids: &pass_ids,
                context: &context,
                reachability_context: &context,
                attribution_report: None,
                resolution_inputs: &resolution_inputs,
                external_sifs: &[],
                source_set_closed: true,
            },
            link_options,
        );
        let linked = admission
            .into_requested_policy_result()
            .map_err(|error| format!("refusal fixture should link: {error:?}"))?;
        let style_fact_entries = style_sources
            .iter()
            .map(|source| {
                collect_omena_query_style_fact_entry(
                    source.style_path.as_str(),
                    source.style_source.as_str(),
                )
            })
            .collect::<Vec<_>>();
        let execution = execute_linked_bundle_modules_with_ownership_reference(
            &linked,
            "src/app.module.css",
            &context::TransformWorkspace::new(
                &style_fact_entries,
                TransformResolutionContext::from_resolution_inputs(&resolution_inputs)
                    .with_inputs(staged_inputs(&context)),
            ),
            &pass_ids,
            &context,
            &[],
            None,
            &[],
            &OmenaQueryConsumerBuildOptionsV0 {
                bundle_emission_path: OmenaQueryBundleEmissionPathV0::LinkedOrder,
                ..OmenaQueryConsumerBuildOptionsV0::default()
            },
        )?;
        let entry = execution
            .module_executions
            .iter()
            .find(|module| module.module_instance == execution.entry_module_instance)
            .ok_or_else(|| "refusal fixture should retain the entry execution".to_string())?;
        let scope_evidence = summarize_linked_bundle_execution_scope(&execution)?;

        // FALSIFIER: using the entry refusal count as the bundle total reports
        // one even though this product run emits one refusal per linked module.
        assert_eq!(
            (
                entry.execution.closed_world_admission.refused_count,
                execution.execution.closed_world_admission.refused_count,
                scope_evidence
                    .bundle_execution
                    .aggregate_closed_world_refusal_count,
            ),
            (1, 1, 3)
        );
        Ok(())
    }

    #[test]
    fn bundle_execution_scope_closes_materializer_regions_and_separators() -> Result<(), String> {
        let style_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/app.css".to_string(),
                style_source: "@import \"./tokens.css\";\n.app { color: green; }\n".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/tokens.css".to_string(),
                style_source: ".token { color: blue; }\n".to_string(),
            },
        ];
        let pass_ids = vec!["import-inline".to_string(), "print-css".to_string()];
        let context = OmenaQueryTransformExecutionContextV0::default();
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let admission = link_closed_world_stylesheet_for_style_sources(
            ClosedWorldStylesheetRequestV0 {
                target_style_path: "src/app.css",
                style_sources: &style_sources,
                requested_pass_ids: &pass_ids,
                context: &context,
                reachability_context: &context,
                attribution_report: None,
                resolution_inputs: &resolution_inputs,
                external_sifs: &[],
                source_set_closed: true,
            },
            TransformBundleLinkOptionsV0::default()
                .with_emission_ordering_policy(EmissionOrderingPolicyV0::ImportOrderPreserving),
        );
        let linked = admission
            .into_requested_policy_result()
            .map_err(|error| format!("missing-region fixture should link: {error:?}"))?;
        let style_fact_entries = style_sources
            .iter()
            .map(|source| {
                collect_omena_query_style_fact_entry(
                    source.style_path.as_str(),
                    source.style_source.as_str(),
                )
            })
            .collect::<Vec<_>>();
        let mut execution = execute_linked_bundle_modules_with_ownership_reference(
            &linked,
            "src/app.css",
            &context::TransformWorkspace::new(
                &style_fact_entries,
                TransformResolutionContext::from_resolution_inputs(&resolution_inputs)
                    .with_inputs(staged_inputs(&context)),
            ),
            &pass_ids,
            &context,
            &[],
            None,
            &[],
            &OmenaQueryConsumerBuildOptionsV0 {
                bundle_emission_path: OmenaQueryBundleEmissionPathV0::LinkedOrder,
                ..OmenaQueryConsumerBuildOptionsV0::default()
            },
        )?;
        let baseline_scope = summarize_linked_bundle_execution_scope(&execution)?;
        let baseline_module_output_byte_lens = baseline_scope
            .bundle_execution
            .module_executions
            .iter()
            .map(|module| module.execution.output_byte_len)
            .collect::<Vec<_>>();
        let insertion_offset = execution
            .materialization
            .module_regions
            .first()
            .ok_or_else(|| "separator fixture should have a first module region".to_string())?
            .generated_end;
        let baseline_second_region_start = execution
            .materialization
            .module_regions
            .get(1)
            .ok_or_else(|| "separator fixture should have a second module region".to_string())?
            .generated_start;
        let mut separator_execution = execution.clone();
        separator_execution
            .materialization
            .output_css
            .insert(insertion_offset, ' ');
        for region in separator_execution
            .materialization
            .module_regions
            .iter_mut()
            .skip(1)
        {
            region.generated_start += 1;
            region.generated_end += 1;
        }
        for region in &mut separator_execution.materialization.order_entry_regions {
            if region.generated_start >= insertion_offset {
                region.generated_start += 1;
                region.generated_end += 1;
            }
        }
        let separator_scope = summarize_linked_bundle_execution_scope(&separator_execution)?;
        let separator_module_output_byte_lens = separator_scope
            .bundle_execution
            .module_executions
            .iter()
            .map(|module| module.execution.output_byte_len)
            .collect::<Vec<_>>();
        // FALSIFIER: seating a materializer-only separator on a module execution
        // changes the right-hand module byte vector instead of only bundle
        // accounting and downstream region offsets.
        assert_eq!(
            (
                separator_scope
                    .bundle_composite
                    .inter_module_separator_byte_len,
                separator_scope
                    .bundle_composite
                    .materialized_output_byte_len,
                separator_module_output_byte_lens,
                separator_scope
                    .bundle_execution
                    .emission_execution
                    .module_regions[1]
                    .generated_start,
            ),
            (
                baseline_scope
                    .bundle_composite
                    .inter_module_separator_byte_len
                    + 1,
                baseline_scope.bundle_composite.materialized_output_byte_len + 1,
                baseline_module_output_byte_lens,
                baseline_second_region_start + 1,
            )
        );
        execution.materialization.module_regions.pop();

        let error = match summarize_linked_bundle_execution_scope(&execution) {
            Err(error) => error,
            Ok(_) => {
                return Err("a retained execution without a region must be rejected".to_string());
            }
        };
        // FALSIFIER: removing the region/execution closure checks makes this
        // malformed product evidence serialize as if the bundle were complete.
        assert!(
            error.contains("has no materialized region") || error.contains("cardinality mismatch"),
            "unexpected missing-region error: {error}"
        );
        Ok(())
    }

    #[test]
    fn bundle_execution_scope_wire_matches_typescript_fixture() -> Result<(), String> {
        let module_instance = omena_parser::ModuleInstanceKeyV0::unconfigured(
            crate::fixture_module_id("src/app.css"),
        );
        let module_source = ".appss { color: red; }\n";
        let execution = execute_omena_query_transform_passes_from_source(
            "src/app.css",
            module_source,
            &["whitespace-strip".to_string()],
        )
        .execution;
        assert_eq!(execution.input_byte_len, 23);
        assert_eq!(execution.output_byte_len, 17);
        let evidence = OmenaQueryBundleExecutionScopeEvidenceV0 {
            schema_version: "0",
            product: "omena-query.bundle-execution-scope",
            entry_module_instance: module_instance.clone(),
            field_scopes: vec![
                OmenaQueryExecutionFieldScopeV0 {
                    field_name: "outcomes",
                    scope: OmenaQueryExecutionEvidenceScopeV0::Entry,
                    derivation: "retained entry outcomes",
                },
                OmenaQueryExecutionFieldScopeV0 {
                    field_name: "outputCss",
                    scope: OmenaQueryExecutionEvidenceScopeV0::Bundle,
                    derivation: "materialized bundle css",
                },
            ],
            module_executions: vec![OmenaQueryBundleModuleExecutionByteFactsV0 {
                module_instance: module_instance.clone(),
                input_byte_len: execution.input_byte_len,
                output_byte_len: execution.output_byte_len,
                generated_start: 2,
                generated_end: 19,
            }],
            bundle_composite: OmenaQueryBundleCompositeExecutionByteFactsV0 {
                module_count: 1,
                summed_module_input_byte_len: execution.input_byte_len,
                summed_module_output_byte_len: execution.output_byte_len,
                inter_module_separator_byte_len: 2,
                materialized_output_byte_len: 19,
            },
            bundle_execution: BundleExecutionSummaryV0 {
                schema_version: "0",
                product: "omena-query.bundle-execution",
                entry_module_instance: module_instance.clone(),
                module_executions: vec![BundleModuleExecutionV0 {
                    module_instance: module_instance.clone(),
                    execution: execution.clone(),
                }],
                emission_execution: BundleEmissionExecutionV0 {
                    module_regions: vec![LinkedEmissionModuleRegionV0 {
                        module_instance: module_instance.clone(),
                        first_global_order_index: Some(0),
                        generated_start: 0,
                        generated_end: execution.output_byte_len,
                    }],
                    order_entry_regions: vec![LinkedEmissionOrderEntryRegionV0 {
                        global_order_index: 0,
                        module_instance: module_instance.clone(),
                        generated_start: 0,
                        generated_end: execution.output_byte_len,
                    }],
                    emitted_module_count: 1,
                    global_order_entry_count: 1,
                },
                aggregate_mutation_count: execution.mutation_count,
                aggregate_executed_pass_ids: execution.executed_pass_ids.clone(),
                aggregate_semantic_removal_count: execution.semantic_removals.len(),
                aggregate_closed_world_refusal_count: execution
                    .closed_world_admission
                    .refused_count,
            },
            source_map_dispositions: vec![
                OmenaQueryLinkedSourceMapDispositionV0 {
                    module_instance: module_instance.clone(),
                    granularity: OmenaQueryLinkedSourceMapGranularityV0::CstAnchors,
                    fallback_reason: None,
                    segment_count: 3,
                },
                OmenaQueryLinkedSourceMapDispositionV0 {
                    module_instance,
                    granularity: OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
                    fallback_reason: Some(LINKED_FALLBACK_SOURCE_START_REASON),
                    segment_count: 1,
                },
            ],
        };
        let actual = serde_json::to_value(evidence).map_err(|error| error.to_string())?;
        let expected_fixture =
            include_str!("../../tests/fixtures/bundle-execution-scope-wire.json");
        let expected: serde_json::Value =
            serde_json::from_str(expected_fixture).map_err(|error| error.to_string())?;
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn linked_bundle_source_map_uses_materialized_module_offsets() -> Result<(), String> {
        let style_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/app.css".to_string(),
                style_source: "@import \"./tokens.css\";\n@import \"./width.css\";\n.linked-map-app-a { color: red; }\n.linked-map-app-b { color: green; }"
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/tokens.css".to_string(),
                style_source: ".linked-map-token-a { color: blue; }\n.linked-map-token-b { color: cyan; }\n.linked-map-token-c { color: navy; }"
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/width.css".to_string(),
                style_source: ".componentAlphaLongerState, .componentBetaLongerState, .componentGammaLongerState,\n.componentDeltaLongerState, .componentEpsilonLongerState {\n  color: red;\n}\n"
                    .to_string(),
            },
        ];
        let modules = style_sources
            .iter()
            .map(|source| {
                TransformBundleModuleInputV0::new(
                    source.style_path.clone(),
                    source.style_source.clone(),
                    omena_parser::StyleDialect::Css,
                )
            })
            .collect::<Vec<_>>();
        let linked = link_omena_transform_bundle_modules(&["src/app.css"], &modules)
            .map_err(|error| format!("source-map fixture should link: {error:?}"))?;
        let transformed = linked
            .module_instances
            .iter()
            .map(|module_instance| {
                let source = style_sources
                    .iter()
                    .find(|source| source.style_path == module_instance.module().as_str())
                    .ok_or_else(|| {
                        format!(
                            "source-map fixture has no source for {:?}",
                            module_instance.module()
                        )
                    })?;
                Ok(TransformBundleTransformedModuleV0::new(
                    module_instance.clone(),
                    source.style_source.clone(),
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let module_executions = linked
            .module_instances
            .iter()
            .map(|module_instance| {
                let source = style_sources
                    .iter()
                    .find(|source| source.style_path == module_instance.module().as_str())
                    .ok_or_else(|| {
                        format!(
                            "source-map fixture has no execution source for {:?}",
                            module_instance.module()
                        )
                    })?;
                let summary = execute_omena_query_consumer_build_style_source_with_context(
                    source.style_path.as_str(),
                    source.style_source.as_str(),
                    &["print-css".to_string()],
                    &TransformExecutionContextV0::default(),
                );
                Ok(LinkedModuleExecutionV0 {
                    module_instance: module_instance.clone(),
                    execution: summary.execution,
                    class_name_rewrites: Vec::new(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let materialization =
            materialize_omena_transform_bundle_linked_stylesheet(&linked, &transformed)
                .map_err(|error| format!("source-map fixture should materialize: {error:?}"))?;
        let (segments, dispositions) = linked_bundle_source_map_segments(
            &style_sources,
            &materialization.output_css,
            &materialization,
            &module_executions,
            None,
        )?;
        let cst_anchor_count = dispositions
            .iter()
            .filter(|disposition| {
                disposition.granularity == OmenaQueryLinkedSourceMapGranularityV0::CstAnchors
            })
            .count();
        let pretty_render_equality = module_executions
            .iter()
            .filter_map(|module| {
                let source_path = module.module_instance.module().as_str();
                let source = style_sources
                    .iter()
                    .find(|source| source.style_path == source_path)?;
                (source.style_source == module.execution.output_css).then(|| {
                    let artifact = print_omena_query_transform_source_with_pretty_options(
                        source_path,
                        source.style_source.as_str(),
                        transform_print_dialect_for_style_path(source_path),
                        format!("linked-module-source-map-measurement:{source_path}"),
                        &[],
                        OmenaQueryTransformPrintOptionsV0 {
                            mode: OmenaQueryTransformPrintMode::Pretty,
                            include_source_map: false,
                        },
                        OmenaQueryPrettyFormatOptionsV0 {
                            line_width: 100,
                            indent_width: 2,
                        },
                    );
                    (
                        source_path.to_string(),
                        artifact.css == module.execution.output_css,
                    )
                })
            })
            .collect::<BTreeMap<_, _>>();
        let pretty_render_equal_count = pretty_render_equality
            .values()
            .filter(|equal| **equal)
            .count();
        eprintln!(
            "linked source-map render census: fixtureCount=1 cstAnchors={} renderedEqual={}",
            cst_anchor_count, pretty_render_equal_count
        );
        // This pins measurement only. It does not choose whether linked source maps should keep
        // identity rendering or move to the pretty-rendered route.
        carrier_hygiene_assertions::assert_pretty_render_measurement(&pretty_render_equality);

        assert!(
            segments.len() > transformed.len(),
            "segments={}, modules={}, dispositions={dispositions:?}",
            segments.len(),
            transformed.len()
        );
        assert_eq!(dispositions.len(), transformed.len());
        assert!(dispositions.iter().all(|disposition| {
            disposition.granularity == OmenaQueryLinkedSourceMapGranularityV0::CstAnchors
                && disposition.fallback_reason.is_none()
        }));
        for segment in &segments {
            let region = materialization
                .module_regions
                .iter()
                .find(|region| region.module_instance.module().as_str() == segment.source_path)
                .ok_or_else(|| {
                    format!(
                        "source-map segment has no region for {:?}",
                        segment.source_path
                    )
                })?;
            assert!(segment.generated_start >= region.generated_start);
            assert!(segment.generated_end <= region.generated_end);
            assert!(segment.generated_end > segment.generated_start);
            assert_eq!(
                segment.generated_start_point.byte_offset,
                segment.generated_start
            );
            assert_eq!(segment.pass_id, "linked-order-emission");
        }
        for region in &materialization.module_regions {
            assert!(segments.iter().any(|segment| {
                segment.source_path == region.module_instance.module().as_str()
                    && segment.original_start > 0
            }));
        }
        let token_lines = segments
            .iter()
            .filter(|segment| segment.source_path == "src/tokens.css")
            .map(|segment| segment.original_start_point.line)
            .collect::<BTreeSet<_>>();
        assert!(token_lines.len() >= 3);
        let third_rule = segments
            .iter()
            .filter(|segment| segment.source_path == "src/tokens.css")
            .find(|segment| segment.original_start_point.line == 2)
            .ok_or_else(|| "third token rule should map to its source line".to_string())?;
        assert_eq!(third_rule.original_start_point.line, 2);

        let entry_instance = linked
            .entrypoints
            .first()
            .ok_or_else(|| "source-map fixture should have an entrypoint".to_string())?;
        let mut bundle_execution = module_executions
            .iter()
            .find(|module| &module.module_instance == entry_instance)
            .ok_or_else(|| "source-map fixture should retain its entry execution".to_string())?
            .execution
            .clone();
        bundle_execution.output_byte_len = materialization.output_css.len();
        bundle_execution
            .output_css
            .clone_from(&materialization.output_css);
        let (source_map, _) = summarize_omena_query_linked_bundle_source_map_v3(
            "src/app.css",
            &style_sources,
            &bundle_execution,
            &materialization,
            &module_executions,
            None,
        )?;
        assert_eq!(
            source_map.x_omena_pass_ids,
            ["linked-order-emission", "print-css"]
        );
        assert_eq!(
            &materialization.output_css[third_rule.generated_start..third_rule.generated_end],
            "linked-map-token-c"
        );
        let generated_point = &third_rule.generated_start_point;
        let decoded = decode_source_map_mappings(&source_map.mappings)?;
        let decoded_third_rule = decoded
            .iter()
            .filter(|segment| {
                segment.generated_line < generated_point.line
                    || (segment.generated_line == generated_point.line
                        && segment.generated_column <= generated_point.utf8_column)
            })
            .max_by_key(|segment| (segment.generated_line, segment.generated_column))
            .ok_or_else(|| "third token rule should have a decoded mapping".to_string())?;
        assert_eq!(
            source_map.sources[decoded_third_rule.source_index],
            "src/tokens.css"
        );
        assert_eq!(decoded_third_rule.original_line, 2);
        Ok(())
    }

    #[test]
    fn linked_bundle_source_map_falls_back_when_module_output_changes() -> Result<(), String> {
        let source = "\n  .app { color: red; }";
        let style_sources = vec![OmenaQueryStyleSourceInputV0 {
            style_path: "src/app.css".to_string(),
            style_source: source.to_string(),
        }];
        let modules = vec![TransformBundleModuleInputV0::new(
            "src/app.css",
            source,
            omena_parser::StyleDialect::Css,
        )];
        let linked = link_omena_transform_bundle_modules(&["src/app.css"], &modules)
            .map_err(|error| format!("fallback fixture should link: {error:?}"))?;
        let module_instance = linked
            .module_instances
            .first()
            .ok_or_else(|| "fallback fixture should contain one module".to_string())?
            .clone();
        let transformed = vec![TransformBundleTransformedModuleV0::new(
            module_instance.clone(),
            ".app{color:red}",
        )];
        let materialization =
            materialize_omena_transform_bundle_linked_stylesheet(&linked, &transformed)
                .map_err(|error| format!("fallback fixture should materialize: {error:?}"))?;
        let mut execution = execute_omena_query_consumer_build_style_source_with_context(
            "src/app.css",
            source,
            &[],
            &TransformExecutionContextV0::default(),
        )
        .execution;
        execution.output_css = ".app{color:red}".to_string();
        execution.output_byte_len = execution.output_css.len();
        let module_executions = vec![LinkedModuleExecutionV0 {
            module_instance,
            execution,
            class_name_rewrites: Vec::new(),
        }];
        let (segments, dispositions) = linked_bundle_source_map_segments(
            &style_sources,
            &materialization.output_css,
            &materialization,
            &module_executions,
            None,
        )?;

        assert_eq!(segments.len(), 1);
        assert_eq!(dispositions.len(), 1);
        assert_eq!(
            dispositions[0].granularity,
            OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback
        );
        assert_eq!(
            dispositions[0].fallback_reason,
            Some(LINKED_FALLBACK_EXACT_TOKEN_REASON)
        );
        assert_eq!(segments[0].original_start, 3);
        assert_eq!(segments[0].original_end, source.len());
        assert_eq!(segments[0].original_start_point.byte_offset, 3);
        assert_eq!(segments[0].original_start_point.line, 1);
        assert_eq!(segments[0].original_start_point.utf8_column, 2);
        #[allow(deprecated)]
        let bundle_execution = project_linked_bundle_execution(
            module_executions[0].execution.clone(),
            materialization.output_css.as_str(),
        );
        let (source_map, _) = summarize_omena_query_linked_bundle_source_map_v3(
            "src/app.css",
            &style_sources,
            &bundle_execution,
            &materialization,
            &module_executions,
            None,
        )?;
        let decoded = decode_source_map_mappings(source_map.mappings.as_str())?;
        let first_mapping = decoded
            .first()
            .ok_or_else(|| "fallback should emit a serialized mapping".to_string())?;
        assert_eq!(
            source_map.sources[first_mapping.source_index],
            "src/app.css"
        );
        assert_eq!(first_mapping.original_line, 1);
        assert_eq!(first_mapping.original_column, 2);
        Ok(())
    }

    #[test]
    fn linked_bundle_source_map_fallback_anchors_surviving_tokens_after_removed_import()
    -> Result<(), String> {
        let source = "@import \"./tokens.css\";\n.app { color: red; }";
        let generated = ".app{color:red}";
        let (segment, reason) =
            linked_whole_module_fallback_segment("src/app.css", source, generated);
        assert_eq!(reason, LINKED_FALLBACK_EXACT_TOKEN_REASON);
        assert_eq!(
            &source[segment.original_start..segment.original_end],
            ".app { color: red; }"
        );
        validate_linked_source_map_original_segment(
            "src/app.css",
            source,
            generated,
            &segment,
            OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
            Some(reason),
        )
    }

    #[test]
    fn linked_bundle_source_map_fallback_discloses_source_start_without_correspondence()
    -> Result<(), String> {
        let source = "@import \"./tokens.css\";\n  .app { color: red; }";
        let generated = "._app_0{color:blue}";
        let (segment, reason) =
            linked_whole_module_fallback_segment("src/app.css", source, generated);
        assert_eq!(reason, LINKED_FALLBACK_SOURCE_START_REASON);
        assert_eq!(&source[segment.original_start..], ".app { color: red; }");
        assert_eq!(segment.original_end, source.len());
        validate_linked_source_map_original_segment(
            "src/app.css",
            source,
            generated,
            &segment,
            OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
            Some(reason),
        )
    }

    #[test]
    fn linked_bundle_source_map_fallback_discloses_ambiguous_surviving_tokens() -> Result<(), String>
    {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/linked-source-map-fallback-ambiguity.json"
        ))
        .map_err(|error| error.to_string())?;
        let source_path = fixture["sourcePath"]
            .as_str()
            .ok_or_else(|| "ambiguity fixture has no sourcePath".to_string())?;
        let source = fixture["source"]
            .as_str()
            .ok_or_else(|| "ambiguity fixture has no source".to_string())?;
        let generated = fixture["generated"]
            .as_str()
            .ok_or_else(|| "ambiguity fixture has no generated output".to_string())?;
        let source_tokens = canonical_map_tokens(
            lex_omena_query_omena_parser_style_source(source, omena_parser::StyleDialect::Css)
                .tokens(),
        )
        .iter()
        .map(|token| format!("{:?}:{}", token.kind, token.text))
        .collect::<Vec<_>>();
        let generated_tokens = canonical_map_tokens(
            lex_omena_query_omena_parser_style_source(generated, omena_parser::StyleDialect::Css)
                .tokens(),
        )
        .iter()
        .map(|token| format!("{:?}:{}", token.kind, token.text))
        .collect::<Vec<_>>();
        assert_eq!(
            serde_json::to_value(&source_tokens).map_err(|error| error.to_string())?,
            fixture["sourceTokens"]
        );
        assert_eq!(
            serde_json::to_value(&generated_tokens).map_err(|error| error.to_string())?,
            fixture["generatedTokens"]
        );
        let matching_window_starts = source_tokens
            .windows(generated_tokens.len())
            .enumerate()
            .filter_map(|(index, window)| (window == generated_tokens).then_some(index))
            .collect::<Vec<_>>();
        assert_eq!(
            serde_json::to_value(&matching_window_starts).map_err(|error| error.to_string())?,
            fixture["matchingWindowStarts"]
        );

        let style_sources = vec![OmenaQueryStyleSourceInputV0 {
            style_path: source_path.to_string(),
            style_source: source.to_string(),
        }];
        let modules = vec![TransformBundleModuleInputV0::new(
            source_path,
            source,
            omena_parser::StyleDialect::Css,
        )];
        let linked = link_omena_transform_bundle_modules(&[source_path], &modules)
            .map_err(|error| format!("ambiguity fixture should link: {error:?}"))?;
        let module_instance = linked
            .module_instances
            .first()
            .ok_or_else(|| "ambiguity fixture should contain one module".to_string())?
            .clone();
        let transformed = vec![TransformBundleTransformedModuleV0::new(
            module_instance.clone(),
            generated,
        )];
        let materialization =
            materialize_omena_transform_bundle_linked_stylesheet(&linked, &transformed)
                .map_err(|error| format!("ambiguity fixture should materialize: {error:?}"))?;
        let mut execution = execute_omena_query_consumer_build_style_source_with_context(
            source_path,
            source,
            &[],
            &TransformExecutionContextV0::default(),
        )
        .execution;
        execution.output_css = generated.to_string();
        execution.output_byte_len = generated.len();
        let module_executions = vec![LinkedModuleExecutionV0 {
            module_instance,
            execution,
            class_name_rewrites: Vec::new(),
        }];
        let (segments, dispositions) = linked_bundle_source_map_segments(
            &style_sources,
            &materialization.output_css,
            &materialization,
            &module_executions,
            None,
        )?;
        assert_eq!(segments.len(), 1);
        assert_eq!(dispositions.len(), 1);
        let segment = &segments[0];
        let (segment, reason) = (
            segment,
            dispositions[0]
                .fallback_reason
                .ok_or_else(|| "ambiguity fixture should disclose a fallback reason".to_string())?,
        );
        assert_eq!(reason, LINKED_FALLBACK_AMBIGUOUS_TOKEN_REASON);
        assert_eq!(
            serde_json::json!({
                "originalStart": segment.original_start,
                "originalEnd": segment.original_end,
                "generatedStart": segment.generated_start,
                "generatedEnd": segment.generated_end,
            }),
            fixture["expectedSegment"]
        );
        validate_linked_source_map_original_segment(
            source_path,
            source,
            generated,
            segment,
            OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
            Some(reason),
        )
    }

    #[test]
    fn linked_bundle_source_map_validator_rejects_exact_claim_for_ambiguous_tokens() {
        let source = ".app { color: red; }\n.app { color: red; }";
        let generated = ".app{color:red}";
        let segment = TransformSourceMapSegmentV0 {
            source_path: "src/app.css".to_string(),
            original_start: 0,
            original_end: 20,
            generated_start: 0,
            generated_end: generated.len(),
            original_start_point: transform_source_map_point(source, 0),
            original_end_point: transform_source_map_point(source, 20),
            generated_start_point: transform_source_map_point(generated, 0),
            generated_end_point: transform_source_map_point(generated, generated.len()),
            pass_id: "linked-order-emission",
        };
        let result = validate_linked_source_map_original_segment(
            "src/app.css",
            source,
            generated,
            &segment,
            OmenaQueryLinkedSourceMapGranularityV0::WholeModuleFallback,
            Some(LINKED_FALLBACK_EXACT_TOKEN_REASON),
        );
        assert!(result.is_err());
        let error = result.err().unwrap_or_default();
        assert!(error.contains("without one unique matching token window"));
    }
}

#[cfg(test)]
mod dependency_resolution_tests {
    use super::*;

    fn configured_sass_sources() -> Vec<OmenaQueryStyleSourceInputV0> {
        vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/blue.scss".to_string(),
                style_source:
                    r#"@use "./theme" with ($brand: blue); .blue { color: theme.$brand; }"#
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/red.scss".to_string(),
                style_source: r#"@use "./theme" with ($brand: red); .red { color: theme.$brand; }"#
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/theme.scss".to_string(),
                style_source:
                    "$brand: black !default; .kept { color: $brand; } .dead { color: gray; }"
                        .to_string(),
            },
        ]
    }

    #[test]
    fn linker_projection_records_resolver_attempt_provenance() {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/app.css".to_string(),
                style_source: r#"@import "@acme/theme/tokens.css"; .app { color: green; }"#
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "node_modules/@acme/theme/dist/tokens.css".to_string(),
                style_source: ".token { color: rebeccapurple; }".to_string(),
            },
        ];
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0 {
            package_manifests: vec![OmenaQueryStylePackageManifestV0 {
                package_json_path: "node_modules/@acme/theme/package.json".to_string(),
                package_json_source:
                    r#"{"name":"@acme/theme","exports":{"./tokens.css":"./dist/tokens.css"}}"#
                        .to_string(),
            }],
            ..OmenaQueryStyleResolutionInputsV0::default()
        };
        let prepared = prepare_transform_bundle_linker_projection(
            &["src/app.css"],
            &sources,
            &[],
            TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
        );
        let resolved = prepared.resolved_dependencies;

        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].resolution.attempt_state, "attempted");
        assert_eq!(
            resolved[0].resolution.resolution_kind,
            Some("packageStyleModule")
        );
        assert_eq!(
            resolved[0].resolution.policy_step_keys,
            vec![
                "externalUrlBoundary",
                "bundlerPathMapping",
                "tsconfigPathMapping",
                "sassPkgImporter",
                "fileRelativeOrAbsolute",
                "packageManifestSubpath",
                "nodePackageFallback",
                "sassLoadPathRoot",
            ]
        );
        assert_eq!(
            resolved[0].resolution.target_instance,
            prepared
                .projection
                .inputs()
                .iter()
                .find(|input| { input.source_path == "node_modules/@acme/theme/dist/tokens.css" })
                .map(|input| input.instance.clone())
        );
    }

    #[test]
    fn linked_default_resolves_explicit_relative_extension_in_memory() -> Result<(), String> {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "linked-byte/css/app.css".to_string(),
                style_source: r#"@import "./z.css"; @import "./a.css"; .app { color: green; }"#
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "linked-byte/css/z.css".to_string(),
                style_source: ".token { color: rebeccapurple; }".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "linked-byte/css/a.css".to_string(),
                style_source: ".base { color: blue; }".to_string(),
            },
        ];
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let prepared = prepare_transform_bundle_linker_projection(
            &["linked-byte/css/app.css"],
            &sources,
            &[],
            TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
        );
        assert_eq!(prepared.resolved_dependencies.len(), 2);
        assert_eq!(
            prepared
                .resolved_dependencies
                .iter()
                .filter_map(|dependency| dependency.resolution.target_instance.as_ref())
                .map(|instance| instance.module().as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["linked-byte/css/a.css", "linked-byte/css/z.css"])
        );
        link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
            &["linked-byte/css/app.css"],
            &prepared.projection,
            prepared.resolved_dependencies.as_slice(),
            &[],
            TransformBundleLinkOptionsV0::default(),
        )
        .map_err(|error| format!("linked default should resolve the in-memory edge: {error:?}"))?;
        Ok(())
    }

    #[test]
    #[allow(deprecated)]
    fn configured_sass_edges_select_distinct_instances_without_reparsing() -> Result<(), String> {
        let sources = configured_sass_sources();
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let mut reachability = TransformBundleSemanticReachabilityInputV0::new("src/theme.scss");
        reachability.class_names.push("kept".to_string());
        let (prepared, parser_snapshot) =
            omena_parser::with_omena_parser_parse_instrumentation(|| {
                prepare_transform_bundle_linker_projection(
                    &["src/blue.scss", "src/red.scss"],
                    &sources,
                    std::slice::from_ref(&reachability),
                    TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
                )
            });

        assert_eq!(parser_snapshot.parse_invocation_count, 3);
        let theme_inputs = prepared
            .projection
            .inputs()
            .iter()
            .filter(|input| input.source_path == "src/theme.scss")
            .collect::<Vec<_>>();
        eprintln!(
            "instance reachability fan-out: expectedConfigurations={} emittedRows={}",
            prepared.expected_instance_reachability_count,
            prepared.emitted_instance_reachability_count
        );
        let reachability_derivations = theme_inputs
            .iter()
            .map(|input| {
                prepared
                    .projection
                    .module_reachability_derivation(&input.instance)
            })
            .collect::<Vec<_>>();
        carrier_hygiene_assertions::assert_instance_reachability_fan_out(
            prepared.expected_instance_reachability_count,
            prepared.emitted_instance_reachability_count,
            reachability_derivations.as_slice(),
        );
        assert_eq!(
            theme_inputs
                .iter()
                .map(|input| input.instance.configuration().as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["with|5:brand=3:red", "with|5:brand=4:blue"])
        );
        assert!(theme_inputs.iter().all(|input| {
            input.class_names == ["kept".to_string()]
                && !input.class_names.contains(&"dead".to_string())
        }));

        let target_by_source = prepared
            .resolved_dependencies
            .iter()
            .map(|dependency| {
                (
                    dependency.source_instance.module().as_str(),
                    dependency
                        .resolution
                        .target_instance
                        .as_ref()
                        .map(|instance| instance.configuration().as_str()),
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            target_by_source.get("src/blue.scss").copied().flatten(),
            Some("with|5:brand=4:blue")
        );
        assert_eq!(
            target_by_source.get("src/red.scss").copied().flatten(),
            Some("with|5:brand=3:red")
        );

        let expected_resolution_count = prepared
            .projection
            .inputs()
            .iter()
            .map(|input| input.dependency_edges.len())
            .sum::<usize>();
        let strict = link_resolved_bundle(
            &["src/blue.scss", "src/red.scss"],
            &prepared.projection,
            &prepared.emission_item_projection,
            prepared.resolved_dependencies.as_slice(),
            &[],
            EmissionOrderingPolicyV0::ModuleIdLegacy,
        )
        .map_err(|error| format!("configured Sass producer should close every edge: {error:?}"))?;
        let legacy_resolution_count = strict
            .dependency_resolution_disclosures
            .iter()
            .filter(|disclosure| {
                disclosure.authority == BundleResolutionAuthorityV0::LegacyPathInferred
            })
            .count();
        eprintln!(
            "resolution authority census: expectedEdges={} disclosedEdges={} legacyEdges={}",
            expected_resolution_count,
            strict.dependency_resolution_disclosures.len(),
            legacy_resolution_count
        );
        carrier_hygiene_assertions::assert_resolution_authority_census(
            expected_resolution_count,
            strict.dependency_resolution_disclosures.len(),
            legacy_resolution_count,
        );

        let linked = link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
            &["src/blue.scss", "src/red.scss"],
            &prepared.projection,
            prepared.resolved_dependencies.as_slice(),
            &[],
            TransformBundleLinkOptionsV0::default(),
        )
        .map_err(|error| format!("configured Sass workspace should link: {error:?}"))?;
        assert_eq!(
            linked
                .module_instances
                .iter()
                .filter(|instance| instance.module().as_str() == "src/theme.scss")
                .count(),
            2
        );
        Ok(())
    }

    #[test]
    fn configured_module_path_can_also_be_an_unconfigured_entrypoint() -> Result<(), String> {
        let sources = configured_sass_sources();
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let prepared = prepare_transform_bundle_linker_projection(
            &["src/blue.scss", "src/red.scss", "src/theme.scss"],
            &sources,
            &[],
            TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
        );
        let linked = link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
            &["src/blue.scss", "src/red.scss", "src/theme.scss"],
            &prepared.projection,
            prepared.resolved_dependencies.as_slice(),
            &[],
            TransformBundleLinkOptionsV0::default(),
        )
        .map_err(|error| format!("configured module entrypoint should link: {error:?}"))?;

        let theme_entrypoint = linked
            .entrypoints
            .iter()
            .find(|entrypoint| entrypoint.module().as_str() == "src/theme.scss")
            .ok_or_else(|| "theme entrypoint was not selected".to_string())?;
        assert_eq!(
            theme_entrypoint.configuration(),
            &omena_parser::ConfigurationHashV0::none()
        );
        Ok(())
    }

    #[test]
    fn unconfigured_projection_preserves_closure_identity() -> Result<(), String> {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/app.css".to_string(),
                style_source: r#"@import "./theme.css"; .app { color: green; }"#.to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/theme.css".to_string(),
                style_source: ".theme { color: rebeccapurple; }".to_string(),
            },
        ];
        let legacy_modules = sources
            .iter()
            .map(|source| {
                TransformBundleModuleInputV0::new(
                    source.style_path.as_str(),
                    source.style_source.as_str(),
                    omena_parser::StyleDialect::Css,
                )
            })
            .collect::<Vec<_>>();
        let legacy = link_omena_transform_bundle_modules(&["src/app.css"], &legacy_modules)
            .map_err(|error| format!("legacy unconfigured fixture should link: {error:?}"))?;
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let prepared = prepare_transform_bundle_linker_projection(
            &["src/app.css"],
            &sources,
            &[],
            TransformResolutionContext::from_resolution_inputs(&resolution_inputs),
        );
        let current =
            link_omena_transform_bundle_projection_with_resolved_dependencies_and_options(
                &["src/app.css"],
                &prepared.projection,
                prepared.resolved_dependencies.as_slice(),
                &[],
                TransformBundleLinkOptionsV0::default(),
            )
            .map_err(|error| format!("prepared unconfigured fixture should link: {error:?}"))?;

        assert_eq!(current.module_instances, legacy.module_instances);
        assert_eq!(
            current.closed_world_bundle.closure_hash(),
            legacy.closed_world_bundle.closure_hash()
        );
        Ok(())
    }
}

#[cfg(test)]
mod closed_world_link_error_tests {
    use super::closed_world_blocker_from_link_error;
    use crate::OmenaQueryClosedWorldBlockerV0;
    use omena_query_transform_runner::{
        EmissionCycleClassV0, EmissionCycleDialectV0, TransformBundleEdgeKind,
        TransformBundleLinkErrorV0,
    };

    #[test]
    fn engine_only_emission_failures_preserve_product_evidence() -> Result<(), String> {
        let requested_pass_ids = vec!["tree-shake".to_string()];
        let expected = OmenaQueryClosedWorldBlockerV0::ClosedWorldPassUnavailable {
            requested_pass_ids: requested_pass_ids.clone(),
        };

        for error in [
            TransformBundleLinkErrorV0::InvalidEmissionPlan {
                reason: "duplicate order key".to_string(),
            },
            TransformBundleLinkErrorV0::UnsupportedEmissionCycle {
                edge_kind: TransformBundleEdgeKind::SassUse,
            },
        ] {
            assert_eq!(
                closed_world_blocker_from_link_error(error, &requested_pass_ids),
                expected
            );
        }

        let dialect_cycle = TransformBundleLinkErrorV0::UnsupportedDialectEmissionCycle {
            dialect: EmissionCycleDialectV0::Scss,
            class: EmissionCycleClassV0::Import,
            edge_kinds: vec![TransformBundleEdgeKind::SassUse],
        };
        let projected = closed_world_blocker_from_link_error(dialect_cycle, &requested_pass_ids);
        assert_eq!(
            projected,
            OmenaQueryClosedWorldBlockerV0::UnsupportedDialectEmissionCycle {
                dialect: EmissionCycleDialectV0::Scss,
                class: EmissionCycleClassV0::Import,
                edge_kinds: vec![TransformBundleEdgeKind::SassUse],
            }
        );
        let serialized = serde_json::to_value(&projected).map_err(|error| error.to_string())?;
        assert_eq!(
            serialized,
            serde_json::json!({
                "kind": "unsupportedDialectEmissionCycle",
                "dialect": "scss",
                "class": "import",
                "edgeKinds": ["sassUse"],
            })
        );
        Ok(())
    }
}

#[cfg(test)]
mod closed_set_precision_tests {
    use super::*;

    #[test]
    fn sealed_bundle_content_binds_finite_reachability_precision() -> Result<(), String> {
        let style_path = "Workspace.module.css";
        let style_source = ".card {} .panel {} .toolbar {} .dead {}";
        let reachable_class_names = vec![
            "card".to_string(),
            "panel".to_string(),
            "toolbar".to_string(),
        ];
        let context = TransformExecutionContextV0 {
            reachable_class_names: reachable_class_names.clone(),
            ..TransformExecutionContextV0::default()
        };
        let requested_pass_ids = vec!["tree-shake-class".to_string()];
        let bundle = build_closed_world_bundle_for_single_style_source_context(
            style_path,
            style_source,
            &requested_pass_ids,
            &context,
        )
        .ok_or_else(|| {
            "the finite reachability fixture should produce a sealed bundle".to_string()
        })?;
        let finite_value = AbstractClassValueV0::FiniteSet {
            values: reachable_class_names,
        };
        let open_world_axes = analysis_precision_from_class_value(&finite_value);
        let open_world_precision =
            omena_query_core::fact_precision_from_precision_axes(&open_world_axes);
        let closed_world_precision =
            closed_world_bound_reachability_precision(&context, &bundle, &[open_world_axes], true);
        let non_enumerated_precision =
            closed_world_bound_reachability_precision(&context, &bundle, &[open_world_axes], false);
        let missing_member_context = TransformExecutionContextV0 {
            reachable_class_names: vec!["card".to_string(), "outside-bundle".to_string()],
            ..TransformExecutionContextV0::default()
        };
        let missing_member_precision = closed_world_bound_reachability_precision(
            &missing_member_context,
            &bundle,
            &[open_world_axes],
            true,
        );
        let empty_context_precision = closed_world_bound_reachability_precision(
            &TransformExecutionContextV0::default(),
            &bundle,
            &[open_world_axes],
            true,
        );
        let empty_input_precision =
            closed_world_bound_reachability_precision(&context, &bundle, &[], true);
        let unknown_input_precision = closed_world_bound_reachability_precision(
            &context,
            &bundle,
            &[AnalysisPrecisionV1::unknown()],
            true,
        );

        assert_eq!(open_world_precision, FactPrecision::Heuristic);
        assert_eq!(closed_world_precision, FactPrecision::Exact);
        assert_eq!(non_enumerated_precision, FactPrecision::Heuristic);
        assert_eq!(missing_member_precision, FactPrecision::Heuristic);
        assert_eq!(empty_context_precision, FactPrecision::Heuristic);
        assert_eq!(empty_input_precision, FactPrecision::Unknown);
        assert_eq!(unknown_input_precision, FactPrecision::Unknown);

        let calibration_report: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../omena-precision-calibration-report.json"
        ))
        .map_err(|error| format!("precision calibration report should be valid JSON: {error}"))?;
        assert_eq!(
            calibration_report["cases"][1],
            serde_json::json!({
                "caseId": "closedSetFiniteReachability",
                "inputClassCount": 3,
                "representation": "finiteSet",
                "witnessDirection": "supersetOfProducible",
                "witnessBasis": "closedSetEnumeration",
                "authority": "closedWorldBundleClosureHash",
                "openWorldPrecision": open_world_precision,
                "closedWorldPrecision": closed_world_precision,
                "nonEnumeratedPrecision": non_enumerated_precision,
                "missingMemberPrecision": missing_member_precision,
                "precisionLabelDrops": [
                    {
                        "output": "closedSetFiniteReachability.openWorldPrecision",
                        "before": "conservative",
                        "after": "heuristic",
                        "loweringAxis": "worldAssumption",
                    },
                    {
                        "output": "closedSetFiniteReachability.nonEnumeratedPrecision",
                        "before": "conservative",
                        "after": "heuristic",
                        "loweringAxis": "worldAssumption",
                    },
                    {
                        "output": "closedSetFiniteReachability.missingMemberPrecision",
                        "before": "conservative",
                        "after": "heuristic",
                        "loweringAxis": "worldAssumption",
                    },
                ],
            })
        );
        Ok(())
    }

    #[test]
    fn live_linked_bundle_emits_interleaved_segments_and_refuses_namespace_inlining()
    -> Result<(), String> {
        let style_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/a.css".to_string(),
                style_source:
                    ".a1 { color: red; }\n@import \"./b.css\" layer(mid);\n.a2 { color: green; }\n"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/b.css".to_string(),
                style_source: ".b1 { color: blue; }\n".to_string(),
            },
        ];
        let linked_options = OmenaQueryConsumerBuildOptionsV0 {
            bundle_emission_path: OmenaQueryBundleEmissionPathV0::LinkedOrder,
            ..OmenaQueryConsumerBuildOptionsV0::default()
        };
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let context = TransformExecutionContextV0::default();
        let run = run_omena_query_bundle_with_execution_scope_evidence_and_options(
            OmenaQueryBundlePlanInputV0 {
                target_style_path: "src/a.css",
                style_sources: &style_sources,
                source_map_sources: &style_sources,
                requested_pass_ids: &[],
                context: &context,
                resolution_inputs: &resolution_inputs,
                asset_rewrites: Vec::new(),
                bundle_entry_style_paths: &[],
            },
            &[],
            &linked_options,
        )?;
        let css = run.bundle_result.artifact.output_css.as_str();
        let a1 = css
            .find(".a1")
            .ok_or_else(|| format!("expected .a1 in {css}"))?;
        let b1 = css
            .find(".b1")
            .ok_or_else(|| format!("expected .b1 in {css}"))?;
        let a2 = css
            .find(".a2")
            .ok_or_else(|| format!("expected .a2 in {css}"))?;
        assert!(
            a1 < b1 && b1 < a2,
            "expected A1 -> B1 -> A2 order in: {css}"
        );
        assert!(
            css.contains("@layer mid"),
            "expected @layer mid wrapper in: {css}"
        );

        let namespace_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/ns.css".to_string(),
                style_source:
                    "@namespace svg url(http://www.w3.org/2000/svg);\n@import \"./child.css\";\nsvg|a { fill: red; }\n"
                        .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/child.css".to_string(),
                style_source: "a { color: blue; }\n".to_string(),
            },
        ];
        let refused = run_omena_query_bundle_with_execution_scope_evidence_and_options(
            OmenaQueryBundlePlanInputV0 {
                target_style_path: "src/ns.css",
                style_sources: &namespace_sources,
                source_map_sources: &namespace_sources,
                requested_pass_ids: &[],
                context: &context,
                resolution_inputs: &resolution_inputs,
                asset_rewrites: Vec::new(),
                bundle_entry_style_paths: &[],
            },
            &[],
            &linked_options,
        );
        assert!(
            refused.is_err(),
            "expected fail-closed refusal for @namespace cross-module inlining"
        );
        Ok(())
    }

    #[test]
    fn live_linked_bundle_emits_wrapperless_interleaving_nested_wrappers_and_accurate_segment_source_map()
    -> Result<(), String> {
        let linked_options = OmenaQueryConsumerBuildOptionsV0 {
            bundle_emission_path: OmenaQueryBundleEmissionPathV0::LinkedOrder,
            ..OmenaQueryConsumerBuildOptionsV0::default()
        };
        let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
        let context = TransformExecutionContextV0::default();

        // 1. Wrapper-less W3C Cascade 5 interleaving: A1 (@layer order) -> B -> A2.
        let wrapperless_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/a.css".to_string(),
                style_source: "@layer alpha, beta;\n@import \"./b.css\";\n@layer alpha { .a2 { color: red; } }\n".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/b.css".to_string(),
                style_source: "@layer beta { .b1 { color: green; } }\n".to_string(),
            },
        ];
        let run = run_omena_query_bundle_with_execution_scope_evidence_and_options(
            OmenaQueryBundlePlanInputV0 {
                target_style_path: "src/a.css",
                style_sources: &wrapperless_sources,
                source_map_sources: &wrapperless_sources,
                requested_pass_ids: &[],
                context: &context,
                resolution_inputs: &resolution_inputs,
                asset_rewrites: Vec::new(),
                bundle_entry_style_paths: &[],
            },
            &[],
            &linked_options,
        )?;
        let css = run.bundle_result.artifact.output_css.as_str();
        let a1 = css
            .find("@layer alpha,beta;")
            .ok_or_else(|| format!("expected transformed @layer order statement in {css}"))?;
        let b1 = css
            .find(".b1")
            .ok_or_else(|| format!("expected .b1 in {css}"))?;
        let a2 = css
            .find(".a2")
            .ok_or_else(|| format!("expected .a2 in {css}"))?;
        assert!(
            a1 < b1 && b1 < a2,
            "expected wrapper-less A1 -> B -> A2 interleaving in: {css}"
        );
        // Verify segment source map anchors split A1 (line 0) and A2 (line 2) of src/a.css
        // with CstAnchors (NOT WholeModuleFallback line 0!), and maps B to src/b.css.
        let scope = run
            .execution_scope
            .as_ref()
            .ok_or("expected linked execution scope")?;
        let dispositions = &scope.source_map_dispositions;
        assert_eq!(
            dispositions.len(),
            3,
            "expected 3 segment dispositions (A1, B, A2)"
        );
        assert_eq!(
            dispositions[0].granularity,
            OmenaQueryLinkedSourceMapGranularityV0::CstAnchors,
            "expected CstAnchors for A1 segment"
        );
        assert_eq!(
            dispositions[2].granularity,
            OmenaQueryLinkedSourceMapGranularityV0::CstAnchors,
            "expected CstAnchors for A2 segment"
        );
        let decoded = super::linked_source_map_tests::decode_source_map_mappings(
            run.bundle_result.artifact.source_map_v3.mappings.as_str(),
        )?;
        let a_source_idx = run
            .bundle_result
            .artifact
            .source_map_v3
            .sources
            .iter()
            .position(|s| s == "src/a.css")
            .ok_or("expected src/a.css in source_map_v3.sources")?;
        let b_source_idx = run
            .bundle_result
            .artifact
            .source_map_v3
            .sources
            .iter()
            .position(|s| s == "src/b.css")
            .ok_or("expected src/b.css in source_map_v3.sources")?;
        assert!(
            decoded
                .iter()
                .any(|m| m.source_index == a_source_idx && m.original_line == 0),
            "expected A1 segment mapping to original_line 0 of src/a.css, got: {decoded:?}"
        );
        assert!(
            decoded
                .iter()
                .any(|m| m.source_index == b_source_idx && m.original_line == 0),
            "expected B segment mapping to original_line 0 of src/b.css, got: {decoded:?}"
        );
        assert!(
            decoded
                .iter()
                .any(|m| m.source_index == a_source_idx && m.original_line == 2),
            "expected A2 segment mapping to original_line 2 of src/a.css, got: {decoded:?}"
        );

        // 2. 2-level nested conditional @import wrapper composition in live bundle.
        let nested_sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/a.css".to_string(),
                style_source: "@import \"./b.css\" layer(outer) screen;\n.a { color: black; }\n"
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/b.css".to_string(),
                style_source: "@import \"./c.css\" layer(inner) supports(display: grid);\n.b { color: blue; }\n"
                    .to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "src/c.css".to_string(),
                style_source: ".c { color: green; }\n".to_string(),
            },
        ];
        let nested_run = run_omena_query_bundle_with_execution_scope_evidence_and_options(
            OmenaQueryBundlePlanInputV0 {
                target_style_path: "src/a.css",
                style_sources: &nested_sources,
                source_map_sources: &nested_sources,
                requested_pass_ids: &[],
                context: &context,
                resolution_inputs: &resolution_inputs,
                asset_rewrites: Vec::new(),
                bundle_entry_style_paths: &[],
            },
            &[],
            &linked_options,
        )?;
        let nested_css = nested_run.bundle_result.artifact.output_css.as_str();
        assert!(
            nested_css.contains("@layer outer.inner"),
            "expected composed @layer outer.inner in: {nested_css}"
        );
        assert!(
            nested_css.contains("@supports (display: grid)"),
            "expected composed @supports in: {nested_css}"
        );
        assert!(
            nested_css.contains("@media screen"),
            "expected inherited @media screen in: {nested_css}"
        );
        Ok(())
    }
}

/// Test-only pass oracles for an explicitly enumerated synthetic world.
/// Kept separate from every product request decoder and build facade.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod synthetic_usage_fixture {
    use super::*;
    pub fn transform(
        path: &str,
        text: &str,
        ids: &[String],
        roots: &TransformExecutionContextV0,
    ) -> OmenaQueryTransformExecuteSummaryV0 {
        execute_transform_passes_for_analyzed_context(path, text, ids, roots)
    }
    pub fn build(
        path: &str,
        sources: &[OmenaQueryStyleSourceInputV0],
        ids: &[String],
        roots: &TransformExecutionContextV0,
        manifests: &[OmenaQueryStylePackageManifestV0],
    ) -> Result<OmenaQueryConsumerBuildSummaryV0, String> {
        let resolution = resolution_inputs_for_transform_style_sources(path, sources, manifests);
        execute_with_workspace(
            path,
            sources,
            ids,
            roots,
            &resolution,
            &OmenaQueryConsumerBuildOptionsV0::default(),
            None,
        )
    }
}
