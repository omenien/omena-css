//! Host-owned builds consume a single admitted module projection and exactly
//! the input set on which it was computed. Nothing on this path discovers
//! additional configuration or sources on disk.
use super::*;
use crate::sdk_workflow_contract_idl_generated::{
    OmenaBundlerHostExportKindV0 as Kind, OmenaBundlerHostResolveModuleResponseV0 as Module,
    OmenaSdkModuleBuildInputV0, OmenaSdkModuleBuildResultV0,
    OmenaSdkModuleUsageDecisionV0 as Usage,
};

pub(super) struct ModuleInputs<'a> {
    pub selected: Option<&'a crate::sdk_workspace::ModuleTargets>,
    pub module: &'a Module,
    pub values: &'a ModuleValues,
    pub documents: &'a [std::sync::Arc<ResidentStyleV0>],
}

type Removals = BTreeSet<(String, CanonicalClassKeyV0)>;

pub(super) fn verify_step(
    path: &str,
    doc: &omena_parser::ParsedStyleDocumentV0,
    execution: &TransformExecutionSummaryV0,
    removals: &mut Removals,
) -> Result<(), String> {
    use omena_query_transform_runner::TransformDecision;
    if !doc.parsed().errors().is_empty() {
        return Err(format!("Invalid syntax in module input {path:?}"));
    }
    execution.validate_sass_output(path)?;
    for step in &execution.decisions {
        let pass = step.compatibility_outcome().pass_id;
        // Several linked modules can share a plan. A module without
        // composition edges need not run the composition pass.
        let required = match transform_pass_kind_from_id(pass) {
            Some(TransformPassKind::HashCssModuleClassNames) => {
                css_modules::style_path_is_css_module_path(path)
            }
            Some(TransformPassKind::ResolveCssModulesComposes) => {
                doc.facts().css_module_composes_edge_count > 0
            }
            Some(TransformPassKind::ValueResolution) => doc.facts().css_module_value_count > 0,
            _ => false,
        };
        if matches!(step, TransformDecision::Rejected { .. })
            || required && matches!(step, TransformDecision::Blocked { .. })
        {
            return Err(format!("Module transform {pass} failed for {path}"));
        }
    }
    for removed in &execution.semantic_removals {
        if matches!(
            transform_pass_kind_from_id(removed.pass_id),
            Some(
                TransformPassKind::TreeShakeKeyframes
                    | TransformPassKind::TreeShakeValue
                    | TransformPassKind::TreeShakeCustomProperty
            )
        ) {
            return Err(format!(
                "Class usage cannot authorize {} in {path}",
                removed.pass_id
            ));
        }
        if removed.symbol_kind == "class"
            && removed.pass_id == TransformPassKind::TreeShakeClass.id()
        {
            // The pass reports one comma-joined list per selector range.
            // Destructive admission excludes escaped or ambiguous keys.
            for raw in removed.name.split(',') {
                if raw.is_empty() || raw.contains('\\') {
                    return Err("Ambiguous removed selector spelling".into());
                }
                removals.insert((path.to_string(), canonical_class_key(raw)));
            }
        }
    }
    Ok(())
}

pub(super) fn verify_candidate(
    module: &Module,
    candidate: &token_integrity::EmittedSelectors,
    removals: &Removals,
    usage: Option<&Usage>,
    owners: &token_integrity::TokenOwners<'_>,
) -> Result<(), String> {
    for (path, removed) in removals {
        if path != &module.module_id
            || !usage.is_some_and(|decision| {
                decision.binding.is_some()
                    && !decision
                        .retained_classes
                        .iter()
                        .any(|name| canonical_class_key(name) == *removed)
                    && module
                        .class_exports
                        .keys()
                        .any(|key| canonical_class_key(key) == *removed)
            })
        {
            return Err(format!("Unverified selector removal in {path}"));
        }
    }
    if candidate.syntax_errors != 0 || candidate.has_module_metadata {
        return Err(format!(
            "Invalid emitted stylesheet for {} (syntax errors: {}, unconsumed module metadata: {})",
            module.module_id, candidate.syntax_errors, candidate.has_module_metadata
        ));
    }
    for emission in &module
        .module_projection
        .as_ref()
        .ok_or("Missing runtime projection")?
        .emissions
    {
        for token in std::iter::once(&emission.local).chain(&emission.composed) {
            owners.verify_reference(
                &token.token,
                &token.module_id,
                &token.class_name,
                token.global == Some(true),
            )?;
            if token.global == Some(true)
                || candidate
                    .names
                    .contains_key(&canonical_class_key(&token.token))
            {
                continue;
            }
            if !removals.contains(&(
                token.module_id.clone(),
                canonical_class_key(&token.class_name),
            )) {
                return Err(format!(
                    "Missing emitted selector for {} in {}",
                    token.class_name, token.module_id
                ));
            }
        }
    }
    Ok(())
}

/// A stand-alone projection has no emitted artifact. Validate its default
/// token claims against the source modules actually referenced. A paired
/// build validates after applying its requested rewrite policy instead.
pub(crate) fn verify_projected_tokens(
    target: &str,
    emissions: &[crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostClassEmissionV0],
    sources: &[OmenaQueryStyleSourceInputV0],
    staged: &[String],
    root: &str,
    workspace: Option<&crate::OmenaSdkWorkspaceV0>,
) -> Result<(), String> {
    let mut paths = BTreeSet::from([target]);
    for item in emissions {
        paths.extend(item.composed.iter().map(|t| t.module_id.as_str()))
    }
    let mut bindings = Vec::new();
    for input in sources
        .iter()
        .filter(|s| paths.contains(s.style_path.as_str()))
    {
        let path = &input.style_path;
        let document = workspace.map_or_else(
            || {
                std::sync::Arc::new(ResidentStyleV0::new(
                    path,
                    &input.style_source,
                    input_dialect(path, staged),
                ))
            },
            |w| w.document_for_input(path, &input.style_source, staged),
        );
        let id = document
            .entry()
            .module_id
            .clone()
            .ok_or_else(|| format!("Invalid module identifier {path}"))?;
        let instance = css_modules::module_instance_key_relative_to_root(
            &omena_parser::ModuleInstanceKeyV0::unconfigured(id),
            root,
        )?;
        let rewrites = derive_class_name_rewrites_for_module_instance(document.entry(), &instance);
        bindings.push((path, document, rewrites));
    }
    let mut owners = token_integrity::TokenOwners::default();
    for (path, doc, rewrites) in &bindings {
        owners.record(
            token_integrity::Origin::single(path),
            &doc.document,
            rewrites,
        )?;
    }
    for item in emissions {
        for t in std::iter::once(&item.local).chain(&item.composed) {
            owners.verify_reference(
                &t.token,
                &t.module_id,
                &t.class_name,
                t.global == Some(true),
            )?;
        }
    }
    Ok(())
}

fn valid_token(name: &str) -> bool {
    let lexed = omena_parser::lex(name, OmenaParserStyleDialect::Css);
    lexed.errors().is_empty()
        && lexed.tokens().first().is_some_and(|t| {
            t.text == name
                && matches!(
                    t.kind,
                    omena_syntax::SyntaxKind::Ident | omena_syntax::SyntaxKind::CustomPropertyName
                )
        })
        && !name.contains('\\')
}

pub(super) fn check_plan(ids: &[String]) -> Result<(), String> {
    let (passes, unknown) = requested_transform_passes_from_ids(ids);
    if !unknown.is_empty() {
        return Err(format!("Unknown transform passes: {unknown:?}"));
    }
    let plan = omena_query_transform_runner::plan_transform_passes_checked(&passes)
        .map_err(|why| format!("Incompatible module transforms: {why:?}"))?;
    if !plan.all_requested_registered || plan.violated_dag_edge_count > 0 {
        return Err("Invalid module transform order".into());
    }
    Ok(())
}

// Apply an explicit spelling override to every local reference, including
// references composed into another binding. Never edit joined strings.
fn select_tokens(
    module: &mut Module,
    context: &mut TransformExecutionContextV0,
    linked: bool,
) -> Result<(), String> {
    let projection = module
        .module_projection
        .as_mut()
        .ok_or("Missing runtime projection")?;
    let mut selected = BTreeMap::new();
    for rewrite in &context.class_name_rewrites {
        if linked {
            return Err(
                "Linked module identity requires native module-local token selection".into(),
            );
        }
        if !module.class_exports.contains_key(&rewrite.original_name)
            || !valid_token(&rewrite.rewritten_name)
            || selected
                .insert(&rewrite.original_name, &rewrite.rewritten_name)
                .is_some()
        {
            return Err(format!(
                "Invalid or duplicate token for {:?}",
                rewrite.original_name
            ));
        }
    }
    for e in &mut projection.emissions {
        for token in std::iter::once(&mut e.local).chain(&mut e.composed) {
            if token.global != Some(true)
                && token.module_id == module.module_id
                && let Some(name) = selected.get(&token.class_name)
            {
                token.token.clone_from(name);
            }
        }
        module.class_exports.insert(
            e.exported_name.clone(),
            std::iter::once(&e.local)
                .chain(&e.composed)
                .map(|t| t.token.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    for export in &mut module.named_exports {
        if export.kind == Kind::Class {
            export.value.clone_from(
                module
                    .class_exports
                    .get(&export.exported_name)
                    .ok_or("Missing named class")?,
            );
        }
    }
    context.class_name_rewrites = projection
        .emissions
        .iter()
        .map(|e| TransformClassNameRewriteV0 {
            original_name: e.exported_name.clone(),
            rewritten_name: e.local.token.clone(),
        })
        .collect();
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkedOutput {
    #[serde(flatten)]
    bundle: OmenaQueryBundleWithEvidenceV0,
    execution_scope: Option<OmenaQueryBundleExecutionScopeEvidenceV0>,
}

pub(crate) fn build_resident_module(
    workspace: &crate::OmenaSdkWorkspaceV0,
    mut module: Module,
    sources: &[OmenaQueryStyleSourceInputV0],
    selected: Option<&crate::sdk_workspace::ModuleTargets>,
    staged: Option<Vec<String>>,
    build: OmenaSdkModuleBuildInputV0,
    values: &ModuleValues,
) -> Result<OmenaSdkModuleBuildResultV0, String> {
    if !module.ready {
        return Ok(OmenaSdkModuleBuildResultV0 {
            module_interface: module,
            summary: None,
            usage: None,
        });
    }
    let mut context = build.context.unwrap_or_default().without_usage_authority();
    if context.preprocessed_css_paths.is_some()
        || context.bundle_workspace_root.is_some()
        || context.emit_module_css.is_some()
    {
        return Err("The module request owns the input stage, root and output kind".into());
    }
    if !context.css_module_value_resolutions.is_empty()
        || !context.css_module_composes_resolutions.is_empty()
        || !context.import_inlines.is_empty()
        || context.scss_module_evaluation.is_some()
        || context.less_module_evaluation.is_some()
    {
        return Err(
            "A module build derives imports, values and composition from the snapshot".into(),
        );
    }
    if !build.linked
        && module
            .composes_edges
            .iter()
            .any(|e| e.module_id != module.module_id)
    {
        return Err("External composition requires linked emission".into());
    }
    if build.linked && build.target_query.is_some() {
        return Err("Linked emission cannot use a target query".into());
    }
    if build.target_query.is_none() && build.target_options.is_some() {
        return Err("Target options require a target query".into());
    }
    context.emit_module_css = Some(true);
    context.preprocessed_css_paths = staged;
    let mut usage = requested_pass_ids_include_tree_shake(&build.pass_ids).then(|| {
        let mut decision = Usage {
            entry_path: None,
            preserved_pass_ids: vec![],
            reason: String::new(),
            source_count: 0,
            retained_classes: module.class_exports.keys().cloned().collect(),
            removed_classes: vec![],
            binding: None,
        };
        match checked_usage(
            workspace,
            &module,
            sources,
            &context,
            build.usage_binding.as_ref(),
            build.linked,
            build.target_query.is_some(),
            &build.pass_ids,
        ) {
            Ok(verified) => {
                context
                    .reachable_class_names
                    .clone_from(&verified.retained_classes);
                verified
            }
            Err(reason) => {
                decision.reason = reason.into();
                decision
            }
        }
    });
    select_tokens(&mut module, &mut context, build.linked)?;
    let target = module.module_id.as_str();
    let mut options = OmenaQueryConsumerBuildOptionsV0::default();
    if build.linked && build.legacy_emission == Some(true) {
        #[allow(deprecated)]
        {
            options.bundle_emission_path = OmenaQueryBundleEmissionPathV0::legacy_compatibility();
        }
    }
    let resolution = workspace.resolution_inputs();
    let mut ids = build.pass_ids;
    if let Some(decision) = usage.as_mut() {
        // A class read neither proves keyframe/ICSS/custom-property coverage
        // nor grants the linked graph permission to invent such coverage.
        ids.retain(|id| {
            let supported = !requested_pass_ids_include_tree_shake(std::slice::from_ref(id))
                || (decision.binding.is_some() && id == TransformPassKind::TreeShakeClass.id());
            if !supported {
                decision.preserved_pass_ids.push(id.clone());
            }
            supported
        });
    }
    // A direct SDK caller may skip the local discovery view. The engine owns
    // the required passes in either case, independently of the caller.
    let documents = sources
        .iter()
        .map(|source| {
            workspace.document_for_input(
                &source.style_path,
                &source.style_source,
                staged_inputs(&context),
            )
        })
        .collect::<Vec<_>>();
    for (source, doc) in sources.iter().zip(&documents) {
        if !build.linked
            && source.style_path == target
            && (!doc.document.facts().icss_import_edges.is_empty()
                || !doc
                    .document
                    .facts()
                    .css_module_value_import_edges
                    .is_empty())
        {
            return Err("External module values require linked emission".into());
        }
        if !build.linked && source.style_path == target && doc.stylesheet_imports().next().is_some()
        {
            return Err("Local CSS imports require linked emission".into());
        }
        if !build.linked && source.style_path != target {
            continue;
        }
        let passes = if let Some((passes, _)) = doc.css_input_plan() {
            passes
        } else {
            omena_query_transform_runner::summarize_omena_transform_bundle_from_document(
                &source.style_path,
                &doc.document,
            )
            .planned_pass_ids
        };
        for pass in passes {
            if !ids.iter().any(|id| id == pass) {
                ids.push(pass.into());
            }
        }
    }
    if ids.is_empty() {
        ids.push(TransformPassKind::PrintCss.id().into());
    }
    check_plan(&ids)?;
    let summary = if build.linked {
        let root = workspace.module_root();
        context.bundle_workspace_root = Some(root.to_string());
        let run = run_omena_query_bundle_with_optional_module_reachability(
            OmenaQueryBundlePlanInputV0 {
                target_style_path: target,
                style_sources: sources,
                source_map_sources: sources,
                requested_pass_ids: &ids,
                context: &context,
                resolution_inputs: resolution,
                asset_rewrites: Vec::new(),
                bundle_entry_style_paths: &[],
            },
            &[],
            &options,
            &[],
            Some(root),
            None,
            Some(ModuleInputs {
                selected,
                module: &module,
                values,
                documents: &documents,
            }),
        )?;
        let result = run.bundle_result;
        let evidence = summarize_omena_query_bundle_evidence(&result);
        if !result.closed_world_decision_parity.equivalent || result.closed_world_outcome.is_open()
        {
            return Err(format!(
                "Linked emission was not admitted: {:?}",
                result.closed_world_outcome
            ));
        }
        serde_json::to_value(LinkedOutput {
            bundle: OmenaQueryBundleWithEvidenceV0 {
                artifact: result.artifact,
                closed_world_outcome: result.closed_world_outcome,
                closed_world_decision_parity: result.closed_world_decision_parity,
                evidence,
            },
            execution_scope: run.execution_scope,
        })
    } else {
        let entries = documents
            .iter()
            .map(|doc| doc.entry().clone())
            .collect::<Vec<_>>();
        let analysis = context::TransformWorkspace::new(
            &entries,
            TransformResolutionContext::from_resolution_inputs(resolution)
                .with_inputs(staged_inputs(&context))
                .with_selected(selected),
        )
        .with_documents(&documents)
        .with_module_values(Some(values));
        let mut output = if let Some(query) = build.target_query {
            execute_target_with_workspace(
                target,
                sources,
                &query,
                &context,
                OmenaQueryTargetConsumerBuildInputsV0 {
                    target_options: build
                        .target_options
                        .unwrap_or_else(crate::conservative_omena_query_target_options),
                    additional_pass_ids: &ids,
                    resolution_inputs: resolution,
                    build_options: &options,
                },
                Some(&analysis),
            )?
        } else {
            execute_with_workspace(
                target,
                sources,
                &ids,
                &context,
                resolution,
                &options,
                Some(&analysis),
            )?
        };
        let mut removals = BTreeSet::new();
        let doc = analysis
            .documents
            .get(target)
            .ok_or("Missing style input")?;
        let mut owners = token_integrity::TokenOwners::default();
        owners.record(
            token_integrity::Origin::single(target),
            doc,
            &context.class_name_rewrites,
        )?;
        verify_step(target, doc, &output.execution, &mut removals)?;
        let candidate = token_integrity::emitted_selectors(&output.execution.output_css);
        if let Some(verified) = usage.as_mut().filter(|u| u.binding.is_some()) {
            verified.removed_classes = module
                .class_exports
                .keys()
                .filter(|name| {
                    !verified.retained_classes.contains(name)
                        && removals.contains(&(target.to_string(), canonical_class_key(name)))
                        && !candidate
                            .names
                            .contains_key(&canonical_class_key(&module.class_exports[*name]))
                })
                .cloned()
                .collect();
        }
        owners.verify_output(&candidate, token_integrity::OutputRegions::Single(target))?;
        verify_candidate(&module, &candidate, &removals, usage.as_ref(), &owners)?;
        attach_source_map_for_inputs(&mut output, sources, resolution, staged_inputs(&context));
        serde_json::to_value(output)
    }
    .map_err(|error| error.to_string())?;
    Ok(OmenaSdkModuleBuildResultV0 {
        module_interface: module,
        summary: Some(summary),
        usage,
    })
}

/// The initial deletion domain is deliberately small: plain isolated modules
/// with a closed, owner-published set of isolated ESM readers. Adding
/// another language or request form requires preserving its resolution first.
#[allow(clippy::too_many_arguments)]
fn checked_usage(
    workspace: &crate::OmenaSdkWorkspaceV0,
    module: &Module,
    sources: &[OmenaQueryStyleSourceInputV0],
    context: &TransformExecutionContextV0,
    binding: Option<&crate::OmenaWorkspaceSnapshotBindingV0>,
    linked: bool,
    targeted: bool,
    ids: &[String],
) -> Result<Usage, &'static str> {
    use crate::style::source_bindings::{Target, resolve_binding};
    if context.closed_style_world == Some(false) {
        return Err("openStyleWorld");
    }
    let binding = binding.ok_or("missingUsageBinding")?;
    let readers = workspace.admitted_usage_sources(binding)?;
    // Projection reachability cannot prove the whole style world.
    if !workspace.has_single_style_source() {
        return Err("unverifiedStyleClosure");
    }
    let [source] = sources else {
        return Err("unverifiedStyleClosure");
    };
    if linked
        || targeted
        || !module.module_id.ends_with(".module.css")
        || module.module_id != source.style_path
        || !context.class_name_rewrites.is_empty()
        || !staged_inputs(context).is_empty()
        || !module.composes_edges.is_empty()
        || !ids
            .iter()
            .any(|id| id == TransformPassKind::TreeShakeClass.id())
    {
        return Err("unsupportedUsageScope");
    }
    let doc = workspace.document_for_input(&source.style_path, &source.style_source, &[]);
    if !doc
        .entry()
        .module_id
        .as_ref()
        .is_some_and(|id| workspace.owns_style_revision(id, &source.style_source))
    {
        return Err("unverifiedStyleClosure");
    }
    let facts = doc.document.facts();
    let surface =
        super::usage_evidence::checked_class_surface(&doc).ok_or("unverifiedStyleClosure")?;
    if doc
        .input_plan()
        .requests
        .as_ref()
        .is_some_and(|r| !r.is_empty())
        || !facts.sass_module_edges.is_empty()
        || !facts.css_module_composes_edges.is_empty()
        || source.style_source.contains(":global")
        || !surface.iter().eq(module.class_exports.keys())
    {
        return Err("unverifiedStyleClosure");
    }
    let projection = module
        .module_projection
        .as_ref()
        .ok_or("missingProjection")?;
    let path = std::path::Path::new(&module.module_id);
    let relative = format!(
        "./{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .ok_or("unverifiedResolution")?
    );
    let mut retained = BTreeSet::new();
    for reader in readers {
        if reader.has_unresolved_style_import
            || std::path::Path::new(&reader.source_path).parent() != path.parent()
            || !matches!(
                reader.source_path.rsplit('.').next(),
                Some("js" | "mjs" | "ts" | "mts")
            )
        {
            return Err("unverifiedResolution");
        }
        let accesses = omena_bridge::observe_isolated_module_reads(
            &reader.source_path,
            &reader.source_source,
            &relative,
            &module.module_id,
        )?;
        for access in &accesses {
            match resolve_binding(&projection.bindings, access) {
                Target::Class(name) if !access.reads.is_empty() => {
                    retained.insert(name.to_owned());
                }
                Target::Class(_) | Target::Value => {}
                Target::Dynamic => return Err("unverifiedBinding"),
                Target::Missing => return Err("missingBinding"),
            }
        }
    }
    if retained.is_empty() {
        return Err("noObservedClassRoot");
    }
    Ok(Usage {
        entry_path: match readers {
            [reader] if workspace.host_resolutions().is_some() => Some(reader.source_path.clone()),
            _ => None,
        },
        preserved_pass_ids: vec![],
        binding: Some(binding.clone()),
        reason: "verifiedBindingReads".into(),
        source_count: readers.len() as u64,
        retained_classes: retained.into_iter().collect(),
        removed_classes: vec![],
    })
}
