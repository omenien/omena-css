use std::collections::BTreeSet;

use omena_parser::{ParsedSassModuleEdgeFact, ParsedSassModuleEdgeFactKind};

pub(super) fn is_omena_query_sass_builtin_symbol_reference_resolved(
    edges: &[ParsedSassModuleEdgeFact],
    symbol_kind: &'static str,
    namespace: Option<&str>,
    name: &str,
) -> bool {
    edges
        .iter()
        .filter(|edge| {
            edge.kind == ParsedSassModuleEdgeFactKind::Use && edge.is_top_level && !edge.configured
        })
        .filter_map(|edge| {
            sass_builtin_module_name(edge.source.as_str()).map(|module| (edge, module))
        })
        .any(|(edge, module)| {
            let namespace_matches =
                match (namespace, edge.namespace_kind, edge.namespace.as_deref()) {
                    (Some(reference_namespace), Some("default" | "alias"), Some(use_namespace)) => {
                        reference_namespace == use_namespace
                    }
                    (None, Some("wildcard"), _) => true,
                    _ => false,
                };
            namespace_matches && sass_builtin_module_has_symbol(module, symbol_kind, name)
        })
}

pub(super) fn sass_builtin_module_name(source: &str) -> Option<&str> {
    source
        .strip_prefix("sass:")
        .filter(|name| !sass_builtin_module_function_names(name).is_empty())
}

pub(super) fn builtin_sass_symbol_exports(module: &str) -> BTreeSet<(&'static str, String)> {
    let mut exports = BTreeSet::new();
    for name in sass_builtin_module_function_names(module) {
        exports.insert(("function", (*name).to_string()));
    }
    for name in sass_builtin_module_mixin_names(module) {
        exports.insert(("mixin", (*name).to_string()));
    }
    for name in sass_builtin_module_variable_names(module) {
        exports.insert(("variable", (*name).to_string()));
    }
    exports
}

fn sass_builtin_module_has_symbol(module: &str, symbol_kind: &'static str, name: &str) -> bool {
    let canonical = omena_semantic::fold_sass_symbol_name(name);
    let name = canonical.as_str();
    match symbol_kind {
        "function" => sass_builtin_module_function_names(module).contains(&name),
        "mixin" => sass_builtin_module_mixin_names(module).contains(&name),
        "variable" => sass_builtin_module_variable_names(module).contains(&name),
        _ => false,
    }
}

fn sass_builtin_module_function_names(module: &str) -> &'static [&'static str] {
    match module {
        "color" => &[
            "adjust",
            "adjust-hue",
            "alpha",
            "blackness",
            "blue",
            "channel",
            "change",
            "complement",
            "darken",
            "desaturate",
            "fade-in",
            "fade-out",
            "grayscale",
            "green",
            "hue",
            "hwb",
            "ie-hex-str",
            "invert",
            "is-in-gamut",
            "is-legacy",
            "is-missing",
            "is-powerless",
            "lighten",
            "lightness",
            "mix",
            "opacify",
            "opacity",
            "red",
            "same",
            "saturate",
            "saturation",
            "scale",
            "space",
            "to-gamut",
            "to-space",
            "transparentize",
            "whiteness",
        ],
        "math" => &[
            "abs",
            "acos",
            "asin",
            "atan",
            "atan2",
            "ceil",
            "clamp",
            "compatible",
            "cos",
            "div",
            "floor",
            "hypot",
            "is-unitless",
            "log",
            "max",
            "min",
            "percentage",
            "pow",
            "random",
            "round",
            "sin",
            "sqrt",
            "tan",
            "unit",
        ],
        "list" => &[
            "append",
            "index",
            "is-bracketed",
            "join",
            "length",
            "separator",
            "set-nth",
            "slash",
            "nth",
            "zip",
        ],
        "map" => &[
            "deep-merge",
            "deep-remove",
            "get",
            "has-key",
            "keys",
            "merge",
            "remove",
            "set",
            "values",
        ],
        "string" => &[
            "index",
            "insert",
            "length",
            "quote",
            "slice",
            "split",
            "to-lower-case",
            "to-upper-case",
            "unique-id",
            "unquote",
        ],
        "selector" => &[
            "append",
            "extend",
            "is-superselector",
            "nest",
            "parse",
            "replace",
            "simple-selectors",
            "unify",
        ],
        "meta" => &[
            "accepts-content",
            "calc-args",
            "calc-name",
            "call",
            "content-exists",
            "function-exists",
            "get-function",
            // `meta.get-mixin` is a real `sass:meta` function added in Sass 1.77.
            "get-mixin",
            "get-module",
            "global-variable-exists",
            "inspect",
            "keywords",
            "load",
            "mixin-exists",
            "module-functions",
            "module-mixins",
            "module-variables",
            "type-of",
            "variable-exists",
        ],
        _ => &[],
    }
}

fn sass_builtin_module_mixin_names(module: &str) -> &'static [&'static str] {
    match module {
        // `meta.apply` is a real `sass:meta` mixin added in Sass 1.77.
        "meta" => &["apply", "css", "load-css"],
        _ => &[],
    }
}

fn sass_builtin_module_variable_names(module: &str) -> &'static [&'static str] {
    match module {
        "math" => &[
            "e",
            "epsilon",
            "max-number",
            "max-safe-integer",
            "min-number",
            "min-safe-integer",
            "pi",
        ],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::{builtin_sass_symbol_exports, sass_builtin_module_has_symbol};
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn builtin_sass_exports_match_independent_compiler_inventory() -> Result<(), serde_json::Error>
    {
        type Groups = BTreeMap<String, Vec<String>>;
        let modules: BTreeMap<String, Groups> =
            serde_json::from_str(include_str!("sass_builtins.fixture.json"))?;
        assert_eq!(modules.len(), 7);
        assert_eq!(super::sass_builtin_module_name("sass:unknown"), None);
        for (module, sets) in modules {
            assert_eq!(
                super::sass_builtin_module_name(&format!("sass:{module}")),
                Some(module.as_str())
            );
            let mut expected = BTreeSet::new();
            for (group, kind) in [
                ("functions", "function"),
                ("variables", "variable"),
                ("mixins", "mixin"),
            ] {
                for name in &sets[group] {
                    assert!(sass_builtin_module_has_symbol(&module, kind, name));
                    expected.insert((kind, name.clone()));
                }
            }
            assert_eq!(
                builtin_sass_symbol_exports(&module),
                expected,
                "sass:{module}"
            );
        }
        assert!(builtin_sass_symbol_exports("no-such-module").is_empty());
        Ok(())
    }
}
