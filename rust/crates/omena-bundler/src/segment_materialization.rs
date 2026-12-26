use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{
    ImportDialectSemanticsV0, ImportOccurrenceContextV0, ImportOccurrenceIdV0, ModuleInstanceKeyV0,
    ParseResult, collect_import_occurrence_facts_from_cst, is_at_rule_node_kind, parse,
};
use serde::Serialize;

use crate::{
    TransformBundleModuleInputV0, TransformBundleTransformedModuleV0,
    occurrence_adjacency::resolve_target_instance,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionWrapperContextV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    pub anonymous_layer: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outer_media: Vec<String>,
}

fn normalize_supports_condition(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        trimmed.to_string()
    } else {
        format!("({trimmed})")
    }
}

impl LinkedEmissionWrapperContextV0 {
    pub fn from_occurrence_context(context: &ImportOccurrenceContextV0) -> Self {
        Self {
            layer: context.layer.clone(),
            anonymous_layer: context.anonymous_layer,
            supports: context.supports.clone(),
            media: context.media.clone(),
            outer_media: Vec::new(),
        }
    }

    pub fn is_default(&self) -> bool {
        self.layer.is_none()
            && !self.anonymous_layer
            && self.supports.is_none()
            && self.media.is_none()
            && self.outer_media.is_empty()
    }

    /// Composes a parent import wrapper context with a nested child import's
    /// wrapper context, preserving W3C Cascade 5 nested `@layer outer.inner`,
    /// nested anonymous `@layer`, `@supports` conjunction, and nested `@media`.
    pub fn compose_child(&self, child: &Self) -> Self {
        if self.is_default() {
            return child.clone();
        }
        if child.is_default() {
            return self.clone();
        }
        let layer = match (self.layer.as_deref(), child.layer.as_deref()) {
            (Some(parent), Some(inner)) => Some(format!("{parent}.{inner}")),
            (Some(parent), None) => Some(parent.to_string()),
            (None, Some(inner)) => Some(inner.to_string()),
            (None, None) => None,
        };
        let anonymous_layer = self.anonymous_layer || child.anonymous_layer;
        let supports = match (self.supports.as_deref(), child.supports.as_deref()) {
            (Some(parent), Some(inner)) => Some(format!(
                "{} and {}",
                normalize_supports_condition(parent),
                normalize_supports_condition(inner)
            )),
            (Some(parent), None) => Some(parent.to_string()),
            (None, Some(inner)) => Some(inner.to_string()),
            (None, None) => None,
        };
        let mut outer_media = self.outer_media.clone();
        let media = match (self.media.as_deref(), child.media.as_deref()) {
            (Some(parent), Some(inner)) => {
                outer_media.push(parent.to_string());
                Some(inner.to_string())
            }
            (Some(parent), None) => Some(parent.to_string()),
            (None, Some(inner)) => Some(inner.to_string()),
            (None, None) => None,
        };
        for inner_outer in &child.outer_media {
            outer_media.push(inner_outer.clone());
        }
        Self {
            layer,
            anonymous_layer,
            supports,
            media,
            outer_media,
        }
    }

    pub fn wrap_css_with_body_offsets(&self, css: &str) -> (String, usize, usize) {
        let body = css.trim();
        if body.is_empty() {
            return (String::new(), 0, 0);
        }
        self.frame(body)
    }

    // Unlike wrap_css, an ordered layer can have a meaningful empty body.
    fn frame(&self, body: &str) -> (String, usize, usize) {
        let mut prefix = String::new();
        let mut suffix = String::new();

        // Outer-to-inner nesting order: outer_media -> media -> supports -> anonymous_layer -> named layer.
        for outer_mq in &self.outer_media {
            prefix.push_str(&format!("@media {outer_mq} {{\n"));
            suffix.insert_str(0, "\n}");
        }
        if let Some(media_query) = self.media.as_deref() {
            prefix.push_str(&format!("@media {media_query} {{\n"));
            suffix.insert_str(0, "\n}");
        }
        if let Some(supports_cond) = self.supports.as_deref() {
            let cond = normalize_supports_condition(supports_cond);
            prefix.push_str(&format!("@supports {cond} {{\n"));
            suffix.insert_str(0, "\n}");
        }
        if self.anonymous_layer && self.layer.is_some() {
            prefix.push_str("@layer {\n");
            suffix.insert_str(0, "\n}");
        }
        if let Some(layer_name) = self.layer.as_deref() {
            prefix.push_str(&format!("@layer {layer_name} {{\n"));
            suffix.insert_str(0, "\n}");
        } else if self.anonymous_layer {
            prefix.push_str("@layer {\n");
            suffix.insert_str(0, "\n}");
        }

        let body_start = prefix.len();
        let body_end = body_start + body.len();
        let mut wrapped = String::with_capacity(prefix.len() + body.len() + suffix.len());
        wrapped.push_str(prefix.as_str());
        wrapped.push_str(body);
        wrapped.push_str(suffix.as_str());
        (wrapped, body_start, body_end)
    }

    pub fn wrap_css(&self, css: &str) -> String {
        self.wrap_css_with_body_offsets(css).0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkedEmissionSegmentRefusalReasonV0 {
    MissingEntrypoint,
    UnresolvedOccurrenceCycle,
    AnonymousLayerReopen,
    NamespaceSensitiveRule,
    UnmatchedTransformedPrelude,
    InvalidOccurrenceTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentV0 {
    pub segment_index: usize,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_path")]
    pub module_instance: ModuleInstanceKeyV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<ImportOccurrenceIdV0>,
    pub source_range_start: usize,
    pub source_range_end: usize,
    pub generated_start: usize,
    pub generated_end: usize,
    pub generated_text: String,
    pub wrapper_context: LinkedEmissionWrapperContextV0,
}

impl LinkedEmissionSegmentV0 {
    /// Returns the generated byte range `(start, end)` of the unwrapped rule
    /// body inside the full materialized `output_css` (excluding synthetic
    /// wrapper headers and closing braces).
    pub fn body_generated_range(&self) -> (usize, usize) {
        // Synthetic opening, closing or empty-layer segments have no
        // corresponding text in the target sheet.
        if self.source_range_start == self.source_range_end {
            return (self.generated_end, self.generated_end);
        }
        if self.wrapper_context.is_default() {
            return (self.generated_start, self.generated_end);
        }
        let (frame, prefix_len, _) = self.wrapper_context.frame("");
        let suffix_len = frame.len() - prefix_len;
        let body_start = self
            .generated_start
            .saturating_add(prefix_len)
            .min(self.generated_end);
        let body_end = self
            .generated_end
            .saturating_sub(suffix_len)
            .max(body_start);
        (body_start, body_end)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentSourceMapEntryV0 {
    pub segment_index: usize,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_path")]
    pub module_instance: ModuleInstanceKeyV0,
    pub source_range_start: usize,
    pub source_range_end: usize,
    pub generated_start: usize,
    pub generated_end: usize,
    pub generated_start_line: usize,
    pub generated_end_line: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentSourceMapOptionsV0 {
    pub include_sources_content: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentSourceMapV0 {
    pub version: u8,
    pub sources: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources_content: Option<Vec<Option<String>>>,
    pub entries: Vec<LinkedEmissionSegmentSourceMapEntryV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentPlanV0 {
    pub segments: Vec<LinkedEmissionSegmentV0>,
    pub output_css: String,
    pub interleaved_module_transition_count: usize,
}

impl LinkedEmissionSegmentPlanV0 {
    pub fn has_non_default_wrappers(&self) -> bool {
        self.segments
            .iter()
            .any(|segment| !segment.wrapper_context.is_default())
    }

    pub fn has_interleaved_or_repeated_occurrences(&self) -> bool {
        needs_occurrence_order(self.segments.iter().map(|s| {
            (
                &s.module_instance,
                s.occurrence.as_ref(),
                s.generated_text.as_str(),
            )
        }))
    }

    /// Derives deterministic 0-based line and byte source-map entries for every
    /// materialized segment, preserving non-monotone interleaved module spans.
    pub fn source_map_entries(&self) -> Vec<LinkedEmissionSegmentSourceMapEntryV0> {
        let mut entries = Vec::new();
        let bytes = self.output_css.as_bytes();
        let mut line = 0usize;
        let mut cursor = 0usize;
        for segment in &self.segments {
            let start = segment.generated_start.min(bytes.len());
            let end = segment.generated_end.min(bytes.len());
            while cursor < start {
                if bytes[cursor] == b'\n' {
                    line += 1;
                }
                cursor += 1;
            }
            let generated_start_line = line;
            while cursor < end {
                if bytes[cursor] == b'\n' {
                    line += 1;
                }
                cursor += 1;
            }
            let generated_end_line = line;
            entries.push(LinkedEmissionSegmentSourceMapEntryV0 {
                segment_index: segment.segment_index,
                module_instance: segment.module_instance.clone(),
                source_range_start: segment.source_range_start,
                source_range_end: segment.source_range_end,
                generated_start: segment.generated_start,
                generated_end: segment.generated_end,
                generated_start_line,
                generated_end_line,
            });
        }
        entries
    }

    /// Builds a segment source map payload following `rfcs#76`:
    /// `sourcesContent` is omitted (`None`) by default and populated only when
    /// `options.include_sources_content` is explicitly `true`.
    pub fn source_map_with_options(
        &self,
        sources_by_instance: &BTreeMap<ModuleInstanceKeyV0, String>,
        options: LinkedEmissionSegmentSourceMapOptionsV0,
    ) -> LinkedEmissionSegmentSourceMapV0 {
        let mut seen = BTreeSet::<String>::new();
        let mut sources = Vec::<String>::new();
        let mut source_instances = Vec::<ModuleInstanceKeyV0>::new();
        for segment in &self.segments {
            let canonical = segment.module_instance.module().as_str().to_string();
            if seen.insert(canonical.clone()) {
                sources.push(canonical);
                source_instances.push(segment.module_instance.clone());
            }
        }
        let sources_content = if options.include_sources_content {
            let mut contents = Vec::with_capacity(source_instances.len());
            for instance in &source_instances {
                contents.push(BTreeMap::get(sources_by_instance, instance).cloned());
            }
            Some(contents)
        } else {
            None
        };
        LinkedEmissionSegmentSourceMapV0 {
            version: 3,
            sources,
            sources_content,
            entries: self.source_map_entries(),
        }
    }
}

fn needs_occurrence_order<'a>(
    entries: impl Iterator<
        Item = (
            &'a ModuleInstanceKeyV0,
            Option<&'a ImportOccurrenceIdV0>,
            &'a str,
        ),
    >,
) -> bool {
    // A valid layer order statement is a source-order barrier. A repeated
    // occurrence is a separate barrier unless it is in a legacy, post-rule
    // fixture. Never parse every ordinary segment twice or scan the entire
    // suffix for every segment.
    let mut post_rule = BTreeSet::new();
    let mut first_occurrence = BTreeMap::<_, &ImportOccurrenceIdV0>::new();
    let mut layer_count = 0usize;
    let mut by_importer = BTreeMap::new();
    let mut by_owner = BTreeMap::new();
    let mut by_pair = BTreeMap::new();
    for (owner, via, text) in entries {
        if let Some(occ) = via {
            let importer = occ.importer();
            // A prefix in an ancestor (or the entry) must stay before
            // imported bodies. Siblings with the same importer alone
            // are not evidence of a split in the parent.
            if layer_count + by_pair.get(&(owner, Some(importer))).copied().unwrap_or(0)
                > by_owner.get(owner).copied().unwrap_or(0)
                    + by_importer.get(&Some(importer)).copied().unwrap_or(0)
            {
                return true;
            }
            if occ.semantics() == ImportDialectSemanticsV0::Occurrence
                && !post_rule.contains(importer)
                && *first_occurrence.entry(owner).or_insert(occ) != occ
            {
                return true;
            }
        }
        match classify_css_text_prelude(text) {
            SegmentPreludeClassV0::SpecValidAtImportPrelude => {
                let importer = via.map(ImportOccurrenceIdV0::importer);
                layer_count += 1;
                *by_importer.entry(importer).or_insert(0usize) += 1;
                *by_owner.entry(owner).or_insert(0usize) += 1;
                *by_pair.entry((owner, importer)).or_insert(0usize) += 1;
            }
            SegmentPreludeClassV0::PostRuleOrBlockLegacy => {
                post_rule.insert(owner);
            }
            SegmentPreludeClassV0::TriviaOnly => {}
        }
    }
    false
}

pub fn materialize_linked_emission_segments_v0(
    entrypoint: &ModuleInstanceKeyV0,
    modules: &[TransformBundleModuleInputV0],
) -> Result<LinkedEmissionSegmentPlanV0, LinkedEmissionSegmentRefusalReasonV0> {
    materialize_linked_emission_segments_inner(entrypoint, modules, None)
}

pub fn materialize_linked_emission_segments_for_bundle_v0(
    entrypoint: &ModuleInstanceKeyV0,
    modules: &[TransformBundleModuleInputV0],
    transformed_modules: &[TransformBundleTransformedModuleV0],
) -> Result<LinkedEmissionSegmentPlanV0, LinkedEmissionSegmentRefusalReasonV0> {
    let transformed_by_instance = transformed_modules
        .iter()
        .map(|module| (module.module_instance.clone(), module.output_css.as_str()))
        .collect::<BTreeMap<_, _>>();
    if transformed_by_instance.len() != transformed_modules.len()
        || modules.len() != transformed_by_instance.len()
        || modules.iter().any(|m| {
            !m.module_instance_key()
                .is_ok_and(|id| transformed_by_instance.contains_key(&id))
        })
    {
        return Err(Refusal::InvalidOccurrenceTarget);
    }
    materialize_linked_emission_segments_inner(entrypoint, modules, Some(&transformed_by_instance))
}

impl crate::LinkedStylesheetWithEmissionItemsV0 {
    /// Validate the original item/selector ordering and the transformed input
    /// set before choosing a writer. The artifact and map use the same steps.
    /// A plain module order retains the exact historical bytes.
    pub fn materialize_ordered(
        &self,
        entrypoint: &ModuleInstanceKeyV0,
        documents: &BTreeMap<ModuleInstanceKeyV0, &omena_parser::ParsedStyleDocumentV0>,
        transformed: &[TransformBundleTransformedModuleV0],
    ) -> Result<
        (
            crate::LinkedEmissionArtifactV0,
            Option<Vec<LinkedEmissionSegmentV0>>,
        ),
        crate::LinkedEmissionItemMaterializationErrorV0,
    > {
        use crate::LinkedEmissionItemMaterializationErrorV0::SegmentRefused;
        let linked = &self.linked_stylesheet;
        let (module_order, first_indices) = crate::emission_item_module_order(self)?;
        let outputs = crate::validated_transformed_modules(linked, transformed)?;
        if !linked.entrypoints.contains(entrypoint) {
            return Err(SegmentRefused {
                reason: Refusal::MissingEntrypoint,
            });
        }
        if documents.len() != outputs.len() || outputs.keys().any(|id| !documents.contains_key(id))
        {
            return Err(SegmentRefused {
                reason: Refusal::InvalidOccurrenceTarget,
            });
        }
        let mut edges = BTreeMap::<_, Vec<_>>::new();
        for edge in &linked.emission_plan.dependency_facts {
            edges.entry(&edge.from_module).or_default().push(edge);
        }
        let mut nodes = BTreeMap::new();
        for (id, doc) in documents {
            if !self.revisions.get(id).is_some_and(|(dialect, text)| {
                *dialect == doc.dialect()
                    && (std::ptr::eq(text.as_str(), doc.text()) || text.as_str() == doc.text())
            }) {
                return Err(SegmentRefused {
                    reason: Refusal::InvalidOccurrenceTarget,
                });
            }
            let deps = edges.get(id).map(Vec::as_slice).unwrap_or_default();
            let node = SegmentInput::prepare(
                id,
                doc.text(),
                doc.parsed(),
                Some(&outputs[id].output_css),
                Some(deps),
                &BTreeMap::new(),
            )
            .map_err(|reason| SegmentRefused { reason })?;
            nodes.insert(id.clone(), node);
        }
        let mut schedule = OccurrenceSchedule::default();
        schedule
            .visit(
                entrypoint,
                None,
                &Wrapper::default(),
                &nodes,
                &mut BTreeSet::new(),
            )
            .map_err(|reason| SegmentRefused { reason })?;
        if !requires_segment_order(&schedule.steps) {
            let artifact =
                crate::write_linked_modules(linked, &outputs, module_order, &first_indices)?;
            return Ok((artifact, None));
        }
        let plan = write_schedule(schedule.steps);
        let artifact = ordered_artifact(
            linked,
            &module_order,
            &first_indices,
            plan.output_css,
            &plan.segments,
        )?;
        Ok((artifact, Some(plan.segments)))
    }
}

// Dependency order alone cannot express repeated CSS imports, conditions,
// or a layer declaration before a later import. Inspect the scheduled input,
// never a second parse of the assembled stylesheet.
fn requires_segment_order(steps: &[EmissionStep<'_>]) -> bool {
    if steps.iter().any(|step| !step.wrapper.is_default()) {
        return true;
    }
    needs_occurrence_order(steps.iter().filter_map(|step| match step.part {
        SegmentPart::Body(css) => Some((step.instance, step.via, css)),
        _ => None,
    }))
}

fn ordered_artifact(
    linked: &crate::LinkedStylesheetV0,
    module_order: &[ModuleInstanceKeyV0],
    first_indices: &BTreeMap<ModuleInstanceKeyV0, u32>,
    output_css: String,
    steps: &[LinkedEmissionSegmentV0],
) -> Result<crate::LinkedEmissionArtifactV0, crate::LinkedEmissionMaterializationErrorV0> {
    use crate::{
        LinkedEmissionArtifactV0, LinkedEmissionModuleRegionV0, LinkedEmissionOrderEntryRegionV0,
    };
    let mut module_regions = Vec::with_capacity(steps.len());
    let mut first_region = BTreeMap::new();
    let mut first_body = BTreeMap::new();
    for step in steps {
        let id = &step.module_instance;
        let span = (step.generated_start, step.generated_end);
        first_region.entry(id).or_insert(span);
        if step.source_range_start < step.source_range_end {
            first_body
                .entry((id, step.source_range_start))
                .or_insert((step.source_range_end, span));
        }
        module_regions.push(LinkedEmissionModuleRegionV0 {
            first_global_order_index: first_indices.get(id).copied(),
            module_instance: id.clone(),
            generated_start: span.0,
            generated_end: span.1,
        });
    }
    let end = output_css.len();
    for id in module_order {
        if let std::collections::btree_map::Entry::Vacant(slot) = first_region.entry(id) {
            slot.insert((end, end));
            module_regions.push(LinkedEmissionModuleRegionV0 {
                first_global_order_index: first_indices.get(id).copied(),
                module_instance: id.clone(),
                generated_start: end,
                generated_end: end,
            });
        }
    }
    // The compatibility table has one row per original selector. Attribute
    // each to the first real occurrence of its source slice, not its module's
    // first layer header. Repetitions remain explicit in the step list.
    let mut order_entry_regions = Vec::with_capacity(linked.global_rule_order.rules.len());
    for rule in &linked.global_rule_order.rules {
        let id = &rule.module_instance;
        let Some(fallback) = first_region.get(id) else {
            return Err(
                crate::LinkedEmissionMaterializationErrorV0::MissingTransformedModule {
                    module_instance: id.clone(),
                },
            );
        };
        let (generated_start, generated_end) = first_body
            .range(..=(id, rule.range_start as usize))
            .next_back()
            .filter(|((owner, _), (end, _))| *owner == id && *end >= rule.range_end as usize)
            .map(|(_, (_, span))| *span)
            .unwrap_or(*fallback);
        order_entry_regions.push(LinkedEmissionOrderEntryRegionV0 {
            global_order_index: rule.global_order_index,
            module_instance: id.clone(),
            generated_start,
            generated_end,
        });
    }
    Ok(LinkedEmissionArtifactV0 {
        schema_version: "0",
        product: "omena-transform-bundle.linked-emission",
        emitted_module_count: module_regions.len(),
        global_order_entry_count: order_entry_regions.len(),
        output_css,
        module_regions,
        order_entry_regions,
    })
}

fn materialize_linked_emission_segments_inner(
    entrypoint: &ModuleInstanceKeyV0,
    modules: &[TransformBundleModuleInputV0],
    transformed_by_instance: Option<&BTreeMap<ModuleInstanceKeyV0, &str>>,
) -> Result<LinkedEmissionSegmentPlanV0, LinkedEmissionSegmentRefusalReasonV0> {
    let mut by_canonical = BTreeMap::new();
    for module in modules {
        let instance = module
            .module_instance_key()
            .map_err(|_| Refusal::InvalidOccurrenceTarget)?;
        if by_canonical
            .insert(instance.module().as_str().to_string(), vec![instance])
            .is_some()
        {
            return Err(LinkedEmissionSegmentRefusalReasonV0::InvalidOccurrenceTarget);
        }
    }
    let mut nodes = BTreeMap::new();
    for module in modules {
        let id = module
            .module_instance_key()
            .map_err(|_| Refusal::InvalidOccurrenceTarget)?;
        let parsed = parse(&module.source, module.dialect);
        let transformed = transformed_by_instance.and_then(|map| map.get(&id).copied());
        let node = SegmentInput::prepare(
            &id,
            &module.source,
            &parsed,
            transformed,
            None,
            &by_canonical,
        )?;
        nodes.insert(id, node);
    }
    materialize_segments(entrypoint, &nodes)
}

struct SegmentInput<'a> {
    source: &'a str,
    transformed: Option<&'a str>,
    statements: Vec<SegmentImport>,
    safety: ModuleCstSegmentSafety,
    preludes: Vec<(usize, usize, usize, usize)>,
    other_dependencies: Vec<ModuleInstanceKeyV0>,
}

struct SegmentImport {
    start: usize,
    end: usize,
    ordinal: ImportOccurrenceIdV0,
    target: Option<ModuleInstanceKeyV0>,
}

impl<'a> SegmentInput<'a> {
    fn prepare(
        instance: &ModuleInstanceKeyV0,
        source: &'a str,
        parsed: &ParseResult,
        transformed: Option<&'a str>,
        dependencies: Option<&[&crate::EmissionDependencyFactV0]>,
        by_canonical: &BTreeMap<String, Vec<ModuleInstanceKeyV0>>,
    ) -> Result<Self, LinkedEmissionSegmentRefusalReasonV0> {
        let mut edges = Vec::new();
        let mut other_dependencies = Vec::new();
        if let Some(deps) = dependencies {
            for edge in deps {
                if crate::occurrence_adjacency::is_import(edge.edge_kind) {
                    edges.push(*edge);
                } else {
                    other_dependencies.push(edge.to_module.clone());
                }
            }
            edges.sort_by_key(|e| e.import_ordinal);
        }
        let (occurrences, safety) = if source.contains('@') {
            (
                collect_import_occurrence_facts_from_cst(source, parsed, instance),
                inspect_module_cst_segment_safety(source, parsed),
            )
        } else {
            (Vec::new(), ModuleCstSegmentSafety::default())
        };
        if dependencies.is_some() && occurrences.len() != edges.len() {
            return Err(LinkedEmissionSegmentRefusalReasonV0::InvalidOccurrenceTarget);
        }
        let mut statements = Vec::with_capacity(occurrences.len());
        for (i, fact) in occurrences.into_iter().enumerate() {
            let occ = fact.occurrence;
            let (start, end) = find_cst_import_statement_span(
                source,
                &safety,
                occ.range_start() as usize,
                occ.range_end() as usize,
            );
            let target = if let Some(edge) = edges.get(i) {
                if edge
                    .occurrence
                    .as_ref()
                    .is_none_or(|expected| *expected != occ)
                    || edge.from_module != *instance
                    || edge.import_source != fact.source
                    || !crate::occurrence_adjacency::matches_dialect(edge.edge_kind, occ.dialect())
                    || i > 0 && edges[i - 1].import_ordinal == edge.import_ordinal
                {
                    return Err(Refusal::InvalidOccurrenceTarget);
                }
                Some(edge.to_module.clone())
            } else {
                resolve_target_instance(instance.module().as_str(), &fact.source, by_canonical)
            };
            statements.push(SegmentImport {
                start,
                end,
                ordinal: occ,
                target,
            });
        }
        statements.sort_by_key(|r| (r.start, r.end, r.ordinal.ordinal()));
        let mut preludes = Vec::new();
        if let Some(output) = transformed
            && !statements.is_empty()
        {
            // Locate each immutable inter-import prelude in the transformed
            // module. The remaining suffix is always taken from the output.
            // Layer-order statements may have changed trivia, never identity.
            let mut from = 0;
            let mut to = 0;
            let mut lexed_output = None;
            for stmt in &statements {
                if stmt.start > from
                    && !source[from..stmt.start].trim().is_empty()
                    && classify_cst_statements_in_range(source, parsed, from, stmt.start)
                        != SegmentPreludeClassV0::TriviaOnly
                {
                    let before = &source[from..stmt.start];
                    let Some(end) = match_prelude(before, output, to, &mut lexed_output) else {
                        return Err(
                            LinkedEmissionSegmentRefusalReasonV0::UnmatchedTransformedPrelude,
                        );
                    };
                    preludes.push((from, stmt.start, to, end));
                    to = end;
                }
                from = from.max(stmt.end);
            }
        }
        Ok(Self {
            source,
            transformed,
            statements,
            safety,
            preludes,
            other_dependencies,
        })
    }
}

fn match_prelude(
    before: &str,
    output: &str,
    offset: usize,
    lexed: &mut Option<omena_parser::LexResult>,
) -> Option<usize> {
    if output.get(offset..)?.starts_with(before) {
        return Some(offset + before.len());
    }
    let dialect = omena_parser::StyleDialect::Css;
    let left = omena_parser::lex(before, dialect);
    let right = lexed.get_or_insert_with(|| omena_parser::lex(output, dialect));
    if !left.errors().is_empty() || !right.errors().is_empty() {
        return None;
    }
    let significant = |t: &&omena_parser::LexedToken| !t.kind.is_trivia();
    let start = right
        .tokens()
        .partition_point(|tok| usize::from(tok.range.end()) <= offset);
    let mut rest = right.tokens()[start..]
        .iter()
        .filter(significant)
        .peekable();
    let mut tokens = left.tokens().iter().filter(significant).peekable();
    let mut end = offset;
    while let Some(token) = tokens.next() {
        if token.kind == omena_syntax::SyntaxKind::Semicolon
            && tokens
                .peek()
                .is_some_and(|t| t.kind == omena_syntax::SyntaxKind::RightBrace)
            && rest
                .peek()
                .is_some_and(|t| t.kind == omena_syntax::SyntaxKind::RightBrace)
        {
            continue;
        }
        let other = rest.next()?;
        if token.kind != other.kind || token.text != other.text {
            return None;
        }
        end = usize::from(other.range.end());
    }
    Some(end)
}

// Each entry is prepared from immutable input and a resolved occurrence.
// Only the producer may walk dependencies or decide multiplicity. The writer
// below consumes this list in order and has no graph to walk.
struct EmissionStep<'a> {
    instance: &'a ModuleInstanceKeyV0,
    via: Option<&'a ImportOccurrenceIdV0>,
    source: std::ops::Range<usize>,
    wrapper: LinkedEmissionWrapperContextV0,
    part: SegmentPart<'a>,
}

enum SegmentPart<'a> {
    Body(&'a str),
    EmptyLayer,
    Open,
    Close,
}

#[derive(Default)]
struct OccurrenceSchedule<'a> {
    steps: Vec<EmissionStep<'a>>,
    active: BTreeSet<&'a ModuleInstanceKeyV0>,
    once: BTreeSet<&'a ModuleInstanceKeyV0>,
}

type Refusal = LinkedEmissionSegmentRefusalReasonV0;
type Wrapper = LinkedEmissionWrapperContextV0;

impl<'a> OccurrenceSchedule<'a> {
    fn visit(
        &mut self,
        instance: &'a ModuleInstanceKeyV0,
        via: Option<&'a ImportOccurrenceIdV0>,
        wrapper: &Wrapper,
        nodes: &'a BTreeMap<ModuleInstanceKeyV0, SegmentInput<'a>>,
        composed: &mut BTreeSet<&'a ModuleInstanceKeyV0>,
    ) -> Result<(), Refusal> {
        let module = nodes
            .get(instance)
            .ok_or(Refusal::InvalidOccurrenceTarget)?;
        if !self.active.insert(instance) {
            return Err(Refusal::UnresolvedOccurrenceCycle);
        }
        let safety = &module.safety;
        if safety.has_namespace_rule
            && (via.is_some() || module.statements.iter().any(|s| s.target.is_some()))
        {
            return Err(Refusal::NamespaceSensitiveRule);
        }
        let mut cursor = 0;
        let mut out_cursor = 0;
        let mut prelude = module.preludes.iter().peekable();
        for stmt in &module.statements {
            if let Some(output) = module.transformed {
                if let Some(&(start, end, from, to)) = prelude.next_if(|p| p.1 == stmt.start) {
                    self.body(instance, via, wrapper, start..end, &output[from..to]);
                    out_cursor = to;
                }
            } else if cursor < stmt.start {
                self.body(
                    instance,
                    via,
                    wrapper,
                    cursor..stmt.start,
                    &module.source[cursor..stmt.start],
                );
            }
            cursor = cursor.max(stmt.end);
            let Some(target) = &stmt.target else { continue };
            if safety
                .anonymous_layer_starts
                .first()
                .is_some_and(|pos| *pos < stmt.start)
                && safety
                    .anonymous_layer_starts
                    .last()
                    .is_some_and(|pos| *pos >= stmt.end)
            {
                return Err(Refusal::AnonymousLayerReopen);
            }
            let ordinal = &stmt.ordinal;
            if ordinal.semantics() == ImportDialectSemanticsV0::Once && !self.once.insert(target) {
                continue;
            }
            let child = Wrapper::from_occurrence_context(ordinal.context());
            let next = wrapper.compose_child(&child);
            let nested = nodes.get(target).ok_or(Refusal::InvalidOccurrenceTarget)?;
            let before = self.steps.len();
            let boundary = |part| EmissionStep {
                instance: target,
                via: Some(ordinal),
                source: 0..0,
                wrapper: next.clone(),
                part,
            };
            // The V0 context can represent a single anonymous layer. A
            // containing layer must open once around *all* descendants, in
            // particular when two anonymous layers are nested or when the
            // parent is named and the inner layer is anonymous.
            let grouped = (child.anonymous_layer
                && (!nested.statements.is_empty() || !nested.other_dependencies.is_empty()))
                || (next.layer.is_some()
                    && nested
                        .statements
                        .iter()
                        .any(|s| s.ordinal.context().anonymous_layer));
            if grouped {
                self.steps.push(boundary(SegmentPart::Open));
            }
            // A CSS import creates a fresh occurrence, including the style
            // dependencies of its class/value graph. Once-only dependencies
            // (Sass @use / @forward, Less once) remain instance-scoped.
            let mut local = BTreeSet::new();
            let scope = if ordinal.semantics() == ImportDialectSemanticsV0::Occurrence {
                &mut local
            } else {
                &mut *composed
            };
            let reset = Wrapper::default();
            self.visit(
                target,
                Some(ordinal),
                if grouped { &reset } else { &next },
                nodes,
                scope,
            )?;
            if grouped {
                // A late import between two rules in the same anonymous
                // scope is not a valid CSS import prelude.
                if child.anonymous_layer && self.steps[before+1..].iter().any(|step|{
                    step.instance==target && step.source.end<nested.source.len()
                        && matches!(step.part,SegmentPart::Body(css) if classify_css_text_prelude(css)==SegmentPreludeClassV0::PostRuleOrBlockLegacy)
                }){
                    return Err(Refusal::AnonymousLayerReopen);
                }
                self.steps.push(boundary(SegmentPart::Close));
            } else if child.layer.is_some() || child.anonymous_layer {
                // CSS Cascade 5 section 2. An empty sheet still establishes its
                // layer, subject to this import's own conditions. A child's
                // narrower conditions cannot postpone the parent's layer.
                let established = self.steps.get(before).is_some_and(|step| {
                    step.wrapper.media == next.media
                        && step.wrapper.outer_media == next.outer_media
                        && step.wrapper.supports == next.supports
                });
                if !established {
                    self.steps.insert(before, boundary(SegmentPart::EmptyLayer));
                }
            }
        }
        for target in &module.other_dependencies {
            if !self.active.contains(target) && composed.insert(target) {
                self.visit(target, None, wrapper, nodes, composed)?;
            }
        }
        let suffix = module
            .transformed
            .map_or_else(|| &module.source[cursor..], |output| &output[out_cursor..]);
        self.body(instance, via, wrapper, cursor..module.source.len(), suffix);
        self.active.remove(instance);
        Ok(())
    }

    fn body(
        &mut self,
        instance: &'a ModuleInstanceKeyV0,
        via: Option<&'a ImportOccurrenceIdV0>,
        wrapper: &Wrapper,
        source: std::ops::Range<usize>,
        css: &'a str,
    ) {
        let body = css.trim();
        if !body.is_empty() {
            self.steps.push(EmissionStep {
                instance,
                via,
                source,
                wrapper: wrapper.clone(),
                part: SegmentPart::Body(body),
            });
        }
    }
}

fn materialize_segments(
    entrypoint: &ModuleInstanceKeyV0,
    nodes: &BTreeMap<ModuleInstanceKeyV0, SegmentInput<'_>>,
) -> Result<LinkedEmissionSegmentPlanV0, Refusal> {
    if !nodes.contains_key(entrypoint) {
        return Err(Refusal::MissingEntrypoint);
    }
    let mut schedule = OccurrenceSchedule::default();
    schedule.visit(
        entrypoint,
        None,
        &Wrapper::default(),
        nodes,
        &mut BTreeSet::new(),
    )?;
    Ok(write_schedule(schedule.steps))
}

fn write_schedule(steps: Vec<EmissionStep<'_>>) -> LinkedEmissionSegmentPlanV0 {
    let mut output_css = String::new();
    let mut segments = Vec::with_capacity(steps.len());
    for step in steps {
        let wrapper = step.wrapper;
        let wrapped = match step.part {
            SegmentPart::Body(body) => wrapper.wrap_css(body),
            SegmentPart::EmptyLayer => {
                // A layer statement also survives css minifiers which can
                // discard empty blocks. An anonymous layer needs a block.
                if let Some(name) = &wrapper.layer {
                    let mut outer = wrapper.clone();
                    outer.layer = None;
                    outer.wrap_css(&format!("@layer {name};"))
                } else {
                    wrapper.frame("").0
                }
            }
            SegmentPart::Open | SegmentPart::Close => {
                let (text, start, end) = wrapper.frame("");
                match step.part {
                    SegmentPart::Open => text[..start].trim_end().to_string(),
                    _ => text[end..].trim_start().to_string(),
                }
            }
        };
        if !output_css.is_empty() {
            output_css.push('\n');
        }
        let generated_start = output_css.len();
        output_css.push_str(&wrapped);
        segments.push(LinkedEmissionSegmentV0 {
            segment_index: segments.len(),
            module_instance: step.instance.clone(),
            occurrence: step.via.cloned(),
            source_range_start: step.source.start,
            source_range_end: step.source.end,
            generated_start,
            generated_end: output_css.len(),
            generated_text: wrapped,
            wrapper_context: wrapper,
        });
    }
    let interleaved_module_transition_count = count_interleaved_module_transitions(&segments);
    LinkedEmissionSegmentPlanV0 {
        segments,
        output_css,
        interleaved_module_transition_count,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegmentPreludeClassV0 {
    TriviaOnly,
    SpecValidAtImportPrelude,
    PostRuleOrBlockLegacy,
}

fn classify_css_text_prelude(css: &str) -> SegmentPreludeClassV0 {
    if css.trim().is_empty() {
        return SegmentPreludeClassV0::TriviaOnly;
    }
    if !css.contains('@') && !css.contains("/*") {
        return SegmentPreludeClassV0::PostRuleOrBlockLegacy;
    }
    let parsed = parse(css, omena_parser::StyleDialect::Css);
    classify_cst_statements_in_range(css, &parsed, 0, css.len())
}

fn at_rule_has_block(node: &omena_syntax::SyntaxNode) -> bool {
    node.children_with_tokens().any(|element| {
        matches!(
            element.kind(),
            omena_syntax::SyntaxKind::LeftBrace
                | omena_syntax::SyntaxKind::SimpleBlock
                | omena_syntax::SyntaxKind::DeclarationList
                | omena_syntax::SyntaxKind::RuleList
        )
    })
}

fn extract_at_rule_keyword<'a>(
    source: &'a str,
    node: &omena_syntax::SyntaxNode,
) -> Option<&'a str> {
    for element in node.children_with_tokens() {
        if element.kind().is_trivia() {
            continue;
        }
        if element.kind() == omena_syntax::SyntaxKind::AtKeyword {
            let r = element.text_range();
            let start = usize::from(r.start()).min(source.len());
            let end = usize::from(r.end()).min(source.len());
            let raw = source.get(start..end)?.trim_start();
            return raw.strip_prefix('@');
        }
        break;
    }
    let r = node.text_range();
    let start = usize::from(r.start()).min(source.len());
    let end = usize::from(r.end()).min(source.len());
    let after_at = source.get(start..end)?.trim_start().strip_prefix('@')?;
    let kw_len = after_at
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        .count();
    Some(&after_at[..kw_len])
}

fn classify_top_level_node(
    source: &str,
    node: &omena_syntax::SyntaxNode,
    range_start: usize,
    range_end: usize,
) -> SegmentPreludeClassV0 {
    let r = node.text_range();
    let start = usize::from(r.start()).min(source.len());
    let end = usize::from(r.end()).min(source.len());
    if end <= range_start || start >= range_end {
        return SegmentPreludeClassV0::TriviaOnly;
    }
    match node.kind() {
        omena_syntax::SyntaxKind::Root
        | omena_syntax::SyntaxKind::Stylesheet
        | omena_syntax::SyntaxKind::RuleList
        | omena_syntax::SyntaxKind::Rule => {
            let mut result = SegmentPreludeClassV0::TriviaOnly;
            for child in node.children() {
                match classify_top_level_node(source, child, range_start, range_end) {
                    SegmentPreludeClassV0::PostRuleOrBlockLegacy => {
                        return SegmentPreludeClassV0::PostRuleOrBlockLegacy;
                    }
                    SegmentPreludeClassV0::SpecValidAtImportPrelude => {
                        result = SegmentPreludeClassV0::SpecValidAtImportPrelude;
                    }
                    SegmentPreludeClassV0::TriviaOnly => {}
                }
            }
            result
        }
        omena_syntax::SyntaxKind::CharsetRule => SegmentPreludeClassV0::SpecValidAtImportPrelude,
        omena_syntax::SyntaxKind::ImportRule => SegmentPreludeClassV0::TriviaOnly,
        omena_syntax::SyntaxKind::LayerRule => {
            if at_rule_has_block(node) {
                SegmentPreludeClassV0::PostRuleOrBlockLegacy
            } else {
                SegmentPreludeClassV0::SpecValidAtImportPrelude
            }
        }
        kind if is_at_rule_node_kind(kind) => {
            let keyword = extract_at_rule_keyword(source, node).unwrap_or("");
            if keyword.eq_ignore_ascii_case("charset") {
                SegmentPreludeClassV0::SpecValidAtImportPrelude
            } else if keyword.eq_ignore_ascii_case("import") {
                SegmentPreludeClassV0::TriviaOnly
            } else if keyword.eq_ignore_ascii_case("layer") && !at_rule_has_block(node) {
                SegmentPreludeClassV0::SpecValidAtImportPrelude
            } else {
                SegmentPreludeClassV0::PostRuleOrBlockLegacy
            }
        }
        _ => SegmentPreludeClassV0::PostRuleOrBlockLegacy,
    }
}

fn classify_cst_statements_in_range(
    source: &str,
    parsed: &ParseResult,
    range_start: usize,
    range_end: usize,
) -> SegmentPreludeClassV0 {
    if range_start >= range_end {
        return SegmentPreludeClassV0::TriviaOnly;
    }
    classify_top_level_node(source, &parsed.syntax(), range_start, range_end)
}

#[derive(Default)]
struct ModuleCstSegmentSafety {
    import_spans: Vec<(usize, usize)>,
    has_namespace_rule: bool,
    anonymous_layer_starts: Vec<usize>,
}

fn inspect_module_cst_segment_safety(source: &str, parsed: &ParseResult) -> ModuleCstSegmentSafety {
    let mut has_namespace_rule = false;
    let mut import_spans = Vec::new();
    let mut anonymous_layer_starts = Vec::new();
    for node in parsed.syntax().descendants() {
        if !is_at_rule_node_kind(node.kind()) {
            continue;
        }
        let range = node.text_range();
        let start = usize::from(range.start()).min(source.len());
        let end = usize::from(range.end()).min(source.len());
        use omena_syntax::SyntaxKind as Kind;
        if matches!(
            node.kind(),
            Kind::ImportRule | Kind::ScssForwardRule | Kind::ScssUseRule
        ) {
            import_spans.push((start, end));
            continue;
        }
        let Some(text) = source.get(start..end) else {
            continue;
        };
        let trimmed = text.trim_start();
        let Some(after_at) = trimmed.strip_prefix('@') else {
            continue;
        };
        let keyword_len = after_at
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
            .count();
        let keyword = &after_at[..keyword_len];
        if keyword.eq_ignore_ascii_case("namespace") {
            has_namespace_rule = true;
        } else if keyword.eq_ignore_ascii_case("layer") {
            let mut has_block = false;
            let mut has_non_trivia_before_block = false;
            for element in node.children_with_tokens() {
                match element.kind() {
                    omena_syntax::SyntaxKind::AtKeyword
                    | omena_syntax::SyntaxKind::Whitespace
                    | omena_syntax::SyntaxKind::BlockComment => {}
                    omena_syntax::SyntaxKind::LeftBrace
                    | omena_syntax::SyntaxKind::SimpleBlock
                    | omena_syntax::SyntaxKind::DeclarationList
                    | omena_syntax::SyntaxKind::RuleList => {
                        has_block = true;
                        break;
                    }
                    _ => {
                        let r = element.text_range();
                        let ps = usize::from(r.start()).min(source.len());
                        let pe = usize::from(r.end()).min(source.len());
                        if source.get(ps..pe).is_some_and(|s| !s.trim().is_empty()) {
                            has_non_trivia_before_block = true;
                        }
                    }
                }
            }
            if has_block && !has_non_trivia_before_block {
                anonymous_layer_starts.push(start);
            }
        }
    }
    ModuleCstSegmentSafety {
        import_spans,
        has_namespace_rule,
        anonymous_layer_starts,
    }
}

fn find_cst_import_statement_span(
    source: &str,
    safety: &ModuleCstSegmentSafety,
    range_start: usize,
    range_end: usize,
) -> (usize, usize) {
    let spans = &safety.import_spans;
    let n = spans.partition_point(|(start, _)| *start <= range_start);
    if let Some(&(start, end)) = spans[..n].last()
        && range_end <= end
    {
        return (start, end);
    }
    (
        find_import_statement_start(source, range_start),
        find_import_statement_end(source, range_end),
    )
}

fn find_import_statement_start(source: &str, range_start: usize) -> usize {
    let prefix = source.get(..range_start).unwrap_or("");
    prefix.rfind('@').unwrap_or(range_start)
}

fn find_import_statement_end(source: &str, range_end: usize) -> usize {
    let suffix = source.get(range_end..).unwrap_or("");
    if let Some(semi) = suffix.find(';') {
        return range_end + semi + 1;
    }
    if let Some(nl) = suffix.find('\n') {
        return range_end + nl + 1;
    }
    source.len()
}

fn count_interleaved_module_transitions(segments: &[LinkedEmissionSegmentV0]) -> usize {
    let mut seen_closed = BTreeSet::<&ModuleInstanceKeyV0>::new();
    let mut previous: Option<&ModuleInstanceKeyV0> = None;
    let mut interleaved = 0usize;
    for segment in segments {
        let current = &segment.module_instance;
        if let Some(prev) = previous
            && prev != current
        {
            seen_closed.insert(prev);
            if seen_closed.contains(current) {
                interleaved = interleaved.saturating_add(1);
            }
        }
        previous = Some(current);
    }
    interleaved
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
    use omena_parser::ConfigurationHashV0;

    fn module_input(
        source_path: &str,
        source: &str,
        dialect: StyleDialect,
        _is_entrypoint: bool,
    ) -> TransformBundleModuleInputV0 {
        TransformBundleModuleInputV0 {
            source_path: source_path.to_string(),
            source: source.to_string(),
            dialect,
            configuration_hash: ConfigurationHashV0::none(),
        }
    }

    #[test]
    #[allow(deprecated)]
    fn ordered_emission_requires_the_same_source_and_cst_occurrences() -> Result<(), String> {
        use crate::{
            TransformBundleParsedModuleInputV0 as M,
            link_omena_transform_bundle_projection_with_emission_items as link,
            project_omena_transform_bundle_linker_and_emission_items_from_parsed_modules as project,
        };
        use omena_parser::ParsedStyleDocumentV0 as Doc;
        let doc = |s: &str| Doc::new(s, StyleDialect::Css);
        let entry = doc(r#"@import "./base.css" layer(a); .root{}"#);
        let base = doc(".old{}");
        let main = M::from_document("entry.css", &entry);
        let child = M::from_document("base.css", &base);
        let root = main.module_instance_keys()[0].clone();
        let id = child.module_instance_keys()[0].clone();
        let outputs = [
            TransformBundleTransformedModuleV0::new(root.clone(), ".root{}"),
            TransformBundleTransformedModuleV0::new(id.clone(), ".old{}"),
        ];
        let bind = |a: M| {
            let p = project(&[a, child.clone()], &[]);
            link(
                &["entry.css"],
                p.linker_projection(),
                p.emission_item_projection(),
                &[],
            )
            .map_err(|e| format!("{e:?}"))
        };
        let plan = bind(main)?;
        let docs = BTreeMap::from([(root.clone(), &entry), (id.clone(), &base)]);
        plan.materialize_ordered(&root, &docs, &outputs)
            .map_err(|e| format!("{e:?}"))?;
        let changed = doc(".new{}");
        let wrapped = doc(r#"@import "./base.css" layer(b); .root{}"#);
        for (a, b) in [(&entry, &changed), (&wrapped, &base)] {
            let newer = BTreeMap::from([(root.clone(), a), (id.clone(), b)]);
            assert!(plan.materialize_ordered(&root, &newer, &outputs).is_err());
        }
        let unbound = bind(M::new(
            "entry.css",
            StyleDialect::Css,
            entry.facts().clone(),
        ))?;
        assert!(unbound.materialize_ordered(&root, &docs, &outputs).is_err());
        Ok(())
    }

    #[test]
    fn materializes_interleaved_segments_with_exact_non_overlapping_spans()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = module_input(
            "src/a.css",
            "@layer alpha, beta;\n@layer alpha { .a1 { color: red; } }\n@import \"./b.css\";\n@layer alpha { .a2 { color: green; } }\n",
            StyleDialect::Css,
            true,
        );
        let imported = module_input(
            "src/b.css",
            "@layer beta { .b1 { color: blue; } }\n",
            StyleDialect::Css,
            false,
        );

        let plan = materialize_linked_emission_segments_v0(
            &fixture_key(&entry),
            &[entry.clone(), imported.clone()],
        )
        .map_err(|err| format!("{err:?}"))?;

        assert_eq!(plan.segments.len(), 3);
        assert_eq!(plan.interleaved_module_transition_count, 1);
        assert_eq!(plan.segments[0].module_instance, fixture_key(&entry));
        assert_eq!(plan.segments[1].module_instance, fixture_key(&imported));
        assert_eq!(plan.segments[2].module_instance, fixture_key(&entry));

        let a1_pos = plan.output_css.find(".a1").ok_or("a1 present")?;
        let b1_pos = plan.output_css.find(".b1").ok_or("b1 present")?;
        let a2_pos = plan.output_css.find(".a2").ok_or("a2 present")?;
        assert!(a1_pos < b1_pos && b1_pos < a2_pos);

        for segment in &plan.segments {
            assert_eq!(
                &plan.output_css[segment.generated_start..segment.generated_end],
                segment.generated_text.as_str()
            );
        }
        assert!(plan.segments[0].generated_end < plan.segments[1].generated_start);
        assert!(plan.segments[1].generated_end < plan.segments[2].generated_start);
        Ok(())
    }

    #[test]
    fn synthesizes_wrapper_contexts_and_preserves_repeated_css_occurrences()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = module_input(
            "src/entry.css",
            "@import \"./card.css\" layer(base);\n@import \"./card.css\" layer(overrides) supports(display: grid) screen;\n",
            StyleDialect::Css,
            true,
        );
        let card = module_input(
            "src/card.css",
            ".card { display: grid; }",
            StyleDialect::Css,
            false,
        );

        let plan = materialize_linked_emission_segments_v0(&fixture_key(&entry), &[entry, card])
            .map_err(|err| format!("{err:?}"))?;

        assert_eq!(plan.segments.len(), 2);
        assert_eq!(
            plan.segments[0].generated_text,
            "@layer base {\n.card { display: grid; }\n}"
        );
        assert_eq!(
            plan.segments[1].generated_text,
            "@media screen {\n@supports (display: grid) {\n@layer overrides {\n.card { display: grid; }\n}\n}\n}"
        );
        assert_ne!(
            plan.segments[0].generated_start,
            plan.segments[1].generated_start
        );
        Ok(())
    }

    #[test]
    fn refuses_recursive_import_cycle_fail_closed() {
        let a = module_input(
            "src/a.css",
            "@import \"./b.css\";\n.a {}",
            StyleDialect::Css,
            true,
        );
        let b = module_input(
            "src/b.css",
            "@import \"./a.css\";\n.b {}",
            StyleDialect::Css,
            false,
        );

        let result = materialize_linked_emission_segments_v0(&fixture_key(&a), &[a, b]);
        assert_eq!(
            result,
            Err(LinkedEmissionSegmentRefusalReasonV0::UnresolvedOccurrenceCycle)
        );
    }

    #[test]
    fn source_map_entries_track_interleaved_lines_and_sass_once_dedup()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = module_input(
            "src/entry.scss",
            "@use \"./tokens.scss\";\n.before { color: red; }\n@use \"./tokens.scss\";\n.after { color: blue; }\n",
            StyleDialect::Scss,
            true,
        );
        let tokens = module_input(
            "src/tokens.scss",
            ".tok { display: block; }\n",
            StyleDialect::Scss,
            false,
        );
        let plan = materialize_linked_emission_segments_v0(
            &fixture_key(&entry),
            &[entry.clone(), tokens.clone()],
        )
        .map_err(|err| format!("{err:?}"))?;

        // Second @use "./tokens.scss" must collapse (Once semantics), yielding 3 segments:
        // tokens -> entry(.before) -> entry(.after).
        assert_eq!(plan.segments.len(), 3);
        assert_eq!(plan.segments[0].module_instance, fixture_key(&tokens));
        assert_eq!(plan.segments[1].module_instance, fixture_key(&entry));
        assert_eq!(plan.segments[2].module_instance, fixture_key(&entry));

        let maps = plan.source_map_entries();
        assert_eq!(maps.len(), 3);
        assert_eq!(maps[0].generated_start_line, 0);
        assert!(maps[1].generated_start_line > maps[0].generated_start_line);
        assert!(maps[2].generated_start_line > maps[1].generated_start_line);
        Ok(())
    }

    #[test]
    fn refuses_anonymous_layer_reopen_across_interleaved_imports() {
        let entry = module_input(
            "src/entry.css",
            "@layer { .a1 { color: red; } }\n@import \"./b.css\";\n@layer { .a2 { color: blue; } }\n",
            StyleDialect::Css,
            true,
        );
        let b = module_input(
            "src/b.css",
            ".b { color: green; }",
            StyleDialect::Css,
            false,
        );
        assert_eq!(
            materialize_linked_emission_segments_v0(&fixture_key(&entry), &[entry, b]),
            Err(LinkedEmissionSegmentRefusalReasonV0::AnonymousLayerReopen)
        );
    }

    #[test]
    fn refuses_anonymous_layer_import_wrapper_split_by_child_interleaving() {
        let entry = module_input(
            "src/entry.css",
            "@import \"./mid.css\" layer;\n",
            StyleDialect::Css,
            true,
        );
        let mid = module_input(
            "src/mid.css",
            ".m1 { color: red; }\n@import \"./leaf.css\";\n.m2 { color: blue; }\n",
            StyleDialect::Css,
            false,
        );
        let leaf = module_input(
            "src/leaf.css",
            ".leaf { color: green; }",
            StyleDialect::Css,
            false,
        );
        assert_eq!(
            materialize_linked_emission_segments_v0(&fixture_key(&entry), &[entry, mid, leaf]),
            Err(LinkedEmissionSegmentRefusalReasonV0::AnonymousLayerReopen)
        );
    }

    #[test]
    fn refuses_namespace_sensitive_rules_across_module_inlining() {
        let entry = module_input(
            "src/entry.css",
            "@namespace svg url(http://www.w3.org/2000/svg);\n@import \"./child.css\";\nsvg|a { fill: red; }\n",
            StyleDialect::Css,
            true,
        );
        let child = module_input(
            "src/child.css",
            "a { color: blue; }",
            StyleDialect::Css,
            false,
        );
        assert_eq!(
            materialize_linked_emission_segments_v0(&fixture_key(&entry), &[entry, child]),
            Err(LinkedEmissionSegmentRefusalReasonV0::NamespaceSensitiveRule)
        );
    }

    #[test]
    fn source_map_omits_sources_content_by_default_and_includes_on_opt_in()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = module_input(
            "src/a.css",
            ".a1 { color: red; }\n@import \"./b.css\";\n.a2 { color: green; }\n",
            StyleDialect::Css,
            true,
        );
        let b = module_input(
            "src/b.css",
            ".b1 { color: blue; }\n",
            StyleDialect::Css,
            false,
        );
        let plan = materialize_linked_emission_segments_v0(
            &fixture_key(&entry),
            &[entry.clone(), b.clone()],
        )
        .map_err(|err| format!("{err:?}"))?;

        let mut sources = BTreeMap::new();
        sources.insert(fixture_key(&entry), entry.source.clone());
        sources.insert(fixture_key(&b), b.source.clone());

        let default_map = plan
            .source_map_with_options(&sources, LinkedEmissionSegmentSourceMapOptionsV0::default());
        assert_eq!(default_map.version, 3);
        assert_eq!(default_map.sources, vec!["src/a.css", "src/b.css"]);
        assert_eq!(default_map.sources_content, None);
        let default_json = serde_json::to_string(&default_map)?;
        assert!(!default_json.contains("sourcesContent"));

        let opt_in_map = plan.source_map_with_options(
            &sources,
            LinkedEmissionSegmentSourceMapOptionsV0 {
                include_sources_content: true,
            },
        );
        assert_eq!(
            opt_in_map.sources_content,
            Some(vec![Some(entry.source), Some(b.source)])
        );
        Ok(())
    }

    #[test]
    fn bundle_segment_materializer_preserves_transformed_css_and_wrappers()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = module_input(
            "src/entry.css",
            "@import \"./theme.css\" layer(base) screen;\n.entry { color: black; }\n",
            StyleDialect::Css,
            true,
        );
        let theme = module_input(
            "src/theme.css",
            ".theme { color: blue; }\n",
            StyleDialect::Css,
            false,
        );
        let transformed = vec![
            TransformBundleTransformedModuleV0::new(
                fixture_key(&entry),
                ".entry_hash1 { color: black; }".to_string(),
            ),
            TransformBundleTransformedModuleV0::new(
                fixture_key(&theme),
                ".theme_hash2 { color: blue; }".to_string(),
            ),
        ];
        let plan = materialize_linked_emission_segments_for_bundle_v0(
            &fixture_key(&entry),
            &[entry, theme],
            &transformed,
        )
        .map_err(|err| format!("{err:?}"))?;

        assert!(plan.has_non_default_wrappers());
        assert!(plan.output_css.contains("@media screen"));
        assert!(plan.output_css.contains("@layer base"));
        assert!(plan.output_css.contains(".theme_hash2"));
        assert!(plan.output_css.contains(".entry_hash1"));
        Ok(())
    }

    #[test]
    fn nested_conditional_imports_compose_parent_and_child_wrappers()
    -> Result<(), Box<dyn std::error::Error>> {
        let a = module_input(
            "src/a.css",
            "@import \"./b.css\" layer(outer) supports(display: grid) screen;\n.a { color: black; }\n",
            StyleDialect::Css,
            true,
        );
        let b = module_input(
            "src/b.css",
            "@import \"./c.css\" layer(inner) supports(color: red) (min-width: 600px);\n.b { color: blue; }\n",
            StyleDialect::Css,
            false,
        );
        let c = module_input(
            "src/c.css",
            ".c { color: green; }\n",
            StyleDialect::Css,
            false,
        );
        let plan = materialize_linked_emission_segments_v0(&fixture_key(&a), &[a, b, c])
            .map_err(|err| format!("{err:?}"))?;

        let c_segment = plan
            .segments
            .iter()
            .find(|segment| segment.generated_text.contains(".c"))
            .ok_or("expected segment for c.css")?;
        assert_eq!(
            c_segment.wrapper_context.layer.as_deref(),
            Some("outer.inner")
        );
        assert_eq!(
            c_segment.wrapper_context.supports.as_deref(),
            Some("(display: grid) and (color: red)")
        );
        assert_eq!(c_segment.wrapper_context.outer_media, vec!["screen"]);
        assert!(
            c_segment
                .wrapper_context
                .media
                .as_deref()
                .is_some_and(|m| m.contains("min-width") && m.contains("600px")),
            "expected child media query in {:?}",
            c_segment.wrapper_context.media
        );
        assert!(c_segment.generated_text.contains("@media screen"));
        assert!(
            c_segment.generated_text.contains("@media")
                && c_segment.generated_text.contains("min-width")
        );
        assert!(
            c_segment
                .generated_text
                .contains("@supports (display: grid) and (color: red)")
        );
        assert!(c_segment.generated_text.contains("@layer outer.inner"));
        let (body_start, body_end) = c_segment.body_generated_range();
        assert_eq!(
            &plan.output_css[body_start..body_end],
            ".c { color: green; }"
        );
        Ok(())
    }

    #[test]
    fn leading_comment_and_uppercase_layer_prelude_preserve_interleaved_cascade_order()
    -> Result<(), Box<dyn std::error::Error>> {
        let b = module_input(
            "src/b.css",
            "@layer second { .x { color: blue; } }\n",
            StyleDialect::Css,
            false,
        );
        for entry_src in [
            "@layer first, second;\n@import \"./b.css\";\n@layer first { .x { color: red; } }\n",
            "/* header */\n@layer first, second;\n@import \"./b.css\";\n@layer first { .x { color: red; } }\n",
            "/* header */\n@LAYER first, second;\n@import \"./b.css\";\n@layer first { .x { color: red; } }\n",
        ] {
            let a = module_input("src/a.css", entry_src, StyleDialect::Css, true);
            let plan = materialize_linked_emission_segments_v0(&fixture_key(&a), &[a, b.clone()])
                .map_err(|err| format!("{err:?}"))?;
            assert!(
                plan.has_interleaved_or_repeated_occurrences(),
                "expected CST-classified spec-valid interleaving for:\n{entry_src}"
            );
            let lower = plan.output_css.to_ascii_lowercase();
            let order_stmt = lower
                .find("@layer first, second;")
                .ok_or("missing layer statement")?;
            let second_block = lower
                .find("@layer second")
                .ok_or("missing imported second layer")?;
            let first_block = lower
                .find("@layer first {")
                .ok_or("missing trailing first layer")?;
            assert!(
                order_stmt < second_block && second_block < first_block,
                "expected order stmt < second < first, got:\n{}",
                plan.output_css
            );
        }
        Ok(())
    }

    #[test]
    fn repeated_adjacent_css_imports_preserve_both_occurrences_while_sass_use_deduplicates()
    -> Result<(), Box<dyn std::error::Error>> {
        let a_css = module_input(
            "src/a.css",
            "@import \"./b.css\";\n@import \"./b.css\";\n",
            StyleDialect::Css,
            true,
        );
        let b_css = module_input(
            "src/b.css",
            ".b { color: green; }\n",
            StyleDialect::Css,
            false,
        );
        let css_plan =
            materialize_linked_emission_segments_v0(&fixture_key(&a_css), &[a_css, b_css])
                .map_err(|err| format!("{err:?}"))?;
        assert!(
            css_plan.has_interleaved_or_repeated_occurrences(),
            "repeated CSS @import must activate segment emission"
        );
        assert_eq!(css_plan.segments.len(), 2);
        assert_ne!(
            css_plan.segments[0].occurrence,
            css_plan.segments[1].occurrence
        );
        assert!(css_plan.segments[0].generated_end < css_plan.segments[1].generated_start);
        assert_eq!(
            css_plan.output_css.matches(".b { color: green; }").count(),
            2
        );

        let a_scss = module_input(
            "src/a.scss",
            "@use \"./b.scss\";\n@use \"./b.scss\";\n",
            StyleDialect::Scss,
            true,
        );
        let b_scss = module_input(
            "src/b.scss",
            ".b { color: green; }\n",
            StyleDialect::Scss,
            false,
        );
        let scss_plan =
            materialize_linked_emission_segments_v0(&fixture_key(&a_scss), &[a_scss, b_scss])
                .map_err(|err| format!("{err:?}"))?;
        assert!(!scss_plan.has_interleaved_or_repeated_occurrences());
        assert_eq!(scss_plan.segments.len(), 1);
        Ok(())
    }

    #[test]
    fn parent_ending_at_import_preserves_layer_order_prelude_ahead_of_imported_blocks()
    -> Result<(), Box<dyn std::error::Error>> {
        let b = module_input(
            "src/b.css",
            "@layer second { .x { color: blue; } }\n@layer first { .x { color: red; } }\n",
            StyleDialect::Css,
            false,
        );
        for entry_src in [
            "@layer first, second;\n@import \"./b.css\";\n",
            "/* header */\n@layer first, second;\n@import \"./b.css\";\n",
        ] {
            let a = module_input("src/a.css", entry_src, StyleDialect::Css, true);
            let plan = materialize_linked_emission_segments_v0(&fixture_key(&a), &[a, b.clone()])
                .map_err(|err| format!("{err:?}"))?;
            assert!(
                plan.has_interleaved_or_repeated_occurrences(),
                "parent ending at @import after @layer order must activate segment emission:\n{entry_src}"
            );
            let order_stmt = plan
                .output_css
                .find("@layer first, second;")
                .ok_or("missing layer order statement")?;
            let second_block = plan
                .output_css
                .find("@layer second")
                .ok_or("missing imported second layer")?;
            assert!(
                order_stmt < second_block,
                "expected @layer order statement ahead of imported block, got:\n{}",
                plan.output_css
            );
        }
        Ok(())
    }

    #[test]
    fn spec_valid_diamond_css_import_preserves_blue_red_blue_cascade_occurrences()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = module_input(
            "src/app.css",
            "@import \"./left.css\";\n@import \"./right.css\";\n",
            StyleDialect::Css,
            true,
        );
        let left = module_input(
            "src/left.css",
            "@import \"./blue.css\";\n.x { color: red; }\n",
            StyleDialect::Css,
            false,
        );
        let right = module_input(
            "src/right.css",
            "@import \"./blue.css\";\n",
            StyleDialect::Css,
            false,
        );
        let blue = module_input(
            "src/blue.css",
            ".x { color: blue; }\n",
            StyleDialect::Css,
            false,
        );
        let plan = materialize_linked_emission_segments_v0(
            &fixture_key(&entry),
            &[entry, left, right, blue],
        )
        .map_err(|err| format!("{err:?}"))?;
        assert!(
            plan.has_interleaved_or_repeated_occurrences(),
            "spec-valid cross-importer CSS diamond must activate segment emission"
        );
        let first_blue = plan
            .output_css
            .find("color: blue")
            .ok_or("missing first blue")?;
        let red = plan.output_css.find("color: red").ok_or("missing red")?;
        let last_blue = plan
            .output_css
            .rfind("color: blue")
            .ok_or("missing last blue")?;
        assert!(
            first_blue < red && red < last_blue,
            "expected blue -> red -> blue, got:\n{}",
            plan.output_css
        );
        Ok(())
    }
}
