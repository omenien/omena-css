use std::collections::{BTreeMap, BTreeSet};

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

/// Derived tree-shake / explain ownership view computed strictly from
/// `SemanticGraphV0` edges without leaking any dense `SemanticNodeIdV0`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticGraphClassOwnershipViewV0 {
    pub snapshot_id: u64,
    pub module_id: ModuleIdV0,
    #[serde(rename = "className")]
    pub symbol: String,
    pub declared: bool,
    pub direct_source_reference_count: usize,
    pub composing_classes: Vec<(ModuleIdV0, String)>,
    pub reachable_via_graph: bool,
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
    source_reference_payload_indices: BTreeMap<u32, usize>,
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
            source_reference_payload_indices: BTreeMap::new(),
            derived_summary_view: None,
        }
    }

    pub const fn snapshot_id(&self) -> u64 {
        self.snapshot_id
    }

    /// Re-stamps this graph and all internal node-id edge endpoints to a new
    /// `snapshot_id` (used when content-addressed cache hits across an A->B->A
    /// revert so the returned graph always carries the active snapshot's ID and
    /// rejects stale node IDs from earlier revisions).
    pub fn rebind_snapshot_id(&self, snapshot_id: u64) -> Self {
        if self.snapshot_id == snapshot_id {
            return self.clone();
        }
        let edges = self
            .edges
            .iter()
            .map(|edge| SemanticEdgeV0 {
                from: SemanticNodeIdV0::new(snapshot_id, edge.from.index() as u32),
                to: SemanticNodeIdV0::new(snapshot_id, edge.to.index() as u32),
                kind: edge.kind.clone(),
            })
            .collect();
        Self {
            snapshot_id,
            nodes: self.nodes.clone(),
            edges,
            outgoing_by_node: self.outgoing_by_node.clone(),
            incoming_by_node: self.incoming_by_node.clone(),
            module_nodes: self.module_nodes.clone(),
            class_nodes: self.class_nodes.clone(),
            source_reference_payload_indices: self.source_reference_payload_indices.clone(),
            derived_summary_view: self.derived_summary_view.clone(),
        }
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

    /// Derives the live canonical class symbol set directly from the arena's
    /// active `ClassSymbol` index (never a pre-cached parallel summary).
    pub fn derive_canonical_class_names(&self) -> Vec<String> {
        let mut names = BTreeSet::<String>::new();
        for (_, symbol) in BTreeMap::keys(&self.class_nodes) {
            names.insert(symbol.clone());
        }
        let mut out = Vec::with_capacity(names.len());
        for name in names {
            out.push(name);
        }
        out
    }

    /// Projects a live `StyleSemanticGraphSummaryV0` derived directly from the
    /// arena's active `ClassSymbol` facts (so pruning or interning nodes
    /// immediately changes the projected summary).
    pub fn derive_summary_view(&self) -> Option<StyleSemanticGraphSummaryV0> {
        let base = self.derived_summary_view.clone()?;
        let mut live_set = BTreeSet::<&str>::new();
        for (_, sym) in BTreeMap::keys(&self.class_nodes) {
            live_set.insert(sym.as_str());
        }
        let StyleSemanticGraphSummaryV0 {
            schema_version,
            product,
            language,
            parser_facts,
            semantic_facts,
            css_modules_semantics,
            design_token_semantics,
            selector_identity_engine,
            selector_reference_engine,
            source_input_evidence,
            promotion_evidence,
            lossless_cst_contract,
        } = base;
        let crate::StyleSemanticFactsV0 {
            selector_identity,
            custom_properties,
            sass,
            context_index,
        } = semantic_facts;
        let crate::StyleSelectorIdentityFactsV0 {
            selector_asts,
            selector_authority_definitions,
            canonical_names,
            bem_suffix_safe_names,
            bem_suffix_parent_names,
            nested_unsafe_names,
            nested_safety_counts,
        } = selector_identity;
        let crate::SelectorIdentityEngineSummaryV0 {
            schema_version: sie_schema_version,
            product: sie_product,
            canonical_id_count: _,
            canonical_ids,
            rewrite_safety,
        } = selector_identity_engine;
        let mut ordered_names = Vec::new();
        let mut seen = BTreeSet::<String>::new();
        for name in canonical_names {
            if live_set.contains(name.as_str()) && seen.insert(name.clone()) {
                ordered_names.push(name);
            }
        }
        for name in self.derive_canonical_class_names() {
            if seen.insert(name.clone()) {
                ordered_names.push(name);
            }
        }
        let mut filtered_ids = Vec::new();
        for entry in canonical_ids {
            let raw = entry
                .canonical_id()
                .strip_prefix("selector:")
                .unwrap_or(entry.canonical_id());
            if live_set.contains(raw) {
                filtered_ids.push(entry);
            }
        }
        let filtered_count = filtered_ids.len();
        Some(StyleSemanticGraphSummaryV0 {
            schema_version,
            product,
            language,
            parser_facts,
            semantic_facts: crate::StyleSemanticFactsV0 {
                selector_identity: crate::StyleSelectorIdentityFactsV0 {
                    selector_asts,
                    selector_authority_definitions,
                    canonical_names: ordered_names,
                    bem_suffix_safe_names,
                    bem_suffix_parent_names,
                    nested_unsafe_names,
                    nested_safety_counts,
                },
                custom_properties,
                sass,
                context_index,
            },
            css_modules_semantics,
            design_token_semantics,
            selector_identity_engine: crate::SelectorIdentityEngineSummaryV0 {
                schema_version: sie_schema_version,
                product: sie_product,
                canonical_id_count: filtered_count,
                canonical_ids: filtered_ids,
                rewrite_safety,
            },
            selector_reference_engine,
            source_input_evidence,
            promotion_evidence,
            lossless_cst_contract,
        })
    }

    /// Removes a class symbol from the active arena index and clears its
    /// incoming adjacency list so derived views and rename queries immediately
    /// reflect the mutation.
    pub fn prune_class_symbol(&mut self, module_id: &ModuleIdV0, symbol: &str) -> bool {
        let Self {
            class_nodes,
            incoming_by_node,
            outgoing_by_node,
            ..
        } = self;
        let Some(node_idx) =
            BTreeMap::remove(class_nodes, &(module_id.clone(), symbol.to_string()))
        else {
            return false;
        };
        if let Some(bucket) = <[Vec<u32>]>::get_mut(incoming_by_node, node_idx as usize) {
            bucket.clear();
        }
        if let Some(bucket) = <[Vec<u32>]>::get_mut(outgoing_by_node, node_idx as usize) {
            bucket.clear();
        }
        true
    }

    pub fn modules_declaring_class(&self, symbol: &str) -> Vec<ModuleIdV0> {
        let mut modules = Vec::new();
        for (module_id, sym) in BTreeMap::keys(&self.class_nodes) {
            if sym == symbol {
                modules.push(module_id.clone());
            }
        }
        modules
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

    /// Registers a cross-language source class reference bound to its caller
    /// payload index so rename queries retrieve exact targets via arena edges
    /// without cross-representation string joins.
    pub fn add_indexed_source_class_reference(
        &mut self,
        source_path: impl Into<String>,
        module_id: ModuleIdV0,
        symbol: impl Into<String>,
        start_byte: usize,
        end_byte: usize,
        payload_index: usize,
    ) -> Result<SemanticNodeIdV0, SemanticGraphErrorV0> {
        let node_id =
            self.add_source_class_reference(source_path, module_id, symbol, start_byte, end_byte)?;
        let Self {
            source_reference_payload_indices,
            ..
        } = self;
        source_reference_payload_indices.insert(node_id.index() as u32, payload_index);
        Ok(node_id)
    }

    /// Returns caller payload indices of `SourceClassSite` nodes linked via
    /// incoming `SourceReferencesClass` arena edges to `(module_id, symbol)`.
    pub fn query_class_reference_indices_for_rename(
        &self,
        module_id: &ModuleIdV0,
        symbol: &str,
    ) -> Vec<usize> {
        self.query_class_references_for_rename(module_id, symbol)
            .into_iter()
            .filter_map(|node_id| {
                BTreeMap::get(
                    &self.source_reference_payload_indices,
                    &(node_id.index() as u32),
                )
                .copied()
            })
            .collect()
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

    /// Queries class declaration, incoming `SourceReferencesClass` edges, and
    /// transitive incoming `ComposesClass` closure for explain / tree-shake
    /// ownership consumers.
    pub fn explain_class_tree_shake_ownership(
        &self,
        module_id: &ModuleIdV0,
        symbol: &str,
    ) -> SemanticGraphClassOwnershipViewV0 {
        let Some(&root_idx) =
            BTreeMap::get(&self.class_nodes, &(module_id.clone(), symbol.to_string()))
        else {
            return SemanticGraphClassOwnershipViewV0 {
                snapshot_id: self.snapshot_id,
                module_id: module_id.clone(),
                symbol: symbol.to_string(),
                declared: false,
                direct_source_reference_count: 0,
                composing_classes: Vec::new(),
                reachable_via_graph: false,
            };
        };

        let mut direct_source_reference_count = 0usize;
        let mut reachable_via_graph = false;
        let mut composing_classes = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let mut queue = vec![root_idx];
        visited.insert(root_idx);
        let mut cursor = 0usize;

        while cursor < queue.len() {
            let current_idx = queue[cursor];
            cursor += 1;
            if let Some(incoming) = <[Vec<u32>]>::get(&self.incoming_by_node, current_idx as usize)
            {
                for &edge_idx in incoming {
                    let Some(edge) = <[SemanticEdgeV0]>::get(&self.edges, edge_idx as usize) else {
                        continue;
                    };
                    match edge.kind {
                        SemanticEdgeKindV0::SourceReferencesClass => {
                            reachable_via_graph = true;
                            if current_idx == root_idx {
                                direct_source_reference_count += 1;
                            }
                        }
                        SemanticEdgeKindV0::ComposesClass => {
                            let from_idx = edge.from.index() as u32;
                            if let Some(SemanticNodeV0::ClassSymbol {
                                module_id: from_mod,
                                symbol: from_sym,
                            }) = <[SemanticNodeV0]>::get(&self.nodes, edge.from.index())
                            {
                                composing_classes.insert((from_mod.clone(), from_sym.clone()));
                            }
                            if visited.insert(from_idx) {
                                queue.push(from_idx);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        SemanticGraphClassOwnershipViewV0 {
            snapshot_id: self.snapshot_id,
            module_id: module_id.clone(),
            symbol: symbol.to_string(),
            declared: true,
            direct_source_reference_count,
            composing_classes: Vec::from_iter(composing_classes),
            reachable_via_graph,
        }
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
            workspace: None, version: "2".to_string(),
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

    #[test]
    fn pruning_arena_class_symbol_immediately_changes_derived_summary_view()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = ".button { color: red; }\n.primary { composes: button; }";
        let input = EngineInputV2 {
            workspace: None, version: "2".to_string(),
            sources: Vec::new(),
            styles: Vec::new(),
            type_facts: Vec::new(),
        };
        let mut arena =
            SemanticGraphV0::from_style_source(9, "src/button.module.css", source, &input)
                .ok_or("arena")?;
        let before = arena.derive_summary_view().ok_or("before derived view")?;
        assert_eq!(
            before.semantic_facts.selector_identity.canonical_names,
            vec!["button".to_string(), "primary".to_string()]
        );
        assert_eq!(before.selector_identity_engine.canonical_id_count, 2);

        let module_id = canonical_module_id("src/button.module.css");
        assert!(arena.prune_class_symbol(&module_id, "button"));

        let after = arena.derive_summary_view().ok_or("after derived view")?;
        assert_eq!(
            after.semantic_facts.selector_identity.canonical_names,
            vec!["primary".to_string()]
        );
        assert_eq!(after.selector_identity_engine.canonical_id_count, 1);
        let ownership_after = arena.explain_class_tree_shake_ownership(&module_id, "button");
        assert!(!ownership_after.declared);
        assert!(!ownership_after.reachable_via_graph);
        Ok(())
    }

    #[test]
    fn class_tree_shake_ownership_follows_transitive_composes_and_source_references() {
        let mut graph = SemanticGraphV0::new(42);
        let base_mod = canonical_module_id("src/base.module.css");
        let btn_mod = canonical_module_id("src/btn.module.css");
        let base_node = graph.intern_class_symbol(base_mod.clone(), "root".to_string());
        let btn_node = graph.intern_class_symbol(btn_mod.clone(), "primary".to_string());
        let _ = graph.add_edge(btn_node, base_node, SemanticEdgeKindV0::ComposesClass);
        let _ = graph.add_indexed_source_class_reference(
            "src/App.tsx",
            btn_mod.clone(),
            "primary",
            10,
            17,
            0,
        );

        let ownership = graph.explain_class_tree_shake_ownership(&base_mod, "root");
        assert_eq!(ownership.snapshot_id, 42);
        assert!(ownership.declared);
        assert_eq!(ownership.direct_source_reference_count, 0);
        assert_eq!(
            ownership.composing_classes,
            vec![(btn_mod.clone(), "primary".to_string())]
        );
        assert!(ownership.reachable_via_graph);

        assert!(graph.prune_class_symbol(&btn_mod, "primary"));
        let ownership_after = graph.explain_class_tree_shake_ownership(&base_mod, "root");
        assert!(ownership_after.declared);
        assert!(!ownership_after.reachable_via_graph);
    }
}
