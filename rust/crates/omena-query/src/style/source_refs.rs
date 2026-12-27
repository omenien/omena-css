use omena_resolver::file_uri::percent_decode_uri_path;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use omena_syntax::ident::PropertyNameV0;

use super::dynamic_classname::{
    OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH,
    harvest_omena_query_dynamic_classname_m_tier_diagnostics,
};
use super::*;

pub enum OmenaWorkspaceMonikerInput<'a> {
    CssModuleSelector {
        target_style_uri: Option<&'a str>,
        selector_name: &'a str,
    },
    CssCustomProperty {
        workspace_folder_uri: Option<&'a str>,
        name: &'a str,
    },
    SassSymbol {
        definition_uri: &'a str,
        family: &'a str,
        name: &'a str,
    },
    SassUnresolvedSymbol {
        workspace_folder_uri: Option<&'a str>,
        family: &'a str,
        namespace: Option<&'a str>,
        name: &'a str,
    },
}

pub fn omena_workspace_moniker(input: OmenaWorkspaceMonikerInput<'_>) -> String {
    match input {
        OmenaWorkspaceMonikerInput::CssModuleSelector {
            target_style_uri,
            selector_name,
        } => {
            let target = target_style_uri.unwrap_or("*");
            format!("css-module-selector:{target}#.{selector_name}")
        }
        OmenaWorkspaceMonikerInput::CssCustomProperty {
            workspace_folder_uri,
            name,
        } => {
            let scope = workspace_folder_uri.unwrap_or("global");
            let property_key = PropertyNameV0::canonical_custom_key(name);
            format!("css-custom-property:{scope}#{}", property_key.as_str())
        }
        OmenaWorkspaceMonikerInput::SassSymbol {
            definition_uri,
            family,
            name,
        } => format!(
            "sass-symbol:{definition_uri}#{family}:{}",
            omena_semantic::fold_sass_symbol_name(name)
        ),
        OmenaWorkspaceMonikerInput::SassUnresolvedSymbol {
            workspace_folder_uri,
            family,
            namespace,
            name,
        } => {
            let scope = workspace_folder_uri.unwrap_or("global");
            let namespace = namespace.unwrap_or("*");
            let member = omena_semantic::fold_sass_symbol_name(name);
            format!("sass-symbol-unresolved:{scope}#{family}:{namespace}:{member}")
        }
    }
}

pub fn summarize_omena_query_refs_for_class(
    selector_name: &str,
    target_style_uri: Option<&str>,
    include_declaration: bool,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    references: &[OmenaQuerySourceSelectorReferenceCandidateV0],
) -> OmenaQueryRefsForClassV0 {
    let mut locations = Vec::new();

    if include_declaration {
        locations.extend(
            definitions
                .iter()
                .filter(|definition| class_names_match(definition.name.as_str(), selector_name))
                .filter(|definition| {
                    target_style_uri.is_none_or(|target_uri| {
                        file_uri_equivalent(target_uri, definition.uri.as_str())
                    })
                })
                .map(|definition| OmenaQueryReferenceLocationV0 {
                    uri: definition.uri.clone(),
                    range: definition.range,
                    name: definition.name.clone(),
                    role: "definition",
                    source: "omenaQueryStyleSelectorDefinitions",
                }),
        );
    }

    for reference in references {
        let reference_candidate = OmenaQuerySourceSelectorCandidateV0 {
            kind: reference.kind,
            name: reference.name.clone(),
            range: reference.range,
            source: reference.source,
            target_style_uri: reference.target_style_uri.clone(),
        };
        if !source_selector_candidate_matches_target_uri(&reference_candidate, target_style_uri) {
            continue;
        }
        let selector_names = resolve_omena_query_source_candidate_selector_names(
            &reference_candidate,
            definitions,
            target_style_uri,
        );
        if selector_names
            .iter()
            .any(|name| class_names_match(name.as_str(), selector_name))
        {
            locations.push(OmenaQueryReferenceLocationV0 {
                uri: reference.uri.clone(),
                range: reference.range,
                name: selector_name.to_string(),
                role: "reference",
                source: "omenaQuerySourceSelectorReferences",
            });
        }
    }

    locations.sort_by_key(|location| {
        (
            reference_location_role_rank(location.role),
            location.uri.clone(),
            location.range.start.line,
            location.range.start.character,
        )
    });
    locations.dedup_by(|left, right| left.uri == right.uri && left.range == right.range);

    OmenaQueryRefsForClassV0 {
        schema_version: "0",
        product: "omena-query.refs-for-class",
        selector_name: selector_name.to_string(),
        target_style_uri: target_style_uri.map(ToString::to_string),
        include_declaration,
        location_count: locations.len(),
        locations,
        ready_surfaces: vec!["refsForClass", "workspaceWideSelectorReferences"],
    }
}

pub fn summarize_omena_query_rename_plan(
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    references: &[OmenaQuerySourceSelectorReferenceEditTargetV0],
) -> OmenaQueryRenamePlanV0 {
    let edits = resolve_omena_query_selector_rename_edits(
        selector_name,
        new_name,
        target_style_uri,
        definitions,
        references,
    );
    OmenaQueryRenamePlanV0 {
        schema_version: "0",
        product: "omena-query.rename-plan",
        selector_name: selector_name.to_string(),
        new_name: new_name.to_string(),
        target_style_uri: target_style_uri.map(ToString::to_string),
        edit_count: edits.len(),
        edits,
        ready_surfaces: vec!["renamePlan", "workspaceWideSelectorRename"],
    }
}

/// Negative edit constraints from the source index. An unknown table read
/// cannot be expanded to a list of exact references. A prefix may even
/// match a key that does not exist yet. Keep both outside navigation and
/// apply them to the old and proposed public names at the same revision.
#[derive(Debug, Default)]
pub struct OmenaQuerySelectorRenameLimitsV0 {
    // Empty sites still constrain rename (e.g. an unknown table read).
    // Navigation-only callers do not need to allocate ranges.
    prefixes: BTreeMap<Option<String>, BTreeMap<String, Vec<OmenaQueryReferenceLocationV0>>>,
}

impl OmenaQuerySelectorRenameLimitsV0 {
    pub fn observe(&mut self, index: &OmenaQuerySourceSyntaxIndexV0, text: &str) {
        self.observe_source(index, text, None);
    }

    fn observe_source(
        &mut self,
        index: &OmenaQuerySourceSyntaxIndexV0,
        text: &str,
        source: Option<(&str, &OmenaLineIndexV0)>,
    ) {
        for access in &index.module_accesses {
            if access.namespace != crate::OmenaQuerySourceModuleNamespaceV0::Value
                && access.name.is_none()
            {
                self.prefixes
                    .entry(Some(access.target_style_uri.clone()))
                    .or_default()
                    .entry(String::new())
                    .or_default();
            }
        }
        for reference in &index.selector_references {
            if reference.match_kind != crate::OmenaQuerySourceSelectorReferenceMatchKindV0::Prefix {
                continue;
            }
            let prefix = reference
                .selector_name
                .as_deref()
                .or_else(|| text.get(reference.byte_span.start..reference.byte_span.end))
                .unwrap_or_default();
            let key = ClassNameV0::new(prefix).decoded().to_owned();
            let sites = self
                .prefixes
                .entry(reference.target_style_uri.clone())
                .or_default()
                .entry(key)
                .or_default();
            if let Some((path, lines)) = source
                && !prefix.is_empty()
                && text
                    .get(reference.byte_span.start..reference.byte_span.end)
                    .is_some()
            {
                sites.push(OmenaQueryReferenceLocationV0 {
                    uri: path.to_owned(),
                    name: prefix.to_owned(),
                    range: parser_range_for_byte_span_with_line_index(
                        text,
                        lines,
                        reference.byte_span,
                    ),
                    role: "reference",
                    source: "sourceSelectorPrefixReference",
                });
            }
        }
    }

    /// The editor can compare canonical file IDs. A batch query compares
    /// its own resolved paths. An unscoped prefix may match any owner.
    pub fn blocks(
        &self,
        name: &str,
        replacement: &str,
        mut applies: impl FnMut(&str) -> bool,
    ) -> bool {
        if self.prefixes.is_empty() {
            return false;
        }
        let old = ClassNameV0::new(name.trim_start_matches('.'));
        let new = ClassNameV0::new(replacement.trim_start_matches('.'));
        self.matching(old.decoded(), new.decoded(), &mut applies)
            .next()
            .is_some()
    }

    fn matching<'a>(
        &'a self,
        old: &'a str,
        new: &'a str,
        mut applies: impl FnMut(&str) -> bool + 'a,
    ) -> impl Iterator<Item = &'a Vec<OmenaQueryReferenceLocationV0>> + 'a {
        self.prefixes
            .iter()
            .filter(move |(uri, _)| uri.as_deref().is_none_or(&mut applies))
            .flat_map(|(_, entries)| entries)
            .filter(move |(p, _)| old.starts_with(p.as_str()) || new.starts_with(p.as_str()))
            .map(|(_, sites)| sites)
    }
}

impl OmenaQuerySourceSelectorReferenceCandidateV0 {
    // Preserve the edit constraint before the legacy workspace surface
    // groups type observations and syntax under one serialized source.
    fn occurrence_kind(&self) -> OmenaWorkspaceOccurrenceKindV0 {
        if self.source
            != OmenaQuerySourceSelectorReferenceSurfaceV0::OmenaQuerySourceSyntaxIndex.as_str()
            || self.kind == "sourceSelectorObservation"
        {
            return OmenaWorkspaceOccurrenceKindV0::SourceModuleFlowKey;
        }
        workspace_occurrence_kind_from_source_reference_kind(self.kind)
            .unwrap_or(OmenaWorkspaceOccurrenceKindV0::SourceSelectorReference)
    }

    /// Materialize one source read for a workspace or a per-document shard.
    /// Projected keys participate in navigation but constrain the whole edit.
    pub fn selector_occurrences(
        &self,
        definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    ) -> Vec<OmenaQuerySourceSelectorOccurrenceV0> {
        let candidate = OmenaQuerySourceSelectorCandidateV0 {
            kind: self.kind,
            name: self.name.clone(),
            range: self.range,
            source: self.source,
            target_style_uri: self.target_style_uri.clone(),
        };
        resolve_omena_query_source_candidate_selector_names(
            &candidate,
            definitions,
            self.target_style_uri.as_deref(),
        )
        .into_iter()
        .map(|selector_name| OmenaQuerySourceSelectorOccurrenceV0 {
            moniker: source_selector_occurrence_moniker(
                &selector_name,
                self.target_style_uri.as_deref(),
            ),
            uri: self.uri.clone(),
            range: self.range,
            kind: self.occurrence_kind(),
            role: OmenaWorkspaceOccurrenceRoleV0::Reference,
            source: source_reference_occurrence_surface(self.projection_surface()),
            target_style_uri: self.target_style_uri.clone(),
            rename_target: self.can_rename_key(&selector_name),
            selector_name,
        })
        .collect()
    }
}

pub fn summarize_omena_query_source_selector_occurrence_index(
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    references: &[OmenaQuerySourceSelectorReferenceCandidateV0],
) -> OmenaQuerySourceSelectorOccurrenceIndexV0 {
    let mut occurrences = references
        .iter()
        .flat_map(|r| r.selector_occurrences(definitions))
        .collect::<Vec<_>>();
    occurrences.sort();
    occurrences.dedup();
    let moniker_count = occurrences
        .iter()
        .map(|occurrence| occurrence.moniker.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let workspace_index = summarize_omena_query_workspace_occurrence_index_from_source_occurrences(
        occurrences.as_slice(),
        vec![
            "workspaceOccurrenceIndex",
            "sourceSelectorOccurrenceIndex",
            "workspaceWideSelectorReferences",
            "workspaceWideSelectorRename",
        ],
    );
    OmenaQuerySourceSelectorOccurrenceIndexV0 {
        schema_version: "0",
        product: "omena-query.source-selector-occurrence-index",
        moniker_count,
        occurrence_count: occurrences.len(),
        workspace_index,
        occurrences,
        ready_surfaces: vec![
            "sourceSelectorOccurrenceIndex",
            "workspaceWideSelectorReferences",
            "workspaceWideSelectorRename",
        ],
    }
}

fn source_reference_occurrence_surface(
    surface: OmenaQuerySourceSelectorReferenceSurfaceV0,
) -> OmenaWorkspaceOccurrenceSurfaceV0 {
    match surface {
        OmenaQuerySourceSelectorReferenceSurfaceV0::OmenaQuerySourceSyntaxIndex
        | OmenaQuerySourceSelectorReferenceSurfaceV0::OmenaTsgoTypeFactProjection => {
            // The published workspace V0 groups source-side projections together.
            OmenaWorkspaceOccurrenceSurfaceV0::OmenaQuerySourceSyntaxIndex
        }
    }
}

pub fn summarize_omena_query_refs_for_class_from_occurrence_index(
    selector_name: &str,
    target_style_uri: Option<&str>,
    include_declaration: bool,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    occurrence_index: &OmenaQuerySourceSelectorOccurrenceIndexV0,
) -> OmenaQueryRefsForClassV0 {
    let mut locations = Vec::new();

    if include_declaration {
        locations.extend(
            definitions
                .iter()
                .filter(|definition| class_names_match(definition.name.as_str(), selector_name))
                .filter(|definition| {
                    target_style_uri.is_none_or(|target_uri| {
                        file_uri_equivalent(target_uri, definition.uri.as_str())
                    })
                })
                .map(|definition| OmenaQueryReferenceLocationV0 {
                    uri: definition.uri.clone(),
                    range: definition.range,
                    name: definition.name.clone(),
                    role: "definition",
                    source: "omenaQueryStyleSelectorDefinitions",
                }),
        );
    }

    locations.extend(
        source_selector_occurrences_for_query(occurrence_index, selector_name, target_style_uri)
            .into_iter()
            .map(|occurrence| OmenaQueryReferenceLocationV0 {
                uri: occurrence.uri.clone(),
                range: occurrence.range,
                name: occurrence.selector_name.clone(),
                role: occurrence.role.as_str(),
                source: "omenaQuerySourceSelectorOccurrenceIndex",
            }),
    );

    locations.sort_by_key(|location| {
        (
            reference_location_role_rank(location.role),
            location.uri.clone(),
            location.range.start.line,
            location.range.start.character,
        )
    });
    locations.dedup_by(|left, right| left.uri == right.uri && left.range == right.range);

    OmenaQueryRefsForClassV0 {
        schema_version: "0",
        product: "omena-query.refs-for-class",
        selector_name: selector_name.to_string(),
        target_style_uri: target_style_uri.map(ToString::to_string),
        include_declaration,
        location_count: locations.len(),
        locations,
        ready_surfaces: vec![
            "refsForClass",
            "workspaceWideSelectorReferences",
            "sourceSelectorOccurrenceIndex",
        ],
    }
}

pub fn summarize_omena_query_rename_plan_from_occurrence_index(
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    occurrence_index: &OmenaQuerySourceSelectorOccurrenceIndexV0,
) -> OmenaQueryRenamePlanV0 {
    let references =
        source_selector_occurrences_for_query(occurrence_index, selector_name, target_style_uri)
            .into_iter()
            .filter(|occurrence| {
                occurrence.rename_target
                    || matches!(
                        occurrence.kind,
                        OmenaWorkspaceOccurrenceKindV0::SourceModuleFlowKey
                            | OmenaWorkspaceOccurrenceKindV0::SourceSelectorPrefixReference
                    )
            })
            .map(|occurrence| OmenaQuerySourceSelectorReferenceEditTargetV0 {
                syntax: occurrence.kind.key_syntax(),
                uri: occurrence.uri.clone(),
                name: occurrence.selector_name.clone(),
                range: occurrence.range,
                target_style_uri: occurrence.target_style_uri.clone(),
            })
            .collect::<Vec<_>>();
    let mut plan = summarize_omena_query_rename_plan(
        selector_name,
        new_name,
        target_style_uri,
        definitions,
        references.as_slice(),
    );
    plan.ready_surfaces.push("sourceSelectorOccurrenceIndex");
    plan
}

pub fn occurrences_for_monikers<'a>(
    index: &'a OmenaWorkspaceOccurrenceIndexV0,
    monikers: &BTreeSet<String>,
) -> Vec<&'a OmenaWorkspaceOccurrenceV0> {
    monikers
        .iter()
        .filter_map(|moniker| index.by_moniker.get(moniker.as_str()))
        .flat_map(|occurrences| occurrences.iter())
        .collect()
}

pub fn summarize_omena_query_refs_for_workspace_class(
    selector_name: &str,
    target_style_uri: Option<&str>,
    include_declaration: bool,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryRefsForClassV0 {
    summarize_omena_query_refs_for_workspace_class_with_resolution_inputs(
        selector_name,
        target_style_uri,
        include_declaration,
        style_sources,
        source_documents,
        package_manifests,
        &OmenaQueryStyleResolutionInputsV0::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_refs_for_workspace_class_with_resolution_inputs(
    selector_name: &str,
    target_style_uri: Option<&str>,
    include_declaration: bool,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryRefsForClassV0 {
    let definitions = summarize_omena_query_style_selector_definitions(style_sources);
    let references = collect_omena_query_source_selector_reference_candidates(
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
    );
    summarize_omena_query_refs_for_class(
        selector_name,
        target_style_uri,
        include_declaration,
        definitions.as_slice(),
        references.as_slice(),
    )
}

pub fn summarize_omena_query_rename_plan_for_workspace_class(
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryRenamePlanV0 {
    summarize_omena_query_rename_plan_for_workspace_class_with_resolution_inputs(
        selector_name,
        new_name,
        target_style_uri,
        style_sources,
        source_documents,
        package_manifests,
        &OmenaQueryStyleResolutionInputsV0::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_rename_plan_for_workspace_class_with_resolution_inputs(
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryRenamePlanV0 {
    let (exact, limits) = workspace_rename_candidates(
        selector_name,
        new_name,
        target_style_uri,
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
    );
    limits.authorize(exact)
}

/// Preview for a plan-first migration. Exact sites are not a publishable
/// subset. Every manual site and every unlocatable read prevents writes.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct OmenaQuerySelectorRenameReviewV0 {
    pub exact_edits: Vec<OmenaQueryWorkspaceTextEditV0>,
    pub manual_references: Vec<OmenaQueryReferenceLocationV0>,
    pub unresolved: bool,
}

impl OmenaQuerySelectorRenameReviewV0 {
    pub fn for_workspace(
        selector_name: &str,
        new_name: &str,
        target_style_uri: Option<&str>,
        style_sources: &[OmenaQueryStyleSourceInputV0],
        source_documents: &[OmenaQuerySourceDocumentInputV0],
        package_manifests: &[OmenaQueryStylePackageManifestV0],
    ) -> Self {
        let (exact, limits) = workspace_rename_candidates(
            selector_name,
            new_name,
            target_style_uri,
            style_sources,
            source_documents,
            package_manifests,
            &OmenaQueryStyleResolutionInputsV0::default(),
        );
        let old = ClassNameV0::new(selector_name.trim_start_matches('.'));
        let new = ClassNameV0::new(new_name.trim_start_matches('.'));
        let applies =
            |uri: &str| target_style_uri.is_none_or(|target| file_uri_equivalent(uri, target));
        let mut unresolved = exact.edits.is_empty();
        let mut manual_references = Vec::new();
        for sites in limits.matching(old.decoded(), new.decoded(), applies) {
            unresolved |= sites.is_empty();
            manual_references.extend_from_slice(sites);
        }
        manual_references.sort_by(|l, r| (&l.uri, l.range).cmp(&(&r.uri, r.range)));
        manual_references.dedup_by(|l, r| l.uri == r.uri && l.range == r.range);
        Self {
            exact_edits: exact.edits,
            manual_references,
            unresolved,
        }
    }
}

impl OmenaQuerySelectorRenameLimitsV0 {
    fn authorize(&self, mut exact: OmenaQueryRenamePlanV0) -> OmenaQueryRenamePlanV0 {
        if self.blocks(&exact.selector_name, &exact.new_name, |uri| {
            exact
                .target_style_uri
                .as_deref()
                .is_none_or(|target| file_uri_equivalent(uri, target))
        }) {
            exact.edits.clear();
            exact.edit_count = 0;
        }
        exact
    }
}

fn workspace_rename_candidates(
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> (OmenaQueryRenamePlanV0, OmenaQuerySelectorRenameLimitsV0) {
    let documents = style_sources
        .iter()
        .map(|s| {
            std::sync::Arc::new(ResidentStyleV0::new(
                &s.style_path,
                &s.style_source,
                input_dialect(&s.style_path, &[]),
            ))
        })
        .collect::<Vec<_>>();
    let definitions = documents
        .iter()
        .flat_map(|d| d.definitions())
        .collect::<Vec<_>>();
    let (arena, references, limits) = workspace_graph_from_documents(
        1,
        &documents,
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
        None,
    );
    let exact = exact_rename_candidates(
        &arena,
        selector_name,
        new_name,
        target_style_uri,
        &definitions,
        &references,
    );
    (exact, limits)
}

pub(crate) fn select_rename_plan_from_semantic_graph(
    arena: &omena_semantic::SemanticGraphV0,
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    references: &[OmenaQuerySourceSelectorReferenceEditTargetV0],
    limits: &OmenaQuerySelectorRenameLimitsV0,
) -> OmenaQueryRenamePlanV0 {
    limits.authorize(exact_rename_candidates(
        arena,
        selector_name,
        new_name,
        target_style_uri,
        definitions,
        references,
    ))
}

fn exact_rename_candidates(
    arena: &omena_semantic::SemanticGraphV0,
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    references: &[OmenaQuerySourceSelectorReferenceEditTargetV0],
) -> OmenaQueryRenamePlanV0 {
    // A single public rename cannot merge two JS object keys or silently
    // overwrite another declaration. Retain read-only navigation in that case.
    let replacement = new_name.trim_start_matches('.');
    let owners = arena.modules_declaring_class(selector_name);
    let target = target_style_uri.and_then(|uri| arena.module_for_path(uri));
    if owners
        .iter()
        .filter(|m| target.is_none_or(|t| t == *m))
        .any(|m| {
            arena.has_ambiguous_public_spelling(m, selector_name)
                || (!class_names_match(selector_name, replacement)
                    && arena
                        .class_id(m, &canonical_class_key(replacement))
                        .is_some())
        })
    {
        return summarize_omena_query_rename_plan(
            selector_name,
            new_name,
            target_style_uri,
            &[],
            &[],
        );
    }
    let mut selected_indices = BTreeSet::<usize>::new();
    if target_style_uri.is_some() {
        let Some(target_module_id) = target else {
            return summarize_omena_query_rename_plan(
                selector_name,
                new_name,
                target_style_uri,
                &[],
                &[],
            );
        };
        for idx in arena.query_class_reference_indices_for_rename(target_module_id, selector_name) {
            selected_indices.insert(idx);
        }
    } else {
        for module_id in owners {
            for idx in arena.query_class_reference_indices_for_rename(&module_id, selector_name) {
                selected_indices.insert(idx);
            }
        }
    }
    for (ref_idx, reference) in
        <[OmenaQuerySourceSelectorReferenceEditTargetV0]>::iter(references).enumerate()
    {
        if target_style_uri.is_none() && reference.target_style_uri.is_none() {
            selected_indices.insert(ref_idx);
        }
    }
    let mut arena_references = Vec::with_capacity(selected_indices.len());
    for idx in selected_indices {
        if let Some(reference) =
            <[OmenaQuerySourceSelectorReferenceEditTargetV0]>::get(references, idx)
        {
            arena_references.push(reference.clone());
        }
    }
    summarize_omena_query_rename_plan(
        selector_name,
        new_name,
        target_style_uri,
        definitions,
        arena_references.as_slice(),
    )
}

/// Builds a snapshot-local `omena_semantic::SemanticGraphV0` arena capturing style
/// class definitions, cross-file `composes:` edges, and cross-language source
/// reference edges for rename queries.
pub(crate) fn workspace_graph_from_documents(
    snapshot_id: u64,
    documents: &[std::sync::Arc<ResidentStyleV0>],
    style_sources: &[OmenaQueryStyleSourceInputV0],
    sources: &[OmenaQuerySourceDocumentInputV0],
    manifests: &[OmenaQueryStylePackageManifestV0],
    resolution: &OmenaQueryStyleResolutionInputsV0,
    selected: Option<&crate::sdk_workspace::ModuleTargets>,
) -> (
    omena_semantic::SemanticGraphV0,
    Vec<OmenaQuerySourceSelectorReferenceEditTargetV0>,
    OmenaQuerySelectorRenameLimitsV0,
) {
    let mut limits = OmenaQuerySelectorRenameLimitsV0::default();
    let entries = documents
        .iter()
        .map(|d| d.entry().clone())
        .collect::<Vec<_>>();
    let paths = style_sources
        .iter()
        .map(|s| s.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let index = build_omena_resolver_style_module_confirmation_identity_index(
        &paths,
        &resolution.disk_style_path_identities,
    );
    let usage = module_interface::CompositionOrder::new(
        &entries.iter().collect::<Vec<_>>(),
        manifests,
        |from, spec| {
            if let Some(host) = selected {
                host.target(from, spec)
            } else {
                resolve_style_module_source_with_resolution_inputs_and_identity_index(
                    from,
                    spec,
                    &paths,
                    manifests,
                    resolution,
                    Some(&index),
                )
            }
        },
    )
    .into_usage(snapshot_id, &entries);
    let CompositionUsage {
        mut graph,
        selected,
        ..
    } = usage;
    let mut references = Vec::new();
    for (doc, entry) in documents.iter().zip(&entries) {
        index_style_references(
            &mut graph,
            &mut references,
            &entry.style_path,
            &doc.document,
            &selected,
        );
    }
    if sources.is_empty() {
        return (graph, references, limits);
    }
    let modules = entries
        .iter()
        .map(module_interface_projection_for_query)
        .collect::<Vec<_>>();
    let first_source = references.len();
    references.extend(collect_omena_query_source_selector_reference_edit_targets(
        style_sources,
        sources,
        manifests,
        resolution,
        &index,
        &modules,
        &mut limits,
    ));
    let texts = sources
        .iter()
        .map(|s| {
            (
                s.source_path.as_str(),
                (
                    s.source_source.as_str(),
                    omena_query_line_index(&s.source_source),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    for (ref_index, reference) in references.iter().enumerate().skip(first_source) {
        let Some(uri) = reference.target_style_uri.as_deref() else {
            continue;
        };
        let Some(target) = graph
            .module_for_path(uri)
            .or_else(|| {
                let mut matches = paths.iter().filter(|p| file_uri_equivalent(p, uri));
                let unique = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                graph.module_for_path(unique)
            })
            .cloned()
        else {
            continue;
        };
        let Some((text, index)) = texts.get(reference.uri.as_str()) else {
            continue;
        };
        let offset = |p| byte_offset_for_parser_position_with_line_index(text, index, p);
        let (Some(start), Some(end)) = (offset(reference.range.start), offset(reference.range.end))
        else {
            continue;
        };
        if start < end {
            let _ = graph.add_indexed_source_class_reference(
                &reference.uri,
                target,
                &reference.name,
                start,
                end,
                ref_index,
            );
        }
    }
    (graph, references, limits)
}

/// Project the parser's target sites through the already selected module
/// table. A global() inside a declaration has a more specific range than
/// the surrounding local/external group. It is never a rename target.
fn index_style_references(
    graph: &mut omena_semantic::SemanticGraphV0,
    references: &mut Vec<OmenaQuerySourceSelectorReferenceEditTargetV0>,
    path: &str,
    doc: &omena_parser::ParsedStyleDocumentV0,
    selected: &BTreeMap<(String, String), Option<String>>,
) {
    use omena_parser::{
        ParsedCssModuleComposesEdgeKind as Edge, ParsedCssModuleComposesFactKind as Kind,
    };
    let text = doc.text();
    let mut index = None;
    let mut add = |target: &str, start: usize, end: usize| {
        let Some(module) = graph.module_for_path(target).cloned() else {
            return;
        };
        let Some(raw) = text.get(start..end) else {
            return;
        };
        if graph
            .add_indexed_style_class_reference(
                path.to_owned(),
                module,
                raw.to_owned(),
                start..end,
                references.len(),
            )
            .is_err()
        {
            return;
        }
        let lines = index.get_or_insert_with(|| omena_query_line_index(text));
        references.push(OmenaQuerySourceSelectorReferenceEditTargetV0 {
            syntax: Default::default(),
            uri: path.to_owned(),
            name: raw.to_owned(),
            range: parser_range_for_byte_span_with_line_index(
                text,
                lines,
                ParserByteSpanV0 { start, end },
            ),
            target_style_uri: Some(target.to_owned()),
        });
    };
    for site in doc
        .class_sites()
        .iter()
        .filter(|s| !s.definition && !s.global)
    {
        add(path, site.range.start().into(), site.range.end().into());
    }
    let facts = doc.facts();
    let mut edges = facts.css_module_composes_edges.iter().collect::<Vec<_>>();
    edges.sort_by_key(|e| e.range.start());
    let mut targets = facts
        .css_module_composes
        .iter()
        .filter(|t| t.kind == Kind::Target)
        .collect::<Vec<_>>();
    targets.sort_by_key(|t| t.range.start());
    let mut active = Vec::new();
    let mut remaining = edges.into_iter().peekable();
    for target in targets {
        while remaining
            .peek()
            .is_some_and(|e| e.range.start() <= target.range.start())
        {
            active.extend(remaining.next());
        }
        active.retain(|e| e.range.end() >= target.range.end());
        let Some(edge) = active
            .iter()
            .filter(|e| e.target_names.contains(&target.name))
            .min_by_key(|e| e.range.len())
        else {
            continue;
        };
        let owner = match edge.kind {
            Edge::Global => continue,
            Edge::Local => path,
            Edge::External => {
                let Some(spec) = edge.import_source.as_ref() else {
                    continue;
                };
                let Some(Some(dest)) = selected.get(&(path.to_owned(), spec.clone())) else {
                    continue;
                };
                dest.as_str()
            }
        };
        add(
            owner,
            target.range.start().into(),
            target.range.end().into(),
        );
    }
}

pub fn summarize_omena_query_missing_selector_diagnostic(
    target_style_uri: &str,
    target_style_source: &str,
    selector_name: &str,
    source_reference_range: ParserRangeV0,
) -> OmenaQuerySourceDiagnosticV0 {
    let insertion_range = end_of_source_range(target_style_source);
    summarize_omena_query_missing_selector_diagnostic_with_insertion_range(
        target_style_uri,
        target_style_source,
        selector_name,
        source_reference_range,
        insertion_range,
    )
}

pub(super) fn summarize_omena_query_missing_selector_diagnostic_with_line_index(
    target_style_uri: &str,
    target_style_source: &str,
    target_style_line_index: &OmenaLineIndexV0,
    selector_name: &str,
    source_reference_range: ParserRangeV0,
) -> OmenaQuerySourceDiagnosticV0 {
    let insertion_range =
        end_of_source_range_with_line_index(target_style_source, target_style_line_index);
    summarize_omena_query_missing_selector_diagnostic_with_insertion_range(
        target_style_uri,
        target_style_source,
        selector_name,
        source_reference_range,
        insertion_range,
    )
}

fn summarize_omena_query_missing_selector_diagnostic_with_insertion_range(
    target_style_uri: &str,
    target_style_source: &str,
    selector_name: &str,
    source_reference_range: ParserRangeV0,
    insertion_range: ParserRangeV0,
) -> OmenaQuerySourceDiagnosticV0 {
    let has_existing_style_content = !target_style_source.trim().is_empty();
    OmenaQuerySourceDiagnosticV0 {
        code: "missingSelector",
        severity: "warning",
        provenance: omena_query_evidence_graph_provenance![
            "omena-query.source-syntax-index",
            "omena-query.style-selector-definitions",
        ],
        range: source_reference_range,
        message: format!(
            "CSS Module selector '.{selector_name}' not found in indexed style tokens."
        ),
        precision: Some(source_diagnostic_precision(
            ValueDomainPrecisionV1::ClassValueResolution,
            FlowPrecisionV1::SourceSyntaxIndex,
            ContextPrecisionV1::PerSourceReference,
            0,
            true,
        )),
        suggestion: None,
        create_selector: Some(OmenaQueryCreateSelectorActionV0 {
            uri: target_style_uri.to_string(),
            range: insertion_range,
            new_text: if has_existing_style_content {
                format!("\n\n.{selector_name} {{\n}}\n")
            } else {
                format!(".{selector_name} {{\n}}\n")
            },
            selector_name: selector_name.to_string(),
        }),
    }
}

/// Two-tier reference universe, tier two: the name failed the bound CSS
/// Module's export set but resolves in the GLOBAL class universe (class
/// selectors of indexed non-module stylesheets). At runtime a bind-style
/// lookup falls through to the literal class name, which the global
/// stylesheet styles — so this is not a missing selector; it is a scoping
/// fact worth disclosing (the emitted class is literal and unscoped).
pub fn summarize_omena_query_global_class_fallthrough_diagnostic(
    selector_name: &str,
    global_definition_uri: &str,
    target_style_uri: &str,
    target_style_source: &str,
    source_reference_range: ParserRangeV0,
) -> OmenaQuerySourceDiagnosticV0 {
    let global_file_label = global_definition_uri
        .rsplit('/')
        .next()
        .filter(|label| !label.is_empty())
        .unwrap_or(global_definition_uri);
    // LSP-provided URIs percent-encode non-ASCII filenames; decode after the
    // split so the user-facing message shows the readable name.
    let global_file =
        percent_decode_uri_path(global_file_label).unwrap_or_else(|| global_file_label.to_string());
    // The one action that changes the scoping fact: adding the selector to
    // the bound module makes the reference module-scoped again. Reuses the
    // missing-selector machinery so the edit shape cannot drift.
    let create_selector = summarize_omena_query_missing_selector_diagnostic(
        target_style_uri,
        target_style_source,
        selector_name,
        source_reference_range,
    )
    .create_selector;
    OmenaQuerySourceDiagnosticV0 {
        code: "globalClassFallthrough",
        severity: "hint",
        provenance: omena_query_evidence_graph_provenance![
            "omena-query.source-syntax-index",
            "omena-query.style-selector-definitions",
        ],
        range: source_reference_range,
        message: format!(
            "'.{selector_name}' is not exported by the bound CSS Module; it resolves to the global stylesheet '{global_file}' and is emitted as a literal, unscoped class name."
        ),
        precision: Some(source_diagnostic_precision(
            ValueDomainPrecisionV1::ClassValueResolution,
            FlowPrecisionV1::GlobalClassUniverse,
            ContextPrecisionV1::PerSourceReference,
            0,
            false,
        )),
        suggestion: None,
        create_selector,
    }
}

pub fn summarize_omena_query_source_diagnostics_for_file(
    source_uri: &str,
    candidates: &[OmenaQuerySourceMissingSelectorDiagnosticCandidateV0],
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    let mut target_line_indexes = BTreeMap::new();
    let mut diagnostics = candidates
        .iter()
        .map(|candidate| {
            let target = (
                candidate.target_style_uri.as_str(),
                candidate.target_style_source.as_str(),
            );
            summarize_omena_query_missing_selector_diagnostic_with_line_index(
                candidate.target_style_uri.as_str(),
                candidate.target_style_source.as_str(),
                target_line_indexes.entry(target).or_insert_with(|| {
                    omena_query_line_index(candidate.target_style_source.as_str())
                }),
                candidate.selector_name.as_str(),
                candidate.source_reference_range,
            )
        })
        .collect::<Vec<_>>();
    apply_omena_query_checker_product_gate_to_source_diagnostics(&mut diagnostics);
    OmenaQuerySourceDiagnosticsForFileV0 {
        schema_version: "0",
        product: "omena-query.diagnostics-for-file",
        file_uri: source_uri.to_string(),
        file_kind: "source",
        diagnostic_count: diagnostics.len(),
        diagnostics,
        ready_surfaces: vec![
            "sourceMissingSelectorDiagnostics",
            "crossLanguageDiagnostics",
            "checkerProductDiagnosticGate",
        ],
    }
}

fn missing_resource(
    source_source: &str,
    line_index: &OmenaLineIndexV0,
    request: &crate::OmenaQuerySourceModuleRequestV0,
    confirmed_missing: bool,
) -> OmenaQuerySourceDiagnosticV0 {
    let specifier = request.specifier.as_deref().unwrap_or_default();
    OmenaQuerySourceDiagnosticV0 {
        code: "missing-module",
        severity: "warning",
        provenance: omena_query_evidence_graph_provenance![
            "omena-query.source-import-declarations",
            "omena-resolver.style-module-resolution",
        ],
        range: parser_range_for_byte_span_with_line_index(
            source_source,
            line_index,
            request.specifier_byte_span,
        ),
        message: if !confirmed_missing {
            format!(
                "Cannot resolve CSS Module '{}' from the provided workspace inputs.",
                specifier
            )
        } else {
            format!(
                "Cannot resolve CSS Module '{}'. The file does not exist.",
                specifier
            )
        },
        precision: Some(source_diagnostic_precision(
            ValueDomainPrecisionV1::StyleModuleResolution,
            FlowPrecisionV1::SourceImportResolution,
            ContextPrecisionV1::PerImportSpecifier,
            1,
            false,
        )),
        suggestion: None,
        create_selector: None,
    }
}

/// A host-provided wildcard type or a syntactically valid candidate is
/// insufficient evidence of resource presence. The caller supplies only
/// occurrences lacking a corresponding resource in its current view.
pub fn summarize_omena_query_unresolved_source_resources(
    source: &str,
    missing: &[crate::OmenaQuerySourceModuleRequestV0],
) -> Vec<OmenaQuerySourceDiagnosticV0> {
    if missing.is_empty() {
        return vec![];
    }
    let line = omena_query_line_index(source);
    let mut diagnostics: Vec<_> = missing
        .iter()
        .filter(|request| {
            request
                .resource()
                .is_some_and(is_query_source_style_module_specifier)
                && request.specifier_byte_span.start <= request.specifier_byte_span.end
                && source
                    .get(request.specifier_byte_span.start..request.specifier_byte_span.end)
                    .is_some()
        })
        .map(|request| missing_resource(source, &line, request, false))
        .collect();
    apply_omena_query_checker_product_gate_to_source_diagnostics(&mut diagnostics);
    diagnostics
}

pub fn summarize_omena_query_source_diagnostics_for_workspace_file(
    source_path: &str,
    source_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
        source_path,
        source_source,
        style_sources,
        package_manifests,
        &OmenaQueryStyleResolutionInputsV0::default(),
    )
}

pub fn summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs(
    source_path: &str,
    source_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_context_depth(
        source_path,
        source_source,
        style_sources,
        package_manifests,
        resolution_inputs,
        Some(&resolver_identity_index),
        OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH,
    )
}

/// Workspace source diagnostics that reuse a caller-owned resolver identity index.
///
/// Batch callers should prefer this entry point so canonical path identities are indexed once per
/// workspace invocation instead of once for every imported source document.
pub fn summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_identity_index(
    source_path: &str,
    source_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: &OmenaResolverStyleModuleConfirmationIdentityIndexV0,
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_context_depth(
        source_path,
        source_source,
        style_sources,
        package_manifests,
        resolution_inputs,
        Some(resolver_identity_index),
        OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH,
    )
}

fn summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_context_depth(
    source_path: &str,
    source_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    max_context_depth: usize,
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let definitions = summarize_omena_query_style_selector_definitions(style_sources);
    let mut lookup = BTreeMap::<String, Option<String>>::new();
    let mut resolve = |specifier: &str| {
        if let Some(path) = lookup.get(specifier) {
            return path.clone();
        }
        let path = resolve_style_module_source_with_path_mappings_and_identity_index(
            source_path,
            specifier,
            &available_style_paths,
            package_manifests,
            &resolution_inputs.bundler_path_mappings,
            &resolution_inputs.tsconfig_path_mappings,
            &resolution_inputs.disk_style_path_identities,
            resolver_identity_index,
        );
        lookup.insert(specifier.to_owned(), path.clone());
        path
    };
    let analysis = crate::analyze_omena_query_source_with_resolver(
        source_path,
        source_source,
        None,
        |requests| {
            requests
                .style_imports()
                .filter(|i| is_query_source_style_module_specifier(&i.specifier))
                .filter_map(|i| resolve(&i.specifier).map(|path| i.style_resolution(&path)))
                .collect()
        },
    );
    let index = analysis.syntax.source_syntax_index;
    let line_index = omena_query_line_index(source_source);
    let diagnostics = analysis
        .requests
        .occurrences
        .iter()
        .filter_map(|request| {
            let resource = request.resource()?;
            if !is_query_source_style_module_specifier(resource) || resolve(resource).is_some() {
                return None;
            }
            Some(missing_resource(
                source_source,
                &line_index,
                request,
                !resolution_inputs.disk_style_path_identities.is_empty()
                    && !request.needs_usage_observation(),
            ))
        })
        .collect();
    summarize_omena_query_source_diagnostics_from_syntax_index(
        source_path,
        source_source,
        &index,
        OmenaQuerySourceDiagnosticsWorkspaceFacts {
            definitions: definitions.as_slice(),
            style_sources,
        },
        diagnostics,
        OmenaQuerySourceDiagnosticsAssemblyOptions {
            max_context_depth,
            ready_surfaces: vec![
                "sourceMissingModuleDiagnostics",
                "sourceMissingSelectorDiagnostics",
                "sourceResolvedClassDiagnostics",
                "crossLanguageDiagnostics",
                "checkerProductDiagnosticGate",
            ],
            include_dynamic_classname_m_tier: true,
        },
    )
}

/// Workspace source diagnostics with an explicit call-string bound `k` for the
/// harvested dynamic-className M-tier flow. The default LSP entry pins
/// `k = OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH`; this variant
/// exposes `k` so the context-sensitivity of the harvested k-CFA flow is
/// observable (a context-insensitive `k = 0` run joins call sites that share a
/// callee binding and emits a different M-tier diagnostic set).
pub fn summarize_omena_query_source_diagnostics_for_workspace_file_with_context_depth(
    source_path: &str,
    source_source: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    max_context_depth: usize,
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );
    summarize_omena_query_source_diagnostics_for_workspace_file_with_resolution_inputs_and_context_depth(
        source_path,
        source_source,
        style_sources,
        package_manifests,
        &resolution_inputs,
        Some(&resolver_identity_index),
        max_context_depth,
    )
}

pub fn summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index(
    source_path: &str,
    source_source: &str,
    source_syntax_index: &OmenaQuerySourceSyntaxIndexV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_context_depth(
        source_path,
        source_source,
        source_syntax_index,
        style_sources,
        OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH,
    )
}

pub fn summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions(
    source_path: &str,
    source_source: &str,
    source_syntax_index: &OmenaQuerySourceSyntaxIndexV0,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    summarize_omena_query_source_diagnostics_from_syntax_index(
        source_path,
        source_source,
        source_syntax_index,
        OmenaQuerySourceDiagnosticsWorkspaceFacts {
            definitions,
            style_sources,
        },
        Vec::new(),
        OmenaQuerySourceDiagnosticsAssemblyOptions {
            max_context_depth: OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH,
            ready_surfaces: vec![
                "sourceIndexedSyntaxDiagnostics",
                "sourceMissingSelectorDiagnostics",
                "sourceResolvedClassDiagnostics",
                "crossLanguageDiagnostics",
                "checkerProductDiagnosticGate",
            ],
            include_dynamic_classname_m_tier: true,
        },
    )
}

pub fn summarize_omena_query_source_baseline_diagnostics_for_workspace_file_with_source_syntax_index_and_definitions(
    source_path: &str,
    source_source: &str,
    source_syntax_index: &OmenaQuerySourceSyntaxIndexV0,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    summarize_omena_query_source_diagnostics_from_syntax_index(
        source_path,
        source_source,
        source_syntax_index,
        OmenaQuerySourceDiagnosticsWorkspaceFacts {
            definitions,
            style_sources,
        },
        Vec::new(),
        OmenaQuerySourceDiagnosticsAssemblyOptions {
            max_context_depth: OMENA_QUERY_WORKSPACE_DYNAMIC_CLASSNAME_CONTEXT_DEPTH,
            ready_surfaces: vec![
                "sourceIndexedSyntaxDiagnostics",
                "sourceMissingSelectorDiagnostics",
                "sourceBaselineDiagnostics",
                "crossLanguageDiagnostics",
                "checkerProductDiagnosticGate",
            ],
            include_dynamic_classname_m_tier: false,
        },
    )
}

pub fn summarize_omena_query_source_diagnostics_for_workspace_file_with_source_syntax_index_and_context_depth(
    source_path: &str,
    source_source: &str,
    source_syntax_index: &OmenaQuerySourceSyntaxIndexV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    max_context_depth: usize,
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    let definitions = summarize_omena_query_style_selector_definitions(style_sources);
    summarize_omena_query_source_diagnostics_from_syntax_index(
        source_path,
        source_source,
        source_syntax_index,
        OmenaQuerySourceDiagnosticsWorkspaceFacts {
            definitions: definitions.as_slice(),
            style_sources,
        },
        Vec::new(),
        OmenaQuerySourceDiagnosticsAssemblyOptions {
            max_context_depth,
            ready_surfaces: vec![
                "sourceIndexedSyntaxDiagnostics",
                "sourceMissingSelectorDiagnostics",
                "sourceResolvedClassDiagnostics",
                "crossLanguageDiagnostics",
                "checkerProductDiagnosticGate",
            ],
            include_dynamic_classname_m_tier: true,
        },
    )
}

struct OmenaQuerySourceDiagnosticsWorkspaceFacts<'a> {
    definitions: &'a [OmenaQueryStyleSelectorDefinitionV0],
    style_sources: &'a [OmenaQueryStyleSourceInputV0],
}

struct OmenaQuerySourceDiagnosticsAssemblyOptions {
    max_context_depth: usize,
    ready_surfaces: Vec<&'static str>,
    include_dynamic_classname_m_tier: bool,
}

#[derive(Clone, Copy)]
struct OmenaQueryTargetStyleInsertionContext<'a> {
    source: &'a str,
    line_index: &'a OmenaLineIndexV0,
}

fn summarize_omena_query_source_diagnostics_from_syntax_index(
    source_path: &str,
    source_source: &str,
    index: &OmenaQuerySourceSyntaxIndexV0,
    workspace_facts: OmenaQuerySourceDiagnosticsWorkspaceFacts<'_>,
    mut diagnostics: Vec<OmenaQuerySourceDiagnosticV0>,
    options: OmenaQuerySourceDiagnosticsAssemblyOptions,
) -> OmenaQuerySourceDiagnosticsForFileV0 {
    let line_index = omena_query_line_index(source_source);
    let style_sources_by_path = workspace_facts
        .style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<BTreeMap<_, _>>();
    let mut style_line_indexes_by_path = BTreeMap::new();
    source_bindings::visit(index, workspace_facts.style_sources, |access, target| {
        use crate::OmenaQuerySourceModuleNamespaceV0 as Space;
        if !matches!(target, source_bindings::Target::Missing) {
            return;
        }
        let Some(key) = access.name.as_deref() else {
            return;
        };
        if access.namespace == Space::Class
            && let Some(AccessTarget { path, text }) =
                public_class_target(&style_sources_by_path, &access.target_style_uri)
        {
            let index = style_line_indexes_by_path
                .entry(path)
                .or_insert_with(|| omena_query_line_index(text));
            let mut diagnostic = summarize_omena_query_unresolved_source_reference_diagnostic(
                source_source,
                &line_index,
                &OmenaQuerySourceSelectorReferenceFactV0 {
                    syntax: Default::default(),
                    byte_span: access.key_span,
                    selector_name: Some(key.into()),
                    match_kind: OmenaQuerySourceSelectorReferenceMatchKindV0::Exact,
                    target_style_uri: Some(path.into()),
                    surface:
                        OmenaQuerySourceSelectorReferenceSurfaceV0::OmenaQuerySourceSyntaxIndex,
                },
                key,
                Some(OmenaQueryTargetStyleInsertionContext {
                    source: text,
                    line_index: index,
                }),
                workspace_facts.definitions,
                1,
            );
            if diagnostic.code == "missingStaticClass" {
                diagnostic.provenance = omena_query_evidence_graph_provenance![
                    "omena-query.source-syntax-index",
                    "omena-query.css-module-interface"
                ];
                diagnostics.push(diagnostic);
                return;
            }
        }
        let (code, message) = match access.namespace {
            Space::Class => (
                "missingStaticClass",
                format!("Class '.{key}' not found in target CSS Module."),
            ),
            Space::Value => (
                "missingModuleValue",
                format!("Value '{key}' not found in target CSS Module."),
            ),
            Space::Named => (
                "missingModuleExport",
                format!("No unambiguous named export '{key}' in target CSS Module."),
            ),
        };
        diagnostics.push(OmenaQuerySourceDiagnosticV0 {
            code,
            severity: "warning",
            message,
            provenance: omena_query_evidence_graph_provenance![
                "omena-query.source-syntax-index",
                "omena-query.css-module-interface"
            ],
            range: parser_range_for_byte_span_with_line_index(
                source_source,
                &line_index,
                access.key_span,
            ),
            precision: Some(source_diagnostic_precision(
                ValueDomainPrecisionV1::ClassValueResolution,
                FlowPrecisionV1::SourceSelectorReference,
                ContextPrecisionV1::PerSourceReference,
                1,
                false,
            )),
            suggestion: None,
            create_selector: None,
        });
    });
    diagnostics.extend(summarize_omena_query_domain_class_reference_diagnostics(
        source_source,
        index,
    ));
    diagnostics.extend(
        summarize_omena_query_type_fact_provider_unavailable_diagnostics(source_source, index),
    );

    if !index.imported_style_bindings.is_empty() {
        if options.include_dynamic_classname_m_tier {
            // Harvest dynamic-className call sites (template-interpolation projections)
            // from the same syntax index and route them through the real k-limited
            // (k-CFA) M-tier flow gate, so the LSP-consumed default path emits the
            // context-sensitive no-unknown-dynamic-class / no-impossible-selector
            // diagnostics without an external producer.
            //
            // `no-unknown-dynamic-class` is module-scoped: a target carrying a
            // resolved `target_style_uri` is matched against ONLY that module's
            // selectors (`selector_universe_by_uri`), so a `btn-` prefix is not
            // cross-attributed to a `btn-*` selector in a different imported module.
            // Targets with no resolved binding fall back to the union universe.
            let selector_universe = workspace_facts
                .definitions
                .iter()
                .map(|definition| definition.name.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let mut selector_universe_by_uri: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for definition in workspace_facts.definitions {
                selector_universe_by_uri
                    .entry(definition.uri.clone())
                    .or_default()
                    .push(definition.name.clone());
            }
            for names in selector_universe_by_uri.values_mut() {
                names.sort();
                names.dedup();
            }
            diagnostics.extend(harvest_omena_query_dynamic_classname_m_tier_diagnostics(
                source_path,
                source_source,
                index,
                selector_universe.as_slice(),
                &selector_universe_by_uri,
                options.max_context_depth,
            ));
        }

        for reference in &index.selector_references {
            if index
                .module_key(reference.byte_span, reference.target_style_uri.as_deref())
                .is_some()
            {
                continue;
            }
            let Some(target_style_uri) = reference.target_style_uri.as_deref() else {
                continue;
            };
            let target_style_is_known =
                workspace_facts.definitions.iter().any(|definition| {
                    file_uri_equivalent(definition.uri.as_str(), target_style_uri)
                }) || style_sources_by_path
                    .keys()
                    .any(|style_uri| file_uri_equivalent(style_uri, target_style_uri));
            if !target_style_is_known {
                continue;
            }
            let Some(selector_name) = reference.selector_name.clone().or_else(|| {
                source_reference_text_selector_name(source_source, reference.byte_span)
            }) else {
                continue;
            };
            let candidate = OmenaQuerySourceSelectorCandidateV0 {
                kind: match reference.match_kind {
                    OmenaQuerySourceSelectorReferenceMatchKindV0::Exact => {
                        "sourceSelectorReference"
                    }
                    OmenaQuerySourceSelectorReferenceMatchKindV0::Prefix => {
                        "sourceSelectorPrefixReference"
                    }
                },
                name: selector_name.clone(),
                range: parser_range_for_byte_span_with_line_index(
                    source_source,
                    &line_index,
                    reference.byte_span,
                ),
                source: "omenaQuerySourceSyntaxIndex",
                target_style_uri: Some(target_style_uri.to_string()),
            };
            if !resolve_omena_query_style_selector_definitions_for_source_candidate(
                &candidate,
                workspace_facts.definitions,
            )
            .is_empty()
            {
                continue;
            }
            let target_style = public_class_target(&style_sources_by_path, target_style_uri)
                .map(|t| (t.path, t.text));
            let target_style_line_index = target_style.map(|(style_uri, source)| {
                &*style_line_indexes_by_path
                    .entry(style_uri)
                    .or_insert_with(|| omena_query_line_index(source))
            });
            let target_style_insertion = target_style
                .map(|(_, source)| source)
                .zip(target_style_line_index)
                .map(
                    |(source, line_index)| OmenaQueryTargetStyleInsertionContext {
                        source,
                        line_index,
                    },
                );
            let value_domain_size = index
                .selector_references
                .iter()
                .filter(|candidate| {
                    candidate.byte_span == reference.byte_span
                        && candidate.target_style_uri == reference.target_style_uri
                        && candidate.match_kind == reference.match_kind
                })
                .filter_map(|candidate| candidate.selector_name.as_deref())
                .collect::<BTreeSet<_>>()
                .len();
            diagnostics.push(
                summarize_omena_query_unresolved_source_reference_diagnostic(
                    source_source,
                    &line_index,
                    reference,
                    selector_name.as_str(),
                    target_style_insertion,
                    workspace_facts.definitions,
                    value_domain_size,
                ),
            );
        }
    }

    diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.range.start.line,
            diagnostic.range.start.character,
            diagnostic.code,
            diagnostic.message.clone(),
        )
    });
    diagnostics.dedup_by(|left, right| {
        left.code == right.code && left.range == right.range && left.message == right.message
    });
    apply_omena_query_checker_product_gate_to_source_diagnostics(&mut diagnostics);

    OmenaQuerySourceDiagnosticsForFileV0 {
        schema_version: "0",
        product: "omena-query.diagnostics-for-file",
        file_uri: source_path.to_string(),
        file_kind: "source",
        diagnostic_count: diagnostics.len(),
        diagnostics,
        ready_surfaces: options.ready_surfaces,
    }
}

/// Undecidability disclosures, split by WHOSE property the cause is.
///
/// `unresolvable` is a property of the CODE (the value's type is an open
/// string, so no finite class-name domain exists — no type checker can
/// enumerate it): disclosed per site at HINT severity, with the one action
/// that lifts it (narrow to a string-literal union). Every other reason is
/// a property of the SESSION (the provider is missing or broken): stamping
/// every dynamic site with the tool's own outage is noise, so those
/// collapse to ONE disclosure per file at the first affected site.
fn summarize_omena_query_type_fact_provider_unavailable_diagnostics(
    source: &str,
    index: &OmenaQuerySourceSyntaxIndexV0,
) -> Vec<OmenaQuerySourceDiagnosticV0> {
    let line_index = omena_query_line_index(source);
    let provenance = || {
        omena_query_evidence_graph_provenance![
            "omena-query.source-syntax-index",
            "omena-tsgo-client.provider-capabilities",
            OMENA_QUERY_TSGO_PROVIDER_UNAVAILABLE_PROVENANCE,
        ]
    };
    let precision = || {
        Some(source_diagnostic_precision(
            ValueDomainPrecisionV1::Unknown,
            FlowPrecisionV1::TypeOracleProviderUnavailable,
            ContextPrecisionV1::PerTypeFactTarget,
            1,
            false,
        ))
    };
    let mut diagnostics = Vec::new();
    let mut session_facts = Vec::new();
    for fact in index
        .type_fact_provider_unavailable
        .iter()
        .filter(|fact| fact.provider_id == "tsgo")
    {
        if fact.reason == "unresolvable" {
            diagnostics.push(OmenaQuerySourceDiagnosticV0 {
                code: "unknownClassValueDomain",
                severity: "hint",
                provenance: provenance(),
                range: parser_range_for_byte_span_with_line_index(
                    source,
                    &line_index,
                    fact.byte_span,
                ),
                message: "This class value has an open string type, so its class names cannot be checked here.".to_string(),
                precision: precision(),
                suggestion: Some(
                    "Narrow the value's type to a string-literal union (for example 'primary' | 'danger') to enable class checking at this site.".to_string(),
                ),
                create_selector: None,
            });
        } else {
            session_facts.push(fact);
        }
    }
    if let Some(first) = session_facts.first() {
        let cause = match first.reason {
            "projectMiss" => "tsgo could not find a project for this source",
            "noTransport" => "no tsgo provider transport is available",
            "processUnavailable" => "the tsgo provider process could not start",
            _ => "the tsgo provider request failed",
        };
        let site_count = session_facts.len();
        diagnostics.push(OmenaQuerySourceDiagnosticV0 {
            code: "unknownClassValueDomain",
            severity: "warning",
            provenance: provenance(),
            range: parser_range_for_byte_span_with_line_index(
                source,
                &line_index,
                first.byte_span,
            ),
            message: format!(
                "CSS Module class value domain is unknown because {cause}. Dynamic class values in this file ({site_count} site{}) are not checked until the provider is available.",
                if site_count == 1 { "" } else { "s" }
            ),
            precision: precision(),
            suggestion: None,
            create_selector: None,
        });
    }
    diagnostics
}

fn summarize_omena_query_domain_class_reference_diagnostics(
    source: &str,
    index: &OmenaQuerySourceSyntaxIndexV0,
) -> Vec<OmenaQuerySourceDiagnosticV0> {
    let line_index = omena_query_line_index(source);
    let mut diagnostics = Vec::new();
    for reference in &index.domain_class_references {
        let Some(option_name) = reference.option_name.as_ref() else {
            continue;
        };
        let Some(universe) = index.class_value_universes.iter().find(|universe| {
            universe.plugin_id == reference.plugin_id
                && universe.domain == reference.domain
                && universe.owner_name == reference.owner_name
        }) else {
            continue;
        };
        let Some(axis) = universe
            .axes
            .iter()
            .find(|axis| axis.axis_name == reference.axis_name)
        else {
            continue;
        };
        if axis.values.iter().any(|value| value == option_name) {
            continue;
        }
        diagnostics.push(OmenaQuerySourceDiagnosticV0 {
            code: "missingClassValueOption",
            severity: "warning",
            provenance: omena_query_evidence_graph_provenance![
                "omena-bridge.class-value-universe-provider",
                "omena-query.source-domain-class-references",
            ],
            range: parser_range_for_byte_span_with_line_index(
                source,
                &line_index,
                reference.byte_span,
            ),
            message: format!(
                "Class value option '{}' is not defined for {}.{}.",
                option_name, reference.owner_name, reference.axis_name
            ),
            precision: Some(source_diagnostic_precision(
                ValueDomainPrecisionV1::ClassValueUniverse,
                FlowPrecisionV1::SourceDomainReference,
                ContextPrecisionV1::PerDomainAxis,
                0,
                true,
            )),
            suggestion: None,
            create_selector: None,
        });
    }
    diagnostics
}

pub(crate) fn summarize_omena_query_style_selector_definitions(
    style_sources: &[OmenaQueryStyleSourceInputV0],
) -> Vec<OmenaQueryStyleSelectorDefinitionV0> {
    let mut definitions = Vec::new();
    for source in style_sources {
        let Some(candidates) = summarize_omena_query_style_hover_candidates(
            source.style_path.as_str(),
            source.style_source.as_str(),
        ) else {
            continue;
        };
        definitions.extend(candidates.candidates.into_iter().filter_map(|candidate| {
            (candidate.kind == "selector").then(|| {
                let mut name = String::new();
                let _ = omena_syntax::ident::render_authored(&candidate.name, &mut name);
                OmenaQueryStyleSelectorDefinitionV0 {
                    uri: source.style_path.clone(),
                    name,
                    range: candidate.range,
                }
            })
        }));
    }
    definitions.sort_by_key(|definition| {
        (
            definition.uri.clone(),
            definition.range.start.line,
            definition.range.start.character,
            canonical_class_key(definition.name.as_str()),
        )
    });
    definitions.dedup();
    definitions
}

fn collect_omena_query_source_selector_reference_candidates(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Vec<OmenaQuerySourceSelectorReferenceCandidateV0> {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );
    collect_omena_query_source_selector_references_with_resolution_inputs(
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
        Some(&resolver_identity_index),
    )
    .into_iter()
    .map(|reference| reference.candidate)
    .collect()
}

fn collect_omena_query_source_selector_reference_edit_targets(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    index: &OmenaResolverStyleModuleConfirmationIdentityIndexV0,
    modules: &[OmenaQueryModuleInterfaceProjectionV0],
    limits: &mut OmenaQuerySelectorRenameLimitsV0,
) -> Vec<OmenaQuerySourceSelectorReferenceEditTargetV0> {
    references_on_interface(
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
        Some(index),
        Some(modules),
        Some(limits),
    )
    .into_iter()
    .filter_map(|reference| {
        let kind = reference.candidate.occurrence_kind();
        (reference.is_exact || kind == OmenaWorkspaceOccurrenceKindV0::SourceModuleFlowKey)
            .then_some(OmenaQuerySourceSelectorReferenceEditTargetV0 {
                syntax: kind.key_syntax(),
                uri: reference.candidate.uri,
                name: reference.candidate.name,
                range: reference.candidate.range,
                target_style_uri: reference.candidate.target_style_uri,
            })
    })
    .collect()
}

pub(super) fn collect_omena_query_source_selector_references_with_resolution_inputs(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> Vec<OmenaQueryWorkspaceSourceReferenceCandidateV0> {
    references_on_interface(
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
        resolver_identity_index,
        None,
        None,
    )
}

pub(super) fn references_on_interface(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    modules: Option<&[OmenaQueryModuleInterfaceProjectionV0]>,
    mut limits: Option<&mut OmenaQuerySelectorRenameLimitsV0>,
) -> Vec<OmenaQueryWorkspaceSourceReferenceCandidateV0> {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let mut references = Vec::new();

    for document in source_documents {
        let Some(mut index) = source_selector_reference_index_for_document(
            document,
            &available_style_paths,
            package_manifests,
            resolution_inputs,
            resolver_identity_index,
        ) else {
            continue;
        };
        let line_index = omena_query_line_index(document.source_source.as_str());
        if let Some(limits) = limits.as_deref_mut() {
            limits.observe_source(
                &index,
                &document.source_source,
                Some((&document.source_path, &line_index)),
            );
        }
        let public = source_bindings::projected_references(
            &index,
            style_sources,
            modules,
            |access, name| {
                // Preserve unresolved observations for invalidation and diagnostics,
                // without converting a decoded look-alike into an editable use.
                references.push(OmenaQueryWorkspaceSourceReferenceCandidateV0 {
                    is_exact: false,
                    candidate: OmenaQuerySourceSelectorReferenceCandidateV0 {
                        uri: document.source_path.clone(),
                        kind: "sourceMissingModuleKey",
                        name: name.to_owned(),
                        range: parser_range_for_byte_span_with_line_index(
                            &document.source_source,
                            &line_index,
                            access.key_span,
                        ),
                        source: "omenaQuerySourceSyntaxIndex",
                        target_style_uri: Some(access.target_style_uri.clone()),
                    },
                });
            },
        );
        let mut legacy = std::mem::take(&mut index.selector_references);
        legacy.retain(|r| {
            index
                .module_key(r.byte_span, r.target_style_uri.as_deref())
                .is_none()
        });
        index.selector_references = legacy;
        index.selector_references.extend(public);
        canonicalize_omena_query_source_selector_references(&mut index.selector_references);
        for reference in std::mem::take(&mut index.selector_references) {
            let Some(name) = reference.selector_name.clone().or_else(|| {
                source_reference_text_selector_name(&document.source_source, reference.byte_span)
            }) else {
                continue;
            };
            let kind = index.reference_kind(&reference);
            references.push(OmenaQueryWorkspaceSourceReferenceCandidateV0 {
                is_exact: !matches!(
                    kind,
                    "sourceModuleAliasReference"
                        | "sourceSelectorPrefixReference"
                        | "sourceSelectorObservation"
                ),
                candidate: OmenaQuerySourceSelectorReferenceCandidateV0 {
                    uri: document.source_path.clone(),
                    kind,
                    name,
                    range: parser_range_for_byte_span_with_line_index(
                        &document.source_source,
                        &line_index,
                        reference.byte_span,
                    ),
                    source: reference.surface.as_str(),
                    target_style_uri: reference.target_style_uri,
                },
            });
        }
    }

    references.sort_by_key(|reference| {
        (
            reference.candidate.uri.clone(),
            reference.candidate.range.start.line,
            reference.candidate.range.start.character,
            reference.candidate.name.clone(),
        )
    });
    references.dedup_by(|left, right| {
        left.candidate.uri == right.candidate.uri
            && left.candidate.range == right.candidate.range
            && left.candidate.name == right.candidate.name
            && left.candidate.kind == right.candidate.kind
            && left.candidate.source == right.candidate.source
            && left.candidate.target_style_uri == right.candidate.target_style_uri
    });
    references
}

fn source_selector_reference_index_for_document(
    document: &OmenaQuerySourceDocumentInputV0,
    available_style_paths: &BTreeSet<&str>,
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> Option<OmenaQuerySourceSyntaxIndexV0> {
    if let Some(index) = document.source_syntax_index.as_ref()
        && index
            .module_reads
            .as_ref()
            .is_none_or(|reads| reads.matches(&document.source_path, &document.source_source))
        && (index.module_reads.is_some()
            || !index.module_accesses.is_empty()
            || !index.imported_style_bindings.is_empty()
            || index
                .selector_references
                .iter()
                .any(|reference| reference.target_style_uri.is_some()))
    {
        return Some(index.clone());
    }

    let analysis = crate::analyze_omena_query_source_with_resolver(
        &document.source_path,
        &document.source_source,
        None,
        |requests| {
            requests
                .style_imports()
                .filter(|import| import.specifier != "classnames/bind")
                .filter_map(|import| {
                    resolve_style_module_source_with_path_mappings_and_identity_index(
                        &document.source_path,
                        &import.specifier,
                        available_style_paths,
                        package_manifests,
                        &resolution_inputs.bundler_path_mappings,
                        &resolution_inputs.tsconfig_path_mappings,
                        &resolution_inputs.disk_style_path_identities,
                        resolver_identity_index,
                    )
                    .map(|uri| import.style_resolution(&uri))
                })
                .collect()
        },
    );
    let index = analysis.syntax.source_syntax_index;
    (!index.imported_style_bindings.is_empty() || !index.module_accesses.is_empty())
        .then_some(index)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OmenaQueryWorkspaceSourceReferenceCandidateV0 {
    pub(super) is_exact: bool,
    pub(super) candidate: OmenaQuerySourceSelectorReferenceCandidateV0,
}

struct AccessTarget<'a> {
    path: &'a str,
    text: &'a str,
}

fn public_class_target<'a>(
    styles: &BTreeMap<&'a str, &'a str>,
    target: &str,
) -> Option<AccessTarget<'a>> {
    styles
        .get_key_value(target)
        .or_else(|| {
            styles
                .iter()
                .find(|(uri, _)| file_uri_equivalent(uri, target))
        })
        .map(|(&path, &text)| AccessTarget { path, text })
}

fn summarize_omena_query_unresolved_source_reference_diagnostic(
    source: &str,
    line_index: &OmenaLineIndexV0,
    reference: &OmenaQuerySourceSelectorReferenceFactV0,
    selector_name: &str,
    target_style: Option<OmenaQueryTargetStyleInsertionContext<'_>>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    value_domain_size: usize,
) -> OmenaQuerySourceDiagnosticV0 {
    let range = parser_range_for_byte_span_with_line_index(source, line_index, reference.byte_span);
    let reference_text = source
        .get(reference.byte_span.start..reference.byte_span.end)
        .unwrap_or_default()
        .trim_matches(['"', '\'', '`']);
    let code = match reference.match_kind {
        OmenaQuerySourceSelectorReferenceMatchKindV0::Exact if reference_text == selector_name => {
            "missingStaticClass"
        }
        OmenaQuerySourceSelectorReferenceMatchKindV0::Exact => "missingResolvedClassValues",
        OmenaQuerySourceSelectorReferenceMatchKindV0::Prefix if reference_text == selector_name => {
            "missingTemplatePrefix"
        }
        OmenaQuerySourceSelectorReferenceMatchKindV0::Prefix => "missingResolvedClassDomain",
    };
    let create_selector = reference
        .target_style_uri
        .as_deref()
        .zip(target_style)
        .filter(|_| {
            matches!(
                reference.match_kind,
                OmenaQuerySourceSelectorReferenceMatchKindV0::Exact
            )
        })
        .and_then(|(target_style_uri, target_style)| {
            summarize_omena_query_missing_selector_diagnostic_with_line_index(
                target_style_uri,
                target_style.source,
                target_style.line_index,
                selector_name,
                range,
            )
            .create_selector
        });
    let suggestion = if code == "missingStaticClass" {
        reference
            .target_style_uri
            .as_deref()
            .and_then(|target_style_uri| {
                closest_selector_name(
                    selector_name,
                    definitions
                        .iter()
                        .filter(|definition| {
                            file_uri_equivalent(definition.uri.as_str(), target_style_uri)
                        })
                        .map(|definition| definition.name.as_str()),
                    3,
                )
            })
    } else {
        None
    };

    OmenaQuerySourceDiagnosticV0 {
        code,
        severity: "warning",
        provenance: omena_query_evidence_graph_provenance![
            "omena-query.source-syntax-index",
            "omena-query.style-selector-definitions",
        ],
        range,
        message: query_source_diagnostic_message(
            code,
            selector_name,
            suggestion.as_deref(),
            value_domain_size,
        ),
        precision: Some(source_diagnostic_precision(
            ValueDomainPrecisionV1::ClassValueResolution,
            FlowPrecisionV1::SourceSelectorReference,
            match code {
                "missingResolvedClassValues" | "missingResolvedClassDomain" => {
                    ContextPrecisionV1::ResolvedClassValueDomain
                }
                _ => ContextPrecisionV1::PerSourceReference,
            },
            usize::from(value_domain_size == 0),
            value_domain_size > 0,
        )),
        suggestion,
        create_selector,
    }
}

fn query_source_diagnostic_message(
    code: &str,
    selector_name: &str,
    suggestion: Option<&str>,
    value_domain_size: usize,
) -> String {
    match code {
        "missingStaticClass" => {
            let hint = suggestion
                .map(|suggestion| format!(" Did you mean '{suggestion}'?"))
                .unwrap_or_default();
            format!("Class '.{selector_name}' not found in target CSS Module.{hint}")
        }
        "missingTemplatePrefix" => {
            format!("No class starting with '{selector_name}' found in target CSS Module.")
        }
        "missingResolvedClassValues" => {
            format!(
                "Missing class for possible value: '{selector_name}'. Analysis reason: analysis preserved multiple finite candidate values. Analysis shape: bounded finite ({value_domain_size})."
            )
        }
        "missingResolvedClassDomain" => {
            format!("No class matched resolved prefix '{selector_name}'.")
        }
        _ => "Source diagnostic reported by omena-query.".to_string(),
    }
}

fn closest_selector_name<'a>(
    target: &str,
    candidates: impl IntoIterator<Item = &'a str>,
    max_distance: usize,
) -> Option<String> {
    let mut best = None::<(&'a str, usize)>;
    for candidate in candidates {
        let current_bound = best
            .map(|(_, distance)| distance.saturating_sub(1))
            .unwrap_or(max_distance);
        let distance = bounded_levenshtein_distance(target, candidate, current_bound);
        if distance <= max_distance
            && best.is_none_or(|(_, best_distance)| distance < best_distance)
        {
            best = Some((candidate, distance));
        }
    }
    best.map(|(candidate, _)| candidate.to_string())
}

fn bounded_levenshtein_distance(left: &str, right: &str, max_distance: usize) -> usize {
    if left == right {
        return 0;
    }
    if left.is_empty() {
        return right.chars().count();
    }
    if right.is_empty() {
        return left.chars().count();
    }

    let left_chars = left.chars().collect::<Vec<_>>();
    let right_chars = right.chars().collect::<Vec<_>>();
    if left_chars.len().abs_diff(right_chars.len()) > max_distance {
        return max_distance + 1;
    }

    let mut previous = (0..=right_chars.len()).collect::<Vec<_>>();
    let mut current = vec![0; right_chars.len() + 1];
    for (left_index, left_char) in left_chars.iter().enumerate() {
        current[0] = left_index + 1;
        let mut row_min = current[0];
        for (right_index, right_char) in right_chars.iter().enumerate() {
            let cost = usize::from(left_char != right_char);
            let value = (current[right_index] + 1)
                .min(previous[right_index + 1] + 1)
                .min(previous[right_index] + cost);
            current[right_index + 1] = value;
            row_min = row_min.min(value);
        }
        if row_min > max_distance {
            return max_distance + 1;
        }
        previous.copy_from_slice(&current);
    }
    previous[right_chars.len()]
}

fn is_query_source_style_module_specifier(specifier: &str) -> bool {
    specifier.contains(".module.") || crate::source::source_specifier_is_style_module(specifier)
}

pub fn resolve_omena_query_source_provider_candidates(
    source_candidates: Vec<OmenaQuerySourceSelectorCandidateV0>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
) -> OmenaQuerySourceProviderCandidateResolutionV0 {
    if definitions.is_empty() {
        return OmenaQuerySourceProviderCandidateResolutionV0 {
            schema_version: "0",
            product: "omena-query.source-provider-candidate-resolution",
            matched: Vec::new(),
            unresolved: Vec::new(),
        };
    }

    let (mut matched, mut unresolved): (Vec<_>, Vec<_>) =
        source_candidates.into_iter().partition(|candidate| {
            definitions.iter().any(|definition| {
                source_selector_candidate_matches_definition(candidate, definition)
            })
        });
    matched.sort();
    unresolved.sort();
    OmenaQuerySourceProviderCandidateResolutionV0 {
        schema_version: "0",
        product: "omena-query.source-provider-candidate-resolution",
        matched,
        unresolved,
    }
}

pub fn resolve_omena_query_style_selector_definitions_for_source_candidate(
    candidate: &OmenaQuerySourceSelectorCandidateV0,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
) -> Vec<OmenaQueryStyleSelectorDefinitionV0> {
    let mut matched = definitions
        .iter()
        .filter(|definition| source_selector_candidate_matches_definition(candidate, definition))
        .cloned()
        .collect::<Vec<_>>();
    matched.sort_by_key(|definition| {
        (
            definition.uri.clone(),
            definition.range.start.line,
            definition.range.start.character,
            definition.name.clone(),
        )
    });
    matched.dedup();
    matched
}

pub fn resolve_omena_query_source_candidate_selector_names(
    candidate: &OmenaQuerySourceSelectorCandidateV0,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    target_style_uri: Option<&str>,
) -> Vec<String> {
    if candidate.kind != "sourceSelectorPrefixReference" {
        return vec![candidate.name.clone()];
    }

    let mut names = definitions
        .iter()
        .filter(|definition| source_selector_candidate_matches_definition(candidate, definition))
        .filter(|definition| {
            candidate
                .target_style_uri
                .as_deref()
                .or(target_style_uri)
                .is_none_or(|target_uri| file_uri_equivalent(target_uri, definition.uri.as_str()))
        })
        .map(|definition| definition.name.clone())
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    names
}

pub fn resolve_omena_query_selector_rename_edits(
    selector_name: &str,
    new_name: &str,
    target_style_uri: Option<&str>,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    references: &[OmenaQuerySourceSelectorReferenceEditTargetV0],
) -> Vec<OmenaQueryWorkspaceTextEditV0> {
    let replacement = new_name.strip_prefix('.').unwrap_or(new_name);
    if !omena_syntax::ident::is_safe_css_identifier(replacement) {
        return Vec::new();
    }
    let direct_key = module_interface::ecmascript_named_export(replacement).is_some();
    let mut spellings = BTreeSet::new();
    for definition in definitions
        .iter()
        .filter(|d| target_style_uri.is_none_or(|uri| file_uri_equivalent(uri, &d.uri)))
    {
        if class_names_match(&definition.name, selector_name) {
            spellings.insert((definition.uri.as_str(), definition.name.as_str()));
        } else if class_names_match(&definition.name, replacement) {
            return Vec::new();
        }
    }
    if spellings.len() > 1
        && spellings
            .iter()
            .map(|(_, key)| key)
            .collect::<BTreeSet<_>>()
            .len()
            > 1
    {
        return Vec::new();
    }
    // A partial rename can leave valid CSS but invalid JS or change a local
    // binding. Refuse the entire edit if a key cannot be expressed in place.
    // One observed expression can produce several public keys. Editing
    // the CSS alone would break the branch that still computes the old key.
    if references.iter().any(|r| {
        matches!(
            r.syntax,
            omena_bridge::SourceKeySyntaxV0::FlowKey | omena_bridge::SourceKeySyntaxV0::Observed
        ) && class_names_match(&r.name, selector_name)
            && source_reference_matches_target_style(r, target_style_uri)
    }) {
        return Vec::new();
    }
    if !direct_key
        && references.iter().any(|r| {
            class_names_match(&r.name, selector_name)
                && source_reference_matches_target_style(r, target_style_uri)
                && !crate::source::source_specifier_is_style_module(&r.uri)
                && matches!(
                    r.syntax,
                    omena_bridge::SourceKeySyntaxV0::Direct
                        | omena_bridge::SourceKeySyntaxV0::NamedComputed
                        | omena_bridge::SourceKeySyntaxV0::ImportShorthand
                )
        })
    {
        return Vec::new();
    }
    let mut edits = definitions
        .iter()
        .filter(|definition| class_names_match(definition.name.as_str(), selector_name))
        .filter(|definition| {
            target_style_uri
                .is_none_or(|target_uri| file_uri_equivalent(target_uri, definition.uri.as_str()))
        })
        .map(|definition| OmenaQueryWorkspaceTextEditV0 {
            uri: definition.uri.clone(),
            range: definition.range,
            new_text: replacement.to_string(),
        })
        .chain(
            references
                .iter()
                .filter(|reference| class_names_match(reference.name.as_str(), selector_name))
                .filter(|reference| {
                    source_reference_matches_target_style(reference, target_style_uri)
                })
                .filter_map(|reference| {
                    Some(OmenaQueryWorkspaceTextEditV0 {
                        uri: reference.uri.clone(),
                        range: reference.range,
                        new_text: match reference.syntax {
                            omena_bridge::SourceKeySyntaxV0::Direct
                            | omena_bridge::SourceKeySyntaxV0::StringContent => {
                                replacement.to_string()
                            }
                            omena_bridge::SourceKeySyntaxV0::Observed
                            | omena_bridge::SourceKeySyntaxV0::FlowKey => return None,
                            omena_bridge::SourceKeySyntaxV0::ImportShorthand => {
                                format!("{replacement} as {}", reference.name)
                            }
                            omena_bridge::SourceKeySyntaxV0::Shorthand => {
                                if direct_key {
                                    format!("{replacement}: {}", reference.name)
                                } else {
                                    format!(
                                        "{}: {}",
                                        serde_json::Value::String(replacement.to_owned()),
                                        reference.name
                                    )
                                }
                            }
                            omena_bridge::SourceKeySyntaxV0::Computed
                            | omena_bridge::SourceKeySyntaxV0::NamedComputed => {
                                serde_json::Value::String(replacement.to_string()).to_string()
                            }
                        },
                    })
                }),
        )
        .collect::<Vec<_>>();
    edits.sort_by_key(|edit| {
        (
            edit.uri.clone(),
            edit.range.start.line,
            edit.range.start.character,
            edit.range.end.line,
            edit.range.end.character,
        )
    });
    edits
}

fn source_selector_candidate_matches_definition(
    candidate: &OmenaQuerySourceSelectorCandidateV0,
    definition: &OmenaQueryStyleSelectorDefinitionV0,
) -> bool {
    if candidate.kind == "sourceMissingModuleKey" {
        return false;
    }
    let selector_matches = if candidate.kind == "sourceSelectorPrefixReference" {
        ClassNameV0::new(definition.name.as_str())
            .decoded()
            .starts_with(ClassNameV0::new(candidate.name.as_str()).decoded())
    } else {
        canonical_class_key(definition.name.as_str())
            == canonical_class_key(candidate.name.as_str())
    };
    selector_matches
        && candidate
            .target_style_uri
            .as_deref()
            .is_none_or(|target_uri| file_uri_equivalent(target_uri, definition.uri.as_str()))
}

fn source_reference_matches_target_style(
    reference: &OmenaQuerySourceSelectorReferenceEditTargetV0,
    target_style_uri: Option<&str>,
) -> bool {
    target_style_uri.is_none_or(|target_uri| {
        reference
            .target_style_uri
            .as_deref()
            .is_none_or(|candidate_target_uri| {
                file_uri_equivalent(candidate_target_uri, target_uri)
            })
    })
}

fn source_selector_occurrences_for_query(
    occurrence_index: &OmenaQuerySourceSelectorOccurrenceIndexV0,
    selector_name: &str,
    target_style_uri: Option<&str>,
) -> Vec<OmenaQuerySourceSelectorOccurrenceV0> {
    let matching_monikers = occurrence_index
        .occurrences
        .iter()
        .filter(|occurrence| class_names_match(occurrence.selector_name.as_str(), selector_name))
        .filter(|occurrence| {
            target_style_uri.is_none_or(|target_uri| {
                occurrence
                    .target_style_uri
                    .as_deref()
                    .is_some_and(|candidate_uri| file_uri_equivalent(candidate_uri, target_uri))
            })
        })
        .map(|occurrence| occurrence.moniker.clone())
        .collect::<BTreeSet<_>>();
    occurrences_for_monikers(&occurrence_index.workspace_index, &matching_monikers)
        .into_iter()
        .filter_map(source_selector_occurrence_from_workspace_occurrence)
        .collect()
}

pub fn summarize_omena_query_workspace_occurrence_index_from_source_occurrences(
    occurrences: &[OmenaQuerySourceSelectorOccurrenceV0],
    ready_surfaces: Vec<&'static str>,
) -> OmenaWorkspaceOccurrenceIndexV0 {
    let occurrences = occurrences
        .iter()
        .map(workspace_occurrence_from_source_occurrence)
        .collect::<Vec<_>>();
    summarize_omena_query_workspace_occurrence_index_from_occurrences(
        occurrences.as_slice(),
        ready_surfaces,
    )
}

pub fn summarize_omena_query_workspace_occurrence_index_from_occurrences(
    occurrences: &[OmenaWorkspaceOccurrenceV0],
    ready_surfaces: Vec<&'static str>,
) -> OmenaWorkspaceOccurrenceIndexV0 {
    let mut by_moniker: BTreeMap<String, Vec<OmenaWorkspaceOccurrenceV0>> = BTreeMap::new();
    let mut by_file: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for occurrence in occurrences {
        let workspace_occurrence = occurrence.clone();
        by_file
            .entry(workspace_occurrence.uri.clone())
            .or_default()
            .insert(workspace_occurrence.moniker.clone());
        by_moniker
            .entry(workspace_occurrence.moniker.clone())
            .or_default()
            .push(workspace_occurrence);
    }
    for occurrences in by_moniker.values_mut() {
        occurrences.sort();
        occurrences.dedup();
    }
    let by_file = by_file
        .into_iter()
        .map(|(uri, monikers)| (uri, monikers.into_iter().collect()))
        .collect::<BTreeMap<_, _>>();
    let moniker_count = by_moniker.len();
    let occurrence_count = by_moniker.values().map(Vec::len).sum();
    OmenaWorkspaceOccurrenceIndexV0 {
        schema_version: "0",
        product: "omena-query.workspace-occurrence-index",
        moniker_count,
        occurrence_count,
        by_moniker,
        by_file,
        ready_surfaces,
    }
}

fn workspace_occurrence_from_source_occurrence(
    occurrence: &OmenaQuerySourceSelectorOccurrenceV0,
) -> OmenaWorkspaceOccurrenceV0 {
    OmenaWorkspaceOccurrenceV0 {
        moniker: occurrence.moniker.clone(),
        uri: occurrence.uri.clone(),
        name: occurrence.selector_name.clone(),
        range: occurrence.range,
        kind: occurrence.kind,
        role: occurrence.role,
        surface: occurrence.source,
        family: Some(OmenaWorkspaceOccurrenceFamilyV0::CssModuleSelector),
        namespace: None,
        target_style_uri: occurrence.target_style_uri.clone(),
        rename_target: occurrence.rename_target,
    }
}

fn source_selector_occurrence_from_workspace_occurrence(
    occurrence: &OmenaWorkspaceOccurrenceV0,
) -> Option<OmenaQuerySourceSelectorOccurrenceV0> {
    (occurrence.family == Some(OmenaWorkspaceOccurrenceFamilyV0::CssModuleSelector)).then(|| {
        OmenaQuerySourceSelectorOccurrenceV0 {
            moniker: occurrence.moniker.clone(),
            uri: occurrence.uri.clone(),
            selector_name: occurrence.name.clone(),
            range: occurrence.range,
            kind: occurrence.kind,
            role: occurrence.role,
            source: occurrence.surface,
            target_style_uri: occurrence.target_style_uri.clone(),
            rename_target: occurrence.rename_target,
        }
    })
}

fn workspace_occurrence_kind_from_source_reference_kind(
    kind: &str,
) -> Option<OmenaWorkspaceOccurrenceKindV0> {
    match kind {
        "sourceModuleImportShorthand" => {
            Some(OmenaWorkspaceOccurrenceKindV0::SourceModuleImportShorthand)
        }
        "sourceModuleShorthand" => Some(OmenaWorkspaceOccurrenceKindV0::SourceModuleShorthand),
        "sourceModuleComputedKey" => Some(OmenaWorkspaceOccurrenceKindV0::SourceModuleComputedKey),
        "sourceModuleFlowKey" => Some(OmenaWorkspaceOccurrenceKindV0::SourceModuleFlowKey),
        "sourceModuleNamedComputedKey" => {
            Some(OmenaWorkspaceOccurrenceKindV0::SourceModuleNamedComputedKey)
        }
        "sourceSelectorStringContent" => {
            Some(OmenaWorkspaceOccurrenceKindV0::SourceSelectorStringContent)
        }
        "sourceSelectorReference" => Some(OmenaWorkspaceOccurrenceKindV0::SourceSelectorReference),
        "sourceSelectorPrefixReference" => {
            Some(OmenaWorkspaceOccurrenceKindV0::SourceSelectorPrefixReference)
        }
        _ => None,
    }
}

fn source_selector_candidate_matches_target_uri(
    candidate: &OmenaQuerySourceSelectorCandidateV0,
    target_style_uri: Option<&str>,
) -> bool {
    target_style_uri.is_none_or(|target_uri| {
        candidate
            .target_style_uri
            .as_deref()
            .is_none_or(|candidate_target_uri| {
                file_uri_equivalent(candidate_target_uri, target_uri)
            })
    })
}

fn source_selector_occurrence_moniker(
    selector_name: &str,
    target_style_uri: Option<&str>,
) -> String {
    omena_workspace_moniker(OmenaWorkspaceMonikerInput::CssModuleSelector {
        target_style_uri,
        selector_name,
    })
}

fn class_names_match(left: &str, right: &str) -> bool {
    ClassNameV0::new(left).same_as(&ClassNameV0::new(right))
}

fn reference_location_role_rank(role: &str) -> u8 {
    match role {
        "definition" => 0,
        "reference" => 1,
        _ => 2,
    }
}

pub(super) fn file_uri_equivalent(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    match (
        file_uri_to_normalized_path(left),
        file_uri_to_normalized_path(right),
    ) {
        (Some(left_path), Some(right_path)) => left_path == right_path,
        _ => false,
    }
}

fn file_uri_to_normalized_path(uri: &str) -> Option<PathBuf> {
    omena_resolver::file_uri::file_uri_to_path(uri)
        .map(omena_resolver::file_uri::normalize_path_lexical)
}

#[cfg(test)]
pub(crate) mod global_class_fallthrough_label_tests {
    use super::{
        omena_query_line_index, summarize_omena_query_global_class_fallthrough_diagnostic,
        summarize_omena_query_unresolved_source_reference_diagnostic,
    };
    use crate::{
        FactPrecision, FlowPrecisionV1, OmenaQuerySourceSelectorReferenceFactV0,
        OmenaQuerySourceSelectorReferenceMatchKindV0, OmenaQuerySourceSelectorReferenceSurfaceV0,
        ParserByteSpanV0, ParserRangeV0, WorldAssumptionV1,
    };

    pub(crate) fn empty_resolved_class_domain_precision_fixture() -> Result<FactPrecision, String> {
        let source = "empty-${suffix}";
        let reference = OmenaQuerySourceSelectorReferenceFactV0 {
            syntax: Default::default(),
            byte_span: ParserByteSpanV0 {
                start: 0,
                end: source.len(),
            },
            selector_name: None,
            match_kind: OmenaQuerySourceSelectorReferenceMatchKindV0::Prefix,
            target_style_uri: Some("file:///workspace/Empty.module.css".to_string()),
            surface: OmenaQuerySourceSelectorReferenceSurfaceV0::OmenaQuerySourceSyntaxIndex,
        };
        let diagnostic = summarize_omena_query_unresolved_source_reference_diagnostic(
            source,
            &omena_query_line_index(source),
            &reference,
            "empty-",
            None,
            &[],
            0,
        );
        if diagnostic.code != "missingResolvedClassDomain" {
            return Err("empty-domain fixture changed diagnostic code".to_string());
        }
        let precision = diagnostic
            .precision
            .ok_or_else(|| "empty domain precision".to_string())?;
        Ok(omena_query_core::fact_precision_from_analysis_precision(
            &precision,
        ))
    }

    #[test]
    fn message_shows_decoded_non_ascii_global_filename() -> Result<(), String> {
        let diagnostic = summarize_omena_query_global_class_fallthrough_diagnostic(
            "chip",
            "file:///ws/%EC%83%98%ED%94%8C%EB%B0%B0%EB%84%88.css",
            "file:///ws/App.module.css",
            ".root {}\n",
            ParserRangeV0::default(),
        );
        assert!(
            diagnostic.message.contains("샘플배너.css"),
            "{}",
            diagnostic.message
        );
        assert!(
            !diagnostic.message.contains("%EC"),
            "{}",
            diagnostic.message
        );
        let precision = diagnostic
            .precision
            .ok_or_else(|| "fallthrough precision".to_string())?;
        assert_eq!(precision.axes.flow(), FlowPrecisionV1::GlobalClassUniverse);
        assert_eq!(precision.axes.world_assumption(), WorldAssumptionV1::Open);
        assert_eq!(
            omena_query_core::fact_precision_from_analysis_precision(&precision),
            FactPrecision::Heuristic,
        );
        Ok(())
    }

    #[test]
    fn empty_resolved_class_domain_derives_unknown_precision() -> Result<(), String> {
        let effective = empty_resolved_class_domain_precision_fixture()?;
        assert_eq!(effective, FactPrecision::Unknown);
        assert!(!effective.satisfies(FactPrecision::Conservative));
        Ok(())
    }
}

#[cfg(test)]
mod class_reference_identity_tests {
    use super::*;

    #[test]
    fn references_join_cross_spelling_names_in_direct_and_indexed_paths() {
        let style_uri = "file:///workspace/App.module.css";
        let source_uri = "file:///workspace/App.tsx";
        let definitions = vec![OmenaQueryStyleSelectorDefinitionV0 {
            uri: style_uri.to_string(),
            name: r"\62 tn".to_string(),
            range: ParserRangeV0::default(),
        }];
        let references = vec![OmenaQuerySourceSelectorReferenceCandidateV0 {
            uri: source_uri.to_string(),
            kind: "sourceSelectorReference",
            name: "btn".to_string(),
            range: ParserRangeV0::default(),
            source: "omenaQuerySourceSyntaxIndex",
            target_style_uri: Some(style_uri.to_string()),
        }];

        let direct = summarize_omena_query_refs_for_class(
            r"\62 tn",
            Some(style_uri),
            true,
            definitions.as_slice(),
            references.as_slice(),
        );
        let occurrence_index = summarize_omena_query_source_selector_occurrence_index(
            definitions.as_slice(),
            references.as_slice(),
        );
        let indexed = summarize_omena_query_refs_for_class_from_occurrence_index(
            r"\62 tn",
            Some(style_uri),
            true,
            definitions.as_slice(),
            &occurrence_index,
        );

        for summary in [direct, indexed] {
            assert_eq!(summary.location_count, 2);
            assert!(
                summary
                    .locations
                    .iter()
                    .any(|location| { location.role == "reference" && location.uri == source_uri })
            );
        }
    }
}

#[cfg(test)]
mod custom_property_moniker_identity_tests {
    use super::*;

    #[test]
    fn monikers_decode_custom_property_escapes_without_folding_case() {
        let moniker = |name| {
            omena_workspace_moniker(OmenaWorkspaceMonikerInput::CssCustomProperty {
                workspace_folder_uri: Some("file:///workspace"),
                name,
            })
        };

        assert_eq!(moniker(r"--f\6f o"), moniker("--foo"));
        assert_ne!(moniker("--FOO"), moniker("--foo"));
    }
}

#[cfg(test)]
#[path = "source_refs_precision_probes.rs"]
mod precision_probe_tests;
