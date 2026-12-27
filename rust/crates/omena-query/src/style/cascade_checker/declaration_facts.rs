use std::collections::{BTreeMap, BTreeSet};

use omena_cascade::{CascadeOriginV0, LayerOrdinal};
use omena_parser::{ParserByteSpanV0, ParserDeclarationSyntaxFactV0, StyleDialect};
use omena_query_checker_orchestrator::{CanonicalSelector, OmenaCheckerCascadeDeclarationInputV0};
use omena_query_transform_runner::expand_css_nested_selector;
use omena_semantic::{
    LayerBindingResolutionV0, StyleContextIndexV0,
    collect_parser_declaration_syntax_and_style_context_from_source, layer_ordinal_for_byte_span,
};
#[cfg(test)]
use omena_syntax::ident::PropertyNameV0;
use omena_syntax::ident::{AuthoredPropertyTextV0, CanonicalPropertyKeyV0};

use super::value_references::collect_query_var_references_in_value;

/// The query-owned join of one parser declaration with its semantic wrapper
/// context. This is deliberately internal: public query payloads continue to
/// carry their existing declaration-id strings and checker inputs.
#[derive(Debug, Clone)]
pub(in crate::style) struct ParsedDeclarationFactV0 {
    pub(in crate::style) declaration_id: String,
    pub(in crate::style) byte_span: ParserByteSpanV0,
    pub(in crate::style) value_span: ParserByteSpanV0,
    pub(in crate::style) selector: CanonicalSelector,
    pub(in crate::style) property_name: AuthoredPropertyTextV0,
    pub(in crate::style) property_key: CanonicalPropertyKeyV0,
    pub(in crate::style) value: String,
    pub(in crate::style) important: bool,
    pub(in crate::style) condition_context: Vec<String>,
    pub(in crate::style) semantic_context_ids: Vec<String>,
    pub(in crate::style) layer_name: Option<String>,
    pub(in crate::style) layer_order: Option<i32>,
    pub(in crate::style) source_order: u32,
}

impl PartialEq for ParsedDeclarationFactV0 {
    fn eq(&self, other: &Self) -> bool {
        self.declaration_id == other.declaration_id
            && self.byte_span == other.byte_span
            && self.value_span == other.value_span
            && self.selector == other.selector
            && self.property_key == other.property_key
            && self.value == other.value
            && self.important == other.important
            && self.condition_context == other.condition_context
            && self.semantic_context_ids == other.semantic_context_ids
            && self.layer_name == other.layer_name
            && self.layer_order == other.layer_order
            && self.source_order == other.source_order
    }
}

impl Eq for ParsedDeclarationFactV0 {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::style) struct ParsedDeclarationFactCollectionV0 {
    pub(in crate::style) facts: Vec<ParsedDeclarationFactV0>,
    pub(in crate::style) unresolved_at_root: BTreeSet<ParserByteSpanV0>,
    pub(in crate::style) topology_incomplete_unresolved_count: Option<usize>,
}

impl ParsedDeclarationFactV0 {
    #[allow(dead_code)]
    pub(in crate::style) fn checker_input(&self) -> OmenaCheckerCascadeDeclarationInputV0 {
        OmenaCheckerCascadeDeclarationInputV0 {
            declaration_id: self.declaration_id.clone(),
            selector: self.selector.clone(),
            property: self.property_name.clone(),
            value: self.value.clone(),
            source_order: self.source_order,
            condition_context: self.condition_context.clone(),
            layer_name: self.layer_name.clone(),
            layer_order: self.layer_order,
            origin: CascadeOriginV0::Author,
            important: self.important,
            var_references: collect_query_var_references_in_value(self.value.as_str()),
        }
    }
}

#[allow(dead_code)]
pub(in crate::style) fn collect_parsed_declaration_facts(
    style_path: &str,
    source: &str,
    dialect: StyleDialect,
) -> Vec<ParsedDeclarationFactV0> {
    collect_parsed_declaration_fact_collection(style_path, source, dialect).facts
}

pub(in crate::style) fn collect_parsed_declaration_fact_collection(
    _style_path: &str,
    source: &str,
    dialect: StyleDialect,
) -> ParsedDeclarationFactCollectionV0 {
    let (syntax_facts, context_index) =
        collect_parser_declaration_syntax_and_style_context_from_source(source, dialect);
    collect_parsed_declaration_fact_collection_from_syntax_and_context(
        source,
        syntax_facts,
        &context_index,
    )
}

pub(in crate::style) fn collect_parsed_declaration_fact_collection_from_syntax_and_context(
    source: &str,
    syntax_facts: Vec<ParserDeclarationSyntaxFactV0>,
    context_index: &StyleContextIndexV0,
) -> ParsedDeclarationFactCollectionV0 {
    let topology_incomplete_unresolved_count = (!context_index.layer_index.topology_complete)
        .then_some(context_index.layer_index.unresolved_topology_count);
    let unresolved_at_root = syntax_facts
        .iter()
        .filter_map(|f| f.unresolved_at_root)
        .collect();
    let facts = join_declaration_syntax_and_context(source, syntax_facts, context_index);
    ParsedDeclarationFactCollectionV0 {
        facts,
        unresolved_at_root,
        topology_incomplete_unresolved_count,
    }
}

fn join_declaration_syntax_and_context(
    source: &str,
    syntax_facts: Vec<ParserDeclarationSyntaxFactV0>,
    context_index: &StyleContextIndexV0,
) -> Vec<ParsedDeclarationFactV0> {
    // A malformed or unexpanded branch can still be a competitor, so never
    // ask for a winner from the remaining subset of that property. Preserve
    // source ordinals and diagnostics on unrelated keys across this boundary.
    let mut blocked = BTreeSet::new();
    let mut checked = BTreeMap::new();
    let mut facts = Vec::new();
    let mut ordinal = 0u32;
    let mut syntax_facts = syntax_facts;
    if !syntax_facts.is_sorted_by_key(|f| f.emission_anchor) {
        syntax_facts.sort_by_key(|f| f.emission_anchor);
    }
    for syntax_fact in syntax_facts {
        if syntax_fact.unresolved_at_root.is_some() {
            blocked.insert(syntax_fact.property_key);
            ordinal = ordinal.saturating_add(1);
            continue;
        }
        let selectors = canonical_selectors_for_syntax_fact(&syntax_fact);
        for branch in selectors {
            let source_order = ordinal;
            ordinal = ordinal.saturating_add(1);
            let Some(selector) = checked
                .entry(branch)
                .or_insert_with_key(|s| CanonicalSelector::try_from_canonical(s.as_str()).ok())
                .clone()
            else {
                blocked.insert(syntax_fact.property_key.clone());
                continue;
            };
            // The normalized spelling is suitable for display, but a comment
            // separates tokens without satisfying calc's whitespace grammar.
            // Keep the parser span tied to the very same snapshot for a
            // possible math use, including through a custom property.
            let raw = source.get(syntax_fact.value_span.start..syntax_fact.value_span.end);
            let value = match raw {
                Some(raw)
                    if raw.contains("/*")
                        && (raw.contains('(')
                            || syntax_fact.property_key.as_custom().is_some()) =>
                {
                    raw.trim().to_owned()
                }
                _ => syntax_fact.value_text.clone(),
            };
            let (layer_name, layer_order) =
                layer_binding_for_span(context_index, syntax_fact.byte_span);
            facts.push(ParsedDeclarationFactV0 {
                declaration_id: declaration_id_for_source_order(source_order),
                byte_span: syntax_fact.byte_span,
                value_span: syntax_fact.value_span,
                semantic_context_ids: semantic_context_ids_for_site(
                    context_index,
                    &syntax_fact.context_starts,
                ),
                selector,
                property_name: syntax_fact.property_name.clone(),
                property_key: syntax_fact.property_key.clone(),
                value,
                important: syntax_fact.important,
                condition_context: syntax_fact.condition_contexts.clone(),
                layer_name,
                layer_order,
                source_order,
            });
        }
    }
    if !blocked.is_empty() {
        let resets_all = blocked.iter().any(|k| k.as_str() == "all");
        facts.retain(|fact| {
            !blocked.contains(&fact.property_key)
                && (!resets_all || fact.property_key.as_custom().is_some())
        });
    }
    facts
}

fn canonical_selectors_for_syntax_fact(fact: &ParserDeclarationSyntaxFactV0) -> Vec<String> {
    let mut current = Vec::<String>::new();
    for context in &fact.selector_contexts {
        let mut next = Vec::new();
        // @at-root suppresses implicit nesting. Escaped ampersands and
        // attribute strings do not constitute a parent reference.
        let members = context
            .selector_members
            .iter()
            .map(|member| {
                let nest = !context.reset_to_root
                    || omena_parser::canonical_selector_ast_from_source(member, StyleDialect::Scss)
                        .is_some_and(|ast| ast.nesting_token_count() != 0);
                (member, nest)
            })
            .collect::<Vec<_>>();
        if current.is_empty() || members.iter().all(|(_, nest)| !*nest) {
            for (member, _) in members {
                push_unique(&mut next, member.trim().to_owned());
            }
        } else {
            for parent in &current {
                for &(member, nest) in &members {
                    if !nest {
                        push_unique(&mut next, member.trim().to_owned());
                        continue;
                    }
                    let expanded = expand_css_nested_selector(parent, member)
                        .unwrap_or_else(|| format!("{parent} {member}"));
                    push_unique(&mut next, expanded);
                }
            }
        }
        current = next;
    }
    current
}

fn push_unique(values: &mut Vec<String>, value: String) {
    if !value.is_empty() && !values.contains(&value) {
        values.push(value);
    }
}

fn semantic_context_ids_for_site(index: &StyleContextIndexV0, starts: &[usize]) -> Vec<String> {
    if starts.is_empty() {
        return Vec::new();
    }
    index
        .layer_index
        .block_layers
        .iter()
        .chain(&index.container_index.containers)
        .chain(&index.scope_index.scopes)
        .filter(|b| starts.contains(&b.byte_span.start))
        .map(|b| b.id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn layer_binding_for_span(
    context_index: &StyleContextIndexV0,
    span: ParserByteSpanV0,
) -> (Option<String>, Option<i32>) {
    let layer_index = &context_index.layer_index;
    let resolution = layer_ordinal_for_byte_span(layer_index, span.start, span.end);
    let binding = layer_index.binding_for_span(span.start, span.end);
    match resolution {
        LayerBindingResolutionV0::Resolved(ordinal) => (
            binding.map(|binding| binding.canonical_name.clone()),
            ordinal.map(LayerOrdinal::get),
        ),
        LayerBindingResolutionV0::TopologyIncomplete { .. } => (None, None),
        LayerBindingResolutionV0::DiscardedInvalidRule => (None, None),
    }
}

fn declaration_id_for_source_order(source_order: u32) -> String {
    format!("decl-{source_order}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsed_declaration_fact_identity_uses_sealed_property_keys() {
        let mut plain = collect_parsed_declaration_facts(
            "fixture.css",
            ".a { color: red; }",
            StyleDialect::Css,
        )
        .remove(0);
        let mut escaped = plain.clone();
        escaped.property_name = AuthoredPropertyTextV0::new(r"C\4f LOR");
        escaped.property_key = escaped.property_name.to_property_name().canonical_key();
        assert_eq!(plain, escaped);

        plain.property_name = AuthoredPropertyTextV0::new("--foo");
        plain.property_key = plain.property_name.to_property_name().canonical_key();
        escaped.property_name = AuthoredPropertyTextV0::new("--FOO");
        escaped.property_key = escaped.property_name.to_property_name().canonical_key();
        assert_ne!(plain, escaped);
    }

    #[test]
    fn cst_join_keeps_live_url_values_and_wire_ids() {
        for source in [
            ".a { background-image: url(a;b.png)!important; background-image: url(clean.png); }",
            ".a { background-image: url(a}b.png)!important; background-image: url(clean.png); }",
        ] {
            let facts = collect_parsed_declaration_facts("fixture.css", source, StyleDialect::Css);
            assert_eq!(facts.len(), 2, "{facts:#?}");
            assert_eq!(facts[0].declaration_id, "decl-0");
            assert_eq!(facts[1].declaration_id, "decl-1");
            assert!(facts[0].important);
            assert!(facts[0].value.starts_with("url(a"));
            assert!(facts[0].value.ends_with("b.png)"));
            assert_eq!(facts[1].value, "url(clean.png)");
        }
    }

    #[test]
    fn cst_join_preserves_ids_above_a_trailing_edit() {
        let before = collect_parsed_declaration_facts(
            "fixture.css",
            ".a { color: red; color: blue; }",
            StyleDialect::Css,
        );
        let after = collect_parsed_declaration_facts(
            "fixture.css",
            ".a { color: red; color: blue; } .later { display: block; }",
            StyleDialect::Css,
        );
        assert_eq!(
            before
                .iter()
                .map(|fact| fact.declaration_id.as_str())
                .collect::<Vec<_>>(),
            ["decl-0", "decl-1"]
        );
        assert_eq!(before, after[..before.len()]);
    }

    #[test]
    fn cst_join_reparse_preserves_declaration_ids_and_spans() {
        let source = r#"
/* header */
@layer theme {
  .target { background-image: url(a;b.png)!important; }
  .target { background-image: url(clean.png); }
}
"#;
        let first = collect_parsed_declaration_facts("fixture.scss", source, StyleDialect::Scss);
        let second = collect_parsed_declaration_facts("fixture.scss", source, StyleDialect::Scss);
        let identity_projection = |facts: &[ParsedDeclarationFactV0]| {
            facts
                .iter()
                .map(|fact| {
                    (
                        fact.declaration_id.clone(),
                        fact.source_order,
                        fact.byte_span,
                    )
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(first, second);
        assert_eq!(
            identity_projection(&first),
            identity_projection(&second),
            "reparsing identical bytes must preserve the declaration wire IDs and their CST spans",
        );
        assert_eq!(
            identity_projection(&first)
                .iter()
                .map(|(id, _, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["decl-0", "decl-1"],
        );
    }

    #[test]
    fn cst_join_materializes_parser_once_for_syntax_and_context() {
        let (_, instrumentation) = omena_parser::with_omena_parser_parse_instrumentation(|| {
            collect_parsed_declaration_facts(
                "fixture.scss",
                "@layer theme { .card { color: red; } }",
                StyleDialect::Scss,
            )
        });

        assert_eq!(instrumentation.parse_invocation_count, 1);
    }

    #[test]
    fn cst_join_carries_semantic_context_memberships_and_nested_selectors() {
        let source = r#"
@layer theme {
  @container card (inline-size > 20rem) {
    .card { &:hover { color: red; } }
  }
}
"#;
        let facts = collect_parsed_declaration_facts("fixture.scss", source, StyleDialect::Scss);
        assert_eq!(facts.len(), 1, "{facts:#?}");
        assert_eq!(facts[0].selector.as_str(), ".card:hover");
        assert_eq!(facts[0].layer_name.as_deref(), Some("theme"));
        assert!(facts[0].layer_order.is_some());
        assert!(
            facts[0]
                .semantic_context_ids
                .iter()
                .any(|id| id.starts_with("layer:")),
            "{:?}",
            facts[0].semantic_context_ids
        );
        assert!(
            facts[0]
                .semantic_context_ids
                .iter()
                .any(|id| id.starts_with("container:")),
            "{:?}",
            facts[0].semantic_context_ids
        );
    }

    #[test]
    fn cst_join_discards_declarations_inside_an_invalid_layer_block() {
        let facts = collect_parsed_declaration_facts(
            "fixture.css",
            "@layer a b { .x { color: red; } } @layer real { .x { color: blue; } }",
            StyleDialect::Css,
        );

        assert_eq!(facts.len(), 1, "{facts:#?}");
        assert_eq!(facts[0].selector.as_str(), ".x");
        assert!(
            facts[0]
                .property_name
                .to_property_name()
                .same_as(&PropertyNameV0::standard("color"))
        );
        assert_eq!(facts[0].value, "blue");
        assert_eq!(facts[0].layer_name.as_deref(), Some("real"));
        assert_eq!(facts[0].layer_order, Some(0));
    }

    #[test]
    fn cst_join_preserves_non_nesting_ampersands_during_selector_expansion() {
        let source = r#"
.card {
  &[data-label="&"].icon\&tail { color: red; }
}
"#;
        let facts = collect_parsed_declaration_facts("fixture.scss", source, StyleDialect::Scss);

        assert_eq!(facts.len(), 1, "{facts:#?}");
        assert_eq!(
            facts[0].selector.as_str(),
            r#".card[data-label="&"].icon\&tail"#,
        );
    }

    #[test]
    fn unexpanded_branch_blocks_its_competitors_and_keeps_other_ordinals() {
        let facts = collect_parsed_declaration_facts(
            "fixture.css",
            ".ok { color: red; } &.orphan { color: blue; } .ok { margin: 0; }",
            StyleDialect::Css,
        );
        assert_eq!(facts.len(), 1, "{facts:#?}");
        assert_eq!(facts[0].source_order, 2);
        assert_eq!(facts[0].property_key.as_str(), "margin");
        assert_eq!(facts[0].checker_input().selector.as_str(), ".ok");
    }

    #[test]
    fn declaration_id_derivation_is_the_existing_wire_spelling() {
        assert_eq!(declaration_id_for_source_order(0), "decl-0");
        assert_eq!(declaration_id_for_source_order(41), "decl-41");
    }
    #[test]
    fn sass_escapes_use_the_emitted_selector_and_surviving_wrapper_sites()
    -> Result<(), &'static str> {
        let source = "@layer a{@container card (width>1px){.p{@media print{@at-root (without: layer media){@layer b{.q{color:red}}} .q{color:green}}}}} .q{color:blue}";
        let facts = collect_parsed_declaration_facts("a.scss", source, StyleDialect::Scss);
        let red = facts.iter().find(|d| d.value == "red").ok_or("escaped")?;
        let green = facts.iter().find(|d| d.value == "green").ok_or("nested")?;
        let blue = facts
            .iter()
            .find(|d| d.value == "blue")
            .ok_or("unrelated")?;
        assert_eq!(red.selector.as_str(), ".p .q");
        assert_eq!(red.layer_name.as_deref(), Some("b"));
        assert_eq!(green.layer_name.as_deref(), Some("a"));
        assert_eq!(red.condition_context, ["@container card (width>1px)"]);
        assert_eq!(
            green.condition_context,
            ["@container card (width>1px)", "@media print"]
        );
        assert_eq!(red.semantic_context_ids, ["container:1", "layer:2"]);
        assert_eq!(green.semantic_context_ids, ["container:1", "layer:0"]);
        assert!(blue.semantic_context_ids.is_empty());
        assert!(blue.layer_order.is_none());
        assert!(source[red.byte_span.start..red.byte_span.end].contains("color:red"));
        Ok(())
    }

    #[test]
    fn sass_escape_order_tracks_siblings_without_moving_diagnostic_ranges() {
        for source in [
            "@media print{.p{@at-root (without: media){.q{color:red}}color:green;.q{color:blue}color:yellow}}",
            ".p{@media print{@at-root (without: media){.q{color:red}}color:green;.q{color:blue}color:yellow}}",
        ] {
            let facts = collect_parsed_declaration_facts("a.scss", source, StyleDialect::Scss);
            assert_eq!(
                facts.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(),
                ["green", "yellow", "red", "blue"]
            );
            assert!(facts[2].condition_context.is_empty());
            assert!(facts[2].byte_span.start < facts[0].byte_span.start);
            assert!(facts[2].source_order > facts[0].source_order);
        }
    }

    #[test]
    fn sass_escapes_only_remove_implicit_parents_and_mark_unknowns() {
        let source = ".p{@at-root {&.explicit{color:red}.implicit{color:purple}} @at-root .a,.b{.c,.d{color:green}} @at-root (WITH: all){color:blue}}";
        let facts = collect_parsed_declaration_facts("a.scss", source, StyleDialect::Scss);
        assert_eq!(
            facts
                .iter()
                .map(|f| f.selector.as_str())
                .collect::<Vec<_>>(),
            [
                ".p.explicit",
                ".implicit",
                ".a .c",
                ".a .d",
                ".b .c",
                ".b .d",
                ".p"
            ]
        );
        for header in [
            "@at-root (without: $kind)",
            "@at-root (without: media) .bad",
            "@at-root (with: rule,media)",
        ] {
            let source = format!(".p{{ color:red; {header} {{.q{{color:blue}}}} width:2px }}");
            let collection =
                collect_parsed_declaration_fact_collection("a.scss", &source, StyleDialect::Scss);
            assert_eq!(collection.facts.len(), 1);
            assert_eq!(collection.facts[0].value, "2px");
            let spans = collection
                .unresolved_at_root
                .into_iter()
                .collect::<Vec<_>>();
            assert_eq!(spans.len(), 1, "missing or ambiguous cause for {header}");
            let span = spans[0];
            assert_eq!(source[span.start..span.end].trim(), header);
        }
    }
}
