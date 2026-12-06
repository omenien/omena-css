use std::collections::{BTreeMap, BTreeSet};

use omena_parser::{
    ImportDialectSemanticsV0, ImportOccurrenceContextV0, ImportOccurrenceIdV0, ModuleIdV0,
    ModuleInstanceKeyV0, collect_import_occurrence_facts_from_cst, parse,
};
use serde::Serialize;

use crate::{TransformBundleModuleInputV0, occurrence_adjacency::resolve_relative_module_path};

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
}

impl LinkedEmissionWrapperContextV0 {
    pub fn from_occurrence_context(context: &ImportOccurrenceContextV0) -> Self {
        Self {
            layer: context.layer.clone(),
            anonymous_layer: context.anonymous_layer,
            supports: context.supports.clone(),
            media: context.media.clone(),
        }
    }

    pub fn wrap_css(&self, css: &str) -> String {
        let mut wrapped = css.trim().to_string();
        if wrapped.is_empty() {
            return wrapped;
        }
        if let Some(layer_name) = self.layer.as_deref() {
            wrapped = format!("@layer {layer_name} {{\n{wrapped}\n}}");
        } else if self.anonymous_layer {
            wrapped = format!("@layer {{\n{wrapped}\n}}");
        }
        if let Some(supports_cond) = self.supports.as_deref() {
            let cond = if supports_cond.starts_with('(') {
                supports_cond.to_string()
            } else {
                format!("({supports_cond})")
            };
            wrapped = format!("@supports {cond} {{\n{wrapped}\n}}");
        }
        if let Some(media_query) = self.media.as_deref() {
            wrapped = format!("@media {media_query} {{\n{wrapped}\n}}");
        }
        wrapped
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedEmissionSegmentPlanV0 {
    pub segments: Vec<LinkedEmissionSegmentV0>,
    pub output_css: String,
    pub interleaved_module_transition_count: usize,
}

impl LinkedEmissionSegmentPlanV0 {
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

fn materialize_module_segments_recursive(
    instance: &ModuleInstanceKeyV0,
    via_occurrence: Option<&ImportOccurrenceIdV0>,
    wrapper: &LinkedEmissionWrapperContextV0,
    by_instance: &BTreeMap<ModuleInstanceKeyV0, &TransformBundleModuleInputV0>,
    by_canonical: &BTreeMap<String, ModuleInstanceKeyV0>,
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

    // Compute exact statement spans for each import occurrence so surrounding
    // non-import CSS segments preserve true source order (enabling A1 -> B1 -> A2).
    let mut import_statements =
        Vec::<(usize, usize, omena_parser::ParsedImportOccurrenceFactV0)>::new();
    for fact in occurrence_facts {
        let occ_start = fact.occurrence.range_start() as usize;
        let occ_end = fact.occurrence.range_end() as usize;
        let stmt_start = find_import_statement_start(source, occ_start);
        let stmt_end = find_import_statement_end(source, occ_end);
        import_statements.push((stmt_start, stmt_end, fact));
    }
    import_statements.sort_by_key(|(start, end, fact)| (*start, *end, fact.occurrence.ordinal()));

    let mut cursor = 0usize;
    for (stmt_start, stmt_end, fact) in import_statements {
        if stmt_start > cursor {
            push_source_slice_segment(
                source,
                cursor,
                stmt_start,
                instance,
                via_occurrence,
                wrapper,
                accumulator,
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
                let child_wrapper = LinkedEmissionWrapperContextV0::from_occurrence_context(
                    fact.occurrence.context(),
                );
                materialize_module_segments_recursive(
                    &target,
                    Some(&fact.occurrence),
                    &child_wrapper,
                    by_instance,
                    by_canonical,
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
        push_source_slice_segment(
            source,
            cursor,
            source.len(),
            instance,
            via_occurrence,
            wrapper,
            accumulator,
        );
    }

    BTreeSet::remove(active_stack, instance);
    Ok(())
}

fn push_source_slice_segment(
    source: &str,
    slice_start: usize,
    slice_end: usize,
    instance: &ModuleInstanceKeyV0,
    via_occurrence: Option<&ImportOccurrenceIdV0>,
    wrapper: &LinkedEmissionWrapperContextV0,
    accumulator: &mut SegmentEmissionAccumulator,
) {
    let Some(raw_slice) = source.get(slice_start..slice_end) else {
        return;
    };
    let trimmed = raw_slice.trim();
    if trimmed.is_empty() {
        return;
    }
    let wrapped = wrapper.wrap_css(trimmed);
    let SegmentEmissionAccumulator {
        segments,
        output_css,
        ..
    } = accumulator;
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
}
