use super::*;

/// Validate a single unqualified member at the edit boundary. Re-tokenize
/// only the proposed replacement, never a reconstructed declaration.
pub fn is_sass_member_identifier(name: &str, variable: bool) -> bool {
    if name.is_empty() || name.starts_with('$') {
        return false;
    }
    let spelling = if variable {
        format!("${name}")
    } else {
        name.to_owned()
    };
    let lexed = omena_parser::lex(&spelling, OmenaParserStyleDialect::Scss);
    let [token] = lexed.tokens() else {
        return false;
    };
    lexed.errors().is_empty()
        && token.text == spelling
        && if variable {
            token.kind == omena_syntax::SyntaxKind::ScssVariable
        } else {
            token.kind == omena_syntax::SyntaxKind::Ident
        }
}

pub fn is_omena_query_sass_symbol_candidate_kind(kind: &str) -> bool {
    omena_query_sass_symbol_kind_from_candidate_kind(kind).is_some()
}

pub fn is_omena_query_sass_symbol_reference_kind(kind: &str) -> bool {
    matches!(
        kind,
        "sassVariableReference"
            | "sassMixinInclude"
            | "sassFunctionCall"
            | "sassMixinReference"
            | "sassFunctionReference"
            | "sassSymbolReference"
    )
}

pub fn is_omena_query_sass_symbol_declaration_kind(kind: &str) -> bool {
    matches!(
        kind,
        "sassVariableDeclaration"
            | "sassMixinDeclaration"
            | "sassFunctionDeclaration"
            | "sassSymbolDeclaration"
    )
}

pub fn omena_query_sass_symbol_kind_from_candidate_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "sassVariableDeclaration" | "sassVariableReference" => Some("variable"),
        "sassMixinDeclaration" | "sassMixinInclude" | "sassMixinReference" => Some("mixin"),
        "sassFunctionDeclaration" | "sassFunctionCall" | "sassFunctionReference" => {
            Some("function")
        }
        "sassSymbolDeclaration" | "sassSymbolReference" => Some("symbol"),
        _ => None,
    }
}

pub fn omena_query_sass_symbol_target_matches(
    candidate_kind: &str,
    candidate_name: &str,
    candidate_namespace: Option<&str>,
    target_kind: &str,
    target_name: &str,
    target_namespace: Option<&str>,
) -> bool {
    is_omena_query_sass_symbol_candidate_kind(candidate_kind)
        && omena_semantic::fold_sass_symbol_name(candidate_name)
            == omena_semantic::fold_sass_symbol_name(target_name)
        && candidate_namespace == target_namespace
        && omena_query_sass_symbol_kind_from_candidate_kind(candidate_kind)
            == omena_query_sass_symbol_kind_from_candidate_kind(target_kind)
}

pub fn resolve_omena_query_sass_symbol_declarations(
    candidates: &[OmenaQueryStyleHoverCandidateV0],
    symbol_kind: &str,
    name: &str,
) -> Vec<OmenaQueryStyleHoverCandidateV0> {
    let target_key = omena_semantic::fold_sass_symbol_name(name);
    candidates
        .iter()
        .filter(|target| {
            is_omena_query_sass_symbol_declaration_kind(target.kind)
                && omena_query_sass_symbol_kind_from_candidate_kind(target.kind)
                    == Some(symbol_kind)
                && omena_semantic::fold_sass_symbol_name(target.name.to_custom_key().as_str())
                    == target_key
        })
        .cloned()
        .collect()
}

pub fn resolve_omena_query_sass_module_use_sources_for_candidate(
    sources: &OmenaQuerySassModuleSourcesV0,
    namespace: Option<&str>,
) -> Vec<String> {
    let mut selected = sources
        .module_use_edges
        .iter()
        .filter(|edge| {
            if let Some(namespace) = namespace {
                edge.namespace.as_deref() == Some(namespace)
            } else {
                edge.namespace_kind == "wildcard"
            }
        })
        .filter(|edge| !is_sass_builtin_module_source(edge.source.as_str()))
        .map(|edge| edge.source.clone())
        .collect::<Vec<_>>();
    selected.sort();
    selected.dedup();
    selected
}

pub fn resolve_omena_query_sass_forward_sources(
    sources: &OmenaQuerySassModuleSourcesV0,
) -> Vec<String> {
    let mut selected = sources
        .module_forward_sources
        .iter()
        .filter(|source| !is_sass_builtin_module_source(source.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    selected.sort();
    selected.dedup();
    selected
}

pub fn summarize_omena_query_sass_module_sources(
    style_path: &str,
    style_source: &str,
) -> Option<OmenaQuerySassModuleSourcesV0> {
    let facts = collect_omena_query_omena_parser_style_facts_raw(
        style_source,
        omena_parser_dialect_for_style_path(style_path),
    );
    Some(sass_module_sources(style_source, &facts))
}

pub(super) fn sass_module_sources(
    style_source: &str,
    facts: &ParsedStyleFacts,
) -> OmenaQuerySassModuleSourcesV0 {
    let mut module_use_edges = Vec::new();
    let mut module_forward_sources = BTreeSet::new();
    for edge in &facts.sass_module_edges {
        if !edge.is_top_level || edge.is_plain_css_import(style_source) {
            continue;
        }
        match edge.kind {
            ParsedSassModuleEdgeFactKind::Use => {
                module_use_edges.push(OmenaQuerySassModuleUseEdgeV0 {
                    source: edge.source.clone(),
                    namespace_kind: edge.namespace_kind.unwrap_or("default"),
                    namespace: edge.namespace.clone(),
                });
            }
            ParsedSassModuleEdgeFactKind::Forward => {
                module_forward_sources.insert(edge.source.clone());
            }
            ParsedSassModuleEdgeFactKind::Import => {
                module_use_edges.push(OmenaQuerySassModuleUseEdgeV0 {
                    source: edge.source.clone(),
                    namespace_kind: "wildcard",
                    namespace: None,
                });
            }
        }
    }
    OmenaQuerySassModuleSourcesV0 {
        schema_version: "0",
        product: "omena-query.sass-module-sources",
        module_use_edges,
        module_forward_sources: module_forward_sources.into_iter().collect(),
    }
}

/// Project dependency sites from one parser product. In particular, the
/// span belongs to the source token, not to another equal string literal.
pub(super) fn dependency_sites(
    text: &str,
    dialect: OmenaParserStyleDialect,
    facts: &ParsedStyleFacts,
    bindings: &omena_parser::SassLexicalBindingsV0,
    index: &OmenaLineIndexV0,
) -> Vec<OmenaStyleDependencySiteV0> {
    use omena_parser::{
        ParsedCssModuleComposesFactKind as Composes, ParsedCssModuleValueFactKind as Value,
        ParsedIcssFactKind as Icss, ParsedSassModuleEdgeFactKind as Kind,
    };
    let mut sites = Vec::new();
    let mut record = |source: &str,
                      start: u32,
                      end: u32,
                      directive,
                      edge: Option<&omena_parser::ParsedSassModuleEdgeFact>| {
        let mut span = ParserByteSpanV0 {
            start: start as usize,
            end: end as usize,
        };
        let Some(token) = text.get(span.start..span.end) else {
            return;
        };
        if token.len() >= 2
            && token.starts_with(['\'', '"'])
            && token.as_bytes().first() == token.as_bytes().last()
        {
            span.start += 1;
            span.end -= 1;
        }
        sites.push(OmenaStyleDependencySiteV0 {
            source: source.to_owned(),
            span,
            directive,
            namespace: edge
                .filter(|e| e.is_top_level)
                .and_then(|e| e.namespace.clone()),
            wildcard: edge.is_some_and(|e| {
                e.kind == Kind::Import || (e.is_top_level && e.namespace_kind == Some("wildcard"))
            }),
            reexport: edge
                .is_some_and(|e| e.is_top_level && matches!(e.kind, Kind::Import | Kind::Forward)),
            import_range: edge
                .and_then(|e| bindings.import_visibility(e))
                .map(|span| parser_range_for_byte_span_with_line_index(text, index, span)),
        });
    };
    let sass = matches!(
        dialect,
        OmenaParserStyleDialect::Sass | OmenaParserStyleDialect::Scss
    );
    for edge in &facts.sass_module_edges {
        let directive =
            (sass && !edge.is_plain_css_import(text)).then_some(if edge.kind == Kind::Import {
                SassDirectiveV0::LegacyImport
            } else {
                SassDirectiveV0::Module
            });
        record(
            &edge.source,
            edge.range.start().into(),
            edge.range.end().into(),
            directive,
            Some(edge),
        );
    }
    for (source, span) in facts
        .css_module_values
        .iter()
        .filter(|v| v.kind == Value::ImportSource)
        .map(|v| (&v.name, v.range))
        .chain(
            facts
                .css_module_composes
                .iter()
                .filter(|v| v.kind == Composes::ImportSource)
                .map(|v| (&v.name, v.range)),
        )
        .chain(
            facts
                .icss
                .iter()
                .filter(|v| v.kind == Icss::ImportSource)
                .map(|v| (&v.name, v.range)),
        )
    {
        record(source, span.start().into(), span.end().into(), None, None);
    }
    sites.sort_by_key(|site| site.span);
    sites.dedup();
    sites
}
