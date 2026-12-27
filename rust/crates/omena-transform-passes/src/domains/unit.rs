use omena_parser::StyleDialect;
use omena_syntax::{
    SyntaxKind,
    ident::{CanonicalPropertyKeyV0, PropertyNameKindV0, PropertyNameV0},
};
use omena_value_lattice::css_number_is_zero;

use crate::runtime::lex_cache::lex_cached as lex;

use crate::{
    domains::{
        number::{compress_number_prefix, format_css_number, numeric_prefix_end},
        unit_filter::normalize_static_filter_functions,
        unit_properties::{
            is_css_length_unit, is_known_css_unit, is_zero_length_unit_property,
            is_zero_percentage_unit_property,
        },
        unit_transform::{
            normalize_individual_rotate_value, normalize_individual_scale_value,
            normalize_individual_translate_value, normalize_static_transform_functions,
        },
    },
    helpers::{
        declarations::{
            collect_simple_declarations_in_block, declaration_ranges_are_adjacent,
            format_replacement_declaration_like_source,
        },
        source_rewrite::{remove_source_ranges, replace_source_ranges},
        tokens::{
            is_comment_token, is_declaration_boundary_end, is_declaration_boundary_start,
            matching_right_brace_index,
        },
        values::{split_top_level_value_arguments, split_top_level_whitespace_value_components},
    },
};

pub(crate) fn normalize_css_units_with_lexer(
    source: &str,
    dialect: StyleDialect,
) -> (String, usize) {
    let lexed = lex(source, dialect);
    let mut output = String::with_capacity(source.len());
    let mut mutation_count = 0;
    let mut property_candidate: Option<CanonicalPropertyKeyV0> = None;
    let mut active_property: Option<CanonicalPropertyKeyV0> = None;
    let mut awaiting_property = false;

    // Property-level unit equivalences only hold in that property's slots.
    // A function may need the dimension for arithmetic, or pass the token to
    // an unrelated grammar (e.g. a var() fallback). Keep arguments intact.
    let mut depth = 0usize;
    for token in lexed.tokens() {
        match token.kind {
            SyntaxKind::LeftParen => depth += 1,
            SyntaxKind::RightParen => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth != 0 {
            output.push_str(&token.text);
            continue;
        }
        if is_declaration_boundary_start(token.kind) {
            awaiting_property = true;
            property_candidate = None;
            active_property = None;
        } else if is_declaration_boundary_end(token.kind) {
            awaiting_property = token.kind == SyntaxKind::Semicolon;
            property_candidate = None;
            active_property = None;
        } else if token.kind == SyntaxKind::Colon && awaiting_property {
            active_property = property_candidate.clone();
            awaiting_property = false;
        } else if awaiting_property
            && !is_comment_token(token.kind)
            && token.kind != SyntaxKind::Whitespace
        {
            if matches!(
                token.kind,
                SyntaxKind::Ident | SyntaxKind::CustomPropertyName
            ) {
                let property_kind = if token.kind == SyntaxKind::CustomPropertyName {
                    PropertyNameKindV0::Custom
                } else {
                    PropertyNameKindV0::Standard
                };
                property_candidate =
                    Some(PropertyNameV0::new(token.text.clone(), property_kind).canonical_key());
            } else {
                awaiting_property = false;
                property_candidate = None;
            }
        }

        let replacement = match token.kind {
            SyntaxKind::Dimension => active_property
                .as_ref()
                .and_then(|property| normalize_dimension_unit_token(&token.text, property)),
            SyntaxKind::Percentage => active_property
                .as_ref()
                .and_then(|property| normalize_percentage_unit_token(&token.text, property)),
            _ => None,
        };

        if let Some(replacement) = replacement {
            if replacement != token.text {
                mutation_count += 1;
            }
            output.push_str(&replacement);
        } else {
            output.push_str(&token.text);
        }
    }

    let (output, declaration_value_mutation_count) =
        normalize_static_unit_declaration_values_with_lexer(&output, dialect);
    let (output, duplicate_declaration_count) =
        remove_adjacent_duplicate_unit_declarations_with_lexer(&output, dialect);
    (
        output,
        mutation_count + declaration_value_mutation_count + duplicate_declaration_count,
    )
}

fn normalize_dimension_unit_token(text: &str, property: &CanonicalPropertyKeyV0) -> Option<String> {
    let property = property.as_standard()?.as_str();

    let split = numeric_prefix_end(text)?;
    let (number, unit) = text.split_at(split);
    if let Some(replacement) = normalize_css_time_unit_token(number, unit) {
        return (replacement != text).then_some(replacement);
    }
    if is_zero_length_unit_property(property)
        && is_zero_number_prefix(number)
        && is_css_length_unit(unit)
    {
        return Some("0".to_string());
    }

    normalize_known_css_unit_case(number, unit)
}

fn normalize_percentage_unit_token(
    text: &str,
    property: &CanonicalPropertyKeyV0,
) -> Option<String> {
    let property = property.as_standard()?.as_str();

    let number = text.strip_suffix('%')?;
    if is_opacity_percentage_property(property) {
        return normalize_opacity_percentage_token(text, number);
    }
    if !is_zero_number_prefix(number) {
        return None;
    }
    if is_zero_percentage_unit_property(property) {
        Some("0".to_string())
    } else {
        None
    }
}

pub(super) fn is_opacity_percentage_property(property: &str) -> bool {
    let property = PropertyNameV0::from_authored(property);
    let property = property.canonical_name();
    matches!(property, "opacity" | "fill-opacity" | "stroke-opacity")
}

pub(super) fn normalize_opacity_percentage_token(text: &str, number: &str) -> Option<String> {
    let value = number.parse::<f64>().ok()?;
    if !value.is_finite() || !(0.0..=100.0).contains(&value) {
        return None;
    }

    // Avoid rounding an observable tiny alpha to fully transparent.
    let alpha = value / 100.0;
    if alpha == 0.0 && value != 0.0 {
        return None;
    }
    let replacement = compress_number_prefix(&alpha.to_string());
    (replacement.len() <= text.len()).then_some(replacement)
}

fn normalize_static_unit_declaration_values_with_lexer(
    source: &str,
    dialect: StyleDialect,
) -> (String, usize) {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let mut replacements = Vec::new();
    let mut index = 0;

    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::LeftBrace
            && let Some(close_index) = matching_right_brace_index(tokens, index)
        {
            for declaration in collect_simple_declarations_in_block(tokens, index, close_index) {
                // Only a complete, typed alpha percentage has a fixed basis.
                // Never normalize the operands of unproved functions. Share
                // the calculation pass's grammar and candidate checks, and
                // write just the value so that trivia and !important survive.
                if let Some(key) = declaration.property_key.as_standard()
                    && is_opacity_percentage_property(key.as_str())
                    && let Some(value) = source.get(declaration.value_range.clone())
                    && declaration.value.starts_with(value)
                    && value.contains('%')
                    && value.contains('(')
                    && let Some(fold) = super::calc::fold_declaration(key, value)
                    && fold.len() < value.len()
                    && !fold.ends_with('%')
                {
                    replacements.push((
                        declaration.value_range.start,
                        declaration.value_range.end,
                        fold,
                    ));
                    continue;
                }
                let Some(replacement_value) = normalize_static_unit_declaration_value(
                    declaration.property_key.as_str(),
                    &declaration.value,
                ) else {
                    continue;
                };
                replacements.push((
                    declaration.start,
                    declaration.end,
                    format_replacement_declaration_like_source(
                        source,
                        &declaration,
                        &replacement_value,
                    ),
                ));
            }
            index += 1;
            continue;
        }
        index += 1;
    }

    replace_source_ranges(source, &replacements)
}

fn remove_adjacent_duplicate_unit_declarations_with_lexer(
    source: &str,
    dialect: StyleDialect,
) -> (String, usize) {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let mut ranges = Vec::new();
    let mut index = 0;

    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::LeftBrace
            && let Some(close_index) = matching_right_brace_index(tokens, index)
        {
            let declarations = collect_simple_declarations_in_block(tokens, index, close_index);
            for pair in declarations.windows(2) {
                let [left, right] = pair else {
                    continue;
                };
                if !declaration_ranges_are_adjacent(tokens, pair)
                    || left.important
                    || right.important
                    || left.property_key != right.property_key
                    || left.value != right.value
                    || !unit_normalized_duplicate_property(left.property_key.as_str())
                {
                    continue;
                }
                ranges.push((right.start, right.end));
            }
            index = close_index + 1;
            continue;
        }
        index += 1;
    }

    remove_source_ranges(source, &ranges)
}

fn unit_normalized_duplicate_property(property: &str) -> bool {
    let property = PropertyNameV0::from_authored(property);
    let property = property.canonical_name();
    is_zero_length_unit_property(property)
        || is_zero_percentage_unit_property(property)
        || matches!(
            property,
            "transform"
                | "translate"
                | "rotate"
                | "scale"
                | "animation-delay"
                | "animation-duration"
                | "transition-delay"
                | "transition-duration"
        )
}

fn normalize_static_unit_declaration_value(property: &str, value: &str) -> Option<String> {
    let property = PropertyNameV0::from_authored(property);
    let property = property.canonical_name();
    match property {
        "aspect-ratio" => normalize_aspect_ratio_value(value),
        "background-position" | "mask-position" | "-webkit-mask-position" => {
            normalize_static_background_position_value(value)
        }
        "perspective-origin" | "transform-origin" => normalize_static_position_keyword_value(value),
        "mask-position-x" | "mask-position-y" => normalize_mask_position_axis_keyword_value(value),
        "background-size" | "mask-size" | "-webkit-mask-size" => {
            normalize_repeated_pair_value(value, "auto")
        }
        "box-shadow" => normalize_shadow_value(value, true),
        "filter" | "-webkit-filter" | "backdrop-filter" | "-webkit-backdrop-filter" => {
            normalize_static_filter_functions(value)
        }
        "text-shadow" => normalize_shadow_value(value, false),
        "transform" => normalize_static_transform_functions(value),
        "rotate" => normalize_individual_rotate_value(value),
        "translate" => normalize_individual_translate_value(value),
        "scale" => normalize_individual_scale_value(value),
        _ => None,
    }
}

fn normalize_static_position_keyword_value(value: &str) -> Option<String> {
    let components = split_top_level_whitespace_value_components(value)?;
    let replacement = match components.as_slice() {
        [component] => normalize_single_position_keyword(component)?,
        [first, second] => normalize_position_keyword_pair(first, second)?,
        _ => return None,
    };
    (replacement.len() < normalize_ascii_position_value(value).len()).then_some(replacement)
}

fn normalize_static_background_position_value(value: &str) -> Option<String> {
    let components = split_top_level_whitespace_value_components(value)?;
    let replacement = match components.as_slice() {
        [component] => normalize_single_position_keyword(component)?,
        [first, second] => normalize_position_keyword_pair(first, second)
            .or_else(|| normalize_background_position_numeric_pair(first, second))?,
        _ => return None,
    };
    (replacement.len() < normalize_ascii_position_value(value).len()).then_some(replacement)
}

fn normalize_background_position_numeric_pair(first: &str, second: &str) -> Option<String> {
    let horizontal = normalize_background_position_numeric_axis(first, PositionAxis::Horizontal)?;
    let vertical = normalize_background_position_numeric_axis(second, PositionAxis::Vertical)?;
    match (horizontal.as_str(), vertical.as_str()) {
        (_, "50%") => Some(horizontal),
        _ => None,
    }
}

fn normalize_background_position_numeric_axis(
    component: &str,
    axis: PositionAxis,
) -> Option<String> {
    match (axis, component.to_ascii_lowercase().as_str()) {
        (PositionAxis::Horizontal, "0" | "0%" | "50%" | "100%") => {
            Some(if component == "0" { "0%" } else { component }.to_string())
        }
        (PositionAxis::Vertical, "50%") => Some("50%".to_string()),
        _ => None,
    }
}

fn normalize_mask_position_axis_keyword_value(value: &str) -> Option<String> {
    let components = split_top_level_whitespace_value_components(value)?;
    let [component] = components.as_slice() else {
        return None;
    };
    component
        .eq_ignore_ascii_case("center")
        .then(|| "50%".to_string())
}

fn normalize_single_position_keyword(component: &str) -> Option<String> {
    match component.to_ascii_lowercase().as_str() {
        "left" => Some("0".to_string()),
        "right" => Some("100%".to_string()),
        "center" => Some("50%".to_string()),
        "top" | "bottom" => Some(component.to_ascii_lowercase()),
        _ => None,
    }
}

fn normalize_position_keyword_pair(first: &str, second: &str) -> Option<String> {
    let first = position_keyword_axis(first)?;
    let second = position_keyword_axis(second)?;
    let (horizontal, vertical) = match (first, second) {
        (PositionKeywordAxis::Center, PositionKeywordAxis::Center) => ("50%", "50%"),
        (PositionKeywordAxis::Horizontal(horizontal), PositionKeywordAxis::Center)
        | (PositionKeywordAxis::Center, PositionKeywordAxis::Horizontal(horizontal)) => {
            (horizontal, "50%")
        }
        (PositionKeywordAxis::Vertical(vertical), PositionKeywordAxis::Center)
        | (PositionKeywordAxis::Center, PositionKeywordAxis::Vertical(vertical)) => {
            ("50%", vertical)
        }
        (PositionKeywordAxis::Horizontal(horizontal), PositionKeywordAxis::Vertical(vertical))
        | (PositionKeywordAxis::Vertical(vertical), PositionKeywordAxis::Horizontal(horizontal)) => {
            (horizontal, vertical)
        }
        _ => return None,
    };
    match (horizontal, vertical) {
        ("50%", "50%") => Some("50%".to_string()),
        ("50%", "0") => Some("top".to_string()),
        ("50%", "100%") => Some("bottom".to_string()),
        (_, "50%") => Some(horizontal.to_string()),
        _ => Some(format!("{horizontal} {vertical}")),
    }
}

enum PositionKeywordAxis {
    Horizontal(&'static str),
    Vertical(&'static str),
    Center,
}

#[derive(Clone, Copy)]
enum PositionAxis {
    Horizontal,
    Vertical,
}

fn position_keyword_axis(component: &str) -> Option<PositionKeywordAxis> {
    match component.to_ascii_lowercase().as_str() {
        "left" => Some(PositionKeywordAxis::Horizontal("0")),
        "right" => Some(PositionKeywordAxis::Horizontal("100%")),
        "top" => Some(PositionKeywordAxis::Vertical("0")),
        "bottom" => Some(PositionKeywordAxis::Vertical("100%")),
        "center" => Some(PositionKeywordAxis::Center),
        _ => None,
    }
}

fn normalize_ascii_position_value(value: &str) -> String {
    split_top_level_whitespace_value_components(value)
        .map(|components| components.join(" "))
        .unwrap_or_else(|| value.to_string())
}

fn normalize_aspect_ratio_value(value: &str) -> Option<String> {
    let (left, right) = value.split_once('/')?;
    if right.contains('/') {
        return None;
    }

    let left_components = split_top_level_whitespace_value_components(left.trim())?;
    let (prefix, numerator) = match left_components.as_slice() {
        [numerator] => ("", numerator.as_str()),
        [auto, numerator] if auto.eq_ignore_ascii_case("auto") => ("auto ", numerator.as_str()),
        _ => return None,
    };
    let right_components = split_top_level_whitespace_value_components(right.trim())?;
    let [denominator] = right_components.as_slice() else {
        return None;
    };

    let numerator = normalize_ratio_number(numerator)?;
    let denominator = normalize_ratio_number(denominator)?;
    let replacement = format!("{prefix}{numerator}/{denominator}");
    (replacement.len() < value.len()).then_some(replacement)
}

fn normalize_ratio_number(text: &str) -> Option<String> {
    let split = numeric_prefix_end(text)?;
    if split != text.len() {
        return None;
    }
    let value = text.parse::<f64>().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }

    Some(compress_number_prefix(&format_css_number(value)))
}

fn normalize_repeated_pair_value(value: &str, repeated: &str) -> Option<String> {
    let components = split_top_level_whitespace_value_components(value)?;
    match components.as_slice() {
        [first, second]
            if first.eq_ignore_ascii_case(repeated) && second.eq_ignore_ascii_case(repeated) =>
        {
            Some(repeated.to_string())
        }
        _ => None,
    }
}

fn normalize_shadow_value(value: &str, allow_inset: bool) -> Option<String> {
    let shadows = split_top_level_value_arguments(value)?;
    let mut changed = false;
    let mut normalized_shadows = Vec::with_capacity(shadows.len());

    for shadow in shadows {
        let normalized =
            normalize_shadow_component(&shadow, allow_inset).unwrap_or_else(|| shadow.clone());
        changed |= normalized != shadow;
        normalized_shadows.push(normalized);
    }

    let replacement = normalized_shadows.join(",");
    (changed && replacement.len() < value.len()).then_some(replacement)
}

fn normalize_shadow_component(component: &str, allow_inset: bool) -> Option<String> {
    let mut components = split_top_level_whitespace_value_components(component)?;
    let length_start = if allow_inset
        && components
            .first()
            .is_some_and(|component| component.eq_ignore_ascii_case("inset"))
    {
        1
    } else {
        0
    };
    if components.len() <= length_start + 2 {
        return None;
    }

    let blur_index = length_start + 2;
    if !components
        .get(blur_index)
        .is_some_and(|component| is_zero_shadow_length_component(component))
    {
        return None;
    }

    if allow_inset {
        let spread_index = blur_index + 1;
        if components
            .get(spread_index)
            .is_some_and(|component| is_shadow_length_component(component))
        {
            if !components
                .get(spread_index)
                .is_some_and(|component| is_zero_shadow_length_component(component))
            {
                return None;
            }
            components.remove(spread_index);
        }
    }

    components.remove(blur_index);
    Some(components.join(" "))
}

fn is_shadow_length_component(component: &str) -> bool {
    if component == "0" {
        return true;
    }

    let split = numeric_prefix_end(component).unwrap_or(0);
    if split == 0 || split == component.len() {
        return false;
    }
    let (_, unit) = component.split_at(split);
    is_css_length_unit(unit)
}

fn is_zero_shadow_length_component(component: &str) -> bool {
    if component == "0" {
        return true;
    }

    if !is_shadow_length_component(component) {
        return false;
    }
    let split = numeric_prefix_end(component).unwrap_or(0);
    let (number, unit) = component.split_at(split);
    is_zero_number_prefix(number) && is_css_length_unit(unit)
}

fn normalize_css_time_unit_token(number: &str, unit: &str) -> Option<String> {
    let normalized_unit = unit.to_ascii_lowercase();
    if !matches!(normalized_unit.as_str(), "ms" | "s") {
        return None;
    }

    let value = number.parse::<f64>().ok()?;
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some("0s".to_string());
    }

    let seconds = if normalized_unit == "ms" {
        value / 1000.0
    } else {
        value
    };
    let seconds_text = format!("{}s", format_css_time_number(seconds));
    let milliseconds_text = format!("{}ms", format_css_time_number(seconds * 1000.0));

    if seconds_text.len() < milliseconds_text.len() {
        Some(seconds_text)
    } else {
        Some(milliseconds_text)
    }
}

fn format_css_time_number(value: f64) -> String {
    compress_number_prefix(&format_css_number(value))
}

fn is_zero_number_prefix(number: &str) -> bool {
    css_number_is_zero(number)
}

fn normalize_known_css_unit_case(number: &str, unit: &str) -> Option<String> {
    let normalized_unit = unit.to_ascii_lowercase();
    if normalized_unit == unit || !is_known_css_unit(&normalized_unit) {
        return None;
    }

    Some(format!("{number}{normalized_unit}"))
}
