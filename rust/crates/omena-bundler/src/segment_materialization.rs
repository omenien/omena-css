use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{
    ImportDialectSemanticsV0, ImportOccurrenceContextV0, ImportOccurrenceIdV0, ModuleIdV0,
    ModuleInstanceKeyV0, ParseResult, collect_import_occurrence_facts_from_cst,
    is_at_rule_node_kind, parse,
};
use serde::Serialize;

use crate::{
    TransformBundleModuleInputV0, TransformBundleTransformedModuleV0,
    occurrence_adjacency::resolve_relative_module_path,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentV0 {
    pub segment_index: usize,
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
        if self.wrapper_context.is_default() {
            return (self.generated_start, self.generated_end);
        }
        let (_, prefix_len, _) = self.wrapper_context.wrap_css_with_body_offsets("x");
        let suffix_len = self
            .wrapper_context
            .wrap_css("x")
            .len()
            .saturating_sub(prefix_len + 1);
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
        // 1. Spec-valid CSS `@import` prelude (`@charset` and/or statement-form
        //    `@layer a, b;` with optional comments/trivia and case-insensitive
        //    keywords) emitted before any later imported module segment. This
        //    applies whether or not the parent emits additional rules after the
        //    `@import` — otherwise topological post-order emission would hoist
        //    imported `@layer` blocks ahead of the parent's `@layer` order
        //    declaration.
        for i in 0..self.segments.len() {
            let candidate = &self.segments[i];
            let has_later_imported_descendant = self.segments[(i + 1)..].iter().any(|later| {
                let Some(later_occ) = later.occurrence.as_ref() else {
                    return false;
                };
                if later.module_instance == candidate.module_instance {
                    return false;
                }
                match candidate.occurrence.as_ref() {
                    None => true,
                    Some(cand_occ) => later_occ.importer() != cand_occ.importer(),
                }
            });
            if !has_later_imported_descendant {
                continue;
            }
            let prelude = self
                .output_css
                .get(candidate.generated_start..candidate.generated_end)
                .unwrap_or("");
            if classify_css_text_prelude(prelude) == SegmentPreludeClassV0::SpecValidAtImportPrelude
            {
                return true;
            }
        }

        // 2. Repeated occurrence-semantics CSS `@import` targets (both within
        //    one importer and across distinct importers in a valid CSS diamond)
        //    must emit each occurrence in cascade order rather than collapsing
        //    onto the legacy module-dedup path. Legacy post-rule `@import`
        //    fixtures (where an importer emitted a style rule or non-prelude
        //    block before its `@import`) retain legacy module deduplication.
        let mut importers_with_post_rule_prelude = BTreeSet::<&ModuleInstanceKeyV0>::new();
        let mut seen_occurrence_targets =
            BTreeMap::<&ModuleInstanceKeyV0, &ImportOccurrenceIdV0>::new();
        for segment in &self.segments {
            let text = self
                .output_css
                .get(segment.generated_start..segment.generated_end)
                .unwrap_or("");
            if classify_css_text_prelude(text) == SegmentPreludeClassV0::PostRuleOrBlockLegacy {
                importers_with_post_rule_prelude.insert(&segment.module_instance);
            }
            if let Some(occ) = segment.occurrence.as_ref()
                && occ.semantics() == ImportDialectSemanticsV0::Occurrence
            {
                let importer = occ.importer();
                if !importers_with_post_rule_prelude.contains(importer) {
                    if let Some(first_occ) = seen_occurrence_targets.get(&segment.module_instance) {
                        if *first_occ != occ {
                            return true;
                        }
                    } else {
                        seen_occurrence_targets.insert(&segment.module_instance, occ);
                    }
                }
            }
        }

        false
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

struct SegmentEmissionAccumulator {
    segments: Vec<LinkedEmissionSegmentV0>,
    output_css: String,
    emitted_once_modules: BTreeSet<ModuleInstanceKeyV0>,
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
    materialize_linked_emission_segments_inner(entrypoint, modules, Some(&transformed_by_instance))
}

fn materialize_linked_emission_segments_inner(
    entrypoint: &ModuleInstanceKeyV0,
    modules: &[TransformBundleModuleInputV0],
    transformed_by_instance: Option<&BTreeMap<ModuleInstanceKeyV0, &str>>,
) -> Result<LinkedEmissionSegmentPlanV0, LinkedEmissionSegmentRefusalReasonV0> {
    let mut by_instance = BTreeMap::<ModuleInstanceKeyV0, &TransformBundleModuleInputV0>::new();
    let mut by_canonical = BTreeMap::<String, ModuleInstanceKeyV0>::new();
    for module in modules {
        let instance = module.module_instance_key();
        by_canonical.insert(instance.module().as_str().to_string(), instance.clone());
        by_instance.insert(instance, module);
    }

    if !by_instance.contains_key(entrypoint) {
        return Err(LinkedEmissionSegmentRefusalReasonV0::MissingEntrypoint);
    }

    let mut accumulator = SegmentEmissionAccumulator {
        segments: Vec::new(),
        output_css: String::new(),
        emitted_once_modules: BTreeSet::new(),
    };
    let mut active_stack = BTreeSet::<ModuleInstanceKeyV0>::new();
    materialize_module_segments_recursive(
        entrypoint,
        None,
        &LinkedEmissionWrapperContextV0::default(),
        &by_instance,
        &by_canonical,
        transformed_by_instance,
        &mut active_stack,
        &mut accumulator,
    )?;

    let interleaved_module_transition_count =
        count_interleaved_module_transitions(accumulator.segments.as_slice());

    Ok(LinkedEmissionSegmentPlanV0 {
        segments: accumulator.segments,
        output_css: accumulator.output_css,
        interleaved_module_transition_count,
    })
}

type ActiveModuleStack = BTreeSet<ModuleInstanceKeyV0>;

#[allow(clippy::too_many_arguments)]
fn materialize_module_segments_recursive(
    instance: &ModuleInstanceKeyV0,
    via_occurrence: Option<&ImportOccurrenceIdV0>,
    wrapper: &LinkedEmissionWrapperContextV0,
    by_instance: &BTreeMap<ModuleInstanceKeyV0, &TransformBundleModuleInputV0>,
    by_canonical: &BTreeMap<String, ModuleInstanceKeyV0>,
    transformed_by_instance: Option<&BTreeMap<ModuleInstanceKeyV0, &str>>,
    active_stack: &mut ActiveModuleStack,
    accumulator: &mut SegmentEmissionAccumulator,
) -> Result<(), LinkedEmissionSegmentRefusalReasonV0> {
    let Some(module) = BTreeMap::get(by_instance, instance).copied() else {
        return Ok(());
    };
    if !active_stack.insert(instance.clone()) {
        return Err(LinkedEmissionSegmentRefusalReasonV0::UnresolvedOccurrenceCycle);
    }

    let source = module.source.as_str();
    let parsed = parse(source, module.dialect);
    let occurrence_facts = collect_import_occurrence_facts_from_cst(source, &parsed, instance);
    let cst_safety = inspect_module_cst_segment_safety(source, &parsed);

    // Compute exact CST statement spans for each import occurrence so surrounding
    // non-import CSS segments preserve true source order (enabling A1 -> B1 -> A2).
    let mut import_statements =
        Vec::<(usize, usize, omena_parser::ParsedImportOccurrenceFactV0)>::new();
    for fact in occurrence_facts {
        let occ_start = fact.occurrence.range_start() as usize;
        let occ_end = fact.occurrence.range_end() as usize;
        let (stmt_start, stmt_end) =
            find_cst_import_statement_span(source, &parsed, occ_start, occ_end);
        import_statements.push((stmt_start, stmt_end, fact));
    }
    import_statements.sort_by_key(|(start, end, fact)| (*start, *end, fact.occurrence.ordinal()));

    let mut has_resolved_import = false;
    for (_, _, fact) in &import_statements {
        if resolve_segment_target(
            module.source_path.as_str(),
            fact.source.as_str(),
            by_canonical,
        )
        .is_some()
        {
            has_resolved_import = true;
            break;
        }
    }

    // Fail closed if `@namespace` interacts with cross-module segment inlining.
    if cst_safety.has_namespace_rule && (via_occurrence.is_some() || has_resolved_import) {
        BTreeSet::remove(active_stack, instance);
        return Err(LinkedEmissionSegmentRefusalReasonV0::NamespaceSensitiveRule);
    }

    // Fail closed if anonymous `@layer { ... }` blocks span across a resolved import.
    if has_resolved_import && !cst_safety.anonymous_layer_starts.is_empty() {
        let mut crosses_anonymous_layer = false;
        for (stmt_start, stmt_end, fact) in &import_statements {
            let resolves = resolve_segment_target(
                module.source_path.as_str(),
                fact.source.as_str(),
                by_canonical,
            )
            .is_some();
            if !resolves {
                continue;
            }
            let mut has_before = false;
            let mut has_after = false;
            for &pos in &cst_safety.anonymous_layer_starts {
                if pos < *stmt_start {
                    has_before = true;
                }
                if pos >= *stmt_end {
                    has_after = true;
                }
            }
            if has_before && has_after {
                crosses_anonymous_layer = true;
                break;
            }
        }
        if crosses_anonymous_layer {
            BTreeSet::remove(active_stack, instance);
            return Err(LinkedEmissionSegmentRefusalReasonV0::AnonymousLayerReopen);
        }
    }

    // Check whether any real (non-trivia/non-comment) CSS statement precedes a
    // resolved import. Leading comments/whitespace alone preserve the
    // module-monotone transformed CSS path.
    let mut has_css_before_resolved_import = false;
    for (stmt_start, _, fact) in &import_statements {
        let resolves = resolve_segment_target(
            module.source_path.as_str(),
            fact.source.as_str(),
            by_canonical,
        )
        .is_some();
        if !resolves {
            continue;
        }
        let mut probe = 0usize;
        let mut found_before = false;
        for (prev_start, prev_end, _) in &import_statements {
            if *prev_start >= *stmt_start {
                break;
            }
            if classify_cst_statements_in_range(source, &parsed, probe, *prev_start)
                != SegmentPreludeClassV0::TriviaOnly
            {
                found_before = true;
                break;
            }
            probe = probe.max(*prev_end);
        }
        if found_before
            || classify_cst_statements_in_range(source, &parsed, probe, *stmt_start)
                != SegmentPreludeClassV0::TriviaOnly
        {
            has_css_before_resolved_import = true;
            break;
        }
    }

    let segments_before_self = accumulator.segments.len();

    if !has_css_before_resolved_import
        && let Some(transformed_css) =
            transformed_by_instance.and_then(|map| BTreeMap::get(map, instance).copied())
    {
        for (_, _, fact) in &import_statements {
            let target_instance = resolve_segment_target(
                module.source_path.as_str(),
                fact.source.as_str(),
                by_canonical,
            );
            if let Some(target) = target_instance {
                let should_emit = match fact.occurrence.semantics() {
                    ImportDialectSemanticsV0::Once => {
                        let SegmentEmissionAccumulator {
                            emitted_once_modules,
                            ..
                        } = accumulator;
                        emitted_once_modules.insert(target.clone())
                    }
                    ImportDialectSemanticsV0::Occurrence => true,
                };
                if should_emit {
                    let edge_wrapper = LinkedEmissionWrapperContextV0::from_occurrence_context(
                        fact.occurrence.context(),
                    );
                    let child_wrapper = wrapper.compose_child(&edge_wrapper);
                    materialize_module_segments_recursive(
                        &target,
                        Some(&fact.occurrence),
                        &child_wrapper,
                        by_instance,
                        by_canonical,
                        transformed_by_instance,
                        active_stack,
                        accumulator,
                    )?;
                }
            }
        }
        let mut slice_start = 0usize;
        for (_, stmt_end, _) in &import_statements {
            slice_start = (*stmt_end).min(source.len());
        }
        accumulator.push_css_text_segment(
            transformed_css,
            slice_start,
            source.len(),
            instance,
            via_occurrence,
            wrapper,
        );
    } else {
        let mut cursor = 0usize;
        for (stmt_start, stmt_end, fact) in import_statements {
            if stmt_start > cursor {
                accumulator.push_source_slice_segment(
                    source,
                    cursor,
                    stmt_start,
                    instance,
                    via_occurrence,
                    wrapper,
                );
            }
            let target_instance = resolve_segment_target(
                module.source_path.as_str(),
                fact.source.as_str(),
                by_canonical,
            );
            if let Some(target) = target_instance {
                let should_emit = match fact.occurrence.semantics() {
                    ImportDialectSemanticsV0::Once => {
                        let SegmentEmissionAccumulator {
                            emitted_once_modules,
                            ..
                        } = accumulator;
                        emitted_once_modules.insert(target.clone())
                    }
                    ImportDialectSemanticsV0::Occurrence => true,
                };
                if should_emit {
                    let edge_wrapper = LinkedEmissionWrapperContextV0::from_occurrence_context(
                        fact.occurrence.context(),
                    );
                    let child_wrapper = wrapper.compose_child(&edge_wrapper);
                    materialize_module_segments_recursive(
                        &target,
                        Some(&fact.occurrence),
                        &child_wrapper,
                        by_instance,
                        by_canonical,
                        transformed_by_instance,
                        active_stack,
                        accumulator,
                    )?;
                }
            }
            if stmt_end > cursor {
                cursor = stmt_end;
            }
        }

        if cursor < source.len() {
            accumulator.push_source_slice_segment(
                source,
                cursor,
                source.len(),
                instance,
                via_occurrence,
                wrapper,
            );
        }
    }

    // Fail closed if an anonymous `@layer` import wrapper would be reopened
    // across multiple emitted segments of the same imported module.
    if wrapper.anonymous_layer && wrapper.layer.is_none() {
        let own_emitted_segments = accumulator.segments[segments_before_self..]
            .iter()
            .filter(|segment| &segment.module_instance == instance)
            .count();
        if own_emitted_segments > 1 {
            BTreeSet::remove(active_stack, instance);
            return Err(LinkedEmissionSegmentRefusalReasonV0::AnonymousLayerReopen);
        }
    }

    BTreeSet::remove(active_stack, instance);
    Ok(())
}

impl SegmentEmissionAccumulator {
    fn push_source_slice_segment(
        &mut self,
        source: &str,
        slice_start: usize,
        slice_end: usize,
        instance: &ModuleInstanceKeyV0,
        via_occurrence: Option<&ImportOccurrenceIdV0>,
        wrapper: &LinkedEmissionWrapperContextV0,
    ) {
        let Some(raw_slice) = source.get(slice_start..slice_end) else {
            return;
        };
        self.push_css_text_segment(
            raw_slice,
            slice_start,
            slice_end,
            instance,
            via_occurrence,
            wrapper,
        );
    }

    fn push_css_text_segment(
        &mut self,
        raw_css: &str,
        slice_start: usize,
        slice_end: usize,
        instance: &ModuleInstanceKeyV0,
        via_occurrence: Option<&ImportOccurrenceIdV0>,
        wrapper: &LinkedEmissionWrapperContextV0,
    ) {
        let trimmed = raw_css.trim();
        if trimmed.is_empty() {
            return;
        }
        let wrapped = wrapper.wrap_css(trimmed);
        let Self {
            segments,
            output_css,
            ..
        } = self;
        if !output_css.is_empty() {
            output_css.push('\n');
        }
        let generated_start = output_css.len();
        output_css.push_str(wrapped.as_str());
        let generated_end = output_css.len();
        let segment_index = segments.len();
        segments.push(LinkedEmissionSegmentV0 {
            segment_index,
            module_instance: instance.clone(),
            occurrence: via_occurrence.cloned(),
            source_range_start: slice_start,
            source_range_end: slice_end,
            generated_start,
            generated_end,
            generated_text: wrapped,
            wrapper_context: wrapper.clone(),
        });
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

struct ModuleCstSegmentSafety {
    has_namespace_rule: bool,
    anonymous_layer_starts: Vec<usize>,
}

fn inspect_module_cst_segment_safety(source: &str, parsed: &ParseResult) -> ModuleCstSegmentSafety {
    let mut has_namespace_rule = false;
    let mut anonymous_layer_starts = Vec::new();
    for node in parsed.syntax().descendants() {
        if !is_at_rule_node_kind(node.kind()) {
            continue;
        }
        let range = node.text_range();
        let start = usize::from(range.start()).min(source.len());
        let end = usize::from(range.end()).min(source.len());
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
        has_namespace_rule,
        anonymous_layer_starts,
    }
}

fn find_cst_import_statement_span(
    source: &str,
    parsed: &ParseResult,
    range_start: usize,
    range_end: usize,
) -> (usize, usize) {
    let mut best: Option<(usize, usize)> = None;
    for node in parsed.syntax().descendants() {
        if !is_at_rule_node_kind(node.kind()) {
            continue;
        }
        let range = node.text_range();
        let start = usize::from(range.start()).min(source.len());
        let end = usize::from(range.end()).min(source.len());
        if start <= range_start && range_end <= end {
            match best {
                Some((best_start, best_end)) if (end - start) >= (best_end - best_start) => {}
                _ => best = Some((start, end)),
            }
        }
    }
    if let Some((start, end)) = best {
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

fn resolve_segment_target(
    importer_path: &str,
    specifier: &str,
    by_canonical: &BTreeMap<String, ModuleInstanceKeyV0>,
) -> Option<ModuleInstanceKeyV0> {
    let resolved = resolve_relative_module_path(importer_path, specifier);
    if let Some(found) = BTreeMap::get(by_canonical, resolved.as_str()) {
        return Some(found.clone());
    }
    let direct = ModuleIdV0::from_resolved_canonical(specifier);
    BTreeMap::get(by_canonical, direct.as_str()).cloned()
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
            &entry.module_instance_key(),
            &[entry.clone(), imported.clone()],
        )
        .map_err(|err| format!("{err:?}"))?;

        assert_eq!(plan.segments.len(), 3);
        assert_eq!(plan.interleaved_module_transition_count, 1);
        assert_eq!(
            plan.segments[0].module_instance,
            entry.module_instance_key()
        );
        assert_eq!(
            plan.segments[1].module_instance,
            imported.module_instance_key()
        );
        assert_eq!(
            plan.segments[2].module_instance,
            entry.module_instance_key()
        );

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

        let plan =
            materialize_linked_emission_segments_v0(&entry.module_instance_key(), &[entry, card])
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

        let result = materialize_linked_emission_segments_v0(&a.module_instance_key(), &[a, b]);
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
            &entry.module_instance_key(),
            &[entry.clone(), tokens.clone()],
        )
        .map_err(|err| format!("{err:?}"))?;

        // Second @use "./tokens.scss" must collapse (Once semantics), yielding 3 segments:
        // tokens -> entry(.before) -> entry(.after).
        assert_eq!(plan.segments.len(), 3);
        assert_eq!(
            plan.segments[0].module_instance,
            tokens.module_instance_key()
        );
        assert_eq!(
            plan.segments[1].module_instance,
            entry.module_instance_key()
        );
        assert_eq!(
            plan.segments[2].module_instance,
            entry.module_instance_key()
        );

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
            materialize_linked_emission_segments_v0(&entry.module_instance_key(), &[entry, b]),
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
            materialize_linked_emission_segments_v0(
                &entry.module_instance_key(),
                &[entry, mid, leaf]
            ),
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
            materialize_linked_emission_segments_v0(&entry.module_instance_key(), &[entry, child]),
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
            &entry.module_instance_key(),
            &[entry.clone(), b.clone()],
        )
        .map_err(|err| format!("{err:?}"))?;

        let mut sources = BTreeMap::new();
        sources.insert(entry.module_instance_key(), entry.source.clone());
        sources.insert(b.module_instance_key(), b.source.clone());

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
                entry.module_instance_key(),
                ".entry_hash1 { color: black; }".to_string(),
            ),
            TransformBundleTransformedModuleV0::new(
                theme.module_instance_key(),
                ".theme_hash2 { color: blue; }".to_string(),
            ),
        ];
        let plan = materialize_linked_emission_segments_for_bundle_v0(
            &entry.module_instance_key(),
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
        let plan = materialize_linked_emission_segments_v0(&a.module_instance_key(), &[a, b, c])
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
            let plan =
                materialize_linked_emission_segments_v0(&a.module_instance_key(), &[a, b.clone()])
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
            materialize_linked_emission_segments_v0(&a_css.module_instance_key(), &[a_css, b_css])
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
        let scss_plan = materialize_linked_emission_segments_v0(
            &a_scss.module_instance_key(),
            &[a_scss, b_scss],
        )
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
            let plan =
                materialize_linked_emission_segments_v0(&a.module_instance_key(), &[a, b.clone()])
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
            &entry.module_instance_key(),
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
