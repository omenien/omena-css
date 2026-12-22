mod requests;
use omena_parser::ParserByteSpanV0;
use oxc_allocator::Allocator;
use oxc_ast::ast::{ImportDeclaration, ImportDeclarationSpecifier, ImportOrExportKind, Statement};
use oxc_ast_visit::Visit;
use oxc_parser::{Parser, ParserReturn};
pub use requests::{
    SourceModuleBindingV0, SourceModuleRequestFormV0, SourceModuleRequestKindV0,
    SourceModuleRequestV0, SourceModuleRequestsV0,
};
use serde::{Deserialize, Serialize};

use crate::source_language::{
    project_source_for_language, recover_panicked_editor_source, source_type_for_language,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImportDeclarationSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub import_count: usize,
    pub imports: Vec<SourceImportDeclarationV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImportDeclarationV0 {
    pub binding: String,
    pub specifier: String,
    pub specifier_byte_span: ParserByteSpanV0,
    pub declaration_id: String,
}

impl SourceImportDeclarationV0 {
    pub fn style_resolution(&self, style_uri: &str) -> SourceStyleImportResolutionV0 {
        SourceStyleImportResolutionV0 {
            declaration_id: self.declaration_id.clone(),
            style_uri: style_uri.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStyleImportResolutionV0 {
    pub declaration_id: String,
    pub style_uri: String,
}

pub fn summarize_omena_bridge_source_import_declarations(
    source: &str,
) -> SourceImportDeclarationSummaryV0 {
    summarize_omena_bridge_source_import_declarations_for_path("source.tsx", source)
}

pub fn summarize_omena_bridge_source_import_declarations_for_path(
    source_path: &str,
    source: &str,
) -> SourceImportDeclarationSummaryV0 {
    summarize_omena_bridge_source_import_declarations_for_source_language(source_path, source, None)
}

pub fn summarize_omena_bridge_source_import_declarations_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
) -> SourceImportDeclarationSummaryV0 {
    collect_requests(source_path, source, source_language, false).imports
}

pub fn summarize_omena_bridge_source_module_requests(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
) -> SourceModuleRequestsV0 {
    collect_requests(source_path, source, source_language, true)
}

fn collect_requests(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    observe_occurrences: bool,
) -> SourceModuleRequestsV0 {
    let projected_source = project_source_for_language(source_path, source, source_language);
    with_source_program(
        &projected_source,
        source_type_for_language(source_path, source_language),
        |program, end, complete| {
            requests_from_program(source, program, end, complete, observe_occurrences)
        },
    )
}

#[cfg(test)]
thread_local! {
    pub(crate) static PARSE_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The arena is deliberately confined to the callback. Resolution and all
/// requested projections see the same program and the same recovery boundary.
pub(crate) fn with_source_program<T>(
    source: &str,
    source_type: oxc_span::SourceType,
    project: impl FnOnce(Option<&oxc_ast::ast::Program<'_>>, usize, bool) -> T,
) -> T {
    #[cfg(test)]
    PARSE_COUNT.with(|n| n.set(n.get() + 1));
    let allocator = Allocator::default();
    let ParserReturn {
        program,
        fatal_error,
        diagnostics,
        ..
    } = Parser::new(&allocator, source, source_type).parse();
    if !fatal_error {
        return project(Some(&program), source.len(), diagnostics.is_empty());
    }
    let offsets = diagnostics
        .iter()
        .flat_map(|d| d.labels.as_slice())
        .map(|l| l.offset() as usize)
        .collect::<Vec<_>>();
    if let Some(recovered) = recover_panicked_editor_source(source, source_type, &offsets) {
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, recovered.source.as_str(), source_type).parse();
        if !parsed.fatal_error {
            return project(Some(&parsed.program), recovered.trusted_byte_end, false);
        }
    }
    project(None, 0, false)
}

pub(crate) fn requests_from_program(
    source: &str,
    program: Option<&oxc_ast::ast::Program<'_>>,
    trusted_end: usize,
    complete: bool,
    observe_occurrences: bool,
) -> SourceModuleRequestsV0 {
    let mut imports = vec![];
    let mut occurrences = vec![];
    if let Some(program) = program {
        if observe_occurrences {
            let mut collector = requests::Collector {
                source,
                trusted_end,
                statement_depth: 0,
                imports: &mut imports,
                occurrences: &mut occurrences,
            };
            collector.visit_statements(&program.body);
        } else {
            push_import_declarations_from_program(source, &program.body, trusted_end, &mut imports);
        }
    }
    canonicalize_import_declarations(&mut imports);
    SourceModuleRequestsV0 {
        complete,
        occurrences,
        imports: SourceImportDeclarationSummaryV0 {
            schema_version: "0",
            product: "omena-bridge.source-import-declarations",
            import_count: imports.len(),
            imports,
        },
    }
}

fn push_import_declarations_from_program(
    source: &str,
    statements: &[Statement<'_>],
    trusted_byte_end: usize,
    imports: &mut Vec<SourceImportDeclarationV0>,
) {
    for statement in statements {
        if let Statement::ImportDeclaration(import) = statement
            && import.span.end as usize <= trusted_byte_end
        {
            push_import_declarations_from_ast(source, import, imports);
        }
    }
}

fn specifier_span(source: &str, span: oxc_span::Span) -> ParserByteSpanV0 {
    let literal_start = span.start as usize;
    let literal_end = span.end as usize;
    source
        .get(literal_start..literal_end)
        .filter(|literal| {
            literal.len() >= 2
                && matches!(literal.as_bytes().first(), Some(b'\'' | b'"' | b'\x60'))
                && literal.as_bytes().first() == literal.as_bytes().last()
        })
        .map_or(
            ParserByteSpanV0 {
                start: literal_start,
                end: literal_end,
            },
            |_| ParserByteSpanV0 {
                start: literal_start + 1,
                end: literal_end - 1,
            },
        )
}

fn push_import_declarations_from_ast(
    source: &str,
    import: &ImportDeclaration<'_>,
    imports: &mut Vec<SourceImportDeclarationV0>,
) {
    if import.import_kind != ImportOrExportKind::Value {
        return;
    }
    let Some(specifiers) = import.specifiers.as_ref() else {
        return;
    };
    // Rust paths cannot represent a JS lone surrogate. A diagnostic spelling
    // would alias a different, valid module specifier.
    let Some(specifier) = import.source.value.as_str() else {
        return;
    };
    if !requests::allows_object_binding(import, specifier) {
        return;
    }
    let specifier_byte_span = specifier_span(source, import.source.span);

    for specifier_item in specifiers {
        match specifier_item {
            ImportDeclarationSpecifier::ImportDefaultSpecifier(default_specifier) => {
                let binding = default_specifier.local.name.as_str();
                imports.push(SourceImportDeclarationV0 {
                    declaration_id: source_declaration_id(
                        source,
                        "import",
                        binding,
                        default_specifier.local.span.start as usize,
                        default_specifier.local.span.end as usize,
                        specifier,
                    ),
                    binding: binding.to_string(),
                    specifier: specifier.to_string(),
                    specifier_byte_span,
                });
            }
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(namespace_specifier) => {
                let binding = namespace_specifier.local.name.as_str();
                imports.push(SourceImportDeclarationV0 {
                    declaration_id: source_declaration_id(
                        source,
                        "import",
                        binding,
                        namespace_specifier.local.span.start as usize,
                        namespace_specifier.local.span.end as usize,
                        specifier,
                    ),
                    binding: binding.to_string(),
                    specifier: specifier.to_string(),
                    specifier_byte_span,
                });
            }
            ImportDeclarationSpecifier::ImportSpecifier(_) => {}
        }
    }
}

pub(crate) fn source_declaration_id(
    source: &str,
    kind: &str,
    binding: &str,
    byte_start: usize,
    byte_end: usize,
    specifier: &str,
) -> String {
    let utf16_start = source
        .get(..byte_start)
        .map_or(byte_start, |prefix| prefix.encode_utf16().count());
    let utf16_end = source
        .get(..byte_end)
        .map_or(byte_end, |prefix| prefix.encode_utf16().count());
    format!("rust-decl:{kind}:{binding}:{utf16_start}:{utf16_end}:{specifier}")
}

fn canonicalize_import_declarations(imports: &mut Vec<SourceImportDeclarationV0>) {
    imports.sort_by(|left, right| {
        left.binding
            .cmp(&right.binding)
            .then_with(|| left.specifier.cmp(&right.specifier))
            .then_with(|| left.declaration_id.cmp(&right.declaration_id))
    });
    imports.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oxc_lone_surrogate_does_not_alias_a_backslash_in_an_import() {
        let input = r#"
import invalid from "./\ud800.module.css";
import literal from "./\\ud800.module.css";
import emoji from "./\ud83c\udf4e.module.css";
"#;
        let summary = summarize_omena_bridge_source_import_declarations(input);
        let bindings = summary
            .imports
            .iter()
            .map(|d| (d.binding.as_str(), d.specifier.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            bindings,
            [
                ("emoji", "./🍎.module.css"),
                ("literal", r"./\ud800.module.css")
            ]
        );
    }

    #[test]
    fn extracts_default_and_namespace_imports_from_oxc_ast() {
        let summary = summarize_omena_bridge_source_import_declarations_for_path(
            "Component.tsx",
            r#"
import bind from "classnames/bind";
import styles from "./Button.module.scss";
import * as tokens from "./tokens.module.css";
import { type BadgeProps } from "./types";
const lazy = import("./ignored.module.scss");
"#,
        );

        assert_eq!(summary.product, "omena-bridge.source-import-declarations");
        assert_eq!(
            summary
                .imports
                .iter()
                .map(|import| (import.binding.as_str(), import.specifier.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("bind", "classnames/bind"),
                ("styles", "./Button.module.scss"),
                ("tokens", "./tokens.module.css"),
            ],
        );
    }

    #[test]
    fn ignores_import_like_strings_and_type_only_default_imports() {
        let summary = summarize_omena_bridge_source_import_declarations_for_path(
            "Component.tsx",
            r#"
const text = "import fake from './Fake.module.scss'";
import type styles from "./Typed.module.scss";
import real from "./Real.module.scss";
"#,
        );

        assert_eq!(
            summary
                .imports
                .iter()
                .map(|import| (import.binding.as_str(), import.specifier.as_str()))
                .collect::<Vec<_>>(),
            vec![("real", "./Real.module.scss")],
        );
    }

    #[test]
    fn declaration_id_reuses_projection_identity_with_utf16_offsets() {
        let source = "const label = '한글';\nimport styles from \"./Card.module.scss\";\n";
        let summary = summarize_omena_bridge_source_import_declarations(source);
        let declaration = &summary.imports[0];
        let byte_start = source.find("styles").unwrap_or(usize::MAX);
        assert_ne!(byte_start, usize::MAX);
        let utf16_start = source[..byte_start].encode_utf16().count();
        assert_eq!(
            declaration.declaration_id,
            format!(
                "rust-decl:import:styles:{utf16_start}:{}:./Card.module.scss",
                utf16_start + "styles".len()
            )
        );
        let specifier_start = source.find("./Card.module.scss").unwrap_or(usize::MAX);
        assert_ne!(specifier_start, usize::MAX);
        assert_eq!(
            declaration.specifier_byte_span,
            ParserByteSpanV0 {
                start: specifier_start,
                end: specifier_start + "./Card.module.scss".len(),
            }
        );
    }

    #[test]
    fn incomplete_editor_buffer_recovers_only_oxc_import_declarations() {
        let source = r#"// import phantom from "./Phantom.module.scss";
import styles from "./Card.module.scss";
const value = styles.
"#;
        let summary = summarize_omena_bridge_source_import_declarations(source);

        assert_eq!(summary.import_count, 1);
        assert_eq!(summary.imports[0].binding, "styles");
        assert_eq!(summary.imports[0].specifier, "./Card.module.scss");
        assert!(!summary.imports[0].declaration_id.contains("phantom"));
    }

    #[test]
    fn trusted_byte_end_accepts_only_complete_import_declarations() -> Result<(), String> {
        let source = r#"import first from "./First.module.scss";
import second from "./Second.module.scss";
"#;
        let allocator = Allocator::default();
        let parsed = Parser::new(
            &allocator,
            source,
            source_type_for_language("Component.tsx", None),
        )
        .parse();
        assert!(!parsed.fatal_error);
        let first_end = match parsed.program.body.first() {
            Some(Statement::ImportDeclaration(import)) => import.span.end as usize,
            _ => return Err("fixture must start with an import declaration".to_string()),
        };

        let mut exact_boundary = Vec::new();
        push_import_declarations_from_program(
            source,
            parsed.program.body.as_slice(),
            first_end,
            &mut exact_boundary,
        );
        assert_eq!(
            exact_boundary
                .iter()
                .map(|import| import.binding.as_str())
                .collect::<Vec<_>>(),
            vec!["first"]
        );

        let mut before_boundary = Vec::new();
        push_import_declarations_from_program(
            source,
            parsed.program.body.as_slice(),
            first_end - 1,
            &mut before_boundary,
        );
        assert!(before_boundary.is_empty());

        let mut full_source = Vec::new();
        push_import_declarations_from_program(
            source,
            parsed.program.body.as_slice(),
            source.len(),
            &mut full_source,
        );
        assert_eq!(full_source.len(), 2);
        Ok(())
    }

    #[test]
    fn extracts_imports_from_vue_sfc_script_projection() {
        let source = r#"<template><button /></template>
<script setup lang="ts">
import styles from "./Card.module.scss";
const local = "not a style import";
</script>
<style module>
.root {}
</style>
"#;
        let summary = summarize_omena_bridge_source_import_declarations_for_source_language(
            "Card.vue",
            source,
            Some("vue"),
        );

        assert_eq!(
            summary
                .imports
                .iter()
                .map(|import| (import.binding.as_str(), import.specifier.as_str()))
                .collect::<Vec<_>>(),
            vec![("styles", "./Card.module.scss")],
        );
    }

    #[test]
    fn extracts_imports_from_html_script_projection() {
        let source = r#"<main>not script</main>
<script type="module">
import styles from "./Page.module.scss";
</script>
"#;
        let summary = summarize_omena_bridge_source_import_declarations_for_source_language(
            "Page.html",
            source,
            Some("html"),
        );

        assert_eq!(
            summary
                .imports
                .iter()
                .map(|import| (import.binding.as_str(), import.specifier.as_str()))
                .collect::<Vec<_>>(),
            vec![("styles", "./Page.module.scss")],
        );
    }
}
