use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{
    ImportDialectSemanticsV0, ImportOccurrenceIdV0, ModuleIdV0, ModuleInstanceKeyV0, ParseResult,
    collect_import_occurrence_facts_from_cst, parse,
};
use serde::Serialize;

use crate::TransformBundleModuleInputV0;

pub(crate) fn resolve_relative_module_path(importer_path: &str, specifier: &str) -> String {
    if specifier.starts_with('/')
        || specifier.starts_with("file://")
        || specifier.starts_with("pkg:")
        || specifier.starts_with("sass:")
    {
        return ModuleIdV0::from_resolved_canonical(specifier)
            .as_str()
            .to_string();
    }
    let parent = match importer_path.rfind('/') {
        Some(idx) => &importer_path[..idx],
        None => "",
    };
    let combined = if parent.is_empty() {
        specifier.to_string()
    } else {
        format!("{parent}/{specifier}")
    };
    ModuleIdV0::from_resolved_canonical(combined)
        .as_str()
        .to_string()
}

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
    let parsed_entries = modules
        .iter()
        .map(|module| (module, parse(module.source.as_str(), module.dialect)))
        .collect::<Vec<_>>();
    let parsed_refs = parsed_entries
        .iter()
        .map(|(module, parsed)| (*module, parsed))
        .collect::<Vec<_>>();
    build_occurrence_aware_adjacency_from_parsed_v0(parsed_refs.as_slice())
}

pub(crate) fn build_occurrence_aware_adjacency_from_parsed_v0(
    modules: &[(&TransformBundleModuleInputV0, &ParseResult)],
) -> OccurrenceAdjacencyGraphV0 {
    let mut known_by_canonical = BTreeMap::<String, ModuleInstanceKeyV0>::new();
    for (module, _) in modules {
        let instance = module.module_instance_key();
        known_by_canonical.insert(instance.module().as_str().to_string(), instance);
    }

    let mut module_edges = BTreeMap::<ModuleInstanceKeyV0, Vec<OccurrenceAdjacencyEdgeV0>>::new();
    let mut preserved_occurrence_edge_count = 0usize;
    let mut collapsed_once_edge_count = 0usize;

    for (module, parsed) in modules {
        let importer = module.module_instance_key();
        let facts =
            collect_import_occurrence_facts_from_cst(module.source.as_str(), parsed, &importer);
        let mut seen_once_targets = BTreeSet::<(Option<ModuleInstanceKeyV0>, String)>::new();
        let mut edges = Vec::new();
        for fact in facts {
            let resolved_target = resolve_target_instance(
                module.source_path.as_str(),
                fact.source.as_str(),
                &known_by_canonical,
            );
            match fact.occurrence.semantics() {
                ImportDialectSemanticsV0::Once => {
                    let dedup_token = (resolved_target.clone(), fact.source.clone());
                    if !seen_once_targets.insert(dedup_token) {
                        collapsed_once_edge_count = collapsed_once_edge_count.saturating_add(1);
                        continue;
                    }
                }
                ImportDialectSemanticsV0::Occurrence => {}
            }
            preserved_occurrence_edge_count = preserved_occurrence_edge_count.saturating_add(1);
            edges.push(OccurrenceAdjacencyEdgeV0 {
                occurrence: fact.occurrence,
                source_specifier: fact.source,
                target: resolved_target,
            });
        }
        module_edges.insert(importer, edges);
    }

    OccurrenceAdjacencyGraphV0 {
        module_edges,
        preserved_occurrence_edge_count,
        collapsed_once_edge_count,
    }
}

pub(crate) fn resolve_target_instance(
    importer_path: &str,
    specifier: &str,
    known_by_canonical: &BTreeMap<String, ModuleInstanceKeyV0>,
) -> Option<ModuleInstanceKeyV0> {
    let resolved_path = resolve_relative_module_path(importer_path, specifier);
    if let Some(found) = BTreeMap::get(known_by_canonical, resolved_path.as_str()) {
        return Some(found.clone());
    }
    let direct = ModuleIdV0::from_resolved_canonical(specifier);
    BTreeMap::get(known_by_canonical, direct.as_str()).cloned()
}

#[cfg(test)]
mod tests {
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
        let edges = graph.edges_for(&entry.module_instance_key());
        assert_eq!(edges.len(), 2);
        assert_eq!(graph.preserved_occurrence_edge_count, 2);
        assert_eq!(graph.collapsed_once_edge_count, 0);

        assert_eq!(edges[0].occurrence.ordinal(), 0);
        assert_eq!(edges[0].occurrence.context().layer.as_deref(), Some("base"));
        assert_eq!(edges[0].target, Some(theme.module_instance_key()));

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
        assert_eq!(edges[1].target, Some(theme.module_instance_key()));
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
        assert_eq!(
            scss_graph
                .edges_for(&scss_entry.module_instance_key())
                .len(),
            1
        );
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
        let less_edges = less_graph.edges_for(&less_entry.module_instance_key());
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
            .edges_for(&entry.module_instance_key());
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
