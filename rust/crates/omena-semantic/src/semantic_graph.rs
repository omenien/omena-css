use std::collections::BTreeMap;

use omena_parser::{ImportOccurrenceContextV0, ImportOccurrenceDialectV0, ModuleIdV0};
use omena_syntax::ident::CanonicalCustomPropertyNameV0;

use crate::{
    CssModulesCrossFileStyleFactsV0, EngineInputV2, SassModuleGraphEdgeFactV0,
    StyleSemanticGraphSummaryV0, summarize_style_semantic_graph_from_source,
};

/// Snapshot-local opaque dense node index.
///
/// Intentionally does NOT implement `Serialize` or `Deserialize` so arena
/// indices can never leak into wire/summary payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemanticNodeIdV0 {
    snapshot_id: u64,
    index: u32,
}

impl SemanticNodeIdV0 {
    pub(crate) const fn new(snapshot_id: u64, index: u32) -> Self {
        Self { snapshot_id, index }
    }

    pub const fn snapshot_id(self) -> u64 {
        self.snapshot_id
    }

    pub const fn index(self) -> usize {
        self.index as usize
    }
}

/// Snapshot-local opaque dense edge index.
///
/// Intentionally does NOT implement `Serialize` or `Deserialize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemanticEdgeIdV0 {
    snapshot_id: u64,
    index: u32,
}

impl SemanticEdgeIdV0 {
    pub(crate) const fn new(snapshot_id: u64, index: u32) -> Self {
        Self { snapshot_id, index }
    }

    pub const fn snapshot_id(self) -> u64 {
        self.snapshot_id
    }

    pub const fn index(self) -> usize {
        self.index as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticGraphErrorV0 {
    CrossSnapshotNode {
        expected_snapshot: u64,
        actual_snapshot: u64,
    },
    CrossSnapshotEdge {
        expected_snapshot: u64,
        actual_snapshot: u64,
    },
    OutOfBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticNodeV0 {
    StyleModule {
        module_id: ModuleIdV0,
    },
    ClassSymbol {
        module_id: ModuleIdV0,
        symbol: String,
    },
    CustomProperty {
        module_id: ModuleIdV0,
        name: CanonicalCustomPropertyNameV0,
    },
    SourceClassSite {
        source_path: String,
        module_id: ModuleIdV0,
        symbol: String,
        start_byte: usize,
        end_byte: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticEdgeKindV0 {
    DeclaresClass,
    DeclaresCustomProperty,
    ComposesClass,
    ImportsModule {
        dialect: ImportOccurrenceDialectV0,
        context: ImportOccurrenceContextV0,
    },
    SourceReferencesClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticEdgeV0 {
    pub from: SemanticNodeIdV0,
    pub to: SemanticNodeIdV0,
    pub kind: SemanticEdgeKindV0,
}

#[derive(Debug, Clone)]
pub struct SemanticGraphV0 {
    snapshot_id: u64,
    nodes: Vec<SemanticNodeV0>,
    edges: Vec<SemanticEdgeV0>,
    outgoing_by_node: Vec<Vec<u32>>,
    incoming_by_node: Vec<Vec<u32>>,
    module_nodes: BTreeMap<ModuleIdV0, u32>,
    class_nodes: BTreeMap<(ModuleIdV0, String), u32>,
    derived_summary_view: Option<StyleSemanticGraphSummaryV0>,
}

fn canonical_module_id(raw_path: &str) -> ModuleIdV0 {
    let resolved = omena_resolver::canonicalize_module_id_v0(raw_path);
    ModuleIdV0::from_resolved_canonical(resolved.canonical_id())
}

impl SemanticGraphV0 {
    pub fn new(snapshot_id: u64) -> Self {
        Self {
            snapshot_id,
            nodes: Vec::new(),
            edges: Vec::new(),
            outgoing_by_node: Vec::new(),
            incoming_by_node: Vec::new(),
            module_nodes: BTreeMap::new(),
            class_nodes: BTreeMap::new(),
            derived_summary_view: None,
        }
    }

    pub const fn snapshot_id(&self) -> u64 {
        self.snapshot_id
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn summary_view(&self) -> Option<&StyleSemanticGraphSummaryV0> {
        self.derived_summary_view.as_ref()
    }

    pub fn node(&self, id: SemanticNodeIdV0) -> Result<&SemanticNodeV0, SemanticGraphErrorV0> {
        if id.snapshot_id != self.snapshot_id {
            return Err(SemanticGraphErrorV0::CrossSnapshotNode {
                expected_snapshot: self.snapshot_id,
                actual_snapshot: id.snapshot_id,
            });
        }
        <[SemanticNodeV0]>::get(&self.nodes, id.index()).ok_or(SemanticGraphErrorV0::OutOfBounds)
    }

    pub fn edge(&self, id: SemanticEdgeIdV0) -> Result<&SemanticEdgeV0, SemanticGraphErrorV0> {
        if id.snapshot_id != self.snapshot_id {
            return Err(SemanticGraphErrorV0::CrossSnapshotEdge {
                expected_snapshot: self.snapshot_id,
                actual_snapshot: id.snapshot_id,
            });
        }
        <[SemanticEdgeV0]>::get(&self.edges, id.index()).ok_or(SemanticGraphErrorV0::OutOfBounds)
    }

    pub fn intern_module(&mut self, module_id: ModuleIdV0) -> SemanticNodeIdV0 {
        let Self {
            snapshot_id,
            nodes,
            outgoing_by_node,
            incoming_by_node,
            module_nodes,
            ..
        } = self;
        if let Some(&existing) = BTreeMap::get(module_nodes, &module_id) {
            return SemanticNodeIdV0::new(*snapshot_id, existing);
        }
        let idx = nodes.len() as u32;
        nodes.push(SemanticNodeV0::StyleModule {
            module_id: module_id.clone(),
        });
        outgoing_by_node.push(Vec::new());
        incoming_by_node.push(Vec::new());
        module_nodes.insert(module_id, idx);
        SemanticNodeIdV0::new(*snapshot_id, idx)
    }

    pub fn intern_class_symbol(
        &mut self,
        module_id: ModuleIdV0,
        symbol: impl Into<String>,
    ) -> SemanticNodeIdV0 {
        let symbol = symbol.into();
        let module_node = self.intern_module(module_id.clone());
        let lookup = (module_id.clone(), symbol.clone());
        let Self {
            snapshot_id,
            nodes,
            outgoing_by_node,
            incoming_by_node,
            class_nodes,
            ..
        } = self;
        if let Some(&existing) = BTreeMap::get(class_nodes, &lookup) {
            return SemanticNodeIdV0::new(*snapshot_id, existing);
        }
        let idx = nodes.len() as u32;
        nodes.push(SemanticNodeV0::ClassSymbol { module_id, symbol });
        outgoing_by_node.push(Vec::new());
        incoming_by_node.push(Vec::new());
        class_nodes.insert(lookup, idx);
        let class_id = SemanticNodeIdV0::new(*snapshot_id, idx);
        let _ = self.add_edge(module_node, class_id, SemanticEdgeKindV0::DeclaresClass);
        class_id
    }

    pub fn add_source_class_reference(
        &mut self,
        source_path: impl Into<String>,
        module_id: ModuleIdV0,
        symbol: impl Into<String>,
        start_byte: usize,
        end_byte: usize,
    ) -> Result<SemanticNodeIdV0, SemanticGraphErrorV0> {
        let symbol = symbol.into();
        let target_class = self.intern_class_symbol(module_id.clone(), symbol.clone());
        let Self {
            snapshot_id,
            nodes,
            outgoing_by_node,
            incoming_by_node,
            ..
        } = self;
        let idx = nodes.len() as u32;
        nodes.push(SemanticNodeV0::SourceClassSite {
            source_path: source_path.into(),
            module_id,
            symbol,
            start_byte,
            end_byte,
        });
        outgoing_by_node.push(Vec::new());
        incoming_by_node.push(Vec::new());
        let source_node_id = SemanticNodeIdV0::new(*snapshot_id, idx);
        self.add_edge(
            source_node_id,
            target_class,
            SemanticEdgeKindV0::SourceReferencesClass,
        )?;
        Ok(source_node_id)
    }

    pub fn add_edge(
        &mut self,
        from: SemanticNodeIdV0,
        to: SemanticNodeIdV0,
        kind: SemanticEdgeKindV0,
    ) -> Result<SemanticEdgeIdV0, SemanticGraphErrorV0> {
        if from.snapshot_id != self.snapshot_id {
            return Err(SemanticGraphErrorV0::CrossSnapshotNode {
                expected_snapshot: self.snapshot_id,
                actual_snapshot: from.snapshot_id,
            });
        }
        if to.snapshot_id != self.snapshot_id {
            return Err(SemanticGraphErrorV0::CrossSnapshotNode {
                expected_snapshot: self.snapshot_id,
                actual_snapshot: to.snapshot_id,
            });
        }
        let Self {
            snapshot_id,
            nodes,
            edges,
            outgoing_by_node,
            incoming_by_node,
            ..
        } = self;
        if from.index() >= nodes.len() || to.index() >= nodes.len() {
            return Err(SemanticGraphErrorV0::OutOfBounds);
        }
        let edge_idx = edges.len() as u32;
        edges.push(SemanticEdgeV0 { from, to, kind });
        if let Some(bucket) = <[Vec<u32>]>::get_mut(outgoing_by_node, from.index()) {
            bucket.push(edge_idx);
        }
        if let Some(bucket) = <[Vec<u32>]>::get_mut(incoming_by_node, to.index()) {
            bucket.push(edge_idx);
        }
        Ok(SemanticEdgeIdV0::new(*snapshot_id, edge_idx))
    }

    pub fn from_style_source(
        snapshot_id: u64,
        style_path: &str,
        style_source: &str,
        input: &EngineInputV2,
    ) -> Option<Self> {
        let summary = summarize_style_semantic_graph_from_source(style_path, style_source, input)?;
        let mut graph = Self::new(snapshot_id);
        let module_id = canonical_module_id(style_path);
        let _ = graph.intern_module(module_id.clone());
        for class_name in &summary.semantic_facts.selector_identity.canonical_names {
            let _ = graph.intern_class_symbol(module_id.clone(), class_name.clone());
        }
        Some(Self {
            derived_summary_view: Some(summary),
            ..graph
        })
    }

    pub fn from_tier_a_cross_file_facts(
        snapshot_id: u64,
        css_modules: &[CssModulesCrossFileStyleFactsV0],
        sass_edges: &[SassModuleGraphEdgeFactV0],
    ) -> Self {
        let mut graph = Self::new(snapshot_id);
        for file in css_modules {
            let from_module = canonical_module_id(file.style_path.as_str());
            let _ = graph.intern_module(from_module.clone());
            for class_name in &file.class_selector_names {
                let _ = graph.intern_class_symbol(from_module.clone(), class_name.clone());
            }
            for composes in &file.css_module_composes_edges {
                let target_module = composes
                    .import_source
                    .as_deref()
                    .map(canonical_module_id)
                    .unwrap_or_else(|| from_module.clone());
                for owner_class_name in &composes.owner_selector_names {
                    let from_class =
                        graph.intern_class_symbol(from_module.clone(), owner_class_name.clone());
                    for remote in &composes.target_names {
                        let to_class =
                            graph.intern_class_symbol(target_module.clone(), remote.clone());
                        let _ =
                            graph.add_edge(from_class, to_class, SemanticEdgeKindV0::ComposesClass);
                    }
                }
            }
        }
        for edge in sass_edges {
            let from_node = graph.intern_module(canonical_module_id(edge.from_style_path.as_str()));
            if let Some(target_path) = edge.resolved_style_path.as_deref() {
                let to_node = graph.intern_module(canonical_module_id(target_path));
                let _ = graph.add_edge(
                    from_node,
                    to_node,
                    SemanticEdgeKindV0::ImportsModule {
                        dialect: ImportOccurrenceDialectV0::SassUse,
                        context: ImportOccurrenceContextV0::default(),
                    },
                );
            }
        }
        graph
    }

    pub fn project_composes_edges(&self) -> Vec<(ModuleIdV0, String, ModuleIdV0, String)> {
        let mut projected = Vec::new();
        for edge in &self.edges {
            if edge.kind != SemanticEdgeKindV0::ComposesClass {
                continue;
            }
            if let (
                Some(SemanticNodeV0::ClassSymbol {
                    module_id: from_mod,
                    symbol: from_sym,
                }),
                Some(SemanticNodeV0::ClassSymbol {
                    module_id: to_mod,
                    symbol: to_sym,
                }),
            ) = (
                <[SemanticNodeV0]>::get(&self.nodes, edge.from.index()),
                <[SemanticNodeV0]>::get(&self.nodes, edge.to.index()),
            ) {
                projected.push((
                    from_mod.clone(),
                    from_sym.clone(),
                    to_mod.clone(),
                    to_sym.clone(),
                ));
            }
        }
        projected
    }

    /// Cross-language rename query via arena incoming edges (no cross-representation string join).
    pub fn query_class_references_for_rename(
        &self,
        module_id: &ModuleIdV0,
        symbol: &str,
    ) -> Vec<SemanticNodeIdV0> {
        let Some(&class_idx) =
            BTreeMap::get(&self.class_nodes, &(module_id.clone(), symbol.to_string()))
        else {
            return Vec::new();
        };
        let Some(incoming) = <[Vec<u32>]>::get(&self.incoming_by_node, class_idx as usize) else {
            return Vec::new();
        };
        let mut refs = Vec::new();
        for &edge_idx in incoming {
            if let Some(edge) = <[SemanticEdgeV0]>::get(&self.edges, edge_idx as usize)
                && matches!(
                    edge.kind,
                    SemanticEdgeKindV0::SourceReferencesClass | SemanticEdgeKindV0::ComposesClass
                )
            {
                refs.push(edge.from);
            }
        }
        refs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_summary_view_is_byte_identical_and_rejects_cross_snapshot_ids()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = ".button { color: red; }\n.primary { composes: button; }";
        let input = EngineInputV2 {
            version: "2".to_string(),
            sources: Vec::new(),
            styles: Vec::new(),
            type_facts: Vec::new(),
        };
        let direct =
            summarize_style_semantic_graph_from_source("src/button.module.css", source, &input)
                .ok_or("direct summary")?;
        let arena_a =
            SemanticGraphV0::from_style_source(1, "src/button.module.css", source, &input)
                .ok_or("arena a")?;
        let arena_b =
            SemanticGraphV0::from_style_source(2, "src/button.module.css", source, &input)
                .ok_or("arena b")?;

        let direct_json = serde_json::to_string(&direct)?;
        let view_json = serde_json::to_string(
            arena_a
                .summary_view()
                .ok_or("arena carries derived summary view")?,
        )?;
        assert_eq!(direct_json, view_json);

        let node_from_a = SemanticNodeIdV0::new(1, 0);
        assert!(arena_a.node(node_from_a).is_ok());
        assert_eq!(
            arena_b.node(node_from_a),
            Err(SemanticGraphErrorV0::CrossSnapshotNode {
                expected_snapshot: 2,
                actual_snapshot: 1,
            })
        );
        Ok(())
    }

    #[test]
    fn arena_handles_cross_language_rename_query_and_tier_a_composes_projection()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut graph = SemanticGraphV0::new(7);
        let base_mod = ModuleIdV0::new("src/base.module.css");
        let btn_mod = ModuleIdV0::new("src/btn.module.css");
        let base_cls = graph.intern_class_symbol(base_mod.clone(), "root");
        let btn_cls = graph.intern_class_symbol(btn_mod.clone(), "primary");
        graph
            .add_edge(btn_cls, base_cls, SemanticEdgeKindV0::ComposesClass)
            .map_err(|err| format!("{err:?}"))?;
        let tsx_site = graph
            .add_source_class_reference("src/App.tsx", base_mod.clone(), "root", 42, 46)
            .map_err(|err| format!("{err:?}"))?;

        let rename_targets = graph.query_class_references_for_rename(&base_mod, "root");
        assert_eq!(rename_targets, vec![btn_cls, tsx_site]);

        let composes = graph.project_composes_edges();
        assert_eq!(
            composes,
            vec![(btn_mod, "primary".to_string(), base_mod, "root".to_string())]
        );
        Ok(())
    }
}
