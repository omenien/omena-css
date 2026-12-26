use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{
    ImportDialectSemanticsV0, ImportOccurrenceIdV0, ModuleInstanceKeyV0,
    ParsedImportOccurrenceFactV0, collect_import_occurrence_facts_from_cst, parse,
};
use serde::Serialize;

use crate::TransformBundleModuleInputV0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OccurrenceAdjacencyEdgeV0 {
    pub occurrence: ImportOccurrenceIdV0,
    pub source_specifier: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ModuleInstanceKeyV0>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OccurrenceAdjacencyGraphV0 {
    pub module_edges: BTreeMap<ModuleInstanceKeyV0, Vec<OccurrenceAdjacencyEdgeV0>>,
    pub preserved_occurrence_edge_count: usize,
    pub collapsed_once_edge_count: usize,
}

impl OccurrenceAdjacencyGraphV0 {
    pub fn edges_for(&self, importer: &ModuleInstanceKeyV0) -> &[OccurrenceAdjacencyEdgeV0] {
        BTreeMap::get(&self.module_edges, importer).map_or(&[], |edges| edges.as_slice())
    }
}

pub fn build_occurrence_aware_adjacency_v0(
    modules: &[TransformBundleModuleInputV0],
) -> OccurrenceAdjacencyGraphV0 {
    let parsed = modules
        .iter()
        .map(|input| {
            let importer = input.module_instance_key().ok()?;
            let tree = parse(&input.source, input.dialect);
            let facts = collect_import_occurrence_facts_from_cst(&input.source, &tree, &importer);
            Some((importer, facts))
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    project_adjacency(
        parsed.iter().map(|(k, v)| (k.clone(), v.as_slice())),
        None,
        &[],
    )
}

impl crate::TransformBundleLinkerProjectionV0 {
    pub(crate) fn adjacency(
        &self,
        decisions: Option<&[crate::TransformBundleResolvedDependencyV0]>,
    ) -> OccurrenceAdjacencyGraphV0 {
        project_adjacency(
            self.imports.iter().map(|(k, v)| (k.clone(), v.as_slice())),
            decisions,
            self.inputs(),
        )
    }
    /// Projects only recorded decisions. Missing or ambiguous requests keep
    /// their own source occurrences and have no selected target.
    pub fn resolved_occurrence_adjacency(
        &self,
        decisions: &[crate::TransformBundleResolvedDependencyV0],
    ) -> OccurrenceAdjacencyGraphV0 {
        self.adjacency(Some(decisions))
    }
    /// Bind the parser occurrence to the linker's exact edge. The output
    /// writer checks the current document against this evidence before use.
    pub(crate) fn bind_occurrences(
        &self,
        mut linked: crate::LinkedStylesheetWithEmissionItemsV0,
    ) -> Result<crate::LinkedStylesheetWithEmissionItemsV0, crate::TransformBundleLinkErrorV0> {
        linked.revisions.clone_from(&self.revisions);
        let expected = import_edges(self.inputs());
        let mut grouped = BTreeMap::<_, Vec<_>>::new();
        for edge in &mut linked.linked_stylesheet.emission_plan.dependency_facts {
            if is_import(edge.edge_kind) {
                grouped
                    .entry(edge.from_module.clone())
                    .or_default()
                    .push(edge);
            }
        }
        for (id, mut selected) in grouped {
            let facts = self.imports.get(&id).map_or(&[][..], Vec::as_slice);
            let current = expected.get(&id).map_or(&[][..], Vec::as_slice);
            if !self.revisions.contains_key(&id) {
                // A legacy projection has no source evidence. It can still link,
                // but cannot authorize an ordered writer.
                continue;
            }
            selected.sort_by_key(|e| e.import_ordinal);
            if facts.len() != selected.len()
                || current.len() != facts.len()
                || selected
                    .windows(2)
                    .any(|pair| pair[0].import_ordinal == pair[1].import_ordinal)
            {
                return Err(crate::TransformBundleLinkErrorV0::InvalidEmissionPlan {
                    reason: format!(
                        "import occurrence count or ordinal mismatch in {}",
                        id.module().as_str()
                    ),
                });
            }
            for ((edge, fact), request) in selected.into_iter().zip(facts).zip(current) {
                if request.import_ordinal != Some(edge.import_ordinal)
                    || request.kind != edge.edge_kind
                    || edge.import_source != fact.source
                    || !matches_dialect(edge.edge_kind, fact.occurrence.dialect())
                {
                    return Err(crate::TransformBundleLinkErrorV0::InvalidEmissionPlan {
                        reason: format!(
                            "import occurrence provenance mismatch in {}",
                            id.module().as_str()
                        ),
                    });
                }
                edge.occurrence = Some(fact.occurrence.clone());
            }
        }
        Ok(linked)
    }
}

fn import_edges(
    inputs: &[crate::LinkerInputV0],
) -> BTreeMap<&ModuleInstanceKeyV0, Vec<&crate::LinkerDependencyEdgeV0>> {
    inputs
        .iter()
        .map(|input| {
            let mut imports = input
                .dependency_edges
                .iter()
                .filter(|e| is_import(e.kind))
                .collect::<Vec<_>>();
            imports.sort_by_key(|e| e.import_ordinal);
            (&input.instance, imports)
        })
        .collect()
}

/// The CST owns import spans and dialect. Rebase only the importer when the
/// same parsed document is instantiated under multiple Sass configurations.
pub(crate) fn project_adjacency<'a>(
    modules: impl Iterator<Item = (ModuleInstanceKeyV0, &'a [ParsedImportOccurrenceFactV0])> + Clone,
    decisions: Option<&[crate::TransformBundleResolvedDependencyV0]>,
    inputs: &[crate::LinkerInputV0],
) -> OccurrenceAdjacencyGraphV0 {
    let mut known = BTreeMap::<String, Vec<ModuleInstanceKeyV0>>::new();
    for (id, _) in modules.clone() {
        known
            .entry(id.module().as_str().to_owned())
            .or_default()
            .push(id);
    }
    let expected = import_edges(inputs);
    let mut per_importer = BTreeMap::<_, Vec<_>>::new();
    for decision in decisions
        .unwrap_or_default()
        .iter()
        .filter(|e| is_import(e.edge_kind))
    {
        per_importer
            .entry(&decision.source_instance)
            .or_default()
            .push(decision);
    }
    let mut graph = OccurrenceAdjacencyGraphV0::default();
    for (importer, facts) in modules {
        let mut seen_once_targets = BTreeSet::new();
        let mut edges = Vec::with_capacity(facts.len());
        // Link ordinals also include composes, ICSS and @value. Match in
        // parser order among import edges, then validate spelling and kind.
        let mut selected = per_importer.remove(&importer).unwrap_or_default();
        selected.sort_by_key(|edge| edge.import_ordinal);
        let current = expected.get(&importer).map_or(&[][..], Vec::as_slice);
        let ordered = selected.len() == facts.len()
            && current.len() == facts.len()
            && selected.iter().zip(current).all(|(edge, request)| {
                edge.import_ordinal.is_some()
                    && edge.import_ordinal == request.import_ordinal
                    && edge.edge_kind == request.kind
                    && edge.import_source == request.import_source
            })
            && selected
                .windows(2)
                .all(|pair| pair[0].import_ordinal != pair[1].import_ordinal);
        for (i, fact) in facts.iter().enumerate() {
            let occ = &fact.occurrence;
            let target = if decisions.is_some() {
                selected
                    .get(i)
                    .filter(|edge| {
                        ordered
                            && edge.import_source == fact.source
                            && matches_dialect(edge.edge_kind, occ.dialect())
                            && edge.resolution.attempt_state == "attempted"
                            && edge.resolution.candidate_count > 0
                    })
                    .and_then(|edge| edge.resolution.target_instance.as_ref())
                    .filter(|id| {
                        known
                            .get(id.module().as_str())
                            .is_some_and(|all| all.contains(id))
                    })
                    .cloned()
            } else {
                resolve_target_instance(importer.module().as_str(), &fact.source, &known)
            };
            if occ.semantics() == ImportDialectSemanticsV0::Once
                && let Some(id) = &target
                && !seen_once_targets.insert((id.clone(), occ.context().clone()))
            {
                graph.collapsed_once_edge_count += 1;
                continue;
            }
            graph.preserved_occurrence_edge_count += 1;
            edges.push(OccurrenceAdjacencyEdgeV0 {
                occurrence: ImportOccurrenceIdV0::new(
                    importer.clone(),
                    occ.range_start(),
                    occ.range_end(),
                    occ.ordinal(),
                    occ.dialect(),
                    occ.context().clone(),
                ),
                source_specifier: fact.source.clone(),
                target,
            });
        }
        graph
            .module_edges
            .entry(importer)
            .or_default()
            .extend(edges);
    }
    graph
}

pub(crate) fn is_import(edge: crate::TransformBundleEdgeKind) -> bool {
    use crate::TransformBundleEdgeKind as E;
    matches!(
        edge,
        E::CssImport | E::LessImport | E::SassImport | E::SassUse | E::SassForward
    )
}

pub(crate) fn matches_dialect(
    edge: crate::TransformBundleEdgeKind,
    dialect: omena_parser::ImportOccurrenceDialectV0,
) -> bool {
    use crate::TransformBundleEdgeKind as E;
    use omena_parser::ImportOccurrenceDialectV0 as D;
    matches!(
        (edge, dialect),
        (E::CssImport, D::CssImport)
            | (E::LessImport, D::LessImportOnce | D::LessImportMultiple)
            | (E::SassImport, D::SassImport | D::SassPlainCssImport)
            | (E::SassUse, D::SassUse)
            | (E::SassForward, D::SassForward)
    )
}

pub(crate) fn resolve_target_instance(
    importer_path: &str,
    specifier: &str,
    known: &BTreeMap<String, Vec<ModuleInstanceKeyV0>>,
) -> Option<ModuleInstanceKeyV0> {
    // Inferred projections can disclose an unknown target but cannot choose
    // between configurations or retry a relative request from another root.
    crate::resolve_imported_module_instance(importer_path, specifier, known)
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    #[allow(clippy::expect_used, reason = "fixed module paths in test fixtures")]
    fn fixture_key(
        input: &crate::TransformBundleModuleInputV0,
    ) -> omena_parser::ModuleInstanceKeyV0 {
        input
            .module_instance_key()
            .expect("fixture has a canonical path")
    }
    use super::*;
    use crate::StyleDialect;
    use omena_parser::{ConfigurationHashV0, ImportOccurrenceDialectV0};

    fn module_input(
        source_path: &str,
        source: &str,
        dialect: StyleDialect,
    ) -> TransformBundleModuleInputV0 {
        TransformBundleModuleInputV0 {
            source_path: source_path.to_string(),
            source: source.to_string(),
            dialect,
            configuration_hash: ConfigurationHashV0::none(),
        }
    }

    #[test]
    fn once_aliases_collapse_only_after_unambiguous_selection() {
        let entry = module_input(
            "src/entry.scss",
            r#"@use "./tokens.scss" as a; @use "./dir/../tokens.scss" as b;"#,
            StyleDialect::Scss,
        );
        let tokens = module_input("src/tokens.scss", "$t:red", StyleDialect::Scss);
        let blue = tokens
            .clone()
            .with_configuration_hash(ConfigurationHashV0::new("with:blue"));
        let single = build_occurrence_aware_adjacency_v0(&[entry.clone(), tokens.clone()]);
        assert_eq!(single.collapsed_once_edge_count, 1);
        for files in [
            vec![entry.clone(), tokens.clone(), blue.clone()],
            vec![blue, tokens, entry.clone()],
            vec![entry.clone()],
        ] {
            let graph = build_occurrence_aware_adjacency_v0(&files);
            let edges = graph.edges_for(&fixture_key(&entry));
            assert_eq!(edges.len(), 2);
            assert!(edges.iter().all(|e| e.target.is_none()));
            assert_eq!(graph.collapsed_once_edge_count, 0);
        }
    }

    #[test]
    fn relative_missing_requests_cannot_escape_to_a_workspace_name() {
        let entry = module_input(
            "src/entry.css",
            r#"@import "./theme.css"; @import "./theme.css";"#,
            StyleDialect::Css,
        );
        let theme = module_input("theme.css", ".t{}", StyleDialect::Css);
        let graph = build_occurrence_aware_adjacency_v0(&[entry.clone(), theme]);
        let edges = graph.edges_for(&fixture_key(&entry));
        assert_eq!(edges.len(), 2);
        assert!(edges.iter().all(|e| e.target.is_none()));
        for specifier in ["", ".", "..", "./", "../", "broken\0.css"] {
            assert!(
                resolve_target_instance("src/entry.css", specifier, &BTreeMap::new()).is_none()
            );
        }
        let root = module_input(
            "file:///entry.css",
            r#"@import "./theme.css";"#,
            StyleDialect::Css,
        );
        let target = module_input("file:///theme.css", ".t{}", StyleDialect::Css);
        let graph = build_occurrence_aware_adjacency_v0(&[root.clone(), target.clone()]);
        assert_eq!(
            graph.edges_for(&fixture_key(&root))[0].target,
            Some(fixture_key(&target))
        );
    }

    #[test]
    fn parsed_projection_retains_context_and_explicit_target_per_occurrence() {
        use crate::{
            TransformBundleDependencyResolutionV0 as R, TransformBundleEdgeKind as E,
            TransformBundleParsedModuleInputV0 as M, TransformBundleResolvedDependencyV0 as D,
            project_omena_transform_bundle_linker_and_emission_items_from_parsed_modules_with_instance_reachability as project,
        };
        let doc = |path: &str, text: &str| {
            M::from_document(
                path,
                &omena_parser::ParsedStyleDocumentV0::new(text, StyleDialect::Css),
            )
        };
        let main = doc(
            "src/main.css",
            r#"@import "alias" layer(a); @import "alias" layer(b) screen;"#,
        );
        let target = doc("src/theme.css", ".t{}").with_configuration_hashes(vec![
            ConfigurationHashV0::new("blue"),
            ConfigurationHashV0::new("red"),
        ]);
        let keys = target.module_instance_keys();
        let importer = main.module_instance_keys()[0].clone();
        let projection = project(&[main, target], &[]);
        let decide = |n: u32, k: usize| {
            D::new(
                importer.clone(),
                E::CssImport,
                "alias",
                Some(n),
                R::attempted(vec!["selected"], "inGraphExact", 1, Some(keys[k].clone())),
            )
        };
        let a = projection
            .linker_projection()
            .resolved_occurrence_adjacency(&[decide(1, 0), decide(0, 1)]);
        let edges = a.edges_for(&importer);
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[0].target.as_ref(), Some(&keys[1]));
        assert_eq!(edges[1].target.as_ref(), Some(&keys[0]));
        assert_eq!(edges[1].occurrence.context().layer.as_deref(), Some("b"));
        assert_eq!(
            edges[1].occurrence.context().media.as_deref(),
            Some("screen")
        );
        let stale = projection
            .linker_projection()
            .resolved_occurrence_adjacency(&[decide(1, 0), decide(2, 1)]);
        assert!(
            stale
                .edges_for(&importer)
                .iter()
                .all(|e| e.target.is_none())
        );
        let duplicate = projection
            .linker_projection()
            .resolved_occurrence_adjacency(&[decide(0, 0), decide(0, 1)]);
        assert!(
            duplicate
                .edges_for(&importer)
                .iter()
                .all(|e| e.target.is_none())
        );
    }

    #[test]
    fn css_repeated_imports_preserve_distinct_occurrence_contexts() {
        let entry = module_input(
            "src/entry.css",
            r#"@import "./theme.css" layer(base);
@import "./theme.css" layer(overrides) supports(display: grid) screen;
.entry { color: black; }"#,
            StyleDialect::Css,
        );
        let theme = module_input("src/theme.css", ".t { color: blue; }", StyleDialect::Css);

        let graph = build_occurrence_aware_adjacency_v0(&[entry.clone(), theme.clone()]);
        let edges = graph.edges_for(&fixture_key(&entry));
        assert_eq!(edges.len(), 2);
        assert_eq!(graph.preserved_occurrence_edge_count, 2);
        assert_eq!(graph.collapsed_once_edge_count, 0);

        assert_eq!(edges[0].occurrence.ordinal(), 0);
        assert_eq!(edges[0].occurrence.context().layer.as_deref(), Some("base"));
        assert_eq!(edges[0].target, Some(fixture_key(&theme)));

        assert_eq!(edges[1].occurrence.ordinal(), 1);
        assert_eq!(
            edges[1].occurrence.context().layer.as_deref(),
            Some("overrides")
        );
        assert_eq!(
            edges[1].occurrence.context().supports.as_deref(),
            Some("display: grid")
        );
        assert_eq!(
            edges[1].occurrence.context().media.as_deref(),
            Some("screen")
        );
        assert_eq!(edges[1].target, Some(fixture_key(&theme)));
    }

    #[test]
    fn sass_use_and_less_once_collapse_while_less_multiple_preserves_occurrences() {
        let scss_entry = module_input(
            "src/app.scss",
            r#"@use "./tokens.scss" as t1;
@use "./tokens.scss" as t2;
.app { color: red; }"#,
            StyleDialect::Scss,
        );
        let tokens = module_input("src/tokens.scss", "$c: red;", StyleDialect::Scss);
        let scss_graph = build_occurrence_aware_adjacency_v0(&[scss_entry.clone(), tokens]);
        assert_eq!(scss_graph.edges_for(&fixture_key(&scss_entry)).len(), 1);
        assert_eq!(scss_graph.collapsed_once_edge_count, 1);

        let less_entry = module_input(
            "src/app.less",
            r#"@import (multiple) "./part.less";
@import (multiple) "./part.less";
.app { color: green; }"#,
            StyleDialect::Less,
        );
        let part = module_input("src/part.less", ".p { margin: 0; }", StyleDialect::Less);
        let less_graph = build_occurrence_aware_adjacency_v0(&[less_entry.clone(), part]);
        let less_edges = less_graph.edges_for(&fixture_key(&less_entry));
        assert_eq!(less_edges.len(), 2);
        assert_eq!(
            less_edges[0].occurrence.dialect(),
            ImportOccurrenceDialectV0::LessImportMultiple
        );
        assert_eq!(less_graph.collapsed_once_edge_count, 0);
    }

    #[test]
    fn link_projection_set_populates_occurrence_adjacency_without_extra_parses() {
        let entry = module_input(
            "src/entry.css",
            r#"@import "./theme.css" layer(base);
@import "./theme.css" layer(overrides) screen;
.entry { color: black; }"#,
            StyleDialect::Css,
        );
        let theme = module_input("src/theme.css", ".t { color: blue; }", StyleDialect::Css);
        let projection = crate::project_omena_transform_bundle_linker_and_emission_items(
            &[entry.clone(), theme.clone()],
            &[],
        );
        let edges = projection
            .occurrence_adjacency()
            .edges_for(&fixture_key(&entry));
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[0].occurrence.context().layer.as_deref(), Some("base"));
        assert_eq!(
            edges[1].occurrence.context().layer.as_deref(),
            Some("overrides")
        );
        assert_eq!(
            edges[1].occurrence.context().media.as_deref(),
            Some("screen")
        );
    }
}
