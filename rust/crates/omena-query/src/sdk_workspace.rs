use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use serde::Deserialize;

use crate::{
    EngineInputV2, IncrementalRevisionV0, OmenaBundlerHostProjectModuleRequestV0,
    OmenaBundlerHostResolveModuleResponseV0, OmenaError, OmenaErrorClassV0, OmenaErrorContextV0,
    OmenaErrorRecoverabilityV0, OmenaErrorSeverityV0, OmenaQueryBuildVerificationProfileV0,
    OmenaQueryConsumerBuildOptionsV0, OmenaQueryExplainInputV0,
    OmenaQuerySourceDiagnosticsForFileV0, OmenaQueryStylePackageManifestV0,
    OmenaQueryStyleResolutionInputsV0, OmenaQueryStyleSourceInputV0,
    OmenaQueryTransformStrictPolicyEventV0, OmenaQueryTransformStrictPolicyReasonV0,
    OmenaQueryTransformStrictPolicySummaryV0, OmenaSdkBuildRequestV0, OmenaSdkBuildResponseV0,
    OmenaSdkBuildVerificationEventV0, OmenaSdkBuildVerificationProfileV0,
    OmenaSdkBuildVerificationReasonV0, OmenaSdkBuildVerificationSummaryV0,
    OmenaSdkDiagnosticsRequestV0, OmenaSdkDiagnosticsResponseV0, OmenaSdkExplainRequestV0,
    OmenaSdkExplainResponseV0, OmenaSdkQueryRequestV0, OmenaSdkQueryResponseV0,
    OmenaSdkResponsePartitionV0, OmenaSdkSnapshotRequestV0, OmenaSdkSnapshotResponseV0,
    OmenaSdkSourceDiagnosticsRequestV0, OmenaWorkspaceSnapshotIdV0, ParserPositionV0,
    attach_omena_query_consumer_build_source_map_v3,
    execute_omena_query_consumer_build_style_source_with_context_and_options, explain_omena_query,
    read_omena_query_cascade_at_position,
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs,
};

use crate::workspace_engine::{
    OmenaWorkspaceEngineV0, WorkspaceEngineCancellationTokenV0, compute_snapshot_file_hashes,
    fnv64_source_content, next_snapshot_nonce,
};

#[cfg(not(target_arch = "wasm32"))]
mod entry_query;
mod module_inputs;
use module_inputs::HostResolutions;
pub(crate) use module_inputs::ModuleTargets;

struct ModuleRead<'a> {
    response: OmenaBundlerHostResolveModuleResponseV0,
    selection: module_inputs::ModuleSelection<'a>,
    values: crate::style::ModuleValues,
}

#[derive(Debug)]
pub struct OmenaSdkWorkspaceV0 {
    snapshot: Arc<OmenaSdkWorkspaceSnapshotData>,
    bound_owner: Option<crate::OmenaWorkspaceSnapshotPublisherV0>,
    engine: OmenaWorkspaceEngineV0,
}

impl Clone for OmenaSdkWorkspaceV0 {
    fn clone(&self) -> Self {
        Self {
            snapshot: Arc::clone(&self.snapshot),
            bound_owner: None,
            engine: self.engine.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct OmenaSdkWorkspaceSnapshotData {
    snapshot_nonce: u64,
    workspace_root: String,
    style_sources: BTreeMap<String, String>,
    host: Option<Arc<HostResolutions>>,
    load_roots: OnceLock<Vec<String>>,
    resident_sources: OnceLock<Arc<[OmenaQueryStyleSourceInputV0]>>,
    file_hashes: BTreeMap<String, u64>,
    cancellation: WorkspaceEngineCancellationTokenV0,
    definitions: OnceLock<Arc<[crate::OmenaQueryStyleSelectorDefinitionV0]>>,
    semantic: OnceLock<Arc<ResidentSemanticView>>,

    style_resolution_inputs: OmenaQueryStyleResolutionInputsV0,
    revision: IncrementalRevisionV0,
    bound_snapshot: Option<Arc<BoundWorkspaceSnapshot>>,
}

// Graph indices address this exact reference array. Neither may be
// rebound using only the styles' content hashes or a linear revision.
#[derive(Debug)]
struct ResidentSemanticView {
    graph: omena_semantic::SemanticGraphV0,
    limits: crate::OmenaQuerySelectorRenameLimitsV0,
    references: Vec<crate::OmenaQuerySourceSelectorReferenceEditTargetV0>,
}

impl OmenaSdkWorkspaceSnapshotData {
    fn new(
        workspace_root: String,
        style_sources: BTreeMap<String, String>,
        style_resolution_inputs: OmenaQueryStyleResolutionInputsV0,
        revision: IncrementalRevisionV0,
        bound_snapshot: Option<Arc<BoundWorkspaceSnapshot>>,
    ) -> Self {
        let file_hashes = compute_snapshot_file_hashes(&style_sources);
        Self {
            snapshot_nonce: next_snapshot_nonce(),
            workspace_root,
            style_sources,
            file_hashes,
            host: None,
            load_roots: OnceLock::new(),
            resident_sources: OnceLock::new(),
            cancellation: WorkspaceEngineCancellationTokenV0::new(),
            definitions: OnceLock::new(),
            semantic: OnceLock::new(),
            style_resolution_inputs,
            revision,
            bound_snapshot,
        }
    }
}

#[derive(Debug, Clone)]
struct BoundWorkspaceSnapshot {
    binding: crate::OmenaWorkspaceSnapshotBindingV0,
    reader: crate::OmenaWorkspaceSnapshotReaderV0,
    imported_utility: Option<Arc<crate::OmenaQueryUtilityClassIntelligenceReportV0>>,
    styles: Vec<OmenaQueryStyleSourceInputV0>,
    sources: Vec<crate::OmenaQuerySourceDocumentInputV0>,
    languages: BTreeMap<String, String>,
    providers: BTreeMap<String, crate::OmenaWorkspaceSourceProviderInputsV0>,
    transfer: crate::OmenaWorkspaceSnapshotTransferV0,
    external_sifs: Vec<crate::OmenaQueryExternalSifInputV0>,
    trust_records: BTreeMap<String, crate::OmenaQueryExternalSifTrustV1>,
    resolution_edges: Vec<crate::OmenaQueryExternalSifResolutionEdgeV0>,
}

impl BoundWorkspaceSnapshot {
    fn inputs<'a>(&'a self, root: &'a str) -> crate::OmenaWorkspaceSnapshotInputsV0<'a> {
        crate::OmenaWorkspaceSnapshotInputsV0 {
            workspace_root: root,
            style_sources: &self.styles,
            source_documents: &self.sources,
            source_language_ids: &self.languages,
            source_provider_inputs: &self.providers,
            package_manifests: &self.transfer.package_manifests,
            external_sifs: &self.external_sifs,
            external_sif_trust_records: &self.trust_records,
            external_sif_resolution_edges: &self.resolution_edges,
            resolution_inputs: &self.transfer.resolution_inputs,
            settings: &self.transfer.settings,
            source_corpus_complete: self.transfer.source_corpus_complete,
        }
    }
}

impl OmenaSdkWorkspaceV0 {
    pub fn open(
        request: OmenaSdkSnapshotRequestV0,
        style_sources: impl IntoIterator<Item = OmenaQueryStyleSourceInputV0>,
    ) -> Result<Self, OmenaError> {
        Self::open_with_resolution_inputs(
            request,
            style_sources,
            OmenaQueryStyleResolutionInputsV0::default(),
        )
    }

    pub fn open_with_resolution_inputs(
        request: OmenaSdkSnapshotRequestV0,
        style_sources: impl IntoIterator<Item = OmenaQueryStyleSourceInputV0>,
        style_resolution_inputs: OmenaQueryStyleResolutionInputsV0,
    ) -> Result<Self, OmenaError> {
        Self::open_at_snapshot_with_resolution_inputs(
            request,
            style_sources,
            OmenaWorkspaceSnapshotIdV0::from_revision(IncrementalRevisionV0 { value: 1 }),
            style_resolution_inputs,
        )
    }

    pub fn open_at_snapshot(
        request: OmenaSdkSnapshotRequestV0,
        style_sources: impl IntoIterator<Item = OmenaQueryStyleSourceInputV0>,
        snapshot_id: OmenaWorkspaceSnapshotIdV0,
    ) -> Result<Self, OmenaError> {
        Self::open_at_snapshot_with_resolution_inputs(
            request,
            style_sources,
            snapshot_id,
            OmenaQueryStyleResolutionInputsV0::default(),
        )
    }

    pub fn open_at_snapshot_with_resolution_inputs(
        request: OmenaSdkSnapshotRequestV0,
        style_sources: impl IntoIterator<Item = OmenaQueryStyleSourceInputV0>,
        snapshot_id: OmenaWorkspaceSnapshotIdV0,
        style_resolution_inputs: OmenaQueryStyleResolutionInputsV0,
    ) -> Result<Self, OmenaError> {
        if request.workspace_root.trim().is_empty() {
            return Err(sdk_error(
                OmenaErrorClassV0::Input,
                "workspace root must not be empty",
                "workspace.empty-root",
                OmenaErrorRecoverabilityV0::UserAction,
            ));
        }
        let mut sources = BTreeMap::new();
        for source in style_sources {
            let style_path = normalize_style_path(source.style_path.as_str());
            if sources
                .insert(style_path.clone(), source.style_source)
                .is_some()
            {
                return Err(sdk_error(
                    OmenaErrorClassV0::Input,
                    format!("workspace contains duplicate style path {style_path:?}"),
                    "workspace.duplicate-style-path",
                    OmenaErrorRecoverabilityV0::UserAction,
                ));
            }
        }
        Ok(Self {
            snapshot: Arc::new(OmenaSdkWorkspaceSnapshotData::new(
                request.workspace_root,
                sources,
                style_resolution_inputs,
                snapshot_id.revision(),
                None,
            )),
            bound_owner: None,
            engine: OmenaWorkspaceEngineV0::default(),
        })
    }

    /// Import an explicit binding after reconstructing source facts from actual
    /// receiver-owned text. External trust claims are not a wire input: receivers
    /// independently regenerate local bridge facts through the existing trust path.
    pub fn open_imported_snapshot(
        request: OmenaSdkSnapshotRequestV0,
        styles: Vec<OmenaQueryStyleSourceInputV0>,
        transfer: crate::OmenaWorkspaceSnapshotTransferV0,
        binding: crate::OmenaWorkspaceSnapshotBindingV0,
        utility: &crate::OmenaQueryUtilityClassIntelligenceReportV0,
    ) -> Result<Self, OmenaError> {
        Self::admit_source_snapshot(request, styles, transfer, Some(binding), utility)
    }

    /// Create a local immutable owner over the explicitly supplied documents.
    /// Both local and imported inputs pass through the same provider replay.
    pub fn open_source_snapshot(
        request: OmenaSdkSnapshotRequestV0,
        styles: Vec<OmenaQueryStyleSourceInputV0>,
        transfer: crate::OmenaWorkspaceSnapshotTransferV0,
        utility: &crate::OmenaQueryUtilityClassIntelligenceReportV0,
    ) -> Result<Self, OmenaError> {
        Self::admit_source_snapshot(request, styles, transfer, None, utility)
    }

    fn admit_source_snapshot(
        request: OmenaSdkSnapshotRequestV0,
        styles: Vec<OmenaQueryStyleSourceInputV0>,
        transfer: crate::OmenaWorkspaceSnapshotTransferV0,
        imported: Option<crate::OmenaWorkspaceSnapshotBindingV0>,
        utility: &crate::OmenaQueryUtilityClassIntelligenceReportV0,
    ) -> Result<Self, OmenaError> {
        let sources = crate::reconstruct_omena_workspace_snapshot_sources_v0(
            &request.workspace_root,
            &transfer.sources,
            &styles,
            &transfer.resolution_inputs,
            utility,
        )?;
        let mut owner = crate::OmenaWorkspaceSnapshotPublisherV0::default();
        let languages = transfer
            .sources
            .iter()
            .map(|source| (source.source_path.clone(), source.language_id.clone()))
            .collect();
        let providers = transfer
            .sources
            .iter()
            .filter_map(|source| {
                source
                    .provider_inputs
                    .clone()
                    .map(|provider| (source.source_path.clone(), provider))
            })
            .collect();
        let mut styles = styles;
        styles.sort_by(|left, right| left.style_path.cmp(&right.style_path));
        let (external_sifs, trust_records, resolution_edges) = admit_snapshot_external_sifs(
            &request.workspace_root,
            &styles,
            &transfer.resolution_inputs,
        )?;
        let inputs = crate::OmenaWorkspaceSnapshotInputsV0 {
            workspace_root: &request.workspace_root,
            style_sources: &styles,
            source_documents: &sources,
            source_language_ids: &languages,
            source_provider_inputs: &providers,
            package_manifests: &transfer.package_manifests,
            external_sifs: &external_sifs,
            external_sif_trust_records: &trust_records,
            external_sif_resolution_edges: &resolution_edges,
            resolution_inputs: &transfer.resolution_inputs,
            settings: &transfer.settings,
            source_corpus_complete: transfer.source_corpus_complete,
        };
        // A caller can describe a finite set for a read-only explanation.
        // It cannot thereby mint authority over a destination or an entry build.
        let binding = match imported {
            Some(binding) => binding,
            None => crate::OmenaWorkspaceSnapshotBindingV0::new(
                &request.workspace_root,
                OmenaWorkspaceSnapshotIdV0::from_revision(IncrementalRevisionV0 { value: 1 }),
                inputs.input_commitment()?,
            ),
        };
        owner.import(&binding, inputs)?;
        let mut workspace = Self::open_owned_snapshot(
            request,
            styles,
            transfer,
            sources,
            external_sifs,
            trust_records,
            resolution_edges,
            binding,
            owner.reader(),
        )?;
        let Self {
            snapshot,
            bound_owner,
            ..
        } = &mut workspace;
        *bound_owner = Some(owner);
        let mut next_snapshot = (**snapshot).clone();
        if let Some(bound) = next_snapshot.bound_snapshot.as_deref() {
            let mut updated_bound = bound.clone();
            updated_bound.imported_utility = Some(Arc::new(utility.clone()));
            next_snapshot.bound_snapshot = Some(Arc::new(updated_bound));
        }
        *snapshot = Arc::new(next_snapshot);
        Ok(workspace)
    }

    /// Attach the existing owner's admitted input view. The publisher validates
    /// every family; this does not create or replace LSP committed/editor state.
    #[expect(
        clippy::too_many_arguments,
        reason = "The SDK admission API keeps each independently admitted input family explicit"
    )]
    pub fn open_owned_snapshot(
        request: OmenaSdkSnapshotRequestV0,
        mut styles: Vec<OmenaQueryStyleSourceInputV0>,
        transfer: crate::OmenaWorkspaceSnapshotTransferV0,
        sources: Vec<crate::OmenaQuerySourceDocumentInputV0>,
        external_sifs: Vec<crate::OmenaQueryExternalSifInputV0>,
        trust_records: BTreeMap<String, crate::OmenaQueryExternalSifTrustV1>,
        resolution_edges: Vec<crate::OmenaQueryExternalSifResolutionEdgeV0>,
        binding: crate::OmenaWorkspaceSnapshotBindingV0,
        reader: crate::OmenaWorkspaceSnapshotReaderV0,
    ) -> Result<Self, OmenaError> {
        styles.sort_by(|left, right| left.style_path.cmp(&right.style_path));
        let mut workspace = Self::open_at_snapshot_with_resolution_inputs(
            request,
            styles.clone(),
            binding.snapshot_id(),
            transfer.resolution_inputs.clone(),
        )?;
        let bound = BoundWorkspaceSnapshot {
            binding,
            reader,
            imported_utility: None,
            styles,
            sources,
            languages: transfer
                .sources
                .iter()
                .map(|source| (source.source_path.clone(), source.language_id.clone()))
                .collect(),
            providers: transfer
                .sources
                .iter()
                .filter_map(|source| {
                    source
                        .provider_inputs
                        .clone()
                        .map(|provider| (source.source_path.clone(), provider))
                })
                .collect(),
            transfer,
            external_sifs,
            trust_records,
            resolution_edges,
        };
        bound.reader.read_view(
            &bound.binding,
            bound.inputs(&workspace.snapshot.workspace_root),
        )?;
        let Self { snapshot, .. } = &mut workspace;
        Arc::make_mut(snapshot).bound_snapshot = Some(Arc::new(bound));
        Ok(workspace)
    }

    pub fn snapshot_binding(&self) -> Option<&crate::OmenaWorkspaceSnapshotBindingV0> {
        self.snapshot
            .bound_snapshot
            .as_deref()
            .map(|bound| &bound.binding)
    }

    pub fn export_snapshot(&self) -> Result<serde_json::Value, OmenaError> {
        let bound = self.snapshot.bound_snapshot.as_deref().ok_or_else(|| {
            sdk_error(
                OmenaErrorClassV0::Workspace,
                "snapshot export requires an admitted owner view",
                "workspace.snapshot-binding-required",
                OmenaErrorRecoverabilityV0::Retry,
            )
        })?;
        bound.reader.with_current_binding(&bound.binding, || serde_json::json!({
            "snapshot": self.snapshot(), "styleSources": bound.styles, "snapshotInputs": bound.transfer,
        }))
    }

    pub fn snapshot_read_view(
        &self,
    ) -> Result<crate::OmenaWorkspaceSnapshotReadViewV0<'_>, OmenaError> {
        let bound = self.snapshot.bound_snapshot.as_deref().ok_or_else(|| {
            sdk_error(
                OmenaErrorClassV0::Workspace,
                "workspace has no admitted bound snapshot",
                "workspace.snapshot-binding-required",
                OmenaErrorRecoverabilityV0::Retry,
            )
        })?;
        bound
            .reader
            .read_view(&bound.binding, bound.inputs(&self.snapshot.workspace_root))
    }

    pub fn ensure_snapshot_binding(
        &self,
        binding: &crate::OmenaWorkspaceSnapshotBindingV0,
    ) -> Result<(), OmenaError> {
        let bound = self.snapshot.bound_snapshot.as_deref().ok_or_else(|| {
            sdk_error(
                OmenaErrorClassV0::Workspace,
                "a bound request requires an imported or owner snapshot",
                "workspace.snapshot-binding-required",
                OmenaErrorRecoverabilityV0::Retry,
            )
        })?;
        bound.reader.with_current_binding(binding, || ())?;
        if &bound.binding != binding {
            return Err(sdk_error(
                OmenaErrorClassV0::Workspace,
                "request binding differs from this snapshot view",
                "workspace.snapshot-mismatch",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        Ok(())
    }

    pub fn snapshot_id(&self) -> OmenaWorkspaceSnapshotIdV0 {
        OmenaWorkspaceSnapshotIdV0::from_revision(self.snapshot.revision)
    }

    pub fn snapshot(&self) -> OmenaSdkSnapshotResponseV0 {
        OmenaSdkSnapshotResponseV0 {
            snapshot_id: self.snapshot_id(),
            partition: OmenaSdkResponsePartitionV0::Public,
            workspace_root: self.snapshot.workspace_root.clone(),
        }
    }

    pub fn resident_style_sources(&self) -> Vec<OmenaQueryStyleSourceInputV0> {
        self.resident_style_inputs().to_vec()
    }

    /// A single, path-ordered array for background jobs on this snapshot.
    pub fn resident_style_inputs(&self) -> &[OmenaQueryStyleSourceInputV0] {
        self.snapshot
            .resident_sources
            .get_or_init(|| self.style_source_inputs().into())
    }

    pub fn engine(&self) -> &OmenaWorkspaceEngineV0 {
        &self.engine
    }

    pub fn resident_cache_hit_count(&self) -> u64 {
        self.engine.cache_hits()
    }

    pub fn resident_preserved_entry_count(&self) -> u64 {
        self.engine.preserved_entry_count()
    }

    /// Share immutable document products without importing snapshot authority.
    pub fn with_engine(mut self, engine: &OmenaWorkspaceEngineV0) -> Self {
        self.engine = engine.clone();
        self
    }

    pub fn replace_style_sources(
        &mut self,
        style_sources: impl IntoIterator<Item = OmenaQueryStyleSourceInputV0>,
    ) -> Result<OmenaSdkSnapshotResponseV0, OmenaError> {
        if let Some(bound) = self.snapshot.bound_snapshot.as_deref() {
            bound.reader.with_current_binding(&bound.binding, || ())?;
        }
        let mut replacement = BTreeMap::new();
        for source in style_sources {
            let style_path = normalize_style_path(source.style_path.as_str());
            if replacement
                .insert(style_path.clone(), source.style_source)
                .is_some()
            {
                return Err(sdk_error(
                    OmenaErrorClassV0::Input,
                    format!("workspace contains duplicate style path {style_path:?}"),
                    "workspace.duplicate-style-path",
                    OmenaErrorRecoverabilityV0::UserAction,
                ));
            }
        }
        if self.host_resolutions().is_some() {
            return Err(module_inputs::invalid(
                "replace host inputs as one complete set",
            ));
        }
        if replacement != self.snapshot.style_sources {
            let next = self
                .snapshot
                .revision
                .value
                .checked_add(1)
                .ok_or_else(snapshot_revision_exhausted)?;
            if let Some(existing_bound) = self.snapshot.bound_snapshot.as_deref() {
                existing_bound
                    .reader
                    .with_current_binding(&existing_bound.binding, || ())?;
                if self.bound_owner.is_none() {
                    return Err(sdk_error(
                        OmenaErrorClassV0::Workspace,
                        "a request clone must submit mutations to its existing workspace owner",
                        "workspace.snapshot-owner-required",
                        OmenaErrorRecoverabilityV0::Retry,
                    ));
                }
                let next_styles = replacement
                    .iter()
                    .map(|(path, source)| OmenaQueryStyleSourceInputV0 {
                        style_path: path.clone(),
                        style_source: source.clone(),
                    })
                    .collect::<Vec<_>>();
                let utility = existing_bound.imported_utility.as_deref().ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Workspace,
                        "source replacement requires the owner's admitted utility inputs",
                        "workspace.snapshot-full-replacement-required",
                        OmenaErrorRecoverabilityV0::Retry,
                    )
                })?;
                // Resolve imports and provider projections against the replacement
                // styles before changing any current owner inputs or publication.
                let next_sources = crate::reconstruct_omena_workspace_snapshot_sources_v0(
                    &self.snapshot.workspace_root,
                    &existing_bound.transfer.sources,
                    &next_styles,
                    &existing_bound.transfer.resolution_inputs,
                    utility,
                )?;
                let (next_sifs, next_trust, next_edges) = admit_snapshot_external_sifs(
                    &self.snapshot.workspace_root,
                    &next_styles,
                    &existing_bound.transfer.resolution_inputs,
                )?;
                let mut next_bound = existing_bound.clone();
                let Self {
                    snapshot,
                    bound_owner,
                    ..
                } = self;
                let mut owner = bound_owner.take().ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Workspace,
                        "a request clone must submit mutations to its existing workspace owner",
                        "workspace.snapshot-owner-required",
                        OmenaErrorRecoverabilityV0::Retry,
                    )
                })?;
                let workspace_root = snapshot.workspace_root.clone();
                let resolution_inputs = snapshot.style_resolution_inputs.clone();
                let result = (|| {
                    owner.begin_mutation(&next_bound.binding)?;
                    next_bound.styles = next_styles;
                    next_bound.sources = next_sources;
                    next_bound.external_sifs = next_sifs;
                    next_bound.trust_records = next_trust;
                    next_bound.resolution_edges = next_edges;
                    next_bound.binding = owner.publish(
                        next_bound.inputs(&workspace_root),
                        OmenaWorkspaceSnapshotIdV0::from_revision(IncrementalRevisionV0 {
                            value: next,
                        }),
                    )?;
                    let next_revision = next_bound.binding.snapshot_id().revision();
                    snapshot.cancellation.cancel();
                    *snapshot = Arc::new(OmenaSdkWorkspaceSnapshotData::new(
                        workspace_root,
                        replacement,
                        resolution_inputs,
                        next_revision,
                        Some(Arc::new(next_bound)),
                    ));
                    Ok(())
                })();
                *bound_owner = Some(owner);
                result?;
            } else {
                let next_data = OmenaSdkWorkspaceSnapshotData::new(
                    self.snapshot.workspace_root.clone(),
                    replacement,
                    self.snapshot.style_resolution_inputs.clone(),
                    IncrementalRevisionV0 { value: next },
                    None,
                );
                self.snapshot = Arc::new(next_data);
            }
        }
        Ok(self.snapshot())
    }

    pub fn replace_style_resolution_inputs(
        &mut self,
        style_resolution_inputs: OmenaQueryStyleResolutionInputsV0,
    ) -> Result<OmenaSdkSnapshotResponseV0, OmenaError> {
        if self.host_resolutions().is_some() {
            return Err(module_inputs::invalid(
                "replace host inputs as one complete set",
            ));
        }
        if style_resolution_inputs != self.snapshot.style_resolution_inputs {
            if self.snapshot.bound_snapshot.is_some() {
                return Err(sdk_error(
                    OmenaErrorClassV0::Workspace,
                    "resolver mutation requires replacement of the complete admitted source-fact view",
                    "workspace.snapshot-full-replacement-required",
                    OmenaErrorRecoverabilityV0::Retry,
                ));
            }
            let next = self
                .snapshot
                .revision
                .value
                .checked_add(1)
                .ok_or_else(snapshot_revision_exhausted)?;
            self.snapshot = Arc::new(OmenaSdkWorkspaceSnapshotData::new(
                self.snapshot.workspace_root.clone(),
                self.snapshot.style_sources.clone(),
                style_resolution_inputs,
                IncrementalRevisionV0 { value: next },
                None,
            ));
        }
        Ok(self.snapshot())
    }

    fn document(&self, path: &str, source: &str) -> Arc<crate::style::ResidentStyleV0> {
        self.document_for_input(
            path,
            source,
            self.host_resolutions()
                .map_or(&[][..], |h| h.staged.as_slice()),
        )
    }

    pub(crate) fn module_root(&self) -> &str {
        &self.snapshot.workspace_root
    }

    pub fn resolution_inputs(&self) -> &OmenaQueryStyleResolutionInputsV0 {
        &self.snapshot.style_resolution_inputs
    }

    pub(crate) fn document_for_input(
        &self,
        path: &str,
        source: &str,
        staged: &[String],
    ) -> Arc<crate::style::ResidentStyleV0> {
        let dialect = crate::style::input_dialect(path, staged);
        let hash = self
            .snapshot
            .file_hashes
            .get(path)
            .filter(|_| {
                self.snapshot
                    .style_sources
                    .get(path)
                    .is_some_and(|current| current == source)
            })
            .copied()
            .unwrap_or_else(|| fnv64_source_content(source));
        self.engine
            .document(self.snapshot.snapshot_nonce, path, hash, source, dialect)
    }

    fn definitions(&self) -> &[crate::OmenaQueryStyleSelectorDefinitionV0] {
        self.snapshot.definitions.get_or_init(|| {
            self.snapshot
                .style_sources
                .iter()
                .flat_map(|(path, source)| self.document(path, source).definitions())
                .collect::<Vec<_>>()
                .into()
        })
    }

    fn semantic_view(&self) -> &ResidentSemanticView {
        self.snapshot.semantic.get_or_init(|| {
            let host = self.host_resolutions();
            let bound = self.snapshot.bound_snapshot.as_deref();
            let styles = self.resident_style_inputs();
            let documents = styles
                .iter()
                .map(|s| self.document(&s.style_path, &s.style_source))
                .collect::<Vec<_>>();
            let (graph, references, limits) = crate::style::workspace_graph_from_documents(
                self.snapshot.revision.value,
                &documents,
                styles,
                bound.map_or(&[][..], |b| b.sources.as_slice()),
                bound.map_or(self.resolution_inputs().package_manifests.as_slice(), |b| {
                    b.transfer.package_manifests.as_slice()
                }),
                self.resolution_inputs(),
                host.map(|h| &h.targets),
            );
            Arc::new(ResidentSemanticView {
                graph,
                references,
                limits,
            })
        })
    }

    pub fn execute_query(
        &self,
        request: OmenaSdkQueryRequestV0,
    ) -> Result<OmenaSdkQueryResponseV0, OmenaError> {
        self.ensure_snapshot(request.snapshot_id, "query")?;
        if self.host_resolutions().is_some()
            && !matches!(
                request.query_kind.as_str(),
                "cssModule" | "cssModuleBuild" | "semanticGraphOwnership"
            )
        {
            return Err(module_inputs::invalid(
                "host-selected inputs only support module views",
            ));
        }
        let input = query_input(request.input.as_ref())?;
        self.execute_parsed_query(request, input)
    }

    fn execute_parsed_query(
        &self,
        request: OmenaSdkQueryRequestV0,
        input: OmenaSdkStyleQueryInputV0,
    ) -> Result<OmenaSdkQueryResponseV0, OmenaError> {
        let (style_path, style_source) = self.style_source(input.style_path.as_str())?;
        let payload = match request.query_kind.as_str() {
            "cssModule" | "cssModuleBuild" => {
                if input.build.is_some() != (request.query_kind == "cssModuleBuild") {
                    return Err(sdk_error(
                        OmenaErrorClassV0::Input,
                        "a build requires an explicit cssModuleBuild request",
                        "query.invalid-module-purpose",
                        OmenaErrorRecoverabilityV0::UserAction,
                    ));
                }
                let view = input.view.ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Input,
                        "cssModule requires view",
                        "query.missing-view",
                        OmenaErrorRecoverabilityV0::UserAction,
                    )
                })?;
                let manifests = self
                    .snapshot
                    .bound_snapshot
                    .as_ref()
                    .map_or(&self.resolution_inputs().package_manifests, |b| {
                        &b.transfer.package_manifests
                    });
                let ModuleRead {
                    response,
                    selection,
                    values,
                } = self.module_projection(
                    request.snapshot_id,
                    style_path.into(),
                    manifests.clone(),
                    Some(view.clone()),
                    input.preprocessed_css_paths.clone(),
                    input.build.is_some(),
                )?;
                if let Some(build) = input.build {
                    if view!=crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostViewV0::Runtime || (self.snapshot.bound_snapshot.is_some() && build.usage_binding.is_none()){
                        return Err(sdk_error(OmenaErrorClassV0::Input,"a module build requires a host-owned runtime snapshot","query.invalid-build-scope",OmenaErrorRecoverabilityV0::UserAction));
                    }
                    let result = crate::style::build_resident_module(
                        self,
                        response,
                        &selection.sources,
                        selection.targets.as_deref(),
                        input.preprocessed_css_paths,
                        build,
                        &values,
                    )
                    .map_err(|message| {
                        sdk_error(
                            OmenaErrorClassV0::Input,
                            message,
                            "query.invalid-module-build",
                            OmenaErrorRecoverabilityV0::UserAction,
                        )
                    })?;
                    serde_json::to_value(result).map_err(serialize_error)?
                } else {
                    serde_json::to_value(response).map_err(serialize_error)?
                }
            }
            "styleSummary" => {
                serde_json::to_value(self.document(style_path, style_source).summary())
                    .map_err(serialize_error)?
            }
            "hoverCandidates" => {
                serde_json::to_value(self.document(style_path, style_source).hover())
                    .map_err(serialize_error)?
            }
            "semanticGraphOwnership" => {
                let target_symbol = input.target_symbol.as_deref().ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Input,
                        "semanticGraphOwnership requires className",
                        "query.missing-class-name",
                        OmenaErrorRecoverabilityV0::UserAction,
                    )
                })?;
                let graph = &self.semantic_view().graph;
                let module_id = graph.module_for_path(style_path).ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Input,
                        "Unregistered or ambiguous module in semantic graph",
                        "query.invalid-module-identity",
                        OmenaErrorRecoverabilityV0::UserAction,
                    )
                })?;
                let ownership = graph.explain_class_tree_shake_ownership(module_id, target_symbol);
                serde_json::to_value(ownership).map_err(serialize_error)?
            }
            "renamePlan" => {
                let target_symbol = input.target_symbol.as_deref().ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Input,
                        "renamePlan requires className",
                        "query.missing-class-name",
                        OmenaErrorRecoverabilityV0::UserAction,
                    )
                })?;
                let new_name = input.new_name.as_deref().ok_or_else(|| {
                    sdk_error(
                        OmenaErrorClassV0::Input,
                        "renamePlan requires newName",
                        "query.missing-new-name",
                        OmenaErrorRecoverabilityV0::UserAction,
                    )
                })?;
                let view = self.semantic_view();
                let plan = crate::style::select_rename_plan_from_semantic_graph(
                    &view.graph,
                    target_symbol,
                    new_name,
                    Some(style_path),
                    self.definitions(),
                    &view.references,
                    &view.limits,
                );
                serde_json::to_value(plan).map_err(serialize_error)?
            }
            _ => {
                return Err(sdk_error(
                    OmenaErrorClassV0::Unsupported,
                    format!("unsupported SDK query kind {:?}", request.query_kind),
                    "query.unsupported-kind",
                    OmenaErrorRecoverabilityV0::UserAction,
                ));
            }
        };
        self.ensure_snapshot(request.snapshot_id, "publish query")?;
        Ok(OmenaSdkQueryResponseV0 {
            snapshot_id: self.snapshot_id(),
            partition: OmenaSdkResponsePartitionV0::Public,
            payload,
        })
    }

    pub fn execute_diagnostics(
        &self,
        request: OmenaSdkDiagnosticsRequestV0,
    ) -> Result<OmenaSdkDiagnosticsResponseV0, OmenaError> {
        self.ensure_snapshot(request.snapshot_id, "diagnostics")?;
        let (style_path, style_source) = self.style_source(request.style_path.as_str())?;
        if request.style_source != style_source {
            return Err(sdk_error(
                OmenaErrorClassV0::Workspace,
                format!("diagnostics source does not match snapshot for {style_path:?}"),
                "workspace.style-source-mismatch",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        let summary = self.document(style_path, style_source).check().clone();
        let response =
            crate::sdk_diagnostics::diagnostics_from_consumer_check(summary, self.snapshot_id())?;
        self.ensure_snapshot(request.snapshot_id, "publish diagnostics")?;
        Ok(response)
    }

    pub fn execute_consumer_check(
        &self,
        snapshot_id: OmenaWorkspaceSnapshotIdV0,
        style_path: &str,
    ) -> Result<serde_json::Value, OmenaError> {
        self.ensure_snapshot(snapshot_id, "check")?;
        let (style_path, style_source) = self.style_source(style_path)?;
        let response = serde_json::to_value(self.document(style_path, style_source).check())
            .map_err(serialize_error)?;
        self.ensure_snapshot(snapshot_id, "publish check")?;
        Ok(response)
    }

    pub fn execute_snapshot_source_diagnostics(
        &self,
        request: OmenaSdkSourceDiagnosticsRequestV0,
    ) -> Result<OmenaQuerySourceDiagnosticsForFileV0, OmenaError> {
        self.ensure_snapshot(request.snapshot_id, "source diagnostics")?;
        let bound = self.snapshot.bound_snapshot.as_deref().ok_or_else(|| {
            sdk_error(
                OmenaErrorClassV0::Workspace,
                "source snapshot diagnostics require admitted source facts",
                "workspace.snapshot-binding-required",
                OmenaErrorRecoverabilityV0::Retry,
            )
        })?;
        let document = bound
            .sources
            .iter()
            .find(|source| source.source_path == request.source_path)
            .ok_or_else(|| {
                sdk_error(
                    OmenaErrorClassV0::Workspace,
                    "source document is absent from the snapshot",
                    "workspace.source-not-found",
                    OmenaErrorRecoverabilityV0::Retry,
                )
            })?;
        let index = document.source_syntax_index.as_ref().ok_or_else(|| {
            sdk_error(
                OmenaErrorClassV0::Workspace,
                "source facts have not been admitted",
                "workspace.source-provider-admission",
                OmenaErrorRecoverabilityV0::Retry,
            )
        })?;
        let definitions = self.definitions();
        let mut response = if bound.transfer.settings.deep_analysis {
            crate::summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions(
                &document.source_path, &document.source_source, index, definitions, &bound.styles,
            )
        } else {
            crate::summarize_omena_query_source_baseline_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions(
                &document.source_path, &document.source_source, index, definitions, &bound.styles,
            )
        };
        let fallback;
        let reads = if let Some(reads) = index
            .module_reads
            .as_deref()
            .filter(|r| r.matches(&document.source_path, &document.source_source))
        {
            Some(reads)
        } else {
            let inputs = &bound.transfer.resolution_inputs;
            let view = crate::SourceStyleViewV0::frozen(
                bound.styles.iter().map(|s| s.style_path.as_str()),
                &inputs.disk_style_path_identities,
            );
            fallback = crate::analyze_source_in_view(
                &document.source_path,
                &document.source_source,
                bound
                    .languages
                    .get(&document.source_path)
                    .map(String::as_str),
                inputs,
                &view,
            )
            .0
            .syntax
            .source_syntax_index;
            fallback.module_reads.as_deref()
        };
        if let Some(reads) = reads {
            let missing = reads.unresolved_resources().cloned().collect::<Vec<_>>();
            response
                .diagnostics
                .extend(crate::summarize_omena_query_unresolved_source_resources(
                    &document.source_source,
                    &missing,
                ));
            response
                .diagnostics
                .sort_by_key(|d| (d.range.start.line, d.range.start.character, d.code));
            response.diagnostic_count = response.diagnostics.len();
        }
        self.ensure_snapshot(request.snapshot_id, "publish source diagnostics")?;
        Ok(response)
    }

    pub fn execute_source_diagnostics(
        &self,
        snapshot_id: OmenaWorkspaceSnapshotIdV0,
        source_path: &str,
        source: &str,
        package_manifests: &[OmenaQueryStylePackageManifestV0],
    ) -> Result<OmenaQuerySourceDiagnosticsForFileV0, OmenaError> {
        self.ensure_snapshot(snapshot_id, "source diagnostics")?;
        if let Some(bound) = self.snapshot.bound_snapshot.as_deref() {
            if !bound.sources.iter().any(|document| {
                document.source_path == source_path && document.source_source == source
            }) || bound.transfer.package_manifests != package_manifests
            {
                return Err(sdk_error(
                    OmenaErrorClassV0::Workspace,
                    "source diagnostics inputs differ from the bound snapshot",
                    "workspace.source-input-mismatch",
                    OmenaErrorRecoverabilityV0::Retry,
                ));
            }
            return self.execute_snapshot_source_diagnostics(OmenaSdkSourceDiagnosticsRequestV0 {
                snapshot_id,
                source_path: source_path.to_string(),
            });
        }
        let style_sources = self.resident_style_inputs();
        Ok(
            summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
                source_path,
                source,
                style_sources,
                package_manifests,
                &self.snapshot.style_resolution_inputs,
            ),
        )
    }

    pub fn execute_bundler_resolve(
        &self,
        snapshot_id: OmenaWorkspaceSnapshotIdV0,
        style_path: String,
        package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    ) -> Result<OmenaBundlerHostResolveModuleResponseV0, OmenaError> {
        self.module_projection(
            snapshot_id,
            style_path,
            package_manifests,
            None,
            None,
            false,
        )
        .map(|read| read.response)
    }

    fn module_projection(
        &self,
        snapshot_id: OmenaWorkspaceSnapshotIdV0,
        style_path: String,
        package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
        view: Option<crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostViewV0>,
        preprocessed_css_paths: Option<Vec<String>>,
        paired: bool,
    ) -> Result<ModuleRead<'_>, OmenaError> {
        self.ensure_snapshot(snapshot_id, "bundler resolve")?;
        if let Some(host) = self.host_resolutions()
            && (style_path != host.entry
                || preprocessed_css_paths.as_deref().unwrap_or_default() != host.staged
                || package_manifests != self.resolution_inputs().package_manifests
                || view.is_none())
        {
            return Err(module_inputs::invalid(
                "request does not match the selected module snapshot",
            ));
        }
        if self.snapshot.bound_snapshot.is_some()
            && preprocessed_css_paths
                .as_ref()
                .is_some_and(|paths| !paths.is_empty())
        {
            return Err(sdk_error(
                OmenaErrorClassV0::Input,
                "bound workspace inputs do not attest preprocessing",
                "workspace.unattested-stage",
                OmenaErrorRecoverabilityV0::UserAction,
            ));
        }
        if self
            .snapshot
            .bound_snapshot
            .as_deref()
            .is_some_and(|bound| bound.transfer.package_manifests != package_manifests)
        {
            return Err(sdk_error(
                OmenaErrorClassV0::Workspace,
                "bundler manifests differ from the bound snapshot",
                "workspace.manifest-input-mismatch",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        let mut selection = self.module_selection(
            &style_path,
            view.as_ref(),
            preprocessed_css_paths.as_deref().unwrap_or_default(),
            &package_manifests,
        );
        let mut values = crate::style::ModuleValues::default();
        let preprocessed_css_paths = preprocessed_css_paths.map(|mut inputs| {
            if selection.sources.len() < self.snapshot.style_sources.len() {
                inputs.retain(|p| selection.sources.iter().any(|s| &s.style_path == p));
            }
            inputs
        });
        let request = OmenaBundlerHostProjectModuleRequestV0 {
            preprocessed_css_paths,
            view,
            snapshot_id: self.snapshot_id(),
            workspace_root: self.snapshot.workspace_root.clone(),
            style_path,
            style_sources: std::mem::take(&mut selection.sources),
            package_manifests,
        };
        let response = crate::bundler_host::project_with_workspace(
            &request,
            Some(self),
            selection.targets.as_deref(),
            paired.then_some(&mut values),
        );
        selection.sources = request.style_sources;
        self.ensure_snapshot(snapshot_id, "publish module")?;
        Ok(ModuleRead {
            response,
            selection,
            values,
        })
    }

    pub fn execute_build(
        &self,
        mut request: OmenaSdkBuildRequestV0,
    ) -> Result<OmenaSdkBuildResponseV0, OmenaError> {
        self.ensure_snapshot(request.snapshot_id, "build")?;
        let (style_path, style_source) = self.style_source(request.style_path.as_str())?;
        if request.style_source != style_source {
            return Err(sdk_error(
                OmenaErrorClassV0::Workspace,
                format!("build source does not match snapshot for {style_path:?}"),
                "workspace.style-source-mismatch",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        request.style_path = style_path.to_string();
        let build_options = OmenaQueryConsumerBuildOptionsV0 {
            verification_profile: match request.verification_profile {
                Some(OmenaSdkBuildVerificationProfileV0::Strict) => {
                    OmenaQueryBuildVerificationProfileV0::Strict
                }
                Some(OmenaSdkBuildVerificationProfileV0::Descriptive) | None => {
                    OmenaQueryBuildVerificationProfileV0::Descriptive
                }
            },
            ..OmenaQueryConsumerBuildOptionsV0::default()
        };
        let supplied = request
            .context
            .take()
            .unwrap_or_default()
            .without_usage_authority();
        let context = &supplied;
        let mut summary = execute_omena_query_consumer_build_style_source_with_context_and_options(
            style_path,
            style_source,
            request.pass_ids.as_slice(),
            context,
            &build_options,
        );
        attach_omena_query_consumer_build_source_map_v3(&mut summary, style_source);
        let verification = sdk_build_verification_summary(&summary.execution.strict_policy);
        self.ensure_snapshot(request.snapshot_id, "publish build")?;
        Ok(OmenaSdkBuildResponseV0 {
            snapshot_id: self.snapshot_id(),
            partition: OmenaSdkResponsePartitionV0::Public,
            verification,
            summary: serde_json::to_value(summary).map_err(serialize_error)?,
        })
    }

    pub fn execute_explain(
        &self,
        request: OmenaSdkExplainRequestV0,
    ) -> Result<OmenaSdkExplainResponseV0, OmenaError> {
        self.ensure_snapshot(request.snapshot_id, "explain")?;
        let (style_path, style_source) = self.style_source(request.style_path.as_str())?;
        let position = parser_position(request.position.line, request.position.character)?;
        let empty_input = EngineInputV2 {
            workspace: None,
            version: "2".to_string(),
            sources: Vec::new(),
            styles: Vec::new(),
            type_facts: Vec::new(),
        };
        let report = match read_omena_query_cascade_at_position(
            style_path,
            style_source,
            &empty_input,
            position,
        ) {
            Some(cascade) => {
                explain_omena_query(OmenaQueryExplainInputV0::Cascade { result: &cascade })
            }
            None => {
                let candidate_count = self
                    .document(style_path, style_source)
                    .hover()
                    .candidates
                    .len();
                explain_omena_query(OmenaQueryExplainInputV0::HoverTrace {
                    document_uri: style_path,
                    position: Some(position),
                    reason_code: "style-position",
                    matched: candidate_count > 0,
                    candidate_count,
                    definition_count: 0,
                })
            }
        };
        let source_identity = serde_json::json!({
            "originalSource": style_path,
            "line": position.line,
            "character": position.character,
        });
        let mut report = serde_json::json!({
            "explanation":report,"sourceIdentity":source_identity,
        });
        if let Some(binding) = self.snapshot_binding()
            && let Some(key) = self.class_binding_at(style_path, position)
        {
            report["classUsage"] = serde_json::to_value(crate::style::explain_class_usage(
                self,
                style_path,
                &key,
                Some(binding),
            ))
            .map_err(serialize_error)?;
        }
        self.ensure_snapshot(request.snapshot_id, "publish explain")?;
        Ok(OmenaSdkExplainResponseV0 {
            snapshot_id: self.snapshot_id(),
            partition: OmenaSdkResponsePartitionV0::Public,
            report,
        })
    }

    fn ensure_snapshot(
        &self,
        requested: OmenaWorkspaceSnapshotIdV0,
        operation: &str,
    ) -> Result<(), OmenaError> {
        if let Some(bound) = self.snapshot.bound_snapshot.as_deref() {
            bound.reader.with_current_binding(&bound.binding, || ())?;
        }
        if self.host_resolutions().is_some()
            && !matches!(
                operation,
                "query" | "publish query" | "bundler resolve" | "publish module"
            )
        {
            return Err(module_inputs::invalid(
                "host-selected inputs only support module views",
            ));
        }
        if requested == self.snapshot_id() {
            return self.snapshot.cancellation.check_cancelled();
        }
        Err(sdk_error(
            OmenaErrorClassV0::Workspace,
            format!("{operation} request does not match the current workspace snapshot"),
            "workspace.snapshot-mismatch",
            OmenaErrorRecoverabilityV0::Retry,
        ))
    }

    fn style_source(&self, style_path: &str) -> Result<(&str, &str), OmenaError> {
        let style_path = normalize_style_path(style_path);
        self.snapshot
            .style_sources
            .get_key_value(style_path.as_str())
            .map(|(path, source)| (path.as_str(), source.as_str()))
            .ok_or_else(|| {
                sdk_error(
                    OmenaErrorClassV0::Resolution,
                    format!("style path {style_path:?} is not present in the workspace snapshot"),
                    "workspace.style-path-not-found",
                    OmenaErrorRecoverabilityV0::UserAction,
                )
            })
    }

    fn style_source_inputs(&self) -> Vec<OmenaQueryStyleSourceInputV0> {
        self.snapshot
            .style_sources
            .iter()
            .map(|(style_path, style_source)| OmenaQueryStyleSourceInputV0 {
                style_path: style_path.clone(),
                style_source: style_source.clone(),
            })
            .collect()
    }
}

fn sdk_build_verification_summary(
    summary: &OmenaQueryTransformStrictPolicySummaryV0,
) -> OmenaSdkBuildVerificationSummaryV0 {
    OmenaSdkBuildVerificationSummaryV0 {
        profile_id: summary.profile_id.clone(),
        refused_count: summary.refused_count as u64,
        rolled_back_count: summary.rolled_back_count as u64,
        refusal_reasons: summary
            .refusal_reasons
            .iter()
            .map(sdk_build_verification_event)
            .collect(),
        rollback_reasons: summary
            .rollback_reasons
            .iter()
            .map(sdk_build_verification_event)
            .collect(),
    }
}

fn sdk_build_verification_event(
    event: &OmenaQueryTransformStrictPolicyEventV0,
) -> OmenaSdkBuildVerificationEventV0 {
    OmenaSdkBuildVerificationEventV0 {
        pass_id: event.pass_id.clone(),
        reasons: event
            .reasons
            .iter()
            .map(sdk_build_verification_reason)
            .collect(),
    }
}

fn sdk_build_verification_reason(
    reason: &OmenaQueryTransformStrictPolicyReasonV0,
) -> OmenaSdkBuildVerificationReasonV0 {
    match reason {
        OmenaQueryTransformStrictPolicyReasonV0::RequiredAxisUnavailable { .. } => {
            OmenaSdkBuildVerificationReasonV0::RequiredAxisUnavailable
        }
        OmenaQueryTransformStrictPolicyReasonV0::CascadeEnvironmentUnavailable => {
            OmenaSdkBuildVerificationReasonV0::CascadeEnvironmentUnavailable
        }
        OmenaQueryTransformStrictPolicyReasonV0::WinnerChanged { .. } => {
            OmenaSdkBuildVerificationReasonV0::WinnerChanged
        }
        OmenaQueryTransformStrictPolicyReasonV0::ObservationUnavailable { .. } => {
            OmenaSdkBuildVerificationReasonV0::ObservationUnavailable
        }
        OmenaQueryTransformStrictPolicyReasonV0::UnknownPass => {
            OmenaSdkBuildVerificationReasonV0::UnknownPass
        }
        OmenaQueryTransformStrictPolicyReasonV0::ClosedWorldEvidenceUnavailable => {
            OmenaSdkBuildVerificationReasonV0::ClosedWorldEvidenceUnavailable
        }
        OmenaQueryTransformStrictPolicyReasonV0::DecisionCoverageIncomplete => {
            OmenaSdkBuildVerificationReasonV0::DecisionCoverageIncomplete
        }
        OmenaQueryTransformStrictPolicyReasonV0::ClosedWorldEvidenceIncomplete { .. }
        | OmenaQueryTransformStrictPolicyReasonV0::LivenessNotClosed { .. }
        | OmenaQueryTransformStrictPolicyReasonV0::EvidenceUnavailable
        | OmenaQueryTransformStrictPolicyReasonV0::OwnershipNotSeparable { .. } => {
            // Admission-tier events are serialized through closedWorldAdmission,
            // never through the strict-policy SDK summary.
            OmenaSdkBuildVerificationReasonV0::ClosedWorldEvidenceUnavailable
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmenaSdkStyleQueryInputV0 {
    build: Option<crate::sdk_workflow_contract_idl_generated::OmenaSdkModuleBuildInputV0>,
    view: Option<crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostViewV0>,
    preprocessed_css_paths: Option<Vec<String>>,
    style_path: String,
    #[serde(default, rename = "className")]
    target_symbol: Option<String>,
    #[serde(default)]
    new_name: Option<String>,
}

fn query_input(input: Option<&serde_json::Value>) -> Result<OmenaSdkStyleQueryInputV0, OmenaError> {
    serde_json::from_value(input.cloned().unwrap_or(serde_json::Value::Null)).map_err(|error| {
        sdk_error(
            OmenaErrorClassV0::Input,
            format!("SDK query input is invalid: {error}"),
            "query.invalid-input",
            OmenaErrorRecoverabilityV0::UserAction,
        )
    })
}

fn parser_position(line: i32, character: i32) -> Result<ParserPositionV0, OmenaError> {
    let line = usize::try_from(line).map_err(|_| {
        sdk_error(
            OmenaErrorClassV0::Input,
            "explain line must be non-negative",
            "explain.invalid-position",
            OmenaErrorRecoverabilityV0::UserAction,
        )
    })?;
    let character = usize::try_from(character).map_err(|_| {
        sdk_error(
            OmenaErrorClassV0::Input,
            "explain character must be non-negative",
            "explain.invalid-position",
            OmenaErrorRecoverabilityV0::UserAction,
        )
    })?;
    Ok(ParserPositionV0 { line, character })
}

fn normalize_style_path(style_path: &str) -> String {
    if style_path.trim().is_empty() {
        "style.css".to_string()
    } else {
        style_path.to_string()
    }
}

fn serialize_error(error: serde_json::Error) -> OmenaError {
    sdk_error(
        OmenaErrorClassV0::Internal,
        format!("failed to serialize SDK workflow response: {error}"),
        "sdk.response-serialization",
        OmenaErrorRecoverabilityV0::Retry,
    )
}

fn sdk_error(
    class: OmenaErrorClassV0,
    message: impl Into<String>,
    code: &str,
    recoverability: OmenaErrorRecoverabilityV0,
) -> OmenaError {
    OmenaError::new(
        class,
        message,
        OmenaErrorContextV0 {
            code: code.to_string(),
            severity: OmenaErrorSeverityV0::Error,
            recoverability,
            evidence: Vec::new(),
        },
    )
}

type SnapshotExternalSifAdmission = (
    Vec<crate::OmenaQueryExternalSifInputV0>,
    BTreeMap<String, crate::OmenaQueryExternalSifTrustV1>,
    Vec<crate::OmenaQueryExternalSifResolutionEdgeV0>,
);

fn admit_snapshot_external_sifs(
    workspace_root: &str,
    styles: &[OmenaQueryStyleSourceInputV0],
    resolution: &OmenaQueryStyleResolutionInputsV0,
) -> Result<SnapshotExternalSifAdmission, OmenaError> {
    // Independently admit each document's resolved targets, as the LSP owner
    // does. Another document's equal raw alias cannot suppress this admission.
    // The bridge reads actual sources and supplies trust on import/mutation;
    // transported lock/trust assertions never enter this path.
    let storage = crate::OmenaQueryExternalSifStorageV0::for_process_workspace_root(workspace_root);
    let mut external_sifs = Vec::new();
    let mut trust_records = BTreeMap::new();
    let mut resolution_edges = Vec::new();
    for style in styles {
        let admitted = match storage.as_ref() {
            Some(storage) => crate::resolve_omena_query_bridge_external_sifs_for_style_sources_with_cache_storage_and_trust(
                std::slice::from_ref(style), &[], resolution, storage,
            ),
            None => crate::resolve_omena_query_bridge_external_sifs_for_style_sources_with_trust(
                std::slice::from_ref(style), &[], resolution,
            ),
        };
        resolution_edges.extend(admitted.resolution_edges);
        external_sifs.extend(admitted.resolution.external_sifs);
        trust_records.extend(
            admitted
                .trust_records
                .into_iter()
                .map(|record| (record.canonical_url.clone(), record)),
        );
    }
    crate::select_omena_workspace_snapshot_external_sifs_v0(
        styles,
        resolution,
        &external_sifs,
        &trust_records,
        &resolution_edges,
    )
}

fn snapshot_revision_exhausted() -> OmenaError {
    sdk_error(
        OmenaErrorClassV0::Workspace,
        "workspace snapshot revision space is exhausted",
        "workspace.snapshot-revision-exhausted",
        OmenaErrorRecoverabilityV0::Retry,
    )
}

#[cfg(test)]
mod tests;
