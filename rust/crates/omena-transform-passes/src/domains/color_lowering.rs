use omena_parser::StyleDialect;
use omena_syntax::SyntaxKind;
use omena_value_lattice::{
    CssValueComponentKindV0 as Kind, CssValueComponentV0 as Component, css_value_component_stream,
    parse_relative_color_value, parse_static_srgb_color_with_alpha,
};

use crate::runtime::lex_cache::lex_cached as lex;

use crate::{
    domains::color::{
        is_static_color_reference_property, parse_color_function_value, parse_color_mix_value,
        parse_oklab_oklch_value,
    },
    helpers::{
        blocks::rule_block_token_indexes,
        declarations::{
            collect_simple_declarations_in_block, format_replacement_declaration_like_source,
        },
        rules::collect_declaration_ordinary_rule_slices,
        tokens::matching_right_brace_index,
        values::StaticCssFunctionSpec,
    },
};

pub(crate) fn lower_css_light_dark_with_lexer(
    source: &str,
    dialect: StyleDialect,
    syntax: Option<&crate::TransformTargetSyntaxPolicyV0>,
) -> (String, usize) {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let rules = collect_declaration_ordinary_rule_slices(source, tokens);
    let mut replacements = Vec::new();
    let mut insertions = Vec::new();
    // Only the old explicit pass (without a resolved target) requests a media branch.
    // A user's preferred scheme alone says nothing about an element's used scheme.
    let scheme_occurrences = tokens
        .iter()
        .filter(|token| {
            token.kind == SyntaxKind::Ident
                && omena_syntax::ident::decode_css_identifier_escapes(token.text.as_str())
                    .eq_ignore_ascii_case("color-scheme")
        })
        .count();

    for rule in &rules {
        let Some((block_start_index, block_end_index)) =
            rule_block_token_indexes(tokens, rule.block_start, rule.block_end)
        else {
            continue;
        };
        let declarations =
            collect_simple_declarations_in_block(tokens, block_start_index, block_end_index);
        let fixed = if scheme_occurrences == 0 {
            None
        } else {
            // Do not guess through inheritance, conditional rules, multiple writes or var().
            let Some(explicit) = declarations
                .iter()
                .find(|d| d.property_key.as_str() == "color-scheme")
            else {
                continue;
            };
            if scheme_occurrences != 1
                || declarations
                    .iter()
                    .any(|d| d.property_key.as_str() == "all")
            {
                continue;
            }
            let value = explicit.value.to_ascii_lowercase();
            match value
                .split_ascii_whitespace()
                .collect::<Vec<_>>()
                .as_slice()
            {
                ["light"] | ["only", "light"] | ["light", "only"] => Some(false),
                ["dark"] | ["only", "dark"] | ["dark", "only"] => Some(true),
                _ => continue,
            }
        };
        for (index, declaration) in declarations.iter().enumerate() {
            if !is_static_color_reference_property(declaration.property_key.as_str()) {
                continue;
            }
            let Some((light_value, dark_value)) =
                substitute_light_dark_references_in_value(&declaration.value)
            else {
                continue;
            };
            let mut replacement = String::new();
            let _ = declaration.property.write_into(&mut replacement);
            replacement.push_str(": ");
            replacement.push_str(if fixed == Some(true) {
                &dark_value
            } else {
                &light_value
            });
            replacement.push(';');
            if let Some(policy) = syntax {
                // Preserve the actual element-level cascade wherever it can be expressed.
                // A second pass recognizes its adjacent fallback and is a no-op.
                if policy.any_color_scheme {
                    if index > 0
                        && source.get(declarations[index - 1].start..declarations[index - 1].end)
                            == Some(replacement.as_str())
                    {
                        continue;
                    }
                    replacement.push(' ');
                    replacement.push_str(&source[declaration.start..declaration.end]);
                }
                replacements.push((declaration.start, declaration.end, replacement));
                continue;
            }
            if fixed.is_some() {
                replacements.push((declaration.start, declaration.end, replacement));
                continue;
            }
            if declarations[index + 1..].iter().any(|d| {
                d.property_key.as_str() == "all"
                    || d.property_key.as_str().split('-').next()
                        == declaration.property_key.as_str().split('-').next()
            }) {
                continue;
            }
            replacements.push((declaration.start, declaration.end, replacement));

            let mut insertion = format!(
                " @media (prefers-color-scheme: dark) {{ {} {{ ",
                rule.selector
            );
            let _ = declaration.property.write_into(&mut insertion);
            insertion.push_str(": ");
            insertion.push_str(dark_value.as_str());
            insertion.push_str("; } }");
            insertions.push((rule.end, insertion));
        }
    }

    if replacements.is_empty() && insertions.is_empty() {
        return (source.to_string(), 0);
    }

    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    let mut insertion_index = 0;
    for (start, end, replacement) in &replacements {
        while insertion_index < insertions.len() && insertions[insertion_index].0 <= *start {
            let (position, insertion) = &insertions[insertion_index];
            if *position > cursor {
                output.push_str(&source[cursor..*position]);
                cursor = *position;
            }
            output.push_str(insertion);
            insertion_index += 1;
        }
        if *start > cursor {
            output.push_str(&source[cursor..*start]);
        }
        output.push_str(replacement);
        cursor = *end;
    }
    while insertion_index < insertions.len() {
        let (position, insertion) = &insertions[insertion_index];
        if *position > cursor {
            output.push_str(&source[cursor..*position]);
            cursor = *position;
        }
        output.push_str(insertion);
        insertion_index += 1;
    }
    if cursor < source.len() {
        output.push_str(&source[cursor..]);
    }

    (output, replacements.len())
}

pub(crate) fn lower_css_color_mix_with_lexer(
    source: &str,
    dialect: StyleDialect,
    syntax: Option<&crate::TransformTargetSyntaxPolicyV0>,
) -> (String, usize) {
    lower_static_color_function_references_with_lexer(
        source,
        dialect,
        syntax.is_some_and(|p| !p.space_rgb),
        &[("color-mix", parse_color_mix_value)],
        StaticColorLoweringTraversal::NestedBlocks,
    )
}

pub(crate) fn lower_css_oklab_oklch_with_lexer(
    source: &str,
    dialect: StyleDialect,
    syntax: Option<&crate::TransformTargetSyntaxPolicyV0>,
) -> (String, usize) {
    lower_static_color_function_references_with_lexer(
        source,
        dialect,
        syntax.is_some_and(|p| !p.space_rgb),
        &[
            ("oklab", parse_oklab_oklch_value),
            ("oklch", parse_oklab_oklch_value),
        ],
        StaticColorLoweringTraversal::NestedBlocks,
    )
}

pub(crate) fn lower_css_color_function_with_lexer(
    source: &str,
    dialect: StyleDialect,
    syntax: Option<&crate::TransformTargetSyntaxPolicyV0>,
) -> (String, usize) {
    lower_static_color_function_references_with_lexer(
        source,
        dialect,
        syntax.is_some_and(|p| !p.space_rgb),
        &[("color", parse_color_function_value)],
        StaticColorLoweringTraversal::SkipBlock,
    )
}

pub(crate) fn lower_relative_color_with_lexer(
    source: &str,
    dialect: StyleDialect,
    syntax: Option<&crate::TransformTargetSyntaxPolicyV0>,
) -> (String, usize) {
    lower_static_color_function_references_with_lexer(
        source,
        dialect,
        syntax.is_some_and(|p| !p.space_rgb),
        &[
            ("rgb", parse_relative_color_value),
            ("rgba", parse_relative_color_value),
        ],
        StaticColorLoweringTraversal::SkipBlock,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StaticColorLoweringTraversal {
    NestedBlocks,
    SkipBlock,
}

fn lower_static_color_function_references_with_lexer(
    source: &str,
    dialect: StyleDialect,
    comma_rgb: bool,
    functions: &[StaticCssFunctionSpec<'_>],
    traversal: StaticColorLoweringTraversal,
) -> (String, usize) {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let mut replacements = Vec::new();
    let mut index = 0;

    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::LeftBrace
            && let Some(close_index) = matching_right_brace_index(tokens, index)
        {
            let declarations = collect_simple_declarations_in_block(tokens, index, close_index);
            for declaration in declarations {
                if !is_static_color_reference_property(declaration.property_key.as_str()) {
                    continue;
                }
                let Some(replacement_value) =
                    substitute_static_color(&declaration.value, functions, comma_rgb)
                else {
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
            index = match traversal {
                StaticColorLoweringTraversal::NestedBlocks => index + 1,
                StaticColorLoweringTraversal::SkipBlock => close_index + 1,
            };
            continue;
        }
        index += 1;
    }

    if replacements.is_empty() {
        return (source.to_string(), 0);
    }

    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    for (start, end, replacement) in &replacements {
        if *start > cursor {
            output.push_str(&source[cursor..*start]);
        }
        output.push_str(replacement);
        cursor = *end;
    }
    if cursor < source.len() {
        output.push_str(&source[cursor..]);
    }

    (output, replacements.len())
}

// Walk components rather than substrings. An identifier suffix, quoted string,
// URL or unrecognised function is never an editable color site.
fn visit_colors(
    tokens: &[Component],
    targets: &[StaticCssFunctionSpec<'_>],
    visit: &mut impl FnMut(&Component),
) {
    for token in tokens {
        if let Kind::Function { name, arguments } = &token.kind {
            if matches!(
                name.as_str(),
                "linear-gradient"
                    | "radial-gradient"
                    | "conic-gradient"
                    | "repeating-linear-gradient"
                    | "repeating-radial-gradient"
                    | "repeating-conic-gradient"
            ) || (matches!(name.as_str(), "color-mix" | "light-dark")
                && !targets.is_empty()
                && !targets.iter().any(|(target, _)| name == target))
            {
                visit_colors(arguments, targets, visit);
            } else {
                visit(token);
            }
        }
    }
}

fn substitute_static_color(
    value: &str,
    functions: &[StaticCssFunctionSpec<'_>],
    comma_rgb: bool,
) -> Option<String> {
    let tokens = css_value_component_stream(value, 0).ok()?;
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    visit_colors(&tokens, functions, &mut |token| {
        let Kind::Function { name, .. } = &token.kind else {
            return;
        };
        let Some((_, parse)) = functions.iter().find(|(target, _)| name == target) else {
            return;
        };
        let Some(mut generated) = parse(&token.text) else {
            return;
        };
        if comma_rgb {
            // Reserialize only the channels just emitted by our sRGB serializer.
            let Some(body) = generated
                .strip_prefix("rgb(")
                .and_then(|s| s.strip_suffix(')'))
            else {
                return;
            };
            generated = match body.split_ascii_whitespace().collect::<Vec<_>>().as_slice() {
                [r, g, b] => format!("rgb({r},{g},{b})"),
                [r, g, b, "/", a] => format!("rgba({r},{g},{b},{a})"),
                _ => return,
            };
        }
        output.push_str(&value[cursor..token.span.start]);
        output.push_str(&generated);
        cursor = token.span.end;
    });
    if cursor == 0 {
        return None;
    }
    output.push_str(&value[cursor..]);
    Some(output)
}

fn substitute_light_dark_references_in_value(value: &str) -> Option<(String, String)> {
    let tokens = css_value_component_stream(value, 0).ok()?;
    let mut light_output = String::with_capacity(value.len());
    let mut dark_output = String::with_capacity(value.len());
    let mut cursor = 0;
    visit_colors(&tokens, &[], &mut |token| {
        let Kind::Function { name, arguments } = &token.kind else {
            return;
        };
        let [light, sep, dark] = arguments.as_slice() else {
            return;
        };
        if name != "light-dark"
            || !matches!(sep.kind, Kind::Comma)
            || ![light, dark].iter().all(|x| {
                matches!(x.kind, Kind::Ident | Kind::Hash)
                    && parse_static_srgb_color_with_alpha(&x.text).is_some()
            })
        {
            return;
        }
        for (out, color) in [(&mut light_output, light), (&mut dark_output, dark)] {
            out.push_str(&value[cursor..token.span.start]);
            out.push_str(&color.text);
        }
        cursor = token.span.end;
    });
    if cursor == 0 {
        return None;
    }
    light_output.push_str(&value[cursor..]);
    dark_output.push_str(&value[cursor..]);
    Some((light_output, dark_output))
}
