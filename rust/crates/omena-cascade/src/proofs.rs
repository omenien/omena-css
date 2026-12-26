//! Conservative proof builders for cascade-sensitive rewrites.
//!
//! The routines here do not rewrite CSS directly. They produce acceptance or
//! blocker witnesses for shorthand combination, static supports evaluation, and
//! scope/layer flattening so transform passes can remain proof-driven.

mod supports_syntax;
use omena_syntax::ident::PropertyNameV0;

use crate::{
    BoxLonghandInputV0, LayerFlattenInputV0, LayerFlattenProofV0, LonghandMergeInputV0,
    LonghandMergeProofV0, ScopeFlattenInputV0, ScopeFlattenProofV0, ShorthandCombinationProofV0,
    StaticSupportsAssumptionV0, StaticSupportsEvalVerdictV0, StaticSupportsEvalWitnessV0,
    SupportsTargetCapabilityV0,
};

pub fn prove_longhand_merge<S>(
    shorthand_property: &str,
    expected_longhands: &[S],
    longhands: &[LonghandMergeInputV0],
) -> LonghandMergeProofV0
where
    S: AsRef<str>,
{
    if expected_longhands.is_empty() {
        return shorthand_combination_proof(
            shorthand_property,
            false,
            Some("unsupported shorthand property"),
            longhands,
            "",
        );
    }

    if longhands.len() != expected_longhands.len() {
        return shorthand_combination_proof(
            shorthand_property,
            false,
            Some("incomplete longhand set"),
            longhands,
            "",
        );
    }

    if longhands
        .iter()
        .zip(expected_longhands.iter())
        .any(|(actual, expected)| {
            actual.property.to_standard_key()
                != PropertyNameV0::canonical_standard_key(expected.as_ref())
        })
    {
        return shorthand_combination_proof(
            shorthand_property,
            false,
            Some("longhands are not in canonical merge order"),
            longhands,
            "",
        );
    }

    if longhands.iter().any(|longhand| longhand.important) {
        return shorthand_combination_proof(
            shorthand_property,
            false,
            Some("important longhands require explicit cascade equivalence proof"),
            longhands,
            "",
        );
    }

    if longhands.iter().any(|longhand| longhand.value.is_empty()) {
        return shorthand_combination_proof(
            shorthand_property,
            false,
            Some("empty longhand value"),
            longhands,
            "",
        );
    }

    if longhands
        .windows(2)
        .any(|pair| pair[1].source_order != pair[0].source_order + 1)
    {
        return shorthand_combination_proof(
            shorthand_property,
            false,
            Some("intervening declaration may change cascade outcome"),
            longhands,
            "",
        );
    }

    shorthand_combination_proof(
        shorthand_property,
        true,
        None,
        longhands,
        "longhands are adjacent, non-important, and in canonical merge order",
    )
}

pub fn prove_box_shorthand_combination(
    shorthand_property: &str,
    longhands: &[BoxLonghandInputV0],
) -> ShorthandCombinationProofV0 {
    let expected = match box_shorthand_longhands(shorthand_property) {
        Some(expected) => expected,
        None => {
            return shorthand_combination_proof(
                shorthand_property,
                false,
                Some("unsupported shorthand property"),
                longhands,
                "",
            );
        }
    };
    prove_longhand_merge(shorthand_property, &expected, longhands)
}

pub fn evaluate_static_supports_condition(
    condition: &str,
    assumption: StaticSupportsAssumptionV0,
) -> StaticSupportsEvalWitnessV0 {
    let normalized_condition = normalize_ascii_whitespace(condition);
    // Do not let textual grouping turn general-enclosed, invalid, or very
    // deeply nested CSS into a proven disjunction. Keep its original guard.
    let (verdict, reason) = if normalized_condition.len() > 8192
        || normalized_condition
            .split_ascii_whitespace()
            .filter(|s| s.eq_ignore_ascii_case("not"))
            .count()
            > 64
        || !condition.is_ascii()
        || normalized_condition.matches('(').count() > 64
        || !supports_value_in_simple_grammar(&normalized_condition)
        || matches!(assumption,StaticSupportsAssumptionV0::Resolved {syntax,..} if !syntax.supports_rule)
    {
        (
            StaticSupportsEvalVerdictV0::Unknown,
            "unsupported supports grammar or target",
        )
    } else {
        evaluate_static_supports_condition_with_assumption(&normalized_condition, assumption)
    };

    StaticSupportsEvalWitnessV0 {
        schema_version: "0",
        product: "omena-cascade.supports-static-eval",
        condition: normalized_condition,
        assumption,
        verdict,
        reason,
        provenance_preserved: verdict != StaticSupportsEvalVerdictV0::Unknown,
    }
}

fn evaluate_static_supports_condition_with_assumption(
    condition: &str,
    assumption: StaticSupportsAssumptionV0,
) -> (StaticSupportsEvalVerdictV0, &'static str) {
    if let Some(inner) = strip_supports_grouping_parens(condition) {
        return evaluate_static_supports_condition_with_assumption(inner, assumption);
    }

    let disjunction = parse_static_supports_logical_parts(condition, "or");
    let conjunction = parse_static_supports_logical_parts(condition, "and");
    if disjunction.is_some() && conjunction.is_some()
        || disjunction
            .as_ref()
            .or(conjunction.as_ref())
            .is_some_and(|parts| {
                parts
                    .iter()
                    .any(|p| parse_static_supports_not_condition(p).is_some())
            })
    {
        return (
            StaticSupportsEvalVerdictV0::Unknown,
            "mixed logical operators require grouping",
        );
    }
    if let Some(parts) = disjunction {
        let verdicts = parts
            .iter()
            .map(|part| evaluate_static_supports_condition_with_assumption(part, assumption).0)
            .collect::<Vec<_>>();
        if verdicts.contains(&StaticSupportsEvalVerdictV0::Unknown) {
            return (
                StaticSupportsEvalVerdictV0::Unknown,
                "unverified logical member",
            );
        }
        if verdicts.contains(&StaticSupportsEvalVerdictV0::AlwaysTrue) {
            return (
                StaticSupportsEvalVerdictV0::AlwaysTrue,
                "static supports assumption accepts a true simple declaration inside disjunction",
            );
        }
        if verdicts
            .iter()
            .all(|verdict| *verdict == StaticSupportsEvalVerdictV0::AlwaysFalse)
        {
            return (
                StaticSupportsEvalVerdictV0::AlwaysFalse,
                "static supports assumption rejects all simple declarations inside disjunction",
            );
        }
        return (
            StaticSupportsEvalVerdictV0::Unknown,
            "unsupported supports disjunction member",
        );
    }

    if let Some(parts) = conjunction {
        let verdicts = parts
            .iter()
            .map(|part| evaluate_static_supports_condition_with_assumption(part, assumption).0)
            .collect::<Vec<_>>();
        if verdicts.contains(&StaticSupportsEvalVerdictV0::Unknown) {
            return (
                StaticSupportsEvalVerdictV0::Unknown,
                "unverified logical member",
            );
        }
        if verdicts.contains(&StaticSupportsEvalVerdictV0::AlwaysFalse) {
            return (
                StaticSupportsEvalVerdictV0::AlwaysFalse,
                "static supports assumption rejects a false simple declaration inside conjunction",
            );
        }
        if verdicts
            .iter()
            .all(|verdict| *verdict == StaticSupportsEvalVerdictV0::AlwaysTrue)
        {
            return (
                StaticSupportsEvalVerdictV0::AlwaysTrue,
                "static supports assumption accepts all simple declarations inside conjunction",
            );
        }
        return (
            StaticSupportsEvalVerdictV0::Unknown,
            "unsupported supports conjunction member",
        );
    }

    if let Some(inner) = parse_static_supports_not_condition(condition) {
        if parse_static_supports_not_condition(inner).is_some() {
            return (
                StaticSupportsEvalVerdictV0::Unknown,
                "a negation requires a supports-in-parens",
            );
        }
        return match evaluate_static_supports_condition_with_assumption(inner, assumption).0 {
            StaticSupportsEvalVerdictV0::AlwaysTrue => (
                StaticSupportsEvalVerdictV0::AlwaysFalse,
                "static supports assumption rejects negated supported condition queries",
            ),
            StaticSupportsEvalVerdictV0::AlwaysFalse => (
                StaticSupportsEvalVerdictV0::AlwaysTrue,
                "static supports assumption accepts negated unsupported condition queries",
            ),
            StaticSupportsEvalVerdictV0::Unknown => (
                StaticSupportsEvalVerdictV0::Unknown,
                "unsupported negated supports condition shape",
            ),
        };
    }

    if let Some(selector) = parse_supports_selector_condition(condition) {
        return match target_conditioned_static_supports_leaf(
            evaluate_modern_supports_selector_condition(selector),
            None,
            assumption,
        ) {
            StaticSupportsEvalVerdictV0::AlwaysTrue => (
                StaticSupportsEvalVerdictV0::AlwaysTrue,
                "static supports assumption accepts selector() feature queries",
            ),
            StaticSupportsEvalVerdictV0::AlwaysFalse => (
                StaticSupportsEvalVerdictV0::AlwaysFalse,
                "static supports assumption rejects known obsolete selector() feature queries",
            ),
            StaticSupportsEvalVerdictV0::Unknown => (
                StaticSupportsEvalVerdictV0::Unknown,
                "unsupported selector() feature query",
            ),
        };
    }

    if let Some((function_name, argument)) = parse_supports_font_condition(condition) {
        return match target_conditioned_static_supports_leaf(
            evaluate_modern_supports_font_condition(function_name, argument),
            None,
            assumption,
        ) {
            StaticSupportsEvalVerdictV0::AlwaysTrue => (
                StaticSupportsEvalVerdictV0::AlwaysTrue,
                "static supports assumption accepts known font feature queries",
            ),
            StaticSupportsEvalVerdictV0::AlwaysFalse => (
                StaticSupportsEvalVerdictV0::AlwaysFalse,
                "static supports assumption rejects known obsolete font feature queries",
            ),
            StaticSupportsEvalVerdictV0::Unknown => (
                StaticSupportsEvalVerdictV0::Unknown,
                "unsupported font feature query",
            ),
        };
    }

    if let Some((property, value)) = parse_simple_supports_declaration(condition) {
        return match supports_syntax::declaration(property, value, assumption) {
            StaticSupportsEvalVerdictV0::AlwaysTrue => (
                StaticSupportsEvalVerdictV0::AlwaysTrue,
                "static supports assumption accepts simple declaration feature queries",
            ),
            StaticSupportsEvalVerdictV0::AlwaysFalse => (
                StaticSupportsEvalVerdictV0::AlwaysFalse,
                "static supports assumption rejects known obsolete declaration feature queries",
            ),
            StaticSupportsEvalVerdictV0::Unknown => (
                StaticSupportsEvalVerdictV0::Unknown,
                "unsupported simple declaration feature query",
            ),
        };
    }

    (
        StaticSupportsEvalVerdictV0::Unknown,
        "unsupported supports condition shape",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SupportsTargetFeature {
    LightDark,
    ColorMix,
    OklchOklab,
    ColorFunction,
    RelativeColor,
    LogicalProperties,
}

fn target_conditioned_static_supports_leaf(
    verdict: StaticSupportsEvalVerdictV0,
    feature: Option<SupportsTargetFeature>,
    assumption: StaticSupportsAssumptionV0,
) -> StaticSupportsEvalVerdictV0 {
    let capability = match assumption {
        StaticSupportsAssumptionV0::ModernBrowser => return verdict,
        StaticSupportsAssumptionV0::Resolved { .. } => return StaticSupportsEvalVerdictV0::Unknown,
        StaticSupportsAssumptionV0::TargetCapability(capability) => capability,
    };
    match verdict {
        StaticSupportsEvalVerdictV0::AlwaysTrue => {
            if feature.is_some_and(|feature| capability_supports_feature(capability, feature)) {
                StaticSupportsEvalVerdictV0::AlwaysTrue
            } else {
                StaticSupportsEvalVerdictV0::Unknown
            }
        }
        StaticSupportsEvalVerdictV0::AlwaysFalse | StaticSupportsEvalVerdictV0::Unknown => verdict,
    }
}

fn capability_supports_feature(
    capability: SupportsTargetCapabilityV0,
    feature: SupportsTargetFeature,
) -> bool {
    match feature {
        SupportsTargetFeature::LightDark => capability.supports_light_dark,
        SupportsTargetFeature::ColorMix => capability.supports_color_mix,
        SupportsTargetFeature::OklchOklab => capability.supports_oklch_oklab,
        SupportsTargetFeature::ColorFunction => capability.supports_color_function,
        SupportsTargetFeature::RelativeColor => capability.supports_relative_color,
        SupportsTargetFeature::LogicalProperties => capability.supports_logical_properties,
    }
}

pub fn prove_scope_flatten_candidate(input: ScopeFlattenInputV0) -> ScopeFlattenProofV0 {
    let blocked_reason = if input.limit_selector.is_some() {
        Some("scope limit selector cannot be encoded by the conservative flatten predicate")
    } else if input.root_selector.trim() != ":root" {
        Some("non-root scope flattening requires selector/proximity equivalence proof")
    } else if input.peer_scope_count > 0 {
        Some("peer scopes may change scope-proximity cascade ordering")
    } else if input.competing_unscoped_rule_count > 0 {
        Some("unscoped competitors may observe changed scope-proximity ordering")
    } else if input.inside_layer {
        Some("layer plus scope composition requires product cascade proof")
    } else {
        None
    };
    let accepted = blocked_reason.is_none();
    ScopeFlattenProofV0 {
        schema_version: "0",
        product: "omena-cascade.scope-flatten-proof",
        accepted,
        blocked_reason,
        root_selector: input.root_selector,
        provenance_preserved: accepted,
        cascade_safe_witness: if accepted {
            "root scope without limit, peer scopes, unscoped competition, or layer context"
        } else {
            "scope proximity cannot be erased by local syntax alone"
        }
        .to_string(),
    }
}

pub fn prove_layer_flatten_candidate(input: LayerFlattenInputV0) -> LayerFlattenProofV0 {
    let blocked_reason = if !input.closed_bundle {
        Some("layer flattening requires a closed bundle witness")
    } else if input.peer_layer_count > 0 {
        Some("peer layers may change layer-rank cascade ordering")
    } else if input.unlayered_rule_count > 0 {
        Some("unlayered rules compete differently from layered normal rules")
    } else if input.important_declaration_count > 0 {
        Some("important declarations invert layer ordering")
    } else {
        None
    };
    let accepted = blocked_reason.is_none();
    LayerFlattenProofV0 {
        schema_version: "0",
        product: "omena-cascade.layer-flatten-proof",
        accepted,
        blocked_reason,
        layer_name: input.layer_name,
        provenance_preserved: accepted,
        cascade_safe_witness: if accepted {
            "closed bundle with a single non-important layer and no unlayered competitors"
        } else {
            "layer rank cannot be erased by local syntax alone"
        }
        .to_string(),
    }
}

fn parse_static_supports_not_condition(condition: &str) -> Option<&str> {
    supports_keyword_at(condition, 0, "not")
        .then(|| condition["not".len()..].trim())
        .filter(|inner| !inner.is_empty())
}

fn parse_simple_supports_declaration(condition: &str) -> Option<(&str, &str)> {
    let inner = condition.strip_prefix('(')?.strip_suffix(')')?.trim();
    let (property, value) = inner.split_once(':')?;
    let property = property.trim();
    let value = value.trim();
    if property.is_empty()
        || value.is_empty()
        || property.contains(|ch: char| !is_supports_declaration_token_char(ch))
        || value.contains(['{', '}', ';'])
        || !supports_value_in_simple_grammar(value)
    {
        return None;
    }
    Some((property, value))
}

fn supports_value_in_simple_grammar(value: &str) -> bool {
    let mut depth = 0usize;
    for ch in value.chars() {
        match ch {
            // No strings, escapes, comments or statement delimiters in this grammar.
            '\\'
            | '"'
            | '\''
            | '/'
            | '{'
            | '}'
            | ';'
            | '\0'..='\x08'
            | '\x0b'
            | '\x0e'..='\x1f'
            | '\x7f' => return false,
            '(' => depth += 1,
            ')' => {
                let Some(next_depth) = depth.checked_sub(1) else {
                    return false;
                };
                depth = next_depth;
            }
            _ => {}
        }
    }
    depth == 0
}

fn parse_supports_selector_condition(condition: &str) -> Option<&str> {
    parse_supports_function_argument(condition, "selector")
}

fn parse_supports_font_condition(condition: &str) -> Option<(&'static str, &str)> {
    if let Some(argument) = parse_supports_function_argument(condition, "font-tech") {
        return Some(("font-tech", argument));
    }
    parse_supports_function_argument(condition, "font-format")
        .map(|argument| ("font-format", argument))
}

fn parse_supports_function_argument<'a>(
    condition: &'a str,
    function_name: &str,
) -> Option<&'a str> {
    let candidate = condition.get(..function_name.len())?;
    if !candidate.eq_ignore_ascii_case(function_name)
        || condition[function_name.len()..]
            .chars()
            .next()
            .is_some_and(is_supports_ident_char)
    {
        return None;
    }
    let arguments = &condition[function_name.len()..];
    let inner = arguments.strip_prefix('(')?.strip_suffix(')')?.trim();
    (!inner.is_empty()
        && supports_outer_parens_wrap_entire_condition(arguments)
        && !inner.contains(['{', '}', ';']))
    .then_some(inner)
}

fn strip_supports_grouping_parens(condition: &str) -> Option<&str> {
    let inner = condition.strip_prefix('(')?.strip_suffix(')')?.trim();
    if parse_simple_supports_declaration(condition).is_some()
        || !supports_outer_parens_wrap_entire_condition(condition)
        || inner.is_empty()
    {
        return None;
    }
    Some(inner)
}

fn supports_outer_parens_wrap_entire_condition(condition: &str) -> bool {
    let mut depth = 0usize;
    for (index, ch) in condition.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && index + ch.len_utf8() < condition.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

fn parse_static_supports_logical_parts<'a>(
    condition: &'a str,
    operator: &str,
) -> Option<Vec<&'a str>> {
    match operator {
        "and" | "or" => {}
        _ => return None,
    }
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut part_start = 0usize;
    let mut index = 0usize;

    while index < condition.len() {
        let ch = condition[index..].chars().next()?;
        match ch {
            '(' => {
                depth += 1;
                index += ch.len_utf8();
            }
            ')' => {
                depth = depth.saturating_sub(1);
                index += ch.len_utf8();
            }
            _ if depth == 0 && supports_keyword_at(condition, index, operator) => {
                parts.push(condition[part_start..index].trim());
                index += operator.len();
                part_start = index;
            }
            _ => index += ch.len_utf8(),
        }
    }

    if parts.is_empty() {
        return None;
    }
    parts.push(condition[part_start..].trim());
    parts.iter().all(|part| !part.is_empty()).then_some(parts)
}

fn evaluate_modern_supports_selector_condition(selector: &str) -> StaticSupportsEvalVerdictV0 {
    match selector.to_ascii_lowercase().as_str() {
        ":-ms-input-placeholder" => StaticSupportsEvalVerdictV0::AlwaysFalse,
        ":has(*)" | ":is(*)" | ":where(*)" => StaticSupportsEvalVerdictV0::AlwaysTrue,
        _ => StaticSupportsEvalVerdictV0::Unknown,
    }
}

fn evaluate_modern_supports_font_condition(
    function_name: &str,
    argument: &str,
) -> StaticSupportsEvalVerdictV0 {
    let Some(argument) = normalize_supports_font_feature_argument(argument) else {
        return StaticSupportsEvalVerdictV0::Unknown;
    };

    match (function_name, argument.as_str()) {
        // Optional font technologies depend on the platform even in a
        // modern engine. Syntax recognition alone cannot eliminate a guard.
        ("font-tech", "variations") => StaticSupportsEvalVerdictV0::AlwaysTrue,
        ("font-format", "collection" | "opentype" | "truetype" | "woff" | "woff2") => {
            StaticSupportsEvalVerdictV0::AlwaysTrue
        }
        ("font-format", "embedded-opentype" | "svg") => StaticSupportsEvalVerdictV0::AlwaysFalse,
        (_, argument) if argument.starts_with("-ms-") => StaticSupportsEvalVerdictV0::AlwaysFalse,
        _ => StaticSupportsEvalVerdictV0::Unknown,
    }
}

fn normalize_supports_font_feature_argument(argument: &str) -> Option<String> {
    let normalized = normalize_ascii_whitespace(argument).to_ascii_lowercase();
    let unquoted = normalized
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .or_else(|| {
            normalized
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
        })
        .unwrap_or(&normalized);

    (!unquoted.is_empty()
        && !unquoted.contains(|ch: char| {
            ch.is_ascii_whitespace() || matches!(ch, '(' | ')' | '{' | '}' | ';' | ',')
        }))
    .then(|| unquoted.to_string())
}

fn is_supports_declaration_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')
}

fn supports_keyword_at(text: &str, index: usize, keyword: &str) -> bool {
    text[index..]
        .get(..keyword.len())
        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(keyword))
        && text[..index]
            .chars()
            .next_back()
            .is_none_or(|ch| ch.is_ascii_whitespace())
        && text[index + keyword.len()..]
            .chars()
            .next()
            .is_none_or(|ch| ch.is_ascii_whitespace())
}

fn is_supports_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-'
}

fn normalize_ascii_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn box_shorthand_longhands(shorthand_property: &str) -> Option<[&'static str; 4]> {
    let shorthand_property = PropertyNameV0::from_authored(shorthand_property);
    let shorthand_property = shorthand_property.as_standard_key()?.as_str();
    match shorthand_property {
        "margin" => Some(["margin-top", "margin-right", "margin-bottom", "margin-left"]),
        "padding" => Some([
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
        ]),
        "border-color" => Some([
            "border-top-color",
            "border-right-color",
            "border-bottom-color",
            "border-left-color",
        ]),
        "border-style" => Some([
            "border-top-style",
            "border-right-style",
            "border-bottom-style",
            "border-left-style",
        ]),
        "border-width" => Some([
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
        ]),
        "scroll-margin" => Some([
            "scroll-margin-top",
            "scroll-margin-right",
            "scroll-margin-bottom",
            "scroll-margin-left",
        ]),
        "scroll-padding" => Some([
            "scroll-padding-top",
            "scroll-padding-right",
            "scroll-padding-bottom",
            "scroll-padding-left",
        ]),
        _ => None,
    }
}

fn shorthand_combination_proof(
    shorthand_property: &str,
    accepted: bool,
    blocked_reason: Option<&'static str>,
    longhands: &[BoxLonghandInputV0],
    witness: &str,
) -> ShorthandCombinationProofV0 {
    ShorthandCombinationProofV0 {
        schema_version: "0",
        product: "omena-cascade.shorthand-combination-proof",
        shorthand_property: omena_syntax::ident::AuthoredPropertyTextV0::new(shorthand_property),
        accepted,
        blocked_reason,
        ordered_longhand_properties: longhands
            .iter()
            .map(|longhand| longhand.property.clone())
            .collect(),
        provenance_preserved: accepted,
        cascade_safe_witness: witness.to_string(),
    }
}
