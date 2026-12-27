//! Static built-ins supported by the native Sass 2 profile. The symbol
//! owner is the actual @use, including its alias, not a familiar spelling.
use super::*;
use omena_parser::{
    ParsedSassModuleEdgeFactKind, ParsedStyleDocumentV0, ProductSyntaxIndexV0, StyleDialect,
};
use omena_syntax::SyntaxKind;
use std::collections::{BTreeMap, BTreeSet};

/// Resolve only a closed set of calls with literal arguments. None means
/// evaluation requires a Sass provider; no partial edits may be committed.
pub fn prepare_static_sass_builtins(source: &str, dialect: StyleDialect) -> Option<String> {
    let document = ParsedStyleDocumentV0::new(source, dialect);
    let parsed = document.parsed();
    if !parsed.errors().is_empty() {
        return None;
    }
    let mut modules = BTreeMap::new();
    for edge in &document.facts().sass_module_edges {
        if edge.kind != ParsedSassModuleEdgeFactKind::Use {
            continue;
        }
        let name = edge.source.strip_prefix("sass:")?;
        if !matches!(name, "math" | "color")
            || !edge.is_top_level
            || edge.configured
            || !matches!(edge.namespace_kind, Some("alias" | "default"))
            || modules.insert(edge.namespace.as_deref()?, name).is_some()
        {
            return None;
        }
    }
    if modules.is_empty() {
        return None;
    }
    let values = ProductSyntaxIndexV0::declarations_from_parse(source, parsed)
        .into_iter()
        .filter(|decl| decl.property_key.as_standard().is_some())
        .map(|decl| (decl.value_span.start, decl.value_span.end))
        .collect::<BTreeSet<_>>();
    let mut edits = Vec::new();
    let mut rules = 0;
    for node in parsed.syntax().descendants() {
        let range = node.text_range();
        let start = usize::from(range.start());
        let end = usize::from(range.end());
        match node.kind() {
            SyntaxKind::ScssUseRule => {
                rules += 1;
                edits.push((start, end, String::new()));
            }
            SyntaxKind::FunctionCall => {
                let (callee, rest) = source.get(start..end)?.split_once('(')?;
                let Some((receiver, member)) = callee.split_once('.') else {
                    continue;
                };
                if !values.contains(&(start, end)) {
                    return None;
                }
                let module = modules.get(receiver)?;
                let call = format!("{module}.{member}({rest}");
                let output = match (*module, member) {
                    ("math", "div") => {
                        let args = parse_whole_function_value_arguments(&call, "math.div")?;
                        let [left, right] = args.as_slice() else {
                            return None;
                        };
                        let number = parse_numeric_value_with_unit(left)?;
                        let divisor = parse_numeric_value_with_unit(right)?;
                        if !divisor.unit.is_empty()
                            || divisor.value == 0.0
                            || !number.value.is_finite()
                            || !divisor.value.is_finite()
                        {
                            return None;
                        }
                        parse_static_scss_math_div_value(&call)?
                    }
                    ("color", "channel") => {
                        let args = parse_whole_function_value_arguments(&call, "color.channel")?;
                        let [color, _] = args.as_slice() else {
                            return None;
                        };
                        let hex = color.trim().strip_prefix('#')?;
                        if !matches!(hex.len(), 3 | 6)
                            || !hex.bytes().all(|b| b.is_ascii_hexdigit())
                        {
                            return None;
                        }
                        parse_static_scss_color_channel_value(&call)?
                    }
                    _ => return None,
                };
                edits.push((start, end, output));
            }
            _ => {}
        }
    }
    if rules != modules.len() {
        return None;
    }
    let mut result = String::with_capacity(source.len());
    let mut cursor = 0;
    for (start, end, replacement) in edits {
        result.push_str(source.get(cursor..start)?);
        result.push_str(&replacement);
        cursor = end;
    }
    result.push_str(source.get(cursor..)?);
    if omena_parser::lex(&result, dialect).contains_sass_module_read() {
        return None;
    }
    Some(result)
}
