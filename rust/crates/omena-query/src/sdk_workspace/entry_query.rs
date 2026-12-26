//! A private, immutable consumer view of one already selected CSS input.
//! The caller supplies comparison bytes, never reachable names or a binding.
//! There is no mutation of the planning workspace and no transferable writer.
use super::*;
use crate::{
    OmenaBundlerHostEntryQueryV0, OmenaQuerySourceDocumentInputV0,
    OmenaWorkspaceSnapshotPublisherV0, OmenaWorkspaceSnapshotSourceV0,
    OmenaWorkspaceSnapshotTransferV0,
};
use std::{fs, io::Read, path::Path};

fn matching_file(root: &Path, name: &str, expected: &str) -> bool {
    let path = Path::new(name);
    if !path.is_absolute()
        || !path.starts_with(root)
        || fs::canonicalize(path).ok().as_deref() != Some(path)
        || !path.is_file()
    {
        return false;
    }
    // A denial is always a loss of precision, never permission to fall
    // back to the caller's source. Bound the read even for a growing file.
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(expected.len() as u64 + 1).read_to_end(&mut bytes))
        .is_ok()
        && bytes == expected.as_bytes()
}

impl OmenaSdkWorkspaceV0 {
    /// Only the native host can compare the real, current files. The result
    /// belongs to this entry's closed program, never to the whole project.
    pub fn execute_entry_query(
        &self,
        input: OmenaBundlerHostEntryQueryV0,
    ) -> Result<OmenaSdkQueryResponseV0, OmenaError> {
        let OmenaBundlerHostEntryQueryV0 { entry, request } = input;
        self.ensure_snapshot(request.snapshot_id, "query")?;
        let mut parsed = query_input(request.input.as_ref())?;
        let Some(build) = parsed.build.as_mut() else {
            return Err(module_inputs::invalid("expected an entry module build"));
        };
        if request.query_kind != "cssModuleBuild"
            || build.usage_binding.is_some()
            || self.snapshot.bound_snapshot.is_some()
        {
            return Err(module_inputs::invalid(
                "entry builds own their usage binding",
            ));
        }
        let Some(host) = self.host_resolutions() else {
            return self.execute_parsed_query(request, parsed);
        };
        let root = Path::new(self.module_root());
        let (style, css) = self.style_source(&parsed.style_path)?;
        let path = Path::new(&entry.source_path);
        // Only this family has a complete resolver proof: one physical
        // sibling, direct relative imports, exact bytes and no other inputs.
        // checked_usage verifies every actual request against this sibling.
        if !host.is_isolated_client(style)
            || !self.has_single_style_source()
            || self.resolution_inputs() != &Default::default()
            || build.context.as_ref().and_then(|v| v.closed_style_world) != Some(true)
            || build.linked
            || build.target_query.is_some()
            || !style.ends_with(".module.css")
            || !matches!(
                path.extension().and_then(|x| x.to_str()),
                Some("js" | "mjs")
            )
            || path.parent() != Path::new(style).parent()
            || fs::canonicalize(root).ok().as_deref() != Some(root)
            || !matching_file(root, &entry.source_path, &entry.source)
            || !matching_file(root, style, css)
        {
            return self.execute_parsed_query(request, parsed);
        }

        let languages = BTreeMap::from([(entry.source_path.clone(), "javascript".to_owned())]);
        let sources = vec![OmenaQuerySourceDocumentInputV0 {
            source_path: entry.source_path.clone(),
            source_source: entry.source.clone(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        }];
        let transfer = OmenaWorkspaceSnapshotTransferV0 {
            sources: vec![OmenaWorkspaceSnapshotSourceV0 {
                source_path: entry.source_path,
                source_source: entry.source,
                language_id: "javascript".into(),
                provider_inputs: None,
            }],
            package_manifests: vec![],
            resolution_inputs: Default::default(),
            settings: crate::OmenaWorkspaceSnapshotSettingsV0 {
                config_content_digest: Some(host.scope_digest()?),
                ..Default::default()
            },
            source_corpus_complete: true,
        };
        let mut owner = OmenaWorkspaceSnapshotPublisherV0::default();
        let styles = self.style_source_inputs();
        let binding = owner.publish(
            crate::OmenaWorkspaceSnapshotInputsV0 {
                workspace_root: self.module_root(),
                style_sources: &styles,
                source_documents: &sources,
                source_language_ids: &languages,
                source_provider_inputs: &BTreeMap::new(),
                package_manifests: &[],
                external_sifs: &[],
                external_sif_trust_records: &BTreeMap::new(),
                external_sif_resolution_edges: &[],
                resolution_inputs: &transfer.resolution_inputs,
                settings: &transfer.settings,
                source_corpus_complete: true,
            },
            request.snapshot_id,
        )?;
        let mut view = Self::open_owned_snapshot(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: self.module_root().into(),
            },
            styles,
            transfer,
            sources,
            vec![],
            BTreeMap::new(),
            vec![],
            binding.clone(),
            owner.reader(),
        )?;
        view.resident_memo = Arc::clone(&self.resident_memo);
        let selected = Arc::make_mut(&mut view.snapshot);
        selected.host.clone_from(&self.snapshot.host);
        selected.cancellation = self.snapshot.cancellation.clone();
        build.usage_binding = Some(binding);
        let result = view.execute_parsed_query(request, parsed);
        owner.invalidate_before_owner_mutation();
        result
    }
}
