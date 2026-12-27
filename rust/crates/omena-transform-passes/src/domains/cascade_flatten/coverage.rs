//! Only raw, source-bound declarations can establish completeness. The
//! mutation IR may omit a rule, recover a declaration, or contain a tombstone.
//! Match the two inventories before drawing any conclusion from absence.
use super::*;
use omena_cascade::css_property_metadata_for_property;
use omena_parser::{ProductSyntaxIndexV0, parse_only};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct FlattenCoverage {
    pub(super) refusal: Option<&'static str>,
    pub(super) outside: usize,
    pub(super) important: BTreeMap<usize, usize>,
    pub(super) pairs: Vec<LayerInversionBundleCandidateV0>,
}

impl FlattenCoverage {
    pub(super) fn inspect(
        ir: &TransformIrV0,
        keyword: &str,
        rules: &[FlattenAtRuleIrViewV0<'_>],
        context: &crate::TransformExecutionContextV0,
    ) -> Self {
        let mut coverage = Self::default();
        if !rules.is_empty() {
            coverage.refusal = coverage.collect(ir, keyword, rules, context).err();
        }
        coverage
    }
    fn collect(
        &mut self,
        ir: &TransformIrV0,
        keyword: &str,
        rules: &[FlattenAtRuleIrViewV0<'_>],
        context: &crate::TransformExecutionContextV0,
    ) -> Result<(), &'static str> {
        let text = ir.source_text();
        let dialect =
            crate::helpers::dialect_from_ir_label(ir.dialect).ok_or("unknown input dialect")?;
        if dialect != StyleDialect::Css {
            return Err("flattening requires evaluated CSS");
        }
        let parsed = parse_only(text, dialect);
        if !parsed.errors().is_empty() {
            return Err("CSS parser recovery prevents a complete declaration inventory");
        }
        let declarations = ProductSyntaxIndexV0::declarations_from_parse(text, &parsed);
        let layered = omena_parser::css_keyword(keyword).equals("@layer");
        if context.closed_style_world == Some(false) {
            return Err("open author stylesheet set");
        }
        if let Some(peers) = &context.cascade_peers {
            peers.check(layered)?;
        }
        let mut ir_sites = Vec::new();
        let mut selector_sites = Vec::new();
        for node in ir.nodes() {
            if node.deleted || node.dirty || node.canonical_text.is_some() {
                return Err("candidate IR no longer represents the original CSS");
            }
            match node.kind {
                IrNodeKindV0::Declaration => {
                    ir_sites.push((node.source_span_start, node.source_span_end))
                }
                IrNodeKindV0::StyleRule => {
                    let span = node.block_span.ok_or("style rule lacks block boundaries")?;
                    let selector = text
                        .get(span.prelude_start..span.open_brace_start)
                        .ok_or("missing selector input")?;
                    // @scope establishes both the scoping root and the meaning
                    // of nesting selectors. Erasure must preserve both.
                    if !layered
                        && (selector.contains(['&', '\\'])
                            || omena_parser::css_keyword(selector).contains(":scope")
                            || selector.trim_start().starts_with(['>', '+', '~']))
                    {
                        return Err("selector depends on the scope root");
                    }
                    selector_sites.push((span.body_start, span.body_end));
                    if !rules.iter().any(|rule| {
                        rule.source_span_start <= node.source_span_start
                            && node.source_span_end <= rule.source_span_end
                    }) {
                        self.outside += 1;
                    }
                }
                IrNodeKindV0::AtRule => {
                    if node.parent.is_none() && at_rule_keyword_matches_ir(ir, node, keyword) {
                        if !rules.iter().any(|rule| rule.node.node_id == node.node_id)
                            && !(layered && layer_statement_prelude_from_ir(ir, node).is_some())
                        {
                            return Err("unaccounted wrapper or layer statement");
                        }
                    } else if !["@media", "@container", "@supports", "@starting-style"]
                        .iter()
                        .any(|k| at_rule_keyword_matches_ir(ir, node, k))
                    {
                        return Err("unsupported at-rule may contribute a cascade carrier");
                    }
                }
                _ => {}
            }
        }
        ir_sites.sort_unstable();
        let mut sites = declarations.iter().collect::<Vec<_>>();
        sites.sort_unstable_by_key(|d| d.byte_span.start);
        verify_declaration_sites(&sites, &ir_sites, &selector_sites)?;
        let layers = if layered {
            let blocks = semantic_layer_blocks(text, dialect).ok_or("incomplete layer topology")?;
            if blocks.len() != rules.len() {
                return Err("layer coverage does not match the emitted blocks");
            }
            blocks
        } else {
            Vec::new()
        };
        let mut competing = Vec::new();
        for declaration in sites {
            let Some(rule) = rules.iter().find(|r| {
                r.source_span_start <= declaration.value_span.start
                    && declaration.value_span.end <= r.source_span_end
            }) else {
                continue;
            };
            if declaration.important {
                *self.important.entry(rule.source_span_start).or_default() += 1;
            }
            if declaration.unresolved_at_root.is_some()
                || declaration.emission_anchor != declaration.byte_span.start
            {
                return Err("Sass relocation requires compiled cascade order");
            }
            let [selector] = declaration.selector_contexts.as_slice() else {
                return Err("nested or missing selector requires expansion before flattening");
            };
            if selector.selector_members.is_empty() || selector.reset_to_root {
                return Err("selector ownership is incomplete");
            }
            if selector
                .selector_members
                .iter()
                .any(|s| !omena_parser::is_expanded_selector_branch(s.trim()))
            {
                return Err("branch is relative, unexpanded or not a valid complete selector");
            }
            if context.cascade_peers.as_ref().is_some_and(|peers| {
                peers.competes(&declaration.property_key, &selector.selector_members)
            }) {
                return Err("another stylesheet may supply a competing declaration");
            }
            if let Some(environment) = &context.cascade_environment {
                for external in &environment.declarations {
                    if properties_may_overlap(
                        &declaration.property_key,
                        &external.property.to_property_name().canonical_key(),
                    ) && selector.selector_members.iter().any(|s| {
                        selector_co_match_verdict(s, &external.selector) != SelectorMatchVerdict::No
                    }) {
                        return Err("an external declaration may change the winner");
                    }
                }
            }
            if !layered {
                continue;
            }
            // A reset can read an earlier layer even without another rule
            // matching the same selector in the explicit module.
            let value = &declaration.value_text;
            if value.contains('\\') || omena_parser::css_keyword(value).contains("revert-layer") {
                return Err("value may observe a layer boundary");
            }
            let rank = layers
                .iter()
                .find(|&&(_, a, b)| {
                    a <= declaration.value_span.start && declaration.value_span.end <= b
                })
                .ok_or("declaration has no resolved layer")?
                .0;
            for member in &selector.selector_members {
                competing.push(CompetingLayerDeclarationV0 {
                    selector: member.clone(),
                    property_key: declaration.property_key.clone(),
                    layer_rank: rank,
                    source_order: declaration.byte_span.start,
                    span_start: declaration.byte_span.start,
                    span_end: declaration_end(text, declaration.byte_span.end),
                });
            }
        }
        let mut uncertain = None;
        for (i, a) in competing.iter().enumerate() {
            for b in &competing[i + 1..] {
                if a.layer_rank == b.layer_rank
                    || !properties_may_overlap(&a.property_key, &b.property_key)
                    || selector_co_match_verdict(&a.selector, &b.selector)
                        == SelectorMatchVerdict::No
                {
                    continue;
                }
                if a.property_key != b.property_key {
                    uncertain = Some("shorthand, alias, reset or logical property crosses layers");
                    continue;
                }
                // The second coordinate represents order *after* removal.
                // Preserve the physical occurrence and span in the record.
                let Some(order) = omena_cascade::compare_unlayered_branches(
                    &a.selector,
                    a.source_order,
                    &b.selector,
                    b.source_order,
                ) else {
                    uncertain = Some("unresolved specificity after layer erasure");
                    continue;
                };
                if order.is_eq() {
                    uncertain = Some("ambiguous declaration order after layer erasure");
                    continue;
                }
                self.pairs.push(if order.is_lt() {
                    layer_inversion_pair(a, b)
                } else {
                    layer_inversion_pair(b, a)
                });
            }
        }
        uncertain.map_or(Ok(()), Err)
    }
}
// Use the engine's property metadata, including transitive shorthands. CSS
// logical mappings can depend on direction and writing-mode at runtime.
fn property_effects(name: &str) -> Option<BTreeSet<&'static str>> {
    let mut result = BTreeSet::new();
    let mut pending = vec![css_property_metadata_for_property(name)?];
    while let Some(meta) = pending.pop() {
        if !result.insert(meta.canonical_name) {
            continue;
        }
        for &next in meta.longhands.iter().chain(meta.legacy_alias_of.iter()) {
            pending.push(css_property_metadata_for_property(next)?);
        }
        // Reset-only subproperties often do not occur in the grammar's list
        // of longhands. Recurse through their own shorthand and alias edges.
        let reset: &[&str] = match meta.canonical_name {
            "border" => &["border-image"],
            "mask" => &["mask-border"],
            "font" => &[
                "font-kerning",
                "font-optical-sizing",
                "font-size-adjust",
                "font-variation-settings",
                "font-feature-settings",
                "font-language-override",
                "font-variant",
            ],
            "animation" => &[
                "animation-timeline",
                "animation-range-start",
                "animation-range-end",
            ],
            _ => &[],
        };
        for &name in reset {
            pending.push(css_property_metadata_for_property(name)?);
        }
    }
    Some(result)
}
pub(super) fn properties_may_overlap(
    a: &CanonicalPropertyKeyV0,
    b: &CanonicalPropertyKeyV0,
) -> bool {
    if a == b {
        return true;
    }
    if a.as_custom().is_some() || b.as_custom().is_some() {
        return false;
    }
    let (a, b) = (a.as_str(), b.as_str());
    if a == "all" || b == "all" {
        return true;
    }
    let logical = |name: &str| {
        name.split('-')
            .any(|part| matches!(part, "inline" | "block" | "start" | "end"))
    };
    if logical(a) || logical(b) {
        return true;
    }
    match (property_effects(a), property_effects(b)) {
        (Some(x), Some(y)) => !x.is_disjoint(&y),
        _ => true,
    }
}

/// Compare independently recovered occurrences before considering properties.
/// A repeated broad range cannot pay for two different source declarations.
fn verify_declaration_sites(
    sites: &[&omena_parser::ParserDeclarationSyntaxFactV0],
    ir_sites: &[(usize, usize)],
    selector_sites: &[(usize, usize)],
) -> Result<(), &'static str> {
    if ir_sites.len() != sites.len()
        || ir_sites.windows(2).any(|p| p[0].1 > p[1].0)
        || sites.iter().zip(ir_sites).any(|(d, &(a, b))| {
            a > d.value_span.start
                || d.value_span.end > b
                || d.byte_span.end < a
                || d.byte_span.start >= b
                || !selector_sites
                    .iter()
                    .any(|&(start, end)| start <= d.value_span.start && d.value_span.end <= end)
        })
    {
        return Err("declaration sites do not correspond to the source CST");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn competing_sites_cannot_be_replaced_by_a_count_or_a_covering_span() -> Result<(), &'static str>
    {
        let source = "@layer tea {.btn {color:red;}} .btn {color:blue;}";
        let parsed = parse_only(source, StyleDialect::Css);
        let declarations = ProductSyntaxIndexV0::declarations_from_parse(source, &parsed);
        let sites = declarations.iter().collect::<Vec<_>>();
        assert_eq!(sites.len(), 2);
        let ir =
            omena_transform_cst::lower_transform_ir_from_source(source, StyleDialect::Css, "a.css");
        let mut ranges = ir
            .nodes()
            .iter()
            .filter(|node| node.kind == IrNodeKindV0::Declaration)
            .map(|node| (node.source_span_start, node.source_span_end))
            .collect::<Vec<_>>();
        ranges.sort_unstable();
        let selectors = ir
            .nodes()
            .iter()
            .filter(|n| n.kind == IrNodeKindV0::StyleRule)
            .filter_map(|n| n.block_span)
            .map(|s| (s.body_start, s.body_end))
            .collect::<Vec<_>>();
        verify_declaration_sites(&sites, &ranges, &selectors)?;
        let [left, right] = ranges.as_slice() else {
            return Err("expected two IR declarations");
        };
        for inventory in [
            vec![*left],
            vec![*right],
            vec![*left, *left],
            vec![*left, (left.0, right.1)],
            vec![(left.0, right.1); 2],
        ] {
            assert!(
                verify_declaration_sites(&sites, &inventory, &selectors).is_err(),
                "{inventory:?}"
            );
        }
        assert!(verify_declaration_sites(&sites, &ranges, &selectors[..1]).is_err());
        Ok(())
    }
}
