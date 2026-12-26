//! A host can select a different instance than the conventional resolver.
//! Install sources, stages and selected edges together. A discovery read
//! may populate the byte-checked document memo but never advances a revision.
use super::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostResolutions {
    pub(super) entry: String,
    pub(super) staged: Vec<String>,
    environment: String,
    conditions: Vec<String>,
    decisions: Vec<crate::OmenaBundlerHostDecisionV0>,
    pub(super) targets: ModuleTargets,
}

pub(super) fn invalid(message: impl Into<String>) -> OmenaError {
    sdk_error(
        OmenaErrorClassV0::Input,
        message.into(),
        "workspace.invalid-module-inputs",
        OmenaErrorRecoverabilityV0::UserAction,
    )
}

/// One decision table for the interface, value evaluator and the transform.
/// The host additionally attests every occurrence before it enters this table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ModuleTargets {
    pub(crate) host_selected: bool,
    edges: BTreeMap<String, BTreeMap<String, SelectedTarget>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectedTarget {
    pub(crate) path: Option<String>,
    pub(crate) resolution_kind: &'static str,
    pub(crate) candidate_count: usize,
}
impl ModuleTargets {
    pub(crate) fn get(&self, importer: &str, specifier: &str) -> Option<&SelectedTarget> {
        self.edges.get(importer)?.get(specifier)
    }
    pub(crate) fn target(&self, importer: &str, specifier: &str) -> Option<String> {
        self.get(importer, specifier)?.path.clone()
    }
}

impl HostResolutions {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn is_isolated_client(&self, style: &str) -> bool {
        self.environment == "client"
            && self.entry == style
            && self.decisions.is_empty()
            && self.staged.is_empty()
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn scope_digest(&self) -> Result<String, OmenaError> {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(&(
            "isolated-entry-v1",
            &self.environment,
            &self.conditions,
            &self.entry,
        ))
        .map_err(serialize_error)?;
        Ok(
            crate::OmenaWorkspaceInputCommitmentV0::from_sha256(Sha256::digest(bytes).into())
                .as_str()
                .to_owned(),
        )
    }

    fn validate(&mut self, workspace: &OmenaSdkWorkspaceV0) -> Result<(), OmenaError> {
        let sources = &workspace.snapshot.style_sources;
        let root = std::path::Path::new(workspace.module_root());
        if self.environment.trim().is_empty() || self.conditions.iter().any(String::is_empty) {
            return Err(invalid("missing host environment or resolution condition"));
        }
        for path in sources.keys() {
            let file = std::path::Path::new(path);
            if path.is_empty()
                || path.contains(['\0', '?', '#'])
                || !file.starts_with(root)
                || file
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                || crate::types::normalize_omena_query_style_path(path) != *path
            {
                return Err(invalid(format!(
                    "non-canonical or out-of-root module {path}"
                )));
            }
        }
        let mut selections = BTreeMap::new();
        for decision in &self.decisions {
            let staged = self.staged.binary_search(&decision.target).is_ok();
            if decision.phase != "evaluation"
                || !sources.contains_key(&decision.target)
                || !matches!(
                    (staged, decision.target_stage.as_str()),
                    (true, "preprocessed") | (false, "source" | "provided")
                )
                || decision
                    .missing_candidates
                    .iter()
                    .any(|path| sources.contains_key(path))
                || selections
                    .insert(
                        (decision.importer.clone(), decision.request.ordinal),
                        decision,
                    )
                    .is_some()
            {
                return Err(invalid(format!(
                    "invalid or duplicate module decision for {} at {}",
                    decision.importer, decision.request.ordinal
                )));
            }
        }
        let mut pending = vec![self.entry.clone()];
        let mut selected = BTreeSet::new();
        while let Some(path) = pending.pop() {
            if !selected.insert(path.clone()) {
                continue;
            }
            let source = sources
                .get(&path)
                .ok_or_else(|| invalid("entry is missing from module inputs"))?;
            let document = workspace.document_for_input(&path, source, &self.staged);
            for request in document.input_plan().requests.iter().flatten() {
                let selection = selections
                    .remove(&(path.clone(), request.ordinal))
                    .filter(|d| &d.request == request)
                    .ok_or_else(|| {
                        invalid(format!(
                            "missing or mismatched host request {} at {} in {path}",
                            request.specifier, request.start_byte
                        ))
                    })?;
                // The semantic projection currently addresses (importer, source).
                // Never collapse two distinct instances into one token table.
                let targets = self.targets.edges.entry(path.clone()).or_default();
                if targets
                    .insert(
                        request.specifier.clone(),
                        SelectedTarget {
                            path: Some(selection.target.clone()),
                            resolution_kind: "hostSelected",
                            candidate_count: 1,
                        },
                    )
                    .is_some_and(|t| t.path.as_ref() != Some(&selection.target))
                {
                    return Err(invalid("conflicting resolutions for one module specifier"));
                }
                pending.push(selection.target.clone());
            }
        }
        if !selections.is_empty() || selected.len() != sources.len() {
            return Err(invalid(
                "unconsumed module decisions or unreachable module inputs",
            ));
        }
        Ok(())
    }
}

impl OmenaSdkWorkspaceV0 {
    /// A binding selects existing source bytes. A serialized transfer, even
    /// with a matching digest and a completeness claim, cannot grant deletion.
    pub(crate) fn admitted_usage_sources(
        &self,
        binding: &crate::OmenaWorkspaceSnapshotBindingV0,
    ) -> Result<&[crate::OmenaQuerySourceDocumentInputV0], &'static str> {
        let bound = self
            .snapshot
            .bound_snapshot
            .as_deref()
            .ok_or("unboundInput")?;
        if &bound.binding != binding {
            return Err("staleBinding");
        }
        bound
            .reader
            .with_current_write_binding(binding, || ())
            .map_err(|_| "unverifiedOwner")?;
        if !bound.transfer.source_corpus_complete || bound.sources.is_empty() {
            return Err("incompleteCorpus");
        }
        if !bound.external_sifs.is_empty()
            || !bound.resolution_edges.is_empty()
            || bound.transfer.resolution_inputs != Default::default()
            || !bound.transfer.package_manifests.is_empty()
            || !bound.providers.is_empty()
        {
            return Err("unverifiedResolution");
        }
        Ok(&bound.sources)
    }

    pub(crate) fn host_resolutions(&self) -> Option<&HostResolutions> {
        self.snapshot.host.as_deref()
    }

    pub fn plan_module(
        &self,
        request: crate::OmenaBundlerHostPlanRequestV0,
    ) -> Result<crate::OmenaBundlerHostInputPlanV0, OmenaError> {
        if self.snapshot.bound_snapshot.is_some() || request.style_path.trim().is_empty() {
            return Err(invalid(
                "discovery requires a private workspace and a style path",
            ));
        }
        let staged = if request.preprocessed {
            std::slice::from_ref(&request.style_path)
        } else {
            &[]
        };
        Ok(self
            .document_for_input(&request.style_path, &request.style_source, staged)
            .input_plan()
            .clone())
    }

    pub fn replace_module_inputs(
        &mut self,
        input: crate::OmenaBundlerHostModuleInputsV0,
    ) -> Result<OmenaSdkSnapshotResponseV0, OmenaError> {
        if self.snapshot.bound_snapshot.is_some() {
            return Err(invalid(
                "cannot replace an admitted workspace with host-selected inputs",
            ));
        }
        crate::style::validate_preprocessed_inputs(
            &input.style_sources,
            &input.preprocessed_css_paths,
        )
        .map_err(invalid)?;
        let mut host = HostResolutions {
            entry: input.style_path,
            staged: input.preprocessed_css_paths,
            environment: input.environment,
            conditions: input.conditions,
            decisions: input.decisions,
            targets: ModuleTargets {
                host_selected: true,
                ..Default::default()
            },
        };
        host.staged.sort();
        let mut next = Self::open_with_resolution_inputs(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: self.module_root().into(),
            },
            input.style_sources,
            OmenaQueryStyleResolutionInputsV0 {
                package_manifests: input.package_manifests,
                ..Default::default()
            },
        )?;
        next.engine = self.engine.clone();
        host.validate(&next)?;
        if self.host_resolutions() != Some(&host)
            || next.snapshot.style_sources != self.snapshot.style_sources
            || next.snapshot.style_resolution_inputs != self.snapshot.style_resolution_inputs
        {
            let snapshot = Arc::make_mut(&mut next.snapshot);
            snapshot.revision.value = self
                .snapshot
                .revision
                .value
                .checked_add(1)
                .ok_or_else(snapshot_revision_exhausted)?;
            snapshot.host = Some(Arc::new(host));
            self.snapshot = next.snapshot;
        }
        Ok(self.snapshot())
    }
}

/// A projection borrows the host's already validated graph or carries the
/// native resolver's decisions. Never re-resolve against a pruned input set.
pub(super) struct ModuleSelection<'a> {
    pub sources: Vec<OmenaQueryStyleSourceInputV0>,
    pub targets: Option<std::borrow::Cow<'a, ModuleTargets>>,
}

impl OmenaSdkWorkspaceV0 {
    pub(super) fn module_selection(
        &self,
        entry: &str,
        view: Option<&crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostViewV0>,
        staged: &[String],
        manifests: &[OmenaQueryStylePackageManifestV0],
    ) -> ModuleSelection<'_> {
        use crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostViewV0 as View;
        use omena_resolver as resolver;
        use std::borrow::Cow;
        let sources = &self.snapshot.style_sources;
        let all = || ModuleSelection {
            sources: self.style_source_inputs(),
            targets: self.host_resolutions().map(|h| Cow::Borrowed(&h.targets)),
        };
        if view.is_none() || self.host_resolutions().is_some() {
            return all();
        }
        // Invalid stage declarations are diagnosed by the common validator,
        // even when the offending path would be outside this projection.
        let stages = staged.iter().collect::<BTreeSet<_>>();
        if stages.len() != staged.len() || stages.iter().any(|p| !sources.contains_key(*p)) {
            return all();
        }
        let resolution = self.resolution_inputs();
        let directories = || {
            self.snapshot
                .load_roots
                .get_or_init(|| {
                    crate::style::collect_load_path_roots(
                        &sources.keys().map(String::as_str).collect(),
                    )
                })
                .iter()
                .map(String::as_str)
                .collect()
        };
        let paths = OnceLock::new();
        let identities = OnceLock::new();
        let packages = OnceLock::new();
        let resolve = |importer: &str, specifier: &str| {
            let packages = packages.get_or_init(|| {
                manifests
                    .iter()
                    .map(|item| resolver::OmenaResolverStylePackageManifestV0 {
                        package_json_path: item.package_json_path.clone(),
                        package_json_source: item.package_json_source.clone(),
                    })
                    .collect::<Vec<_>>()
            });
            let result = resolver::resolve_omena_resolver_style_module_from_snapshot(
                importer,
                specifier,
                sources,
                packages,
                &resolution.bundler_path_mappings,
                &resolution.tsconfig_path_mappings,
                directories,
                |candidates| {
                    let paths = paths.get_or_init(|| sources.keys().map(String::as_str).collect());
                    let disk = &resolution.disk_style_path_identities;
                    let index = identities.get_or_init(|| {
                        resolver::build_omena_resolver_style_module_confirmation_identity_index(
                            paths, disk,
                        )
                    });
                    resolver::confirm_omena_resolver_style_module_candidate_with_options(
                        candidates,
                        paths,
                        disk,
                        resolver::OmenaResolverStyleModuleConfirmationOptionsV0 {
                            allow_disk_confirmation: true,
                            identity_index: Some(index),
                            ..Default::default()
                        },
                    )
                    .resolved_style_path
                },
            );
            SelectedTarget {
                path: result.resolved_style_path,
                resolution_kind: result.resolution_kind,
                candidate_count: result.candidate_count,
            }
        };

        let mut targets = ModuleTargets::default();
        let mut selected = BTreeMap::new();
        let mut pending = vec![entry.to_owned()];
        while let Some(path) = pending.pop() {
            if selected.contains_key(&path) {
                continue;
            }
            let Some(source) = sources.get(&path) else {
                continue;
            };
            selected.insert(path.clone(), source);
            if view != Some(&View::Runtime) {
                continue;
            }
            // Sass and Less may have implicit language edges that the CSS
            // request planner does not own. Keep their complete input scope.
            if crate::style::input_dialect(&path, staged) != omena_parser::StyleDialect::Css {
                return all();
            }
            let document = self.document_for_input(&path, source, staged);
            for request in document.input_plan().requests.iter().flatten() {
                let edge = targets
                    .edges
                    .entry(path.clone())
                    .or_default()
                    .entry(request.specifier.clone());
                if let std::collections::btree_map::Entry::Vacant(slot) = edge {
                    let decision = resolve(&path, &request.specifier);
                    if let Some(dependency) = &decision.path {
                        pending.push(dependency.clone());
                    }
                    slot.insert(decision);
                }
            }
        }
        ModuleSelection {
            sources: selected
                .into_iter()
                .map(|(style_path, text)| OmenaQueryStyleSourceInputV0 {
                    style_path,
                    style_source: text.clone(),
                })
                .collect(),
            targets: Some(Cow::Owned(targets)),
        }
    }

    pub(crate) fn owns_style_revision(&self, id: &omena_parser::ModuleIdV0, bytes: &str) -> bool {
        self.snapshot
            .style_sources
            .get_key_value(id.source_path())
            .is_some_and(|(path, source)| {
                omena_resolver::SnapshotModuleV0::from_source(path, source).confirms_source(
                    id,
                    bytes,
                    &[],
                )
            })
    }

    pub(crate) fn has_single_style_source(&self) -> bool {
        self.snapshot.style_sources.len() == 1
    }
}
