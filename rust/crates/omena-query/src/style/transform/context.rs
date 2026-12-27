use super::css_modules::{
    derive_class_name_rewrites_for_transform_context,
    derive_css_module_composes_resolutions_for_transform_context,
};
use super::design_tokens::derive_design_token_routes_for_transform_context;
use super::imports::derive_import_inlines_for_transform_context;
use super::static_stylesheet::derive_static_scss_module_use_evaluations_for_transform_context;
use super::*;
use crate::types::{
    OmenaQueryEngineInputModuleAttributionV0, normalize_omena_query_style_path,
    resolve_omena_query_style_path_against_known,
};
use omena_syntax::ident::{AuthoredPropertyTextV0, CanonicalCustomPropertyNameV0, ClassNameV0};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub(super) struct TransformResolutionContext<'a> {
    pub(super) sass_load_paths: Option<&'a [String]>,
    pub(super) selected: Option<&'a crate::sdk_workspace::ModuleTargets>,
    pub(super) preprocessed_css_paths: &'a [String],
    pub(super) package_manifests: &'a [OmenaQueryStylePackageManifestV0],
    pub(super) bundler_path_mappings: &'a [OmenaResolverBundlerPathAliasMappingV0],
    pub(super) tsconfig_path_mappings: &'a [OmenaResolverTsconfigPathMappingV0],
    pub(super) disk_style_path_identities: &'a [OmenaResolverStyleModuleDiskCandidateIdentityV0],
    pub(super) resolver_identity_index:
        Option<&'a OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
}

pub(super) struct ResolvedStyle {
    pub(super) resolved_style_path: Option<String>,
    pub(super) resolution_kind: &'static str,
    pub(super) candidate_count: usize,
}

impl<'a> TransformResolutionContext<'a> {
    pub(super) fn with_selected(
        mut self,
        selected: Option<&'a crate::sdk_workspace::ModuleTargets>,
    ) -> Self {
        self.selected = selected;
        self
    }
    pub(super) fn from_resolution_inputs(
        resolution_inputs: &'a OmenaQueryStyleResolutionInputsV0,
    ) -> Self {
        Self {
            sass_load_paths: resolution_inputs.sass_load_paths.as_deref(),
            selected: None,
            preprocessed_css_paths: &[],
            package_manifests: resolution_inputs.package_manifests.as_slice(),
            bundler_path_mappings: resolution_inputs.bundler_path_mappings.as_slice(),
            tsconfig_path_mappings: resolution_inputs.tsconfig_path_mappings.as_slice(),
            disk_style_path_identities: resolution_inputs.disk_style_path_identities.as_slice(),
            resolver_identity_index: None,
        }
    }

    pub(super) fn with_inputs(mut self, paths: &'a [String]) -> Self {
        self.preprocessed_css_paths = paths;
        self
    }

    fn with_resolver_identity_index<'b>(
        self,
        resolver_identity_index: Option<&'b OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    ) -> TransformResolutionContext<'b>
    where
        'a: 'b,
    {
        TransformResolutionContext {
            sass_load_paths: self.sass_load_paths,
            selected: self.selected,
            preprocessed_css_paths: self.preprocessed_css_paths,
            package_manifests: self.package_manifests,
            bundler_path_mappings: self.bundler_path_mappings,
            tsconfig_path_mappings: self.tsconfig_path_mappings,
            disk_style_path_identities: self.disk_style_path_identities,
            resolver_identity_index,
        }
    }

    pub(super) fn resolve_sass_source(
        self,
        from: &str,
        specifier: &str,
        available: &BTreeSet<&str>,
    ) -> Option<String> {
        if self.selected.is_some() {
            return self.resolve_style_module_source(from, specifier, available);
        }
        let result = omena_resolver::SassResolverV0 {
            manifests: &crate::source::resolver_manifests(self.package_manifests),
            bundler: self.bundler_path_mappings,
            tsconfig: self.tsconfig_path_mappings,
            load_paths: self.sass_load_paths,
        }
        .resolve_in_graph(
            from,
            specifier,
            omena_resolver::SassDirectiveV0::Module,
            available,
            self.resolver_identity_index,
        );
        let target = result.resolution.resolved_style_path?;
        super::super::canonical_available_style_path(&target, available)
    }
    pub(super) fn resolve_style_module_source(
        self,
        from_style_path: &str,
        source: &str,
        available_style_paths: &BTreeSet<&str>,
    ) -> Option<String> {
        self.resolve_style_module(from_style_path, source, available_style_paths)
            .resolved_style_path
    }

    pub(super) fn resolve_style_module(
        self,
        from_style_path: &str,
        source: &str,
        available_style_paths: &BTreeSet<&str>,
    ) -> ResolvedStyle {
        if let Some(table) = self.selected {
            let edge = table.get(from_style_path, source);
            return ResolvedStyle {
                candidate_count: edge.map_or(0, |e| e.candidate_count),
                resolved_style_path: edge
                    .and_then(|e| e.path.clone())
                    .filter(|path| available_style_paths.contains(path.as_str())),
                resolution_kind: edge.map_or("unresolved", |e| e.resolution_kind),
            };
        }
        let load_path_roots = super::super::collect_load_path_roots(available_style_paths);
        let load_path_root_refs = load_path_roots
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let resolver_package_manifests = self
            .package_manifests
            .iter()
            .map(|manifest| OmenaResolverStylePackageManifestV0 {
                package_json_path: manifest.package_json_path.clone(),
                package_json_source: manifest.package_json_source.clone(),
            })
            .collect::<Vec<_>>();
        let result = summarize_omena_resolver_style_module_resolution_with_confirmation_inputs(
            from_style_path,
            source,
            available_style_paths,
            self.disk_style_path_identities,
            &resolver_package_manifests,
            self.bundler_path_mappings,
            self.tsconfig_path_mappings,
            &load_path_root_refs,
            OmenaResolverStyleModuleConfirmationOptionsV0 {
                allow_disk_confirmation: true,
                identity_index: self.resolver_identity_index,
                ..OmenaResolverStyleModuleConfirmationOptionsV0::default()
            },
        );
        ResolvedStyle {
            resolved_style_path: result.resolved_style_path,
            resolution_kind: result.resolution_kind,
            candidate_count: result.candidate_count,
        }
    }
}

pub(super) fn merge_transform_context(
    mut merged: TransformExecutionContextV0,
    context: &TransformExecutionContextV0,
) -> TransformExecutionContextV0 {
    merged.closed_style_world = match (merged.closed_style_world, context.closed_style_world) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (left, right) => left.or(right),
    };
    if context.bundle_workspace_root.is_some() {
        merged
            .bundle_workspace_root
            .clone_from(&context.bundle_workspace_root);
    }
    if context.preprocessed_css_paths.is_some() {
        merged
            .preprocessed_css_paths
            .clone_from(&context.preprocessed_css_paths);
    }
    if context.emit_module_css.is_some() {
        merged.emit_module_css = context.emit_module_css;
    }
    merged.drop_dark_mode_media_queries =
        merged.drop_dark_mode_media_queries || context.drop_dark_mode_media_queries;
    if context.resolved_target_syntax.is_some() {
        merged
            .resolved_target_syntax
            .clone_from(&context.resolved_target_syntax);
    }
    if context.vendor_prefix_policy.is_some() {
        merged.vendor_prefix_policy = context.vendor_prefix_policy;
    }
    if context.supports_target_capability.is_some() {
        merged.supports_target_capability = context.supports_target_capability;
    }
    merge_context_list(
        &mut merged.reachable_class_names,
        &context.reachable_class_names,
    );
    merge_context_list(
        &mut merged.reachable_keyframe_names,
        &context.reachable_keyframe_names,
    );
    merge_context_list(
        &mut merged.reachable_value_names,
        &context.reachable_value_names,
    );
    merged
        .reachable_custom_property_names
        .extend(context.reachable_custom_property_names.iter().cloned());
    merged.reachable_custom_property_names =
        dedupe_custom_property_names(merged.reachable_custom_property_names.drain(..));

    if merged.node_key_issuance_error.is_none() {
        merged
            .node_key_issuance_error
            .clone_from(&context.node_key_issuance_error);
    }
    if context.scss_module_evaluation.is_some() {
        merged.scss_module_evaluation = context.scss_module_evaluation.clone();
    }
    if context.less_module_evaluation.is_some() {
        merged.less_module_evaluation = context.less_module_evaluation.clone();
    }
    if !context.import_inlines.is_empty() {
        merge_context_records_by_key(
            &mut merged.import_inlines,
            &context.import_inlines,
            |inline| inline.import_source.as_str(),
        );
    }
    if !context.class_name_rewrites.is_empty() {
        merge_class_context_records_by_key(
            &mut merged.class_name_rewrites,
            &context.class_name_rewrites,
            |rewrite| rewrite.original_name.as_str(),
        );
    }
    if !context.css_module_composes_resolutions.is_empty() {
        merge_class_context_records_by_key(
            &mut merged.css_module_composes_resolutions,
            &context.css_module_composes_resolutions,
            |resolution| resolution.local_class_name.as_str(),
        );
    }
    if !context.css_module_value_resolutions.is_empty() {
        merge_context_records_by_key(
            &mut merged.css_module_value_resolutions,
            &context.css_module_value_resolutions,
            |resolution| resolution.local_name.as_str(),
        );
    }
    if !context.design_token_routes.is_empty() {
        merge_design_token_routes_by_key(
            &mut merged.design_token_routes,
            &context.design_token_routes,
        );
    }
    if context.cascade_environment.is_some() {
        merged.cascade_environment = context.cascade_environment.clone();
    }

    expand_reachable_class_names_through_composes(&mut merged);
    merged
}

fn expand_reachable_class_names_through_composes(context: &mut TransformExecutionContextV0) {
    let mut changed = true;
    while changed {
        changed = false;
        for resolution in &context.css_module_composes_resolutions {
            if !class_name_is_reachable(
                &resolution.local_class_name,
                &context.reachable_class_names,
            ) {
                continue;
            }
            for exported_class_name in &resolution.exported_class_names {
                if !class_name_is_reachable(exported_class_name, &context.reachable_class_names) {
                    context
                        .reachable_class_names
                        .push(exported_class_name.clone());
                    changed = true;
                }
            }
        }
    }
    context.reachable_class_names.sort();
    context.reachable_class_names.dedup();
}

fn class_name_is_reachable(class_name: &str, reachable_class_names: &[String]) -> bool {
    let Some(normalized_class_name) = normalize_reachable_class_name(class_name) else {
        return false;
    };
    reachable_class_names
        .iter()
        .filter_map(|name| normalize_reachable_class_name(name))
        .any(|name| css_identifier_names_match(name, normalized_class_name))
}

fn normalize_reachable_class_name(name: &str) -> Option<&str> {
    let name = name.trim().strip_prefix('.').unwrap_or(name.trim());
    (!name.is_empty()).then_some(name)
}

pub(super) fn css_identifier_names_match(left: &str, right: &str) -> bool {
    ClassNameV0::new(left).same_as(&ClassNameV0::new(right))
}

pub(super) fn merge_target_options_transform_context(
    context: &TransformExecutionContextV0,
    target_options: OmenaQueryTargetTransformOptionsV0,
) -> TransformExecutionContextV0 {
    let mut merged = context.clone();
    if target_options.drop_dark_mode_media_queries {
        merged.drop_dark_mode_media_queries = true;
    }
    merged
}

pub(super) fn find_target_style_source<'a>(
    target_style_path: &str,
    style_sources: &'a [OmenaQueryStyleSourceInputV0],
) -> Option<&'a str> {
    style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
        .map(|source| source.style_source.as_str())
}

pub(super) fn summarize_omena_query_transform_context_from_sources_with_resolution_context<'a>(
    target_style_path: &str,
    styles: impl IntoIterator<Item = (&'a str, &'a str)>,
    resolution_context: TransformResolutionContext<'_>,
) -> OmenaQueryTransformContextFromSourcesSummaryV0 {
    let sources = styles.into_iter().collect::<Vec<_>>();
    let entries =
        collect_style_facts_for_inputs(&sources, resolution_context.preprocessed_css_paths);
    TransformWorkspace::new(&entries, resolution_context).derive(target_style_path)
}

/// One immutable interpretation of the supplied sources for all targets of a
/// build. The closures are specific to this resolution policy, never global.
pub(super) struct TransformWorkspace<'a> {
    pub(super) entries: &'a [OmenaQueryStyleFactEntry],
    pub(super) documents: BTreeMap<&'a str, &'a omena_parser::ParsedStyleDocumentV0>,
    pub(super) by_path: BTreeMap<&'a str, &'a OmenaQueryStyleFactEntry>,
    source_by_path: BTreeMap<String, String>,
    paths: BTreeSet<&'a str>,
    identities: Option<OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    resolution: TransformResolutionContext<'a>,
    composes: std::cell::OnceCell<CompositionUsage>,
    values: std::cell::OnceCell<ModuleValues>,
    pub(super) paired: Option<&'a ModuleValues>,
    tokens: std::cell::OnceCell<Vec<DesignTokenWorkspaceDeclarationFactV0>>,
}

impl<'a> TransformWorkspace<'a> {
    pub(super) fn new(
        entries: &'a [OmenaQueryStyleFactEntry],
        resolution: TransformResolutionContext<'a>,
    ) -> Self {
        let paths = entries
            .iter()
            .map(|e| e.style_path.as_str())
            .collect::<BTreeSet<_>>();
        let identities = resolution.selected.is_none().then(|| {
            build_omena_resolver_style_module_confirmation_identity_index(
                &paths,
                resolution.disk_style_path_identities,
            )
        });
        Self {
            entries,
            paths,
            identities,
            resolution,
            documents: BTreeMap::new(),
            by_path: entries.iter().map(|e| (e.style_path.as_str(), e)).collect(),
            source_by_path: entries
                .iter()
                .map(|e| (e.style_path.clone(), e.style_source.clone()))
                .collect(),
            composes: Default::default(),
            tokens: Default::default(),
            values: Default::default(),
            paired: None,
        }
    }

    pub(super) fn with_documents(
        mut self,
        documents: &'a [std::sync::Arc<ResidentStyleV0>],
    ) -> Self {
        self.documents = documents
            .iter()
            .map(|doc| {
                let entry = doc.entry();
                (entry.style_path.as_str(), entry.document())
            })
            .collect();
        self
    }

    pub(super) fn with_module_values(mut self, values: Option<&'a ModuleValues>) -> Self {
        self.paired = values;
        self
    }

    fn composition_graph(&self) -> &CompositionUsage {
        self.composes.get_or_init(|| {
            let resolution = self
                .resolution
                .with_resolver_identity_index(self.identities.as_ref());
            crate::style::module_interface::CompositionOrder::new(
                &self.entries.iter().collect::<Vec<_>>(),
                resolution.package_manifests,
                |path, source| resolution.resolve_style_module_source(path, source, &self.paths),
            )
            .into_usage(1, self.entries)
        })
    }

    pub(super) fn derive(
        &self,
        target_style_path: &str,
    ) -> OmenaQueryTransformContextFromSourcesSummaryV0 {
        self.derive_for_emission(target_style_path, false)
    }

    pub(super) fn derive_for_emission(
        &self,
        target_style_path: &str,
        linked: bool,
    ) -> OmenaQueryTransformContextFromSourcesSummaryV0 {
        let style_count = self.entries.len();
        let resolution_context = self
            .resolution
            .with_resolver_identity_index(self.identities.as_ref());
        let available_style_paths = &self.paths;
        let source_by_path = &self.source_by_path;
        let target_entry = self.by_path.get(target_style_path).copied().or_else(|| {
            let known_style_paths = available_style_paths
                .iter()
                .map(|path| normalize_omena_query_style_path(path))
                .collect::<Vec<_>>();
            let canonical =
                resolve_omena_query_style_path_against_known(target_style_path, &known_style_paths)
                    .unwrap_or_else(|| normalize_omena_query_style_path(target_style_path));
            self.entries
                .iter()
                .find(|entry| normalize_omena_query_style_path(&entry.style_path) == canonical)
        });
        let mut context = TransformExecutionContextV0::default();

        if let Some(entry) = target_entry {
            let dialect =
                input_dialect(&entry.style_path, resolution_context.preprocessed_css_paths);
            // A linked module only consumes its own import sites. Building
            // and then discarding every transitive inlined string here
            // expanded diamonds before the occurrence plan could run.
            let evaluate = || -> Result<_, omena_scss_eval::StableNodeKeyCollisionErrorV0> {
                let imports = if linked && dialect == OmenaParserStyleDialect::Css {
                    entry
                        .facts
                        .sass_module_edges
                        .iter()
                        .filter(|edge| edge.kind == "sassImport")
                        .filter(|edge| {
                            resolution_context
                                .resolve_style_module_source(
                                    &entry.style_path,
                                    &edge.source,
                                    available_style_paths,
                                )
                                .is_some()
                        })
                        .map(
                            |edge| omena_query_transform_runner::TransformImportInlineV0 {
                                import_source: edge.source.clone(),
                                replacement_css: String::new(),
                            },
                        )
                        .collect()
                } else {
                    derive_import_inlines_for_transform_context(
                        entry,
                        &self.by_path,
                        available_style_paths,
                        source_by_path,
                        resolution_context,
                    )?
                };
                let evaluation = match dialect {
                    OmenaParserStyleDialect::Scss
                    | OmenaParserStyleDialect::Sass
                    | OmenaParserStyleDialect::Less => {
                        let uses = derive_static_scss_module_use_evaluations_for_transform_context(
                            entry,
                            available_style_paths,
                            source_by_path,
                            resolution_context,
                        )?;
                        omena_query_transform_runner::PreparedStylesheetV0::prepare(
                            &entry.style_source,
                            dialect,
                            &imports,
                            &uses,
                        )?
                    }
                    OmenaParserStyleDialect::Css => None,
                };
                Ok((imports, evaluation))
            };
            match evaluate() {
                Ok((imports, evaluation)) => {
                    context.import_inlines = imports;
                    context.prepared_stylesheet = evaluation;
                    let evaluation = context
                        .prepared_stylesheet
                        .as_ref()
                        .map(|prepared| prepared.evaluation().clone());
                    match dialect {
                        OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass => {
                            context.scss_module_evaluation = evaluation
                        }
                        OmenaParserStyleDialect::Less => {
                            context.less_module_evaluation = evaluation
                        }
                        OmenaParserStyleDialect::Css => {}
                    }
                }
                Err(error) => context.node_key_issuance_error = Some(error),
            }
            context.class_name_rewrites = derive_class_name_rewrites_for_transform_context(entry);
            if !entry.facts.css_module_composes_edges.is_empty() {
                context.css_module_composes_resolutions =
                    derive_css_module_composes_resolutions_for_transform_context(
                        entry,
                        &self.composition_graph().graph,
                    );
            }
            context.css_module_value_resolutions = if let Some(values) = self.paired {
                values.replacements(&entry.style_path, true)
            } else if !entry.facts.css_module_value_import_edges.is_empty()
                || !entry.facts.icss_import_edges.is_empty()
            {
                self.values
                    .get_or_init(|| {
                        ModuleValues::resolve(self.entries, |path, source| {
                            resolution_context.resolve_style_module_source(
                                path,
                                source,
                                available_style_paths,
                            )
                        })
                    })
                    .replacements(&entry.style_path, false)
            } else {
                Vec::new()
            };
            context.design_token_routes = derive_design_token_routes_for_transform_context(
                entry,
                self.entries,
                resolution_context,
                &self.tokens,
                &self.documents,
            );
        }

        OmenaQueryTransformContextFromSourcesSummaryV0 {
            schema_version: "0",
            product: "omena-query.transform-context",
            target_style_path: target_style_path.to_string(),
            style_count,
            import_inline_count: context.import_inlines.len(),
            class_name_rewrite_count: context.class_name_rewrites.len(),
            css_module_composes_resolution_count: context.css_module_composes_resolutions.len(),
            css_module_value_resolution_count: context.css_module_value_resolutions.len(),
            design_token_route_count: context.design_token_routes.len(),
            reachable_class_name_count: context.reachable_class_names.len(),
            reachable_keyframe_name_count: context.reachable_keyframe_names.len(),
            reachable_value_name_count: context.reachable_value_names.len(),
            reachable_custom_property_name_count: context.reachable_custom_property_names.len(),
            context,
            ready_surfaces: vec![
                "transformContextProducer",
                "stylesheetModuleEvaluationProducer",
                "cssModuleClassRewriteProducer",
                "cssModuleComposesResolutionProducer",
                "cssModuleValueResolutionProducer",
                "designTokenRouteProducer",
                "transitiveImportInlineProducer",
            ],
        }
    }
}

pub(super) struct OmenaQueryEngineInputTransformContextDerivationV0 {
    pub(super) module_reachability: OmenaQueryEngineInputModuleReachabilityV0,
    pub(super) reachability_precisions: Vec<AnalysisPrecisionV1>,
    pub(super) closed_set_enumeration_candidate: bool,
}

pub fn summarize_omena_query_transform_context_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
    closed_world_requested: bool,
) -> OmenaQueryTransformContextFromEngineInputSummaryV0 {
    derive_omena_query_transform_context_from_engine_input(
        input,
        target_style_path,
        closed_world_requested,
    )
    .module_reachability
    .into_summary()
}

pub fn derive_omena_query_module_reachability_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
    closed_world_requested: bool,
) -> OmenaQueryEngineInputModuleReachabilityV0 {
    derive_omena_query_transform_context_from_engine_input(
        input,
        target_style_path,
        closed_world_requested,
    )
    .module_reachability
}

pub(super) fn derive_omena_query_transform_context_from_engine_input(
    input: &EngineInputV2,
    target_style_path: &str,
    closed_world_requested: bool,
) -> OmenaQueryEngineInputTransformContextDerivationV0 {
    let mut known_style_paths = input
        .styles
        .iter()
        .map(|style| normalize_omena_query_style_path(style.file_path.as_str()))
        .collect::<Vec<_>>();
    known_style_paths.sort();
    known_style_paths.dedup();
    let canonical_target_style_path = resolve_omena_query_style_path_against_known(
        target_style_path,
        known_style_paths.as_slice(),
    )
    .unwrap_or_else(|| normalize_omena_query_style_path(target_style_path));
    let (projection_summary, projection_precisions) =
        omena_query_core::summarize_omena_query_expression_domain_selector_projection_with_precision_and_style_path_resolver(
            input,
            resolve_omena_query_style_path_against_known,
        );
    let precision_by_projection = projection_precisions
        .iter()
        .map(|entry| {
            (
                (entry.file_path.as_str(), entry.node_id.as_str()),
                entry.precision,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let documents = input
        .styles
        .iter()
        .filter_map(|style| {
            let path = &style.file_path;
            Some(std::sync::Arc::new(ResidentStyleV0::new(
                path,
                style.source.as_deref()?,
                input_dialect(path, &[]),
            )))
        })
        .collect::<Vec<_>>();
    let entries = documents
        .iter()
        .map(|document| document.entry().clone())
        .collect::<Vec<_>>();
    let sources = entries
        .iter()
        .map(|entry| OmenaQueryStyleSourceInputV0 {
            style_path: entry.style_path.clone(),
            style_source: entry.style_source.clone(),
        })
        .collect::<Vec<_>>();
    let resolution =
        resolution_inputs_for_transform_style_sources(target_style_path, &sources, &[]);
    let workspace = TransformWorkspace::new(
        &entries,
        TransformResolutionContext::from_resolution_inputs(&resolution),
    )
    .with_documents(&documents);
    let source_context_summary =
        (!documents.is_empty()).then(|| workspace.derive(target_style_path));
    let composition = workspace.composition_graph();
    let (upstream, complete) = composition.upstream(&canonical_target_style_path);
    let mut reachable_class_names = BTreeSet::new();
    let mut reachability_sources = Vec::new();
    let mut reachability_precisions = Vec::new();
    let mut closed_set_enumeration_candidate = true;
    let mut selected_projection_count = 0_usize;
    let mut targeted_class_names_by_style_path = BTreeMap::<String, BTreeSet<String>>::new();
    let mut targeted_projection_count_by_style_path = BTreeMap::<String, usize>::new();
    let mut unattributed_class_names = BTreeSet::new();
    let mut unattributed_projection_count = 0_usize;
    let mut projected_class_names = BTreeSet::new();

    for projection in &projection_summary.projections {
        projected_class_names.extend(projection.selector_names.iter().cloned());
        if projection.target_style_paths.is_empty() {
            unattributed_projection_count += 1;
            unattributed_class_names.extend(projection.selector_names.iter().cloned());
        } else {
            let mut has_unresolved_target = false;
            for target_style_path in projection
                .target_style_paths
                .iter()
                .collect::<BTreeSet<_>>()
            {
                let Some(target_style_path) = resolve_omena_query_style_path_against_known(
                    target_style_path,
                    known_style_paths.as_slice(),
                ) else {
                    let target_style_path = normalize_omena_query_style_path(target_style_path);
                    *targeted_projection_count_by_style_path
                        .entry(target_style_path.clone())
                        .or_default() += 1;
                    targeted_class_names_by_style_path
                        .entry(target_style_path)
                        .or_default()
                        .extend(projection.selector_names.iter().cloned());
                    has_unresolved_target = true;
                    continue;
                };
                *targeted_projection_count_by_style_path
                    .entry(target_style_path.clone())
                    .or_default() += 1;
                targeted_class_names_by_style_path
                    .entry(target_style_path)
                    .or_default()
                    .extend(projection.selector_names.iter().cloned());
            }
            if has_unresolved_target {
                unattributed_projection_count += 1;
                unattributed_class_names.extend(projection.selector_names.iter().cloned());
            }
        }
        let projection_targets_current_style = projection.target_style_paths.is_empty()
            || projection.target_style_paths.iter().any(|path| {
                resolve_omena_query_style_path_against_known(path, known_style_paths.as_slice())
                    .is_none_or(|path| path == canonical_target_style_path)
            });
        let indirect = !upstream.is_empty()
            && projection.target_style_paths.iter().any(|path| {
                resolve_omena_query_style_path_against_known(path, &known_style_paths).is_some_and(
                    |path| {
                        projection.selector_names.iter().any(|name| {
                            usage_key(&composition.graph, &path, name)
                                .is_some_and(|key| upstream.contains(&key))
                        })
                    },
                )
            });
        if projection_targets_current_style {
            reachable_class_names.extend(projection.selector_names.iter().cloned());
        }
        if projection_targets_current_style || indirect {
            selected_projection_count += 1;
            closed_set_enumeration_candidate &=
                matches!(projection.value_kind, "bottom" | "exact" | "finiteSet");
            let projection_precision = precision_by_projection
                .get(&(projection.file_path.as_str(), projection.node_id.as_str()))
                .copied()
                .unwrap_or_else(AnalysisPrecisionV1::unknown);
            reachability_precisions.push(projection_precision);
            reachability_sources.push(OmenaQuerySemanticReachabilitySourceV0 {
                graph_id: projection.graph_id.clone(),
                file_path: projection.file_path.clone(),
                node_id: projection.node_id.clone(),
                target_style_paths: projection.target_style_paths.clone(),
                value_kind: projection.value_kind,
                reduced_product: projection.reduced_product.clone(),
                selector_names: projection.selector_names.clone(),
                certainty: projection.certainty,
            });
        }
    }

    composition.propagate(&mut targeted_class_names_by_style_path);
    if let Some(used) = targeted_class_names_by_style_path.get(&canonical_target_style_path) {
        reachable_class_names.extend(used.iter().cloned());
    }
    let semantic_context = TransformExecutionContextV0 {
        reachable_class_names: reachable_class_names.into_iter().collect(),
        ..TransformExecutionContextV0::default()
    };
    let context = if let Some(source_context_summary) = &source_context_summary {
        merge_transform_context(source_context_summary.context.clone(), &semantic_context)
    } else {
        semantic_context
    };

    let mut ready_surfaces = vec![
        "expressionDomainSelectorProjection",
        "semanticReachabilityTransformContext",
    ];
    if source_context_summary.is_some() {
        ready_surfaces.push("engineInputStyleSourceTransformContext");
    }

    let summary = OmenaQueryTransformContextFromEngineInputSummaryV0 {
        schema_version: "0",
        product: "omena-query.transform-context-from-engine-input",
        input_version: input.version.clone(),
        target_style_path: target_style_path.to_string(),
        closed_world_requested,
        style_source_count: source_context_summary
            .as_ref()
            .map_or(0, |summary| summary.style_count),
        projection_count: projection_summary.projection_count,
        selected_projection_count: reachability_sources.len(),
        import_inline_count: context.import_inlines.len(),
        class_name_rewrite_count: context.class_name_rewrites.len(),
        css_module_composes_resolution_count: context.css_module_composes_resolutions.len(),
        css_module_value_resolution_count: context.css_module_value_resolutions.len(),
        design_token_route_count: context.design_token_routes.len(),
        reachable_class_name_count: context.reachable_class_names.len(),
        reachable_keyframe_name_count: context.reachable_keyframe_names.len(),
        reachable_value_name_count: context.reachable_value_names.len(),
        reachable_custom_property_name_count: context.reachable_custom_property_names.len(),
        reachability_sources,
        context,
        ready_surfaces,
    };
    let targeted_class_names_by_style_path = targeted_class_names_by_style_path
        .into_iter()
        .map(|(path, names)| (path, names.into_iter().collect()))
        .collect();
    let declared_class_names_by_style_path = input
        .styles
        .iter()
        .map(|style| {
            let mut class_names = style
                .document
                .selectors
                .iter()
                .filter_map(|selector| {
                    let name = selector
                        .canonical_name
                        .as_deref()
                        .unwrap_or(selector.name.as_str())
                        .trim();
                    let name = name.strip_prefix('.').unwrap_or(name);
                    (!name.is_empty()).then(|| name.to_string())
                })
                .collect::<Vec<_>>();
            class_names.sort();
            class_names.dedup();
            (
                normalize_omena_query_style_path(style.file_path.as_str()),
                class_names,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let admitted_inputs = (closed_world_requested && complete)
        .then(|| {
            super::usage_evidence::admit(
                input,
                &known_style_paths,
                &documents,
                &projection_summary,
                &precision_by_projection,
                &composition.selected,
            )
        })
        .flatten();
    let module_reachability = OmenaQueryEngineInputModuleReachabilityV0::new(
        admitted_inputs,
        summary,
        known_style_paths,
        OmenaQueryEngineInputModuleAttributionV0::new(
            declared_class_names_by_style_path,
            targeted_class_names_by_style_path,
            targeted_projection_count_by_style_path,
        ),
        unattributed_class_names.into_iter().collect(),
        unattributed_projection_count,
        projected_class_names.into_iter().collect(),
    );

    OmenaQueryEngineInputTransformContextDerivationV0 {
        reachability_precisions,
        closed_set_enumeration_candidate: selected_projection_count > 0
            && closed_set_enumeration_candidate,
        module_reachability,
    }
}

fn merge_context_list(target: &mut Vec<String>, additional: &[String]) {
    for item in additional {
        if !target.contains(item) {
            target.push(item.clone());
        }
    }
    target.sort();
}

pub(super) fn dedupe_custom_property_names(
    names: impl IntoIterator<Item = AuthoredPropertyTextV0>,
) -> Vec<AuthoredPropertyTextV0> {
    let mut by_identity = BTreeMap::<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0>::new();
    for authored in names {
        by_identity
            .entry(authored.to_custom_key())
            .or_insert(authored);
    }
    by_identity.into_values().collect()
}

// These are replacement tables. Only their legacy wire view is sorted.
// Actual import order is owned by the linker's occurrence sequence.
pub(super) fn normalize_execution_tables(context: &mut TransformExecutionContextV0) {
    context
        .import_inlines
        .sort_by(|a, b| a.import_source.cmp(&b.import_source));
    context
        .css_module_value_resolutions
        .sort_by(|a, b| a.local_name.cmp(&b.local_name));
    context
        .design_token_routes
        .sort_by_key(|route| route.token_name.to_custom_key());
}

fn merge_context_records_by_key<T, F>(target: &mut Vec<T>, overrides: &[T], key: F)
where
    T: Clone,
    F: Fn(&T) -> &str,
{
    for item in overrides {
        let item_key = key(item);
        if let Some(existing) = target.iter_mut().find(|existing| key(existing) == item_key) {
            *existing = item.clone();
        } else {
            target.push(item.clone());
        }
    }
    target.sort_by(|left, right| key(left).cmp(key(right)));
}

fn merge_design_token_routes_by_key(
    target: &mut Vec<omena_query_transform_runner::TransformDesignTokenRouteV0>,
    overrides: &[omena_query_transform_runner::TransformDesignTokenRouteV0],
) {
    for item in overrides {
        let item_key = item.token_name.to_custom_key();
        if let Some(existing) = target
            .iter_mut()
            .find(|existing| existing.token_name.to_custom_key() == item_key)
        {
            *existing = item.clone();
        } else {
            target.push(item.clone());
        }
    }
    target.sort_by_key(|route| route.token_name.to_custom_key());
}

fn merge_class_context_records_by_key<T, F>(target: &mut Vec<T>, overrides: &[T], key: F)
where
    T: Clone,
    F: Fn(&T) -> &str,
{
    // Precedence follows the caller's module partition and then source declaration order.
    // An explicit record replaces a derived record under the same canonical class key;
    // raw spelling order never selects a winner. A future module-qualified compound key
    // adds module identity to this normalized name component rather than decoding it again.
    let mut merged = Vec::with_capacity(target.len() + overrides.len());
    append_class_context_records_first_witness(&mut merged, overrides, &key);
    append_class_context_records_first_witness(&mut merged, target, &key);
    *target = merged;
}

fn append_class_context_records_first_witness<T, F>(target: &mut Vec<T>, candidates: &[T], key: &F)
where
    T: Clone,
    F: Fn(&T) -> &str,
{
    let occupied_canonical_keys = target
        .iter()
        .map(|existing| ClassNameV0::new(key(existing)).canonical_key())
        .collect::<BTreeSet<_>>();
    let mut admitted_raw_keys = target
        .iter()
        .map(|existing| key(existing).to_string())
        .collect::<BTreeSet<_>>();
    for item in candidates {
        let item_key = ClassNameV0::new(key(item));
        if !occupied_canonical_keys.contains(&item_key.canonical_key())
            && admitted_raw_keys.insert(key(item).to_string())
        {
            target.push(item.clone());
        }
    }
}

pub(super) fn merge_module_css_module_contexts_first_witness(
    left: &[TransformModuleCssModuleContextV0],
    right: &[TransformModuleCssModuleContextV0],
) -> Vec<TransformModuleCssModuleContextV0> {
    let mut merged = Vec::<TransformModuleCssModuleContextV0>::new();
    for context in left.iter().chain(right) {
        let target = if let Some(index) = merged
            .iter()
            .position(|candidate| candidate.module_instance == context.module_instance)
        {
            &mut merged[index]
        } else {
            let index = merged.len();
            merged.push(TransformModuleCssModuleContextV0::new(
                context.module_instance.clone(),
            ));
            &mut merged[index]
        };
        append_class_context_records_first_witness(
            &mut target.class_name_rewrites,
            context.class_name_rewrites.as_slice(),
            &|rewrite: &TransformClassNameRewriteV0| rewrite.original_name.as_str(),
        );
        append_class_context_records_first_witness(
            &mut target.composes_resolutions,
            context.composes_resolutions.as_slice(),
            &|resolution: &TransformCssModuleComposesResolutionV0| {
                resolution.local_class_name.as_str()
            },
        );
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use omena_query_transform_runner::{
        TransformClassNameRewriteV0, TransformCssModuleComposesResolutionV0,
        TransformCssModuleValueResolutionV0, TransformDesignTokenRouteV0, TransformImportInlineV0,
    };

    fn class_rewrite(original_name: &str, rewritten_name: &str) -> TransformClassNameRewriteV0 {
        TransformClassNameRewriteV0 {
            original_name: original_name.to_string(),
            rewritten_name: rewritten_name.to_string(),
        }
    }

    #[test]
    fn explicit_class_rewrite_precedence_ignores_escape_spelling_order() {
        for (derived_name, explicit_name) in [(r#"\E9 tat"#, "état"), ("état", r#"\E9 tat"#)] {
            let derived = TransformExecutionContextV0 {
                class_name_rewrites: vec![class_rewrite(derived_name, "_derived")],
                css_module_composes_resolutions: vec![TransformCssModuleComposesResolutionV0 {
                    local_class_name: derived_name.to_string(),
                    exported_class_names: vec!["derived".to_string()],
                }],
                ..TransformExecutionContextV0::default()
            };
            let explicit = TransformExecutionContextV0 {
                class_name_rewrites: vec![class_rewrite(explicit_name, "_explicit")],
                css_module_composes_resolutions: vec![TransformCssModuleComposesResolutionV0 {
                    local_class_name: explicit_name.to_string(),
                    exported_class_names: vec!["explicit".to_string()],
                }],
                ..TransformExecutionContextV0::default()
            };

            let merged = merge_transform_context(derived, &explicit);

            assert_eq!(
                merged.class_name_rewrites,
                vec![class_rewrite(explicit_name, "_explicit")]
            );
            assert_eq!(
                merged.css_module_composes_resolutions,
                vec![TransformCssModuleComposesResolutionV0 {
                    local_class_name: explicit_name.to_string(),
                    exported_class_names: vec!["explicit".to_string()],
                }]
            );
            println!(
                "canonical-merge derived={derived_name:?} explicit={explicit_name:?} winner={:?}",
                merged.class_name_rewrites
            );
        }
    }

    #[test]
    fn class_and_property_merge_authorities_stay_scoped_to_their_fields() {
        let derived = TransformExecutionContextV0 {
            import_inlines: vec![TransformImportInlineV0 {
                import_source: r#"\E9 tat"#.to_string(),
                replacement_css: "derived".to_string(),
            }],
            css_module_value_resolutions: vec![TransformCssModuleValueResolutionV0 {
                local_name: r#"\E9 tat"#.to_string(),
                resolved_value: "derived".to_string(),
            }],
            design_token_routes: vec![TransformDesignTokenRouteV0 {
                token_name: AuthoredPropertyTextV0::new(r#"\E9 tat"#),
                routed_value: "derived".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };
        let explicit = TransformExecutionContextV0 {
            import_inlines: vec![TransformImportInlineV0 {
                import_source: "état".to_string(),
                replacement_css: "explicit".to_string(),
            }],
            css_module_value_resolutions: vec![TransformCssModuleValueResolutionV0 {
                local_name: "état".to_string(),
                resolved_value: "explicit".to_string(),
            }],
            design_token_routes: vec![TransformDesignTokenRouteV0 {
                token_name: AuthoredPropertyTextV0::new("état"),
                routed_value: "explicit".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };

        let merged = merge_transform_context(derived, &explicit);

        assert_eq!(merged.import_inlines.len(), 2);
        assert_eq!(merged.css_module_value_resolutions.len(), 2);
        assert_eq!(merged.design_token_routes.len(), 1);
        assert_eq!(merged.design_token_routes[0].routed_value, "explicit");
    }

    fn module_context(
        module: &str,
        original_name: &str,
        rewritten_name: &str,
    ) -> TransformModuleCssModuleContextV0 {
        TransformModuleCssModuleContextV0::new(omena_parser::ModuleInstanceKeyV0::unconfigured(
            crate::fixture_module_id(module),
        ))
        .with_class_name_rewrites(vec![class_rewrite(original_name, rewritten_name)])
    }

    fn merge_module_css_module_contexts_last_witness(
        left: &[TransformModuleCssModuleContextV0],
        right: &[TransformModuleCssModuleContextV0],
    ) -> Vec<TransformModuleCssModuleContextV0> {
        merge_module_css_module_contexts_first_witness(right, left)
    }

    #[test]
    fn module_context_explicit_precedence_ignores_escape_spelling_order() {
        for (derived_name, explicit_name) in [(r#"\E9 tat"#, "état"), ("état", r#"\E9 tat"#)] {
            let explicit = vec![module_context(
                "src/app.module.css",
                explicit_name,
                "_explicit",
            )];
            let derived = vec![module_context(
                "src/app.module.css",
                derived_name,
                "_derived",
            )];

            let merged = merge_module_css_module_contexts_first_witness(&explicit, &derived);

            // FALSIFIER: raw-spelling equality admits both records, or a
            // derived-first merge selects `_derived`. Both states are emitted
            // by these two module-context inputs, so the arm is not structural.
            assert_eq!(
                merged,
                vec![module_context(
                    "src/app.module.css",
                    explicit_name,
                    "_explicit",
                )]
            );
            println!(
                "module-canonical-merge derived={derived_name:?} explicit={explicit_name:?} winner={:?}",
                merged[0].class_name_rewrites
            );
        }
    }

    #[test]
    fn module_context_first_witness_merge_obeys_left_regular_band_laws() {
        let u = vec![
            module_context("src/a.module.css", "shared", "_u"),
            module_context("src/b.module.css", "own", "_b"),
        ];
        let v = vec![
            module_context("src/a.module.css", "shared", "_v"),
            module_context("src/c.module.css", "own", "_c"),
        ];
        let w = vec![module_context("src/a.module.css", "third", "_w")];

        let uv = merge_module_css_module_contexts_first_witness(&u, &v);
        assert_eq!(
            merge_module_css_module_contexts_first_witness(&uv, &w),
            merge_module_css_module_contexts_first_witness(
                &u,
                &merge_module_css_module_contexts_first_witness(&v, &w),
            ),
            "associativity"
        );
        assert_eq!(
            merge_module_css_module_contexts_first_witness(&u, &u),
            u,
            "idempotence"
        );
        assert_eq!(
            merge_module_css_module_contexts_first_witness(&uv, &u),
            uv,
            "left-regular-band absorption"
        );

        let last_wins_uv = merge_module_css_module_contexts_last_witness(&u, &v);
        let last_wins_uv_then_u = merge_module_css_module_contexts_last_witness(&last_wins_uv, &u);
        assert_ne!(
            last_wins_uv_then_u, last_wins_uv,
            "a last-wins variant must fail the absorption control"
        );
    }
}
