//! Fold whole numeric functions, never substrings. The same function token
//! can have different rounding, range and percentage rules at two use sites.
use omena_abstract_value::{CssValueValidationClassV0, validate_standard_property_value_v0};
use omena_parser::StyleDialect;
use omena_syntax::SyntaxKind;
use omena_value_lattice::{
    CssValueComponentKindV0 as Kind, CssValueComponentV0 as Token, css_value_component_stream,
    parse_numeric_value_with_unit,
};

use crate::runtime::lex_cache::lex_cached as lex;
use crate::{
    domains::number::{
        parse_reducible_abs_value, parse_reducible_calc_value, parse_reducible_clamp_value,
        parse_reducible_exp_value, parse_reducible_hypot_value, parse_reducible_log_value,
        parse_reducible_max_value, parse_reducible_min_value, parse_reducible_mod_value,
        parse_reducible_pow_value, parse_reducible_rem_value, parse_reducible_round_value,
        parse_reducible_sign_value, parse_reducible_sqrt_value,
    },
    helpers::{
        declarations::collect_simple_declarations_in_block, source_rewrite::replace_source_ranges,
    },
};

fn fold_call(name: &str, text: &str) -> Option<String> {
    let result = match name {
        "calc" => parse_reducible_calc_value(text),
        "min" => parse_reducible_min_value(text),
        "max" => parse_reducible_max_value(text),
        "clamp" => parse_reducible_clamp_value(text),
        "abs" => parse_reducible_abs_value(text),
        "sign" => parse_reducible_sign_value(text),
        "round" => parse_reducible_round_value(text),
        "mod" => parse_reducible_mod_value(text),
        "rem" => parse_reducible_rem_value(text),
        "hypot" => parse_reducible_hypot_value(text),
        "sqrt" => parse_reducible_sqrt_value(text),
        "pow" => parse_reducible_pow_value(text),
        "exp" => parse_reducible_exp_value(text),
        "log" => parse_reducible_log_value(text),
        _ => None,
    }?;
    // A serialized number must be finite and must not acquire a unit from
    // adjacent text. Keep exponential overflow and signed-zero edge cases.
    let number = parse_numeric_value_with_unit(&result)?;
    (number.value.is_finite() && number.value.abs() <= 16_777_216.0).then_some(result)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PercentageBasis {
    ContextDependent,
    Alpha,
}

fn fold_token(token: &Token, basis: PercentageBasis) -> Option<String> {
    let Kind::Function { name, arguments } = &token.kind else {
        return None;
    };
    // Replace a complete numeric subtree, or none. Do not edit an inner
    // function of a rejected expression, strings, url(), var() or selectors.
    let mut input = String::new();
    let mut at = 0;
    for arg in arguments {
        match arg.kind {
            Kind::Function { .. } => {
                let start = arg.span.start - token.span.start;
                let end = arg.span.end - token.span.start;
                input.push_str(&token.text[at..start]);
                input.push_str(&fold_token(arg, basis)?);
                at = end;
            }
            Kind::Number | Kind::Dimension | Kind::Percentage => {
                let value = parse_numeric_value_with_unit(&arg.text)?;
                if !value.value.is_finite() || value.value.abs() > 16_777_216.0 {
                    return None;
                }
                if !value.unit.is_empty()
                    && value.unit != "%"
                    && !super::unit_properties::is_known_css_unit(&value.unit.to_ascii_lowercase())
                {
                    return None;
                }
                // Relative units and percentages can be zero or negative at
                // used-value time. They are not context-free sign tests.
                if name == "sign"
                    && !matches!(value.unit, "" | "px" | "pt" | "s" | "ms" | "deg" | "turn")
                {
                    return None;
                }
                // Only a fixed, positive basis preserves the ordering used by
                // comparison functions. An alpha has 100% = 1. Mixing numbers
                // and percentages is still rejected by the typed subtree check.
                if value.unit == "%"
                    && name != "calc"
                    && !(basis == PercentageBasis::Alpha
                        && matches!(name.as_str(), "min" | "max" | "clamp"))
                {
                    return None;
                }
            }
            Kind::Ident if name == "round" => {}
            Kind::Parenthesized { .. } if name == "calc" => {}
            Kind::Delimiter | Kind::Slash | Kind::Comma => {}
            _ => return None,
        }
    }
    input.push_str(&token.text[at..]);
    let result = fold_call(name, &input)?;
    let number = parse_numeric_value_with_unit(&result)?;
    // Recheck the original typed subtree against the result's actual
    // dimension. A number cannot legitimize an invalid sum or an implicit 0.
    if matches!(name.as_str(), "calc" | "min" | "max" | "clamp") {
        let context = if number.unit.is_empty() {
            "<number>"
        } else if number.unit == "%" {
            "<percentage>"
        } else if super::unit_properties::is_css_length_unit(&number.unit.to_ascii_lowercase()) {
            "<length>"
        } else if super::unit_properties::is_css_angle_unit(&number.unit.to_ascii_lowercase()) {
            "<angle>"
        } else if matches!(number.unit, "s" | "ms") {
            "<time>"
        } else {
            return None;
        };
        if omena_abstract_value::validate_registered_property_value_v0(context, &token.text).class
            != CssValueValidationClassV0::Valid
        {
            return None;
        }
    }
    Some(result)
}

pub(super) fn fold_static_math(value: &str) -> Option<String> {
    fold_in_context(value, PercentageBasis::ContextDependent)
}

fn fold_in_context(value: &str, basis: PercentageBasis) -> Option<String> {
    if !value.contains('(') || value.len() > 65536 {
        return None;
    }
    let tokens = css_value_component_stream(value, 0).ok()?;
    let [token] = tokens.as_slice() else {
        return None;
    };
    fold_token(token, basis)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumericSlot {
    Transform,
    Filter,
    Length,
    Number,
}

fn replace_in_container(slot: NumericSlot, value: &str, parts: &[Token]) -> Option<String> {
    let mut result = String::new();
    let mut at = 0;
    for part in parts {
        let Kind::Function { name, arguments } = &part.kind else {
            continue;
        };
        if part.span.end < value.len()
            && !matches!(
                value.as_bytes()[part.span.end],
                b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b',' | b')'
            )
        {
            return None;
        }
        if matches!(slot, NumericSlot::Transform | NumericSlot::Filter) {
            let argument = match (slot, name.as_str()) {
                (NumericSlot::Transform, "translate" | "translatex" | "translatey") => {
                    NumericSlot::Length
                }
                (NumericSlot::Filter, "brightness") => NumericSlot::Number,
                _ => return None,
            };
            return replace_in_container(argument, value, arguments);
        }
        let replacement = fold_token(part, PercentageBasis::ContextDependent)?;
        let n = parse_numeric_value_with_unit(&replacement)?;
        // Both shadow offsets and translate arguments require a length.
        // brightness accepts a number. A bare zero must not change slots.
        let slot_accepts = if slot == NumericSlot::Number {
            n.unit.is_empty()
        } else {
            super::unit_properties::is_css_length_unit(&n.unit.to_ascii_lowercase())
        };
        if !slot_accepts || n.value < 0.0 {
            return None;
        }
        result.push_str(value.get(at..part.span.start)?);
        result.push_str(&replacement);
        at = part.span.end;
    }
    if at == 0 {
        return None;
    }
    result.push_str(value.get(at..)?);
    Some(result)
}

pub(super) fn fold_declaration(
    key: &omena_syntax::ident::CanonicalStandardPropertyNameV0,
    value: &str,
) -> Option<String> {
    let property = key.as_str();
    let container = match property {
        "transform" => Some(NumericSlot::Transform),
        "filter" => Some(NumericSlot::Filter),
        "box-shadow" => Some(NumericSlot::Length),
        _ => None,
    };
    let replacement = if let Some(slot) = container {
        let tokens = css_value_component_stream(value, 0).ok()?;
        replace_in_container(slot, value, &tokens)?
    } else {
        let alpha = super::unit::is_opacity_percentage_property(property);
        let result = if alpha {
            fold_in_context(value, PercentageBasis::Alpha)?
        } else {
            fold_static_math(value)?
        };
        let number = parse_numeric_value_with_unit(&result)?;
        if number.value < 0.0
            && !matches!(
                property,
                "margin"
                    | "margin-left"
                    | "margin-right"
                    | "margin-top"
                    | "margin-bottom"
                    | "left"
                    | "right"
                    | "top"
                    | "bottom"
                    | "inset"
                    | "z-index"
                    | "order"
                    | "letter-spacing"
                    | "animation-delay"
                    | "transition-delay"
                    | "rotate"
                    | "opacity"
            )
        {
            return None;
        }
        if matches!(
            property,
            "z-index"
                | "order"
                | "widows"
                | "orphans"
                | "column-count"
                | "grid-row"
                | "grid-column"
        ) && number.value.fract() != 0.0
        {
            return None;
        }
        if number.value == 0.0
            && number.unit.is_empty()
            && !omena_abstract_value::css_property_accepts_calculated_number_v0(property)
        {
            return None;
        }
        if alpha && number.unit == "%" {
            super::unit::normalize_opacity_percentage_token(&result, result.strip_suffix('%')?)
                .unwrap_or(result)
        } else {
            result
        }
    };
    // Candidate validity is necessary even when the original function's type
    // is correct. Bare literals can have stricter bounds and integer grammar.
    (validate_standard_property_value_v0(property, &replacement).class
        == CssValueValidationClassV0::Valid)
        .then_some(replacement)
}

/// Retain one decision for a property/value pair across all IR windows.
/// Range and provenance belong to each occurrence, including duplicate declarations.
#[derive(Default)]
pub(crate) struct CalcFolds(
    std::collections::BTreeMap<
        omena_syntax::ident::CanonicalStandardPropertyNameV0,
        std::collections::BTreeMap<String, Option<String>>,
    >,
);

pub(crate) fn reduce_css_calc_with_lexer(
    source: &str,
    dialect: StyleDialect,
    folds: &mut CalcFolds,
) -> (String, usize) {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let mut replacements = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != SyntaxKind::LeftBrace {
            continue;
        }
        let Some(close) = omena_transform_cst::matching_block_end_token_index(tokens, index) else {
            continue;
        };
        for decl in collect_simple_declarations_in_block(tokens, index, close) {
            let Some(key) = decl.property_key.as_standard() else {
                continue;
            };
            // A numeric fold owns only the component value. Never feed a
            // re-rendered declaration back into the numeric or property domain.
            let Some(source_value) = source.get(decl.value_range.clone()) else {
                continue;
            };
            if !decl.value.starts_with(source_value)
                || !source_value.contains('(')
                || source_value.len() > 65536
            {
                continue;
            }
            let values = folds.0.entry(key.clone()).or_default();
            let result = if let Some(cached) = values.get(source_value) {
                cached
            } else {
                let decision = fold_declaration(key, source_value);
                values.entry(source_value.to_owned()).or_insert(decision)
            };
            if let Some(value) = result {
                replacements.push((decl.value_range.start, decl.value_range.end, value.clone()));
            }
        }
    }
    replace_source_ranges(source, &replacements)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_windows_share_only_property_specific_folds() {
        let mut folds = CalcFolds::default();
        for (selector, property, expected) in [
            ("a", "margin", "-1px"),
            ("b", "padding", "calc(1px - 2px)"),
            ("c", "margin", "-1px"),
        ] {
            let source = format!(".{selector}{{{property}:calc(1px - 2px)}}");
            let (result, count) =
                reduce_css_calc_with_lexer(&source, StyleDialect::Css, &mut folds);
            assert_eq!(result, format!(".{selector}{{{property}:{expected}}}"));
            assert_eq!(count, usize::from(property == "margin"));
        }
        assert_eq!(
            folds
                .0
                .values()
                .map(std::collections::BTreeMap::len)
                .sum::<usize>(),
            2
        );
    }
}
