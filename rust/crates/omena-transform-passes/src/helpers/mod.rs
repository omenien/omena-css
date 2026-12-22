pub(crate) mod ascii;
pub(crate) mod blocks;
pub(crate) mod collections;
pub(crate) mod css_modules_imports;
pub(crate) mod css_modules_values;
pub(crate) mod declarations;
pub(crate) mod identifiers;
pub(crate) mod ir_transaction;
pub(crate) mod rules;
pub(crate) mod selectors;
pub(crate) mod source_rewrite;
pub(crate) mod tokens;
pub(crate) mod values;


pub(crate) fn dialect_from_ir_label(label: &str) -> Option<omena_parser::StyleDialect> {
    match label {
        "css" => Some(omena_parser::StyleDialect::Css),
        "scss" => Some(omena_parser::StyleDialect::Scss),
        "sass" => Some(omena_parser::StyleDialect::Sass),
        "less" => Some(omena_parser::StyleDialect::Less),
        _ => None,
    }
}
