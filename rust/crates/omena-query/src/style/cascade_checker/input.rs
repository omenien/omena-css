use std::collections::BTreeMap;

use omena_cascade::CascadeStandardValueVerdictV0;
#[cfg(feature = "salsa-memo")]
use omena_parser::ParserDeclarationSyntaxFactV0;
#[cfg(test)]
use omena_query_checker_orchestrator::CanonicalSelector;
#[cfg(test)]
use omena_query_checker_orchestrator::standard_property_value_verdicts_v0;
use omena_query_checker_orchestrator::{
    OmenaCheckerCascadeDeclarationInputV0, OmenaCheckerCascadeInputV0,
    OmenaCheckerCustomPropertyInputV0, standard_property_value_verdict_v0,
};
#[cfg(feature = "salsa-memo")]
use omena_semantic::StyleContextIndexV0;
#[cfg(test)]
use omena_semantic::{
    LayerBindingResolutionV0, StyleLayerIndexV0, layer_ordinal_for_byte_span,
    summarize_style_layer_order_from_source,
};
use omena_syntax::StyleDialect;
#[cfg(test)]
use omena_syntax::ident::PropertyNameV0;
use omena_syntax::ident::{
    AuthoredPropertyTextV0, CanonicalCustomPropertyNameV0, CanonicalPropertyKeyV0,
};

use super::super::{
    ParserByteSpanV0, ParserRangeV0, omena_parser_dialect_for_style_path, omena_query_line_index,
    parser_range_for_byte_span_with_line_index,
};
use super::custom_property_registration::registration_inventory;
use super::declaration_facts::collect_parsed_declaration_fact_collection;
#[cfg(feature = "salsa-memo")]
use super::declaration_facts::collect_parsed_declaration_fact_collection_from_syntax_and_context;
#[cfg(test)]
use super::source_scanner::{
    canonical_query_checker_selector, find_query_top_level_byte, find_query_top_level_colon,
    matching_query_block_end, normalize_query_condition_prelude,
    query_at_root_selector_from_prelude, query_layer_name_from_prelude, query_prelude_start,
    query_value_has_important_suffix, split_query_selector_list, strip_query_statement_comments,
    trimmed_query_span,
};
use super::value_references::collect_query_var_references_in_value;

pub(super) fn collect_query_checker_cascade_input(
    style_uri: &str,
    source: &str,
) -> QueryCheckerCascadeInputCollection {
    collect_with_bindings(style_uri, source, None)
}

pub(super) fn collect_with_bindings(
    style_uri: &str,
    source: &str,
    bindings: Option<&super::super::module_values::DeclarationBindings>,
) -> QueryCheckerCascadeInputCollection {
    let dialect = omena_parser_dialect_for_style_path(style_uri);
    let collection =
        collect_query_checker_cascade_declaration_collection(style_uri, source, dialect);
    let mut declarations = collection.declarations;
    // Bind once before constructing dependency edges, registered values or
    // standard property verdicts. Source spans always describe the input.
    let mut expanded = std::collections::BTreeSet::new();
    let mut unresolved_values = std::collections::BTreeSet::new();
    if let Some(bindings) = bindings {
        for decl in &mut declarations {
            let input = &mut decl.input;
            match bindings.evaluate(&input.value, dialect) {
                Some(std::borrow::Cow::Borrowed(_)) => {}
                Some(std::borrow::Cow::Owned(value)) => {
                    input.var_references = collect_query_var_references_in_value(&value);
                    input.value = value;
                    expanded.insert(input.declaration_id.clone());
                }
                None => {
                    decl.unresolved_value = true;
                    unresolved_values.insert(input.declaration_id.clone());
                }
            }
        }
    }
    let (custom_property_registrations, nested) = registration_inventory(style_uri, source);
    let regs = super::super::custom_bindings::registrations_from_inventory(
        &custom_property_registrations,
        nested,
    );
    let line_index = omena_query_line_index(source);
    let declaration_ranges = declarations
        .iter()
        .map(|declaration| {
            (
                declaration.input.declaration_id.clone(),
                parser_range_for_byte_span_with_line_index(
                    source,
                    &line_index,
                    declaration.byte_span,
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut custom_properties_by_name = BTreeMap::<
        CanonicalCustomPropertyNameV0,
        (
            AuthoredPropertyTextV0,
            BTreeMap<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0>,
            ParserByteSpanV0,
        ),
    >::new();

    for declaration in &declarations {
        let Some(property_key) = declaration.property_key.as_custom().cloned() else {
            continue;
        };
        let entry = custom_properties_by_name
            .entry(property_key.clone())
            .or_insert_with(|| {
                (
                    declaration.input.property.clone(),
                    BTreeMap::new(),
                    declaration.byte_span,
                )
            });
        for dependency in &declaration.input.var_references {
            entry
                .1
                .entry(dependency.to_custom_key())
                .or_insert_with(|| dependency.clone());
        }
    }

    // Structural edges outside SCCs also support fan-out diagnostics.
    // Only a union-cycle requires a feasible, per-element witness.
    let edges = custom_properties_by_name
        .iter()
        .map(|(name, (_, deps, _))| (name.clone(), deps.keys().cloned().collect()))
        .collect();
    let components = omena_cascade::custom_property_cyclic_components_v0(&edges);
    let facts =
        super::super::custom_bindings::diagnostic_bindings(&regs, &declarations, &components);
    let members = facts.cycles;
    if !components.is_empty() {
        for (name, (_, dependencies, _)) in &mut custom_properties_by_name {
            if let Some(label) = components.get(name) {
                dependencies.retain(|key, _| {
                    components.get(key) != Some(label)
                        || (members.contains(name) && members.contains(key))
                });
            }
        }
    }
    let custom_property_ranges = custom_properties_by_name
        .iter()
        .map(|(property_key, (_, _, byte_span))| {
            (
                property_key.clone(),
                parser_range_for_byte_span_with_line_index(source, &line_index, *byte_span),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let custom_properties = custom_properties_by_name
        .into_iter()
        .map(
            |(key, (authored, dependencies, _))| OmenaCheckerCustomPropertyInputV0 {
                name: authored,
                dependencies: dependencies.into_values().collect(),
                guaranteed_invalid: facts.invalid.contains_key(&key),
            },
        )
        .collect::<Vec<_>>();
    let standard_property_value_verdicts = declarations
        .iter()
        .filter_map(|d| {
            let name = d.property_key.as_standard()?.as_str();
            if d.unresolved_value {
                return Some((
                    d.input.declaration_id.clone(),
                    CascadeStandardValueVerdictV0::Unknown,
                ));
            }
            let value = d.input.value.as_str();
            // An authored Sass/Less expression is not the emitted CSS token stream.
            let verdict = if dialect != StyleDialect::Css
                && (omena_query_core::type_css_math_v0(name, value).is_some()
                    || (matches!(dialect, StyleDialect::Sass | StyleDialect::Scss)
                        && value.contains('.')
                        && omena_parser::lex(value, dialect).contains_sass_module_read()))
            {
                CascadeStandardValueVerdictV0::Unknown
            } else {
                standard_property_value_verdict_v0(name, value)
            };
            Some((d.input.declaration_id.clone(), verdict))
        })
        .collect::<BTreeMap<_, _>>();
    // The optional locus is only needed for an actual CSS mismatch.
    let math_failures = declarations
        .iter()
        .filter_map(|d| {
            let name = d.property_key.as_standard()?;
            if dialect != StyleDialect::Css
                || expanded.contains(&d.input.declaration_id)
                || standard_property_value_verdicts.get(&d.input.declaration_id)
                    != Some(&CascadeStandardValueVerdictV0::Unmatched)
                || !d.input.value.contains('(')
            {
                return None;
            }
            let omena_query_core::CssMathJudgementV0::Invalid { locus, reason, .. } =
                omena_query_core::type_css_math_v0(name.as_str(), &d.input.value)?
            else {
                return None;
            };
            let authored = source.get(d.value_span.start..d.value_span.end)?;
            let at = d.value_span.start + authored.len() - authored.trim_start().len();
            if !source
                .get(at..d.value_span.end)?
                .starts_with(&d.input.value)
            {
                return None;
            }
            let span = ParserByteSpanV0 {
                start: at + locus.start,
                end: at + locus.end,
            };
            let range = parser_range_for_byte_span_with_line_index(source, &line_index, span);
            Some((d.input.declaration_id.clone(), (range, reason)))
        })
        .collect();
    let checker_declarations = declarations
        .into_iter()
        .map(|declaration| declaration.input)
        .collect::<Vec<_>>();
    QueryCheckerCascadeInputCollection {
        checker_input: OmenaCheckerCascadeInputV0 {
            declarations: checker_declarations,
            custom_properties,
            custom_property_registrations,
        },
        declaration_ranges,
        math_failures,
        invalid: facts.invalid,
        custom_property_ranges,
        unresolved_at_root: collection.unresolved_at_root,
        topology_incomplete_unresolved_count: collection.topology_incomplete_unresolved_count,
        standard_property_value_verdicts,
        unresolved_values,
    }
}

pub(super) struct QueryCheckerCascadeInputCollection {
    pub(super) unresolved_values: std::collections::BTreeSet<String>,
    pub(super) math_failures: BTreeMap<String, (ParserRangeV0, omena_query_core::CssMathReasonV0)>,
    pub(super) invalid: BTreeMap<
        CanonicalCustomPropertyNameV0,
        (
            ParserByteSpanV0,
            omena_cascade::CustomPropertyGuaranteedInvalidReasonV0,
        ),
    >,
    pub(super) checker_input: OmenaCheckerCascadeInputV0,
    pub(super) declaration_ranges: BTreeMap<String, ParserRangeV0>,
    pub(super) custom_property_ranges: BTreeMap<CanonicalCustomPropertyNameV0, ParserRangeV0>,
    pub(super) unresolved_at_root: std::collections::BTreeSet<ParserByteSpanV0>,
    pub(super) topology_incomplete_unresolved_count: Option<usize>,
    pub(super) standard_property_value_verdicts: BTreeMap<String, CascadeStandardValueVerdictV0>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::style) struct QueryCheckerCascadeDeclaration {
    pub(in crate::style) unresolved_value: bool,
    pub(in crate::style) input: OmenaCheckerCascadeDeclarationInputV0,
    pub(in crate::style) property_key: CanonicalPropertyKeyV0,
    pub(in crate::style) byte_span: ParserByteSpanV0,
    pub(in crate::style) value_span: ParserByteSpanV0,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(test)]
struct QueryCheckerCascadeScope {
    condition_context: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QueryCheckerCascadeDeclarationCollection {
    declarations: Vec<QueryCheckerCascadeDeclaration>,
    unresolved_at_root: std::collections::BTreeSet<ParserByteSpanV0>,
    topology_incomplete_unresolved_count: Option<usize>,
}

pub(in crate::style) fn collect_query_checker_cascade_declarations(
    source: &str,
) -> Vec<QueryCheckerCascadeDeclaration> {
    collect_query_checker_cascade_declarations_with_dialect(source, StyleDialect::Css)
}

pub(in crate::style) fn collect_query_checker_cascade_declarations_with_dialect(
    source: &str,
    dialect: StyleDialect,
) -> Vec<QueryCheckerCascadeDeclaration> {
    collect_query_checker_cascade_declaration_collection(
        synthetic_cascade_style_path(dialect),
        source,
        dialect,
    )
    .declarations
}

#[cfg(feature = "salsa-memo")]
pub(in crate::style) fn collect_query_checker_cascade_declarations_from_syntax_and_context(
    source: &str,
    syntax_facts: Vec<ParserDeclarationSyntaxFactV0>,
    context_index: &StyleContextIndexV0,
) -> Vec<QueryCheckerCascadeDeclaration> {
    #[cfg(test)]
    cascade_declarations_collect_probe::record();
    collect_parsed_declaration_fact_collection_from_syntax_and_context(
        source,
        syntax_facts,
        context_index,
    )
    .facts
    .into_iter()
    .map(|fact| QueryCheckerCascadeDeclaration {
        unresolved_value: false,
        input: fact.checker_input(),
        property_key: fact.property_key,
        byte_span: fact.byte_span,
        value_span: fact.value_span,
    })
    .collect()
}

fn collect_query_checker_cascade_declaration_collection(
    style_uri: &str,
    source: &str,
    dialect: StyleDialect,
) -> QueryCheckerCascadeDeclarationCollection {
    #[cfg(test)]
    cascade_declarations_collect_probe::record();
    collect_query_checker_cascade_declaration_collection_from_facts(style_uri, source, dialect)
}

#[cfg(test)]
pub(in crate::style) fn collect_query_checker_cascade_declarations_from_facts(
    style_uri: &str,
    source: &str,
    dialect: StyleDialect,
) -> Vec<QueryCheckerCascadeDeclaration> {
    collect_query_checker_cascade_declaration_collection_from_facts(style_uri, source, dialect)
        .declarations
}

fn collect_query_checker_cascade_declaration_collection_from_facts(
    style_uri: &str,
    source: &str,
    dialect: StyleDialect,
) -> QueryCheckerCascadeDeclarationCollection {
    let collection = collect_parsed_declaration_fact_collection(style_uri, source, dialect);
    QueryCheckerCascadeDeclarationCollection {
        declarations: collection
            .facts
            .into_iter()
            .map(|fact| QueryCheckerCascadeDeclaration {
                unresolved_value: false,
                input: fact.checker_input(),
                property_key: fact.property_key,
                byte_span: fact.byte_span,
                value_span: fact.value_span,
            })
            .collect(),
        unresolved_at_root: collection.unresolved_at_root,
        topology_incomplete_unresolved_count: collection.topology_incomplete_unresolved_count,
    }
}

fn synthetic_cascade_style_path(dialect: StyleDialect) -> &'static str {
    match dialect {
        StyleDialect::Css => "cascade-input.css",
        StyleDialect::Scss => "cascade-input.scss",
        StyleDialect::Sass => "cascade-input.sass",
        StyleDialect::Less => "cascade-input.less",
    }
}

#[cfg(test)]
pub(in crate::style) fn collect_query_checker_cascade_declarations_from_scanner(
    source: &str,
    dialect: StyleDialect,
) -> Vec<QueryCheckerCascadeDeclaration> {
    collect_query_checker_cascade_declaration_collection_from_scanner(source, dialect).declarations
}

#[cfg(test)]
fn collect_query_checker_cascade_declaration_collection_from_scanner(
    source: &str,
    dialect: StyleDialect,
) -> QueryCheckerCascadeDeclarationCollection {
    let layer_index = summarize_style_layer_order_from_source(source, dialect);
    let mut declarations = Vec::new();
    collect_query_checker_cascade_blocks(
        source,
        0,
        source.len(),
        None,
        Vec::new(),
        &mut declarations,
    );
    for declaration in &mut declarations {
        apply_query_checker_layer_binding(&layer_index, declaration);
    }
    QueryCheckerCascadeDeclarationCollection {
        declarations,
        unresolved_at_root: Default::default(),
        topology_incomplete_unresolved_count: (!layer_index.topology_complete)
            .then_some(layer_index.unresolved_topology_count),
    }
}

#[cfg(test)]
fn collect_query_checker_cascade_blocks(
    source: &str,
    start: usize,
    end: usize,
    parent_selector: Option<String>,
    condition_context: Vec<String>,
    declarations: &mut Vec<QueryCheckerCascadeDeclaration>,
) {
    let mut index = start;
    while let Some(open_index) = find_query_top_level_byte(source, index, end, b'{') {
        let Some(close_index) = matching_query_block_end(source, open_index, end) else {
            break;
        };
        let prelude_start = query_prelude_start(source, start, open_index);
        let prelude = source[prelude_start..open_index].trim();
        let body_start = open_index + 1;

        if query_layer_name_from_prelude(prelude).is_some() {
            collect_query_checker_cascade_blocks(
                source,
                body_start,
                close_index,
                parent_selector.clone(),
                condition_context.clone(),
                declarations,
            );
        } else if let Some(at_root_selector) = query_at_root_selector_from_prelude(prelude) {
            // `@at-root <selector> { ... }` resets the cascade context to the
            // document root and applies `<selector>` as the new context. This
            // keeps nested Sass declarations tied to the selector that will
            // own them after Sass expansion.
            let mut canonical_members = Vec::new();
            for member in split_query_selector_list(&at_root_selector) {
                let canonical_selector = canonical_query_checker_selector(None, &member);
                if !canonical_members.contains(&canonical_selector) {
                    canonical_members.push(canonical_selector);
                }
            }

            for canonical_selector in canonical_members {
                collect_query_checker_direct_declarations(
                    source,
                    body_start,
                    close_index,
                    &canonical_selector,
                    QueryCheckerCascadeScope {
                        condition_context: condition_context.clone(),
                    },
                    declarations,
                );
                collect_query_checker_cascade_blocks(
                    source,
                    body_start,
                    close_index,
                    Some(canonical_selector),
                    condition_context.clone(),
                    declarations,
                );
            }
        } else if prelude.starts_with('@') {
            let mut nested_condition_context = condition_context.clone();
            nested_condition_context.push(normalize_query_condition_prelude(prelude));
            collect_query_checker_cascade_blocks(
                source,
                body_start,
                close_index,
                parent_selector.clone(),
                nested_condition_context,
                declarations,
            );
        } else if !prelude.is_empty() {
            // A selector list records one declaration set per member so each
            // member can tie with a sibling rule on the same selector. Identical
            // canonical members within one prelude are de-duplicated to avoid a
            // spurious self-tie.
            let mut canonical_members = Vec::new();
            for member in split_query_selector_list(prelude) {
                let canonical_selector =
                    canonical_query_checker_selector(parent_selector.as_deref(), &member);
                if !canonical_members.contains(&canonical_selector) {
                    canonical_members.push(canonical_selector);
                }
            }

            for canonical_selector in canonical_members {
                collect_query_checker_direct_declarations(
                    source,
                    body_start,
                    close_index,
                    &canonical_selector,
                    QueryCheckerCascadeScope {
                        condition_context: condition_context.clone(),
                    },
                    declarations,
                );
                collect_query_checker_cascade_blocks(
                    source,
                    body_start,
                    close_index,
                    Some(canonical_selector),
                    condition_context.clone(),
                    declarations,
                );
            }
        }

        index = close_index + 1;
    }
}

#[cfg(test)]
fn apply_query_checker_layer_binding(
    layer_index: &StyleLayerIndexV0,
    declaration: &mut QueryCheckerCascadeDeclaration,
) {
    let span = declaration.byte_span;
    let resolution = layer_ordinal_for_byte_span(layer_index, span.start, span.end);
    let binding = layer_index
        .block_bindings
        .iter()
        .filter(|binding| {
            binding.byte_span.start <= span.start && span.end <= binding.byte_span.end
        })
        .max_by_key(|binding| binding.nesting_depth);

    match resolution {
        LayerBindingResolutionV0::Resolved(ordinal) => {
            declaration.input.layer_name = binding.map(|binding| binding.canonical_name.clone());
            declaration.input.layer_order = ordinal.map(omena_cascade::LayerOrdinal::get);
        }
        LayerBindingResolutionV0::TopologyIncomplete { .. } => {
            declaration.input.layer_name = None;
            declaration.input.layer_order = None;
        }
        LayerBindingResolutionV0::DiscardedInvalidRule => {
            declaration.input.layer_name = None;
            declaration.input.layer_order = None;
        }
    }
}

#[cfg(test)]
fn collect_query_checker_direct_declarations(
    source: &str,
    body_start: usize,
    body_end: usize,
    selector: &str,
    scope: QueryCheckerCascadeScope,
    declarations: &mut Vec<QueryCheckerCascadeDeclaration>,
) {
    let mut statement_start = body_start;
    let mut index = body_start;
    while index < body_end {
        if let Some(open_index) = find_query_top_level_byte(source, index, body_end, b'{') {
            while let Some(semicolon_index) =
                find_query_top_level_byte(source, index, open_index, b';')
            {
                push_query_checker_declaration(
                    source,
                    statement_start,
                    semicolon_index,
                    selector,
                    &scope,
                    declarations,
                );
                statement_start = semicolon_index + 1;
                index = statement_start;
            }
            let Some(close_index) = matching_query_block_end(source, open_index, body_end) else {
                break;
            };
            statement_start = close_index + 1;
            index = statement_start;
            continue;
        }

        while let Some(semicolon_index) = find_query_top_level_byte(source, index, body_end, b';') {
            push_query_checker_declaration(
                source,
                statement_start,
                semicolon_index,
                selector,
                &scope,
                declarations,
            );
            statement_start = semicolon_index + 1;
            index = statement_start;
        }
        break;
    }

    push_query_checker_declaration(
        source,
        statement_start,
        body_end,
        selector,
        &scope,
        declarations,
    );
}

#[cfg(test)]
fn push_query_checker_declaration(
    source: &str,
    start: usize,
    end: usize,
    selector: &str,
    scope: &QueryCheckerCascadeScope,
    declarations: &mut Vec<QueryCheckerCascadeDeclaration>,
) {
    let Some((trimmed_start, trimmed_end)) = trimmed_query_span(source, start, end) else {
        return;
    };
    let raw_statement = &source[trimmed_start..trimmed_end];
    // Strip CSS/Sass comments before the property/value split. A leading
    // comment before the property name otherwise poisons the property string,
    // so the whitespace guard below rejects it and drops the declaration from
    // cascade analysis.
    let statement = strip_query_statement_comments(raw_statement);
    let statement = statement.as_str();
    let Some(colon_offset) = find_query_top_level_colon(statement) else {
        return;
    };
    let property = statement[..colon_offset].trim();
    if property.is_empty()
        || property.starts_with('@')
        // Sass `$`-variable assignments are compile-time bindings that are erased
        // before CSS emission, so they never participate in the cascade.
        || property.starts_with('$')
        || property.contains(char::is_whitespace)
        || property.contains('{')
        || property.contains('}')
    {
        return;
    }
    let mut value = statement[colon_offset + 1..].trim().to_string();
    let important = query_value_has_important_suffix(&value);
    if important {
        value = value
            .trim_end()
            .trim_end_matches(|ch: char| ch.is_ascii_whitespace())
            .trim_end_matches("!important")
            .trim_end()
            .to_string();
    }
    // This historical scanner is a test-only differential baseline.
    // Preserve the failure to recover a branch without constructing invalid checker input.
    let Ok(selector) = CanonicalSelector::try_from_canonical(selector) else {
        return;
    };
    let source_order = declarations.len();
    let declaration_id = format!("decl-{source_order}");
    declarations.push(QueryCheckerCascadeDeclaration {
        unresolved_value: false,
        property_key: PropertyNameV0::from_authored(property).canonical_key(),
        input: OmenaCheckerCascadeDeclarationInputV0 {
            declaration_id,
            selector,
            property: AuthoredPropertyTextV0::new(property),
            value: value.clone(),
            source_order: source_order.min(u32::MAX as usize) as u32,
            condition_context: scope.condition_context.clone(),
            layer_name: None,
            layer_order: None,
            origin: omena_cascade::CascadeOriginV0::Author,
            important,
            var_references: collect_query_var_references_in_value(&value),
        },
        value_span: {
            let start = trimmed_start + raw_statement.rfind(&value).unwrap_or(0);
            ParserByteSpanV0 {
                start,
                end: start + value.len(),
            }
        },
        byte_span: ParserByteSpanV0 {
            start: trimmed_start,
            end: trimmed_end,
        },
    });
}

/// Test-only per-thread counter of cascade-declaration collections, so the
/// substrate-backed narrowing paths can assert zero re-collections per candidate.
#[cfg(test)]
pub(crate) mod cascade_declarations_collect_probe {
    use std::cell::Cell;

    thread_local! {
        static COLLECT_CALLS: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn reset() {
        COLLECT_CALLS.with(|calls| calls.set(0));
    }

    pub(crate) fn count() -> usize {
        COLLECT_CALLS.with(Cell::get)
    }

    pub(super) fn record() {
        COLLECT_CALLS.with(|calls| calls.set(calls.get() + 1));
    }
}

#[cfg(test)]
mod layer_binding_tests {
    use super::*;
    use crate::style::cascade_checker::runtime_state::query_runtime_cascade_declaration_from_input;
    use omena_cascade::{
        CascadeComputedValueInputV0, CascadeDeclaration, CascadeKey, CascadeLevel, CascadeOutcome,
        CascadeStandardValueVerdictV0, CascadeValue, ComputedCascadeValueStatusV0,
        CustomPropertyEnv, OpenWorldTieEvidence, Specificity, SpecificityExactnessV0,
        cascade_property, compute_cascade_computed_value, normalized_layer_rank,
    };
    use omena_query_checker_orchestrator::{
        OmenaCheckerCascadeInputV0,
        run_omena_query_checker_cascade_gate_with_standard_property_value_verdicts_v0,
    };

    fn authored_text(property: &AuthoredPropertyTextV0) -> String {
        let mut text = String::new();
        let _ = omena_syntax::ident::render_authored(property, &mut text);
        text
    }

    #[test]
    fn query_property_identity_survives_fact_join_checker_and_ranking_planes() -> Result<(), String>
    {
        let source = r#"
@property --f\6f o {
  syntax: '<length>';
  inherits: false;
  initial-value: 8px;
}
:root { --foo: red; --FOO: blue; }
.card { color: var(--f\6f o); }
.standard { COLOR: red; color: blue; }
"#;
        let collection = collect_query_checker_cascade_input("file:///tmp/identity.css", source);
        let custom_declarations = collect_query_checker_cascade_declarations(source)
            .into_iter()
            .filter(|declaration| declaration.property_key.as_custom().is_some())
            .collect::<Vec<_>>();

        assert_eq!(
            custom_declarations
                .iter()
                .map(|declaration| (
                    authored_text(&declaration.input.property),
                    declaration.property_key.as_str(),
                ))
                .collect::<Vec<_>>(),
            [
                ("--foo".to_string(), "--foo"),
                ("--FOO".to_string(), "--FOO"),
            ]
        );
        let ranked = cascade_property(
            custom_declarations.iter().map(|declaration| {
                query_runtime_cascade_declaration_from_input(&declaration.input)
            }),
            r"--f\6f o",
        );
        let (winner, also_considered) = match ranked {
            CascadeOutcome::Definite {
                winner,
                also_considered,
                ..
            } => (winner, also_considered),
            outcome => {
                return Err(format!(
                    "escape-equivalent custom property should rank definitively: {outcome:?}"
                ));
            }
        };
        assert_eq!(authored_text(&winner.property), "--foo");
        assert!(
            also_considered.is_empty(),
            "custom-property case must stay split"
        );

        let gate = run_omena_query_checker_cascade_gate_with_standard_property_value_verdicts_v0(
            collection.checker_input,
            &collection.standard_property_value_verdicts,
        );
        assert!(!gate.evaluations.iter().any(|evaluation| {
            evaluation.rule_code_name == "iacvt-prone"
                && evaluation.declaration_ids == vec!["decl-2"]
        }));
        assert!(gate.evaluations.iter().any(|evaluation| {
            evaluation.rule_code_name == "registered-property-type-mismatch"
                && evaluation
                    .custom_property_names
                    .iter()
                    .map(authored_text)
                    .eq(["--foo".to_string()])
        }));
        assert!(gate.evaluations.iter().any(|evaluation| {
            evaluation.rule_code_name == "unspecified-cascade-tie"
                && evaluation.declaration_ids.len() == 2
        }));
        Ok(())
    }

    #[test]
    fn one_standard_grammar_verdict_drives_checker_and_computed_value() {
        let declaration_id = "invalid-box-sizing";
        let invalid_value = "inline-box";
        let non_definite_value = "!!! not-a-color 42px };drop";
        assert_eq!(
            omena_query_checker_orchestrator::standard_property_value_verdict_v0(
                "color",
                non_definite_value,
            ),
            CascadeStandardValueVerdictV0::Unknown
        );
        let checker_input = OmenaCheckerCascadeInputV0 {
            declarations: vec![OmenaCheckerCascadeDeclarationInputV0 {
                declaration_id: declaration_id.to_string(),
                selector: CanonicalSelector::from_canonical(".target"),
                property: AuthoredPropertyTextV0::new("box-sizing"),
                value: invalid_value.to_string(),
                source_order: 0,
                condition_context: Vec::new(),
                layer_name: None,
                layer_order: None,
                origin: omena_cascade::CascadeOriginV0::Author,
                important: false,
                var_references: Vec::new(),
            }],
            custom_properties: Vec::new(),
            custom_property_registrations: Vec::new(),
        };
        let verdicts = standard_property_value_verdicts_v0(checker_input.declarations.as_slice());
        let checker_gate =
            run_omena_query_checker_cascade_gate_with_standard_property_value_verdicts_v0(
                checker_input,
                &verdicts,
            );
        let computed = compute_cascade_computed_value(CascadeComputedValueInputV0 {
            property: AuthoredPropertyTextV0::new("box-sizing"),
            declarations: vec![CascadeDeclaration {
                id: declaration_id.to_string(),
                property: omena_syntax::ident::AuthoredPropertyTextV0::new("box-sizing"),
                property_key: PropertyNameV0::standard("box-sizing").canonical_key(),
                value: CascadeValue::Literal(invalid_value.to_string()),
                key: CascadeKey::new(
                    CascadeLevel::AuthorNormal,
                    normalized_layer_rank(false, None),
                    0,
                    Specificity::ZERO,
                    0,
                ),
                open_world_tie_evidence: OpenWorldTieEvidence::NONE,
                specificity_exactness: SpecificityExactnessV0::Exact,
            }],
            custom_property_env: CustomPropertyEnv::new(),
            parent_computed_value: None,
            registered_custom_property: None,
            standard_property_value_verdicts: verdicts.clone(),
        });

        assert_eq!(
            verdicts.get(declaration_id),
            Some(&CascadeStandardValueVerdictV0::Unmatched)
        );
        assert!(
            checker_gate
                .evaluations
                .iter()
                .any(|evaluation| evaluation.rule_code_name == "invalid-property-value")
        );
        assert_eq!(
            computed.status,
            ComputedCascadeValueStatusV0::InvalidAtComputedValueTime
        );
        assert!(computed.invalid_at_computed_value_time);
    }

    #[test]
    fn sass_members_defer_only_the_authored_read() {
        let collection = collect_query_checker_cascade_input(
            "file:///tmp/valid.scss",
            r#"@use "./tokens" as t; .a { color: t.t-ink(); background-color: t.$tone; box-sizing: inline-box; color: "t.t-ink()"; }"#,
        );
        let verdicts = collection
            .checker_input
            .declarations
            .iter()
            .map(|decl| &collection.standard_property_value_verdicts[&decl.declaration_id])
            .collect::<Vec<_>>();
        use CascadeStandardValueVerdictV0::{Unknown, Unmatched};
        assert_eq!(verdicts, vec![&Unknown, &Unknown, &Unmatched, &Unmatched]);
    }

    #[test]
    fn cascade_input_collection_carries_standard_grammar_verdicts() {
        let collection = collect_query_checker_cascade_input(
            "file:///tmp/invalid.css",
            ".target { box-sizing: inline-box; }",
        );
        let declaration_id = collection.checker_input.declarations[0]
            .declaration_id
            .as_str();

        assert_eq!(
            collection
                .standard_property_value_verdicts
                .get(declaration_id),
            Some(&CascadeStandardValueVerdictV0::Unmatched)
        );
    }

    #[test]
    fn statement_order_and_nested_paths_share_the_semantic_layer_index() {
        let statement_order = collect_query_checker_cascade_declarations_with_dialect(
            r#"
@layer overrides, base;
@layer base { .target { color: red; } }
@layer overrides { .target { color: blue; } }
"#,
            StyleDialect::Css,
        );
        let statement_bindings = statement_order
            .iter()
            .map(|declaration| {
                (
                    declaration.input.value.as_str(),
                    declaration.input.layer_name.as_deref(),
                    declaration.input.layer_order,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            statement_bindings,
            vec![
                ("red", Some("base"), Some(1)),
                ("blue", Some("overrides"), Some(0)),
            ]
        );

        let nested = collect_query_checker_cascade_declarations_with_dialect(
            r#"
@layer b { .target { color: blue; } }
@layer a { @layer b { .target { color: purple; } } }
"#,
            StyleDialect::Css,
        );
        let nested_bindings = nested
            .iter()
            .map(|declaration| {
                (
                    declaration.input.value.as_str(),
                    declaration.input.layer_name.as_deref(),
                    declaration.input.layer_order,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            nested_bindings,
            vec![
                ("blue", Some("b"), Some(0)),
                ("purple", Some("a.b"), Some(1)),
            ]
        );
    }

    #[test]
    fn string_embedded_layer_tokens_do_not_enter_checker_bindings() {
        let declarations = collect_query_checker_cascade_declarations_with_dialect(
            r#"
.noise::before {
  content: "@layer fakeString; @layer fakeStringBlock { .fakeString {";
}
@layer reset;
@layer components {
  .card { content: "{"; color: red; }
}
"#,
            StyleDialect::Scss,
        );
        let noise = declarations
            .iter()
            .filter(|declaration| declaration.input.selector.as_str() == ".noise::before")
            .collect::<Vec<_>>();

        assert_eq!(noise.len(), 1);
        assert!(
            noise
                .iter()
                .all(|declaration| declaration.input.layer_name.is_none())
        );
        assert!(
            noise
                .iter()
                .all(|declaration| declaration.input.layer_order.is_none())
        );
        assert!(
            declarations
                .iter()
                .all(|declaration| declaration.input.layer_name.as_deref() != Some("fakeString"))
        );
    }

    #[test]
    fn mixed_case_anonymous_layer_is_not_a_condition_context() {
        let declarations = collect_query_checker_cascade_declarations_with_dialect(
            "@LaYeR { .target { color: red; } }",
            StyleDialect::Css,
        );

        assert_eq!(declarations.len(), 1);
        assert!(declarations[0].input.condition_context.is_empty());
    }
}
