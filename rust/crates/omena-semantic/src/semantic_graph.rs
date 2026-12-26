use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{ImportOccurrenceContextV0, ImportOccurrenceDialectV0, ModuleIdV0};
use omena_syntax::ident::{CanonicalClassKeyV0, CanonicalCustomPropertyNameV0, ClassNameV0};
use std::sync::atomic::{AtomicU64, Ordering};

// A wire revision is local to a workspace. Two independent owners, or two
// mutable forks of one graph, may have the same revision and dense indices.
fn next_arena() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .unwrap_or_else(|_| std::process::abort())
}

fn class_key(symbol: &str) -> CanonicalClassKeyV0 {
    ClassNameV0::new(symbol).canonical_key()
}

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
    arena: u64,
    index: u32,
}

impl SemanticNodeIdV0 {
    const fn new(snapshot_id: u64, arena: u64, index: u32) -> Self {
        Self {
            snapshot_id,
            arena,
            index,
        }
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
    arena: u64,
    index: u32,
}

impl SemanticEdgeIdV0 {
    const fn new(snapshot_id: u64, arena: u64, index: u32) -> Self {
        Self {
            snapshot_id,
            arena,
            index,
        }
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
    ForeignArena,
    Retired,
    UndeclaredClass,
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
    /// An editable CSS operand, never a consumer usage root.
    StyleReferencesClass,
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
    #[serde(serialize_with = "ModuleIdV0::serialize_path")]
    pub module_id: ModuleIdV0,
    #[serde(rename = "className")]
    pub symbol: String,
    pub declared: bool,
    pub direct_source_reference_count: usize,
    #[serde(serialize_with = "serialize_owners")]
    pub composing_classes: Vec<(ModuleIdV0, String)>,
    pub reachable_via_graph: bool,
}

#[derive(Debug)]
pub struct SemanticGraphV0 {
    arena: u64,
    retired_nodes: BTreeSet<u32>,
    retired_edges: BTreeSet<u32>,
    snapshot_id: u64,
    nodes: Vec<SemanticNodeV0>,
    edges: Vec<SemanticEdgeV0>,
    outgoing_by_node: Vec<Vec<u32>>,
    incoming_by_node: Vec<Vec<u32>>,
    module_nodes: BTreeMap<ModuleIdV0, u32>,
    // Path lookup is a projection of issued ids. Conflicting package
    // identities have no unqualified answer, even if their paths match.
    modules_by_path: BTreeMap<String, Option<ModuleIdV0>>,
    class_nodes: BTreeMap<(ModuleIdV0, CanonicalClassKeyV0), u32>,
    source_reference_payload_indices: BTreeMap<u32, usize>,
    // Extra public spellings of one semantic class. Most classes have one.
    aliases: BTreeMap<u32, Vec<String>>,
    edge_spelling: BTreeMap<u32, String>,
    derived_summary_view: Option<StyleSemanticGraphSummaryV0>,
}

fn serialize_owners<S: serde::Serializer>(
    owners: &[(ModuleIdV0, String)],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
        owners
            .iter()
            .map(|(module, symbol)| (module.as_str(), symbol)),
    )
}

impl Clone for SemanticGraphV0 {
    fn clone(&self) -> Self {
        self.rebind_snapshot_id(self.snapshot_id)
    }
}

impl SemanticGraphV0 {
    pub fn new(snapshot_id: u64) -> Self {
        Self {
            snapshot_id,
            arena: next_arena(),
            retired_nodes: Default::default(),
            retired_edges: Default::default(),
            nodes: Vec::new(),
            edges: Vec::new(),
            outgoing_by_node: Vec::new(),
            incoming_by_node: Vec::new(),
            module_nodes: BTreeMap::new(),
            modules_by_path: BTreeMap::new(),
            class_nodes: BTreeMap::new(),
            source_reference_payload_indices: BTreeMap::new(),
            aliases: BTreeMap::new(),
            edge_spelling: BTreeMap::new(),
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
        let arena = next_arena();
        let edges = self
            .edges
            .iter()
            .map(|edge| SemanticEdgeV0 {
                from: SemanticNodeIdV0::new(snapshot_id, arena, edge.from.index() as u32),
                to: SemanticNodeIdV0::new(snapshot_id, arena, edge.to.index() as u32),
                kind: edge.kind.clone(),
            })
            .collect();
        Self {
            snapshot_id,
            arena,
            retired_nodes: self.retired_nodes.clone(),
            retired_edges: self.retired_edges.clone(),
            nodes: self.nodes.clone(),
            edges,
            outgoing_by_node: self.outgoing_by_node.clone(),
            incoming_by_node: self.incoming_by_node.clone(),
            module_nodes: self.module_nodes.clone(),
            modules_by_path: self.modules_by_path.clone(),
            class_nodes: self.class_nodes.clone(),
            source_reference_payload_indices: self.source_reference_payload_indices.clone(),
            aliases: self.aliases.clone(),
            edge_spelling: self.edge_spelling.clone(),
            derived_summary_view: self.derived_summary_view.clone(),
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len() - self.retired_nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len() - self.retired_edges.len()
    }

    pub fn summary_view(&self) -> Option<&StyleSemanticGraphSummaryV0> {
        self.derived_summary_view.as_ref()
    }

    /// Derives the live canonical class symbol set directly from the arena's
    /// active `ClassSymbol` index (never a pre-cached parallel summary).
    pub fn derive_canonical_class_names(&self) -> Vec<String> {
        let mut names = BTreeSet::<String>::new();
        for (_, symbol) in BTreeMap::keys(&self.class_nodes) {
            names.insert(symbol.as_str().to_owned());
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

    /// Tombstone the incidence in both directions. Do not reuse indices:
    /// a retained handle can never name a different class or edge.
    pub fn prune_class_symbol(&mut self, module_id: &ModuleIdV0, symbol: &str) -> bool {
        // A single public spelling must never retire its other public aliases.
        if self.has_ambiguous_public_spelling(module_id, symbol) {
            return false;
        }
        let Some(index) = self
            .class_nodes
            .remove(&(module_id.clone(), class_key(symbol)))
        else {
            return false;
        };
        self.retired_nodes.insert(index);
        self.aliases.remove(&index);
        let incoming = std::mem::take(&mut self.incoming_by_node[index as usize]);
        let outgoing = std::mem::take(&mut self.outgoing_by_node[index as usize]);
        for edge_index in incoming.into_iter().chain(outgoing) {
            if !self.retired_edges.insert(edge_index) {
                continue;
            }
            self.edge_spelling.remove(&edge_index);
            let edge = &self.edges[edge_index as usize];
            self.outgoing_by_node[edge.from.index()].retain(|n| *n != edge_index);
            self.incoming_by_node[edge.to.index()].retain(|n| *n != edge_index);
            if matches!(
                edge.kind,
                SemanticEdgeKindV0::SourceReferencesClass
                    | SemanticEdgeKindV0::StyleReferencesClass
            ) {
                self.retired_nodes.insert(edge.from.index);
                self.source_reference_payload_indices
                    .remove(&edge.from.index);
            }
        }
        true
    }

    pub fn modules_declaring_class(&self, symbol: &str) -> Vec<ModuleIdV0> {
        let mut modules = Vec::new();
        let key = class_key(symbol);
        for (module_id, sym) in BTreeMap::keys(&self.class_nodes) {
            if sym == &key {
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
        if id.arena != self.arena {
            return Err(SemanticGraphErrorV0::ForeignArena);
        }
        if self.retired_nodes.contains(&id.index) {
            return Err(SemanticGraphErrorV0::Retired);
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
        if id.arena != self.arena {
            return Err(SemanticGraphErrorV0::ForeignArena);
        }
        if self.retired_edges.contains(&id.index) {
            return Err(SemanticGraphErrorV0::Retired);
        }
        <[SemanticEdgeV0]>::get(&self.edges, id.index()).ok_or(SemanticGraphErrorV0::OutOfBounds)
    }

    /// Look up only admitted graph members. Never manufacture an id from
    /// an untrusted reference or discard package identity at a use site.
    pub fn module_for_path(&self, path: &str) -> Option<&ModuleIdV0> {
        self.modules_by_path
            .get(path)
            .or_else(|| {
                self.modules_by_path
                    .get(&omena_parser::canonicalize_module_id_str_v0(path))
            })?
            .as_ref()
    }

    pub fn intern_module(&mut self, module_id: ModuleIdV0) -> SemanticNodeIdV0 {
        for path in [module_id.as_str(), module_id.source_path()] {
            if let Some(previous) = self.modules_by_path.get_mut(path) {
                if previous.as_ref() != Some(&module_id) {
                    *previous = None;
                }
            } else {
                self.modules_by_path
                    .insert(path.to_owned(), Some(module_id.clone()));
            }
            if module_id.source_path() == module_id.as_str() {
                break;
            }
        }
        let Self {
            arena,
            snapshot_id,
            nodes,
            outgoing_by_node,
            incoming_by_node,
            module_nodes,
            ..
        } = self;
        if let Some(&existing) = BTreeMap::get(module_nodes, &module_id) {
            return SemanticNodeIdV0::new(*snapshot_id, *arena, existing);
        }
        let idx = nodes.len() as u32;
        nodes.push(SemanticNodeV0::StyleModule {
            module_id: module_id.clone(),
        });
        outgoing_by_node.push(Vec::new());
        incoming_by_node.push(Vec::new());
        module_nodes.insert(module_id, idx);
        SemanticNodeIdV0::new(*snapshot_id, *arena, idx)
    }

    pub fn intern_class_symbol(
        &mut self,
        module_id: ModuleIdV0,
        symbol: impl Into<String>,
    ) -> SemanticNodeIdV0 {
        let symbol = symbol.into();
        let module_node = self.intern_module(module_id.clone());
        let lookup = (module_id.clone(), class_key(&symbol));
        let Self {
            arena,
            snapshot_id,
            nodes,
            outgoing_by_node,
            incoming_by_node,
            class_nodes,
            ..
        } = self;
        if let Some(&existing) = BTreeMap::get(class_nodes, &lookup) {
            if let SemanticNodeV0::ClassSymbol { symbol: first, .. } = &nodes[existing as usize]
                && first != &symbol
            {
                let aliases = self.aliases.entry(existing).or_default();
                if !aliases.contains(&symbol) {
                    aliases.push(symbol);
                }
            }
            return SemanticNodeIdV0::new(*snapshot_id, *arena, existing);
        }
        let idx = nodes.len() as u32;
        nodes.push(SemanticNodeV0::ClassSymbol { module_id, symbol });
        outgoing_by_node.push(Vec::new());
        incoming_by_node.push(Vec::new());
        class_nodes.insert(lookup, idx);
        let class_id = SemanticNodeIdV0::new(*snapshot_id, *arena, idx);
        let _ = self.add_edge(module_node, class_id, SemanticEdgeKindV0::DeclaresClass);
        class_id
    }

    pub fn has_ambiguous_public_spelling(&self, module: &ModuleIdV0, symbol: &str) -> bool {
        self.class_id(module, &class_key(symbol))
            .is_some_and(|id| self.aliases.contains_key(&id.index))
    }

    pub fn add_source_class_reference(
        &mut self,
        source_path: impl Into<String>,
        module_id: ModuleIdV0,
        symbol: impl Into<String>,
        start_byte: usize,
        end_byte: usize,
    ) -> Result<SemanticNodeIdV0, SemanticGraphErrorV0> {
        self.add_class_site(
            source_path.into(),
            module_id,
            symbol.into(),
            start_byte,
            end_byte,
            SemanticEdgeKindV0::SourceReferencesClass,
        )
    }

    pub fn add_indexed_style_class_reference(
        &mut self,
        source_path: String,
        module_id: ModuleIdV0,
        symbol: String,
        bytes: std::ops::Range<usize>,
        payload_index: usize,
    ) -> Result<SemanticNodeIdV0, SemanticGraphErrorV0> {
        let id = self.add_class_site(
            source_path,
            module_id,
            symbol,
            bytes.start,
            bytes.end,
            SemanticEdgeKindV0::StyleReferencesClass,
        )?;
        self.source_reference_payload_indices
            .insert(id.index, payload_index);
        Ok(id)
    }

    fn add_class_site(
        &mut self,
        source_path: String,
        module_id: ModuleIdV0,
        symbol: String,
        start_byte: usize,
        end_byte: usize,
        kind: SemanticEdgeKindV0,
    ) -> Result<SemanticNodeIdV0, SemanticGraphErrorV0> {
        let target_class = self
            .class_id(&module_id, &class_key(&symbol))
            .ok_or(SemanticGraphErrorV0::UndeclaredClass)?;
        if start_byte > end_byte {
            return Err(SemanticGraphErrorV0::OutOfBounds);
        }
        let Self {
            arena,
            snapshot_id,
            nodes,
            outgoing_by_node,
            incoming_by_node,
            ..
        } = self;
        let idx = nodes.len() as u32;
        nodes.push(SemanticNodeV0::SourceClassSite {
            source_path,
            module_id,
            symbol,
            start_byte,
            end_byte,
        });
        outgoing_by_node.push(Vec::new());
        incoming_by_node.push(Vec::new());
        let source_node_id = SemanticNodeIdV0::new(*snapshot_id, *arena, idx);
        self.add_edge(source_node_id, target_class, kind)?;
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

    /// Record the exact export selected by the resolver even when several JS
    /// spellings share a canonical CSS identity. No implicit alias expansion.
    pub fn compose_class(
        &mut self,
        owner: SemanticNodeIdV0,
        target: SemanticNodeIdV0,
        raw: &str,
    ) -> Result<SemanticEdgeIdV0, SemanticGraphErrorV0> {
        let SemanticNodeV0::ClassSymbol { symbol, .. } = self.node(target)? else {
            return Err(SemanticGraphErrorV0::UndeclaredClass);
        };
        let alternate = symbol != raw;
        if (alternate
            && !self
                .aliases
                .get(&target.index)
                .is_some_and(|a| a.iter().any(|s| s == raw)))
            || !matches!(self.node(owner)?, SemanticNodeV0::ClassSymbol { .. })
        {
            return Err(SemanticGraphErrorV0::UndeclaredClass);
        }
        let id = self.add_edge(owner, target, SemanticEdgeKindV0::ComposesClass)?;
        if alternate {
            self.edge_spelling.insert(id.index, raw.to_owned());
        }
        Ok(id)
    }

    pub fn add_edge(
        &mut self,
        from: SemanticNodeIdV0,
        to: SemanticNodeIdV0,
        kind: SemanticEdgeKindV0,
    ) -> Result<SemanticEdgeIdV0, SemanticGraphErrorV0> {
        self.node(from)?;
        self.node(to)?;
        let Self {
            arena,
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
        Ok(SemanticEdgeIdV0::new(*snapshot_id, *arena, edge_idx))
    }

    pub fn from_style_source(
        snapshot_id: u64,
        style_path: &str,
        style_source: &str,
        input: &EngineInputV2,
    ) -> Option<Self> {
        let summary = summarize_style_semantic_graph_from_source(style_path, style_source, input)?;
        let mut graph = Self::new(snapshot_id);
        let module_id = omena_resolver::SnapshotModuleV0::from_source(style_path, style_source)
            .resolve(&[])
            .ok()?;
        let _ = graph.intern_module(module_id.clone());
        for class_name in &summary.parser_facts.selectors.names {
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
        let available = css_modules
            .iter()
            .map(|f| f.style_path.as_str())
            .chain(sass_edges.iter().flat_map(|edge| {
                std::iter::once(edge.from_style_path.as_str())
                    .chain(edge.resolved_style_path.as_deref())
            }))
            .collect::<BTreeSet<_>>();
        let canonical_module_id = |path: &str| {
            let candidate =
                omena_resolver::confirm_omena_resolver_style_module_candidate_with_options(
                    &[path.to_owned()],
                    &available,
                    &[],
                    Default::default(),
                );
            candidate.snapshot_module_id(&[]).ok()
        };
        for file in css_modules {
            let Some(from_module) = canonical_module_id(file.style_path.as_str()) else {
                continue;
            };
            let _ = graph.intern_module(from_module.clone());
            for class_name in &file.class_selector_names {
                let _ = graph.intern_class_symbol(from_module.clone(), class_name.clone());
            }
            // This legacy projection has no resolution witness. An import
            // string is not an issued module id. Only bind intra-file edges.
            for composes in &file.css_module_composes_edges {
                if composes.import_source.is_some() || composes.kind != "local" {
                    continue;
                }
                for owner in &composes.owner_selector_names {
                    let Some(from) = graph.class_id(&from_module, &class_key(owner)) else {
                        continue;
                    };
                    for remote in &composes.target_names {
                        if let Some(to) = graph.class_id(&from_module, &class_key(remote)) {
                            let _ = graph.add_edge(from, to, SemanticEdgeKindV0::ComposesClass);
                        }
                    }
                }
            }
        }
        for edge in sass_edges {
            let Some(from) = canonical_module_id(&edge.from_style_path) else {
                continue;
            };
            let from_node = graph.intern_module(from);
            if let Some(target) = edge
                .resolved_style_path
                .as_deref()
                .and_then(canonical_module_id)
            {
                let to_node = graph.intern_module(target);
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

    pub fn class_id(
        &self,
        module: &ModuleIdV0,
        key: &CanonicalClassKeyV0,
    ) -> Option<SemanticNodeIdV0> {
        self.class_nodes
            .get(&(module.clone(), key.clone()))
            .map(|&i| SemanticNodeIdV0::new(self.snapshot_id, self.arena, i))
    }

    /// Walk only attested class edges; source payloads and module declarations
    /// are never themselves usage roots. Duplicates do not change this view.
    pub fn composed_classes(
        &self,
        roots: impl IntoIterator<Item = (ModuleIdV0, CanonicalClassKeyV0)>,
    ) -> Vec<(&ModuleIdV0, &str)> {
        self.composed_classes_observing(roots, |_, _, _, _| {})
    }

    /// Observe each reached composition edge, including alternate incoming
    /// edges and back edges. Source order is maintained at the occurrence owner.
    pub fn composed_classes_observing(
        &self,
        roots: impl IntoIterator<Item = (ModuleIdV0, CanonicalClassKeyV0)>,
        observe: impl FnMut(&ModuleIdV0, &str, &ModuleIdV0, &str),
    ) -> Vec<(&ModuleIdV0, &str)> {
        self.follow_composition(roots, true, observe)
    }

    pub fn composed_exports(
        &self,
        roots: impl IntoIterator<Item = (ModuleIdV0, CanonicalClassKeyV0)>,
    ) -> Vec<(&ModuleIdV0, &str)> {
        self.follow_composition(roots, false, |_, _, _, _| {})
    }

    fn follow_composition(
        &self,
        roots: impl IntoIterator<Item = (ModuleIdV0, CanonicalClassKeyV0)>,
        protect_aliases: bool,
        mut observe: impl FnMut(&ModuleIdV0, &str, &ModuleIdV0, &str),
    ) -> Vec<(&ModuleIdV0, &str)> {
        let mut queue = roots
            .into_iter()
            .filter_map(|key| self.class_nodes.get(&key).copied())
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        while let Some(index) = queue.pop() {
            if !seen.insert(index) {
                continue;
            }
            for &i in &self.outgoing_by_node[index as usize] {
                let edge = &self.edges[i as usize];
                if edge.kind == SemanticEdgeKindV0::ComposesClass
                    && let SemanticNodeV0::ClassSymbol { module_id, symbol } =
                        &self.nodes[edge.to.index()]
                {
                    if let SemanticNodeV0::ClassSymbol {
                        module_id: from,
                        symbol: owner,
                    } = &self.nodes[index as usize]
                    {
                        observe(from, owner, module_id, symbol);
                    }
                    let export = if protect_aliases {
                        symbol
                    } else {
                        self.edge_spelling.get(&i).unwrap_or(symbol)
                    };
                    result.push((module_id, export.as_str()));
                    if protect_aliases && let Some(aliases) = self.aliases.get(&edge.to.index) {
                        result.extend(aliases.iter().map(|alias| (module_id, alias.as_str())));
                    }
                    queue.push(edge.to.index);
                }
            }
        }
        result
    }

    pub fn composing_roots(
        &self,
        target: &ModuleIdV0,
    ) -> (BTreeSet<(ModuleIdV0, CanonicalClassKeyV0)>, bool) {
        let mut counts = vec![0usize; self.nodes.len()];
        let mut upstream = BTreeSet::new();
        for (i, edge) in self.edges.iter().enumerate() {
            if edge.kind != SemanticEdgeKindV0::ComposesClass
                || self.retired_edges.contains(&(i as u32))
            {
                continue;
            }
            counts[edge.from.index()] += 1;
            if matches!(&self.nodes[edge.to.index()],SemanticNodeV0::ClassSymbol{module_id,..} if module_id==target)
            {
                upstream.insert(edge.to.index);
            }
        }
        let mut leaves = self
            .class_nodes
            .values()
            .copied()
            .filter(|&n| counts[n as usize] == 0)
            .collect::<Vec<_>>();
        while let Some(child) = leaves.pop() {
            for &i in &self.incoming_by_node[child as usize] {
                let edge = &self.edges[i as usize];
                if edge.kind != SemanticEdgeKindV0::ComposesClass {
                    continue;
                }
                if upstream.contains(&child) {
                    upstream.insert(edge.from.index);
                }
                counts[edge.from.index()] -= 1;
                if counts[edge.from.index()] == 0 {
                    leaves.push(edge.from.index);
                }
            }
        }
        (
            self.class_nodes
                .iter()
                .filter(|(_, i)| upstream.contains(i))
                .map(|(k, _)| k.clone())
                .collect(),
            counts.into_iter().all(|n| n == 0),
        )
    }

    /// A dynamic use of one module conservatively covers every class it
    /// transitively composes. Preserve intra-module declaration boundaries.
    pub fn composed_modules(&self, mut modules: BTreeSet<String>) -> BTreeSet<String> {
        let mut pending = modules
            .iter()
            .filter_map(|path| self.module_for_path(path))
            .collect::<Vec<_>>();
        let mut visited = BTreeSet::new();
        while let Some(module) = pending.pop() {
            if !visited.insert(module) {
                continue;
            }
            let Some(&index) = self.module_nodes.get(module) else {
                continue;
            };
            for &i in &self.outgoing_by_node[index as usize] {
                let owner = &self.edges[i as usize];
                if owner.kind != SemanticEdgeKindV0::DeclaresClass {
                    continue;
                }
                for &j in &self.outgoing_by_node[owner.to.index()] {
                    let edge = &self.edges[j as usize];
                    if edge.kind == SemanticEdgeKindV0::ComposesClass
                        && let SemanticNodeV0::ClassSymbol { module_id, .. } =
                            &self.nodes[edge.to.index()]
                    {
                        modules.insert(module_id.as_str().to_owned());
                        pending.push(module_id);
                    }
                }
            }
        }
        modules
    }

    pub fn project_composes_edges(&self) -> Vec<(ModuleIdV0, String, ModuleIdV0, String)> {
        let mut projected = Vec::new();
        for (index, edge) in self.edges.iter().enumerate() {
            if self.retired_edges.contains(&(index as u32))
                || edge.kind != SemanticEdgeKindV0::ComposesClass
            {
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
                    self.edge_spelling
                        .get(&(index as u32))
                        .unwrap_or(to_sym)
                        .clone(),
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
            BTreeMap::get(&self.class_nodes, &(module_id.clone(), class_key(symbol)))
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
                    SemanticEdgeKindV0::SourceReferencesClass
                        | SemanticEdgeKindV0::StyleReferencesClass
                        | SemanticEdgeKindV0::ComposesClass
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
            BTreeMap::get(&self.class_nodes, &(module_id.clone(), class_key(symbol)))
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
    fn composition_preserves_selected_spelling_and_protects_all_aliases() -> Result<(), String> {
        let mut graph = SemanticGraphV0::new(9);
        let module = crate::fixture_module_id("src/a.module.css");
        let owner = graph.intern_class_symbol(module.clone(), "owner");
        let node = graph.intern_class_symbol(module.clone(), "a");
        assert_eq!(node, graph.intern_class_symbol(module.clone(), r"\61 "));
        assert_eq!(
            graph.compose_class(owner, node, "b"),
            Err(SemanticGraphErrorV0::UndeclaredClass)
        );
        graph
            .compose_class(owner, node, r"\61 ")
            .map_err(|e| format!("{e:?}"))?;
        assert!(!graph.prune_class_symbol(&module, "a"));
        let roots = [(module.clone(), class_key("owner"))];
        assert_eq!(graph.composed_classes(roots.clone()).len(), 2);
        let fork = graph.clone();
        assert_eq!(fork.composed_exports(roots), vec![(&module, r"\61 ")]);
        assert_eq!(fork.project_composes_edges()[0].3, r"\61 ");
        Ok(())
    }

    #[test]
    fn same_revision_forks_and_retired_edges_cannot_alias() -> Result<(), String> {
        let mut graph = SemanticGraphV0::new(1);
        let module = crate::fixture_module_id("src/a.module.css");
        let owner = graph.intern_class_symbol(module.clone(), "owner");
        let token = graph.intern_class_symbol(module.clone(), r"\61 ");
        assert_eq!(graph.class_id(&module, &class_key("a")), Some(token));
        let link = graph
            .add_edge(owner, token, SemanticEdgeKindV0::ComposesClass)
            .map_err(|e| format!("{e:?}"))?;
        let mut fork = graph.clone();
        assert_eq!(fork.node(owner), Err(SemanticGraphErrorV0::ForeignArena));
        assert_eq!(fork.edge(link), Err(SemanticGraphErrorV0::ForeignArena));
        assert_eq!(
            fork.add_edge(owner, token, SemanticEdgeKindV0::ComposesClass),
            Err(SemanticGraphErrorV0::ForeignArena)
        );
        assert!(graph.prune_class_symbol(&module, "a"));
        assert_eq!(graph.edge(link), Err(SemanticGraphErrorV0::Retired));
        assert_eq!(graph.node(token), Err(SemanticGraphErrorV0::Retired));
        assert!(graph.project_composes_edges().is_empty());
        assert_eq!(
            graph.add_source_class_reference("x.ts", module.clone(), "ghost", 1, 4),
            Err(SemanticGraphErrorV0::UndeclaredClass)
        );
        assert!(
            !graph
                .explain_class_tree_shake_ownership(&module, "ghost")
                .declared
        );
        let fresh = graph.intern_class_symbol(module.clone(), "a");
        assert_ne!(fresh, token);
        assert!(
            graph
                .query_class_references_for_rename(&module, "a")
                .is_empty()
        );
        assert_eq!(fork.project_composes_edges().len(), 1);
        Ok(())
    }

    #[test]
    fn arena_summary_view_is_byte_identical_and_rejects_cross_snapshot_ids()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = ".button { color: red; }\n.primary { composes: button; }";
        let input = EngineInputV2 {
            workspace: None,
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

        let node_from_a = SemanticNodeIdV0::new(1, arena_a.arena, 0);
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
        let base_mod = crate::fixture_module_id("src/base.module.css");
        let btn_mod = crate::fixture_module_id("src/btn.module.css");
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
            workspace: None,
            version: "2".to_string(),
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

        let module_id = crate::fixture_module_id("src/button.module.css");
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
        let base_mod = crate::fixture_module_id("src/base.module.css");
        let btn_mod = crate::fixture_module_id("src/btn.module.css");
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
