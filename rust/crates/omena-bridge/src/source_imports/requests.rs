//! One syntax observation per occurrence. Only an ordinary, unqualified request
//! may enter the legacy object-binding projection. A known attribute describes
//! a requested result, never evidence that a particular host supplied it.
use super::*;
use oxc_ast::ast::{
    ExportAllDeclaration, ExportFromDeclaration, Expression, ImportAttributeKey, ImportExpression,
    ImportPhase, ModuleExportName, ObjectPropertyKind, PropertyKey, WithClause, WithClauseKeyword,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceModuleRequestsV0 {
    pub imports: SourceImportDeclarationSummaryV0,
    pub occurrences: Vec<SourceModuleRequestV0>,
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceModuleRequestFormV0 {
    Static,
    SideEffect,
    Dynamic,
    Reexport,
    ReexportAll,
    Require,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceModuleRequestKindV0 {
    Ordinary,
    Stylesheet,
    Text,
    Bytes,
    Inline,
    Url,
    Raw,
    UnknownQualifier,
    UnknownAttributes,
    DynamicOptions,
    UnsupportedPhase,
    NonLiteral,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceModuleRequestV0 {
    pub byte_span: ParserByteSpanV0,
    pub specifier_byte_span: ParserByteSpanV0,
    /// Includes parentheses and erased type assertions on a dynamic source.
    pub source_expression_end: usize,
    /// A template tail is evidence about the request's form, never a path.
    pub template_tail: Option<String>,
    pub specifier: Option<String>,
    pub form: SourceModuleRequestFormV0,
    pub phase: Option<String>,
    pub type_only: bool,
    pub attributes: Vec<(String, String)>,
    pub attributes_byte_span: Option<ParserByteSpanV0>,
    pub kind: SourceModuleRequestKindV0,
    /// Imported names before aliasing, excluding type-only specifiers.
    pub named: Vec<String>,
    /// Runtime binding identities. Object-import compatibility callers retain
    /// their original, narrower projection in SourceModuleRequestsV0.imports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<SourceModuleBindingV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceModuleBindingV0 {
    pub local: SourceImportDeclarationV0,
    pub local_span: ParserByteSpanV0,
    pub remote: Option<String>,
    pub remote_span: ParserByteSpanV0,
    pub namespace: bool,
}

impl SourceModuleRequestsV0 {
    /// The resolution for a named binding is keyed by its own local symbol,
    /// not by another import with the same spelling.
    pub fn style_imports(&self) -> impl Iterator<Item = &SourceImportDeclarationV0> {
        self.imports.imports.iter().chain(
            self.occurrences
                .iter()
                .filter(|r| r.kind == Kind::Ordinary && !r.type_only)
                .flat_map(|r| &r.bindings)
                .filter(|b| b.remote.is_some())
                .map(|b| &b.local),
        )
    }
}
use SourceModuleRequestFormV0 as Form;
use SourceModuleRequestKindV0 as Kind;

impl SourceModuleRequestV0 {
    /// The host still owns the suffix. This path can support a presence
    /// check but does not identify the requested module instance.
    pub fn resource(&self) -> Option<&str> {
        let specifier = self.specifier.as_deref()?;
        Some(&specifier[..suffix_offset(specifier)])
    }

    pub fn needs_usage_observation(&self) -> bool {
        !self.type_only
            && (self.kind != Kind::Ordinary || self.form != Form::Static || !self.named.is_empty())
    }
}

fn suffix_offset(s: &str) -> usize {
    // A leading '#' is a package import, not a fragment.
    s.char_indices()
        .find(|(i, c)| *c == '?' || (*i > 0 && *c == '#'))
        .map_or(s.len(), |(i, _)| i)
}

pub(super) fn allows_object_binding(import: &ImportDeclaration<'_>, specifier: &str) -> bool {
    import.phase.is_none()
        && import.with_clause.is_none()
        && suffix_offset(specifier) == specifier.len()
}

fn range(span: Span) -> ParserByteSpanV0 {
    ParserByteSpanV0 {
        start: span.start as usize,
        end: span.end as usize,
    }
}

fn key_name<'a>(key: &'a PropertyKey<'_>) -> Option<&'a str> {
    match key {
        PropertyKey::StaticIdentifier(id) => Some(id.name.as_str()),
        PropertyKey::StaticStringLiteral(value) => value.value.as_str(),
        _ => None,
    }
}

fn imported_name(name: &ModuleExportName<'_>) -> Option<String> {
    match name {
        ModuleExportName::IdentifierName(id) => Some(id.name.to_string()),
        ModuleExportName::IdentifierReference(id) => Some(id.name.to_string()),
        ModuleExportName::StringLiteral(lit) => lit.value.as_str().map(str::to_owned),
    }
}

enum Options<'a, 'b> {
    Static(Option<&'a WithClause<'b>>),
    Dynamic(Option<&'a Expression<'b>>),
}

impl Options<'_, '_> {
    fn read(&self, request: &mut SourceModuleRequestV0) -> Option<Kind> {
        let attrs = &mut request.attributes;
        match self {
            Self::Static(None) | Self::Dynamic(None) => return None,
            Self::Static(Some(clause)) => {
                request.attributes_byte_span = Some(range(clause.span));
                for entry in &clause.with_entries {
                    let key = match &entry.key {
                        ImportAttributeKey::Identifier(id) => Some(id.name.as_str()),
                        ImportAttributeKey::StringLiteral(lit) => lit.value.as_str(),
                    };
                    let (Some(key), Some(value)) = (key, entry.value.value.as_str()) else {
                        return Some(Kind::UnknownAttributes);
                    };
                    attrs.push((key.to_owned(), value.to_owned()));
                }
                if clause.keyword != WithClauseKeyword::With {
                    return Some(Kind::UnknownAttributes);
                }
            }
            Self::Dynamic(Some(options)) => {
                request.attributes_byte_span = Some(range(options.span()));
                let Expression::ObjectExpression(obj) = options.get_inner_expression() else {
                    return Some(Kind::DynamicOptions);
                };
                let [ObjectPropertyKind::ObjectProperty(prop)] = obj.properties.as_slice() else {
                    return Some(Kind::DynamicOptions);
                };
                if prop.shorthand || key_name(&prop.key) != Some("with") {
                    return Some(Kind::DynamicOptions);
                }
                let Expression::ObjectExpression(with) = prop.value.get_inner_expression() else {
                    return Some(Kind::DynamicOptions);
                };
                for prop in &with.properties {
                    let ObjectPropertyKind::ObjectProperty(prop) = prop else {
                        return Some(Kind::DynamicOptions);
                    };
                    let Some(key) = key_name(&prop.key) else {
                        return Some(Kind::DynamicOptions);
                    };
                    let Expression::StringLiteral(lit) = prop.value.get_inner_expression() else {
                        return Some(Kind::DynamicOptions);
                    };
                    let Some(value) = lit.value.as_str() else {
                        return Some(Kind::DynamicOptions);
                    };
                    attrs.push((key.to_owned(), value.to_owned()));
                }
            }
        }
        Some(match attrs.as_slice() {
            [(key, value)] if key == "type" => match value.as_str() {
                "css" => Kind::Stylesheet,
                "text" => Kind::Text,
                "bytes" => Kind::Bytes,
                _ => Kind::UnknownAttributes,
            },
            _ => Kind::UnknownAttributes,
        })
    }
}

pub(super) struct Collector<'a> {
    pub source: &'a str,
    pub trusted_end: usize,
    pub statement_depth: usize,
    pub occurrences: &'a mut Vec<SourceModuleRequestV0>,
    pub imports: &'a mut Vec<SourceImportDeclarationV0>,
}

impl Collector<'_> {
    fn record(
        &mut self,
        span: Span,
        specifier: Option<&str>,
        source_span: Span,
        form: Form,
        phase: Option<ImportPhase>,
        options: Options<'_, '_>,
    ) -> Option<&mut SourceModuleRequestV0> {
        if span.end as usize > self.trusted_end {
            return None;
        }
        let mut request = SourceModuleRequestV0 {
            byte_span: range(span),
            source_expression_end: source_span.end as usize,
            template_tail: None,
            specifier_byte_span: if specifier.is_some() {
                super::specifier_span(self.source, source_span)
            } else {
                range(source_span)
            },
            specifier: specifier.map(str::to_owned),
            phase: phase.map(|p| match p {
                ImportPhase::Source => "source".into(),
                ImportPhase::Defer => "defer".into(),
            }),
            type_only: false,
            attributes: vec![],
            attributes_byte_span: None,
            kind: Kind::Ordinary,
            form,
            named: vec![],
            bindings: vec![],
        };
        let attributes = options.read(&mut request);
        request.kind = if phase.is_some() {
            Kind::UnsupportedPhase
        } else if let Some(s) = specifier {
            match (&s[suffix_offset(s)..], attributes) {
                ("", kind) => kind.unwrap_or(Kind::Ordinary),
                ("?inline", None) => Kind::Inline,
                ("?url", None) => Kind::Url,
                ("?raw", None) => Kind::Raw,
                _ => Kind::UnknownQualifier,
            }
        } else {
            Kind::NonLiteral
        };
        self.occurrences.push(request);
        self.occurrences.last_mut()
    }
}

impl<'a> Visit<'a> for Collector<'_> {
    fn visit_statement(&mut self, statement: &Statement<'a>) {
        self.statement_depth += 1;
        walk::walk_statement(self, statement);
        self.statement_depth -= 1;
    }

    // Ambient declarations describe another module, not the importer.
    fn visit_ts_external_module_declaration(
        &mut self,
        _: &oxc_ast::ast::TSExternalModuleDeclaration<'a>,
    ) {
    }
    fn visit_ts_global_declaration(&mut self, _: &oxc_ast::ast::TSGlobalDeclaration<'a>) {}
    fn visit_ts_namespace_declaration(
        &mut self,
        namespace: &oxc_ast::ast::TSNamespaceDeclaration<'a>,
    ) {
        if !namespace.declare {
            walk::walk_ts_namespace_declaration(self, namespace);
        }
    }

    fn visit_import_declaration(&mut self, import: &ImportDeclaration<'a>) {
        if self.statement_depth != 1 || import.span.end as usize > self.trusted_end {
            return;
        }
        super::push_import_declarations_from_ast(self.source, import, self.imports);
        let specs = import
            .specifiers
            .as_ref()
            .map(|s| s.as_slice())
            .unwrap_or_default();
        let form = if specs.is_empty() {
            Form::SideEffect
        } else {
            Form::Static
        };
        let source = self.source;
        let Some(row) = self.record(
            import.span,
            import.source.value.as_str(),
            import.source.span,
            form,
            import.phase,
            Options::Static(import.with_clause.as_deref()),
        ) else {
            return;
        };
        let mut value = specs.is_empty();
        for spec in specs {
            let (local, remote, remote_span, namespace) = match spec {
                ImportDeclarationSpecifier::ImportSpecifier(named) => {
                    if named.import_kind == ImportOrExportKind::Type {
                        continue;
                    }
                    value = true;
                    if let Some(name) = imported_name(&named.imported) {
                        row.named.push(name.clone());
                        let span = named.imported.span();
                        let span = if matches!(named.imported, ModuleExportName::StringLiteral(_)) {
                            super::specifier_span(source, span)
                        } else {
                            range(span)
                        };
                        (&named.local, Some(name), span, false)
                    } else {
                        row.kind = Kind::NonLiteral;
                        continue;
                    }
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(ns) => {
                    (&ns.local, None, range(ns.local.span), true)
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(d) => {
                    (&d.local, None, range(d.local.span), false)
                }
            };
            value = true;
            if let Some(specifier) = row.specifier.as_deref() {
                let local_span = range(local.span);
                row.bindings.push(SourceModuleBindingV0 {
                    local: SourceImportDeclarationV0 {
                        declaration_id: super::source_declaration_id(
                            source,
                            "import",
                            local.name.as_str(),
                            local_span.start,
                            local_span.end,
                            specifier,
                        ),
                        binding: local.name.to_string(),
                        specifier: specifier.into(),
                        specifier_byte_span: row.specifier_byte_span,
                    },
                    local_span,
                    remote,
                    remote_span,
                    namespace,
                });
            }
        }
        row.type_only = !value || import.import_kind == ImportOrExportKind::Type;
        if row.type_only {
            row.named.clear();
            row.bindings.clear();
        }
    }

    // Require is an opaque module read. It may be shadowed or intercepted by
    // a host. Only suppress absence for the selected resource, never synthesize
    // an ESM binding, an exact usage or an edit from this call.
    fn visit_call_expression(&mut self, call: &oxc_ast::ast::CallExpression<'a>) {
        let callee = call.callee.get_inner_expression();
        let require = matches!(callee,Expression::Identifier(id) if id.name=="require")
            || matches!(callee,Expression::StaticMemberExpression(member) if member.property.name=="require" && matches!(member.object.get_inner_expression(),Expression::Identifier(id) if id.name=="module"));
        if require && let Some(arg) = call.arguments.first() {
            let inner = arg.as_expression().map(|a| a.get_inner_expression());
            let literal = match inner {
                Some(Expression::StringLiteral(lit)) => lit.value.as_str(),
                Some(Expression::TemplateLiteral(tpl)) if tpl.expressions.is_empty() => tpl
                    .quasis
                    .first()
                    .and_then(|q| q.value.cooked.as_ref()?.as_str()),
                _ => None,
            };
            self.record(
                call.span,
                literal,
                inner.map_or(arg.span(), GetSpan::span),
                Form::Require,
                None,
                Options::Static(None),
            );
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_ts_import_equals_declaration(
        &mut self,
        import: &oxc_ast::ast::TSImportEqualsDeclaration<'a>,
    ) {
        if let oxc_ast::ast::TSModuleReference::ExternalModuleReference(reference) =
            &import.module_reference
            && let Some(row) = self.record(
                import.span,
                reference.expression.value.as_str(),
                reference.expression.span,
                Form::Require,
                None,
                Options::Static(None),
            )
        {
            row.type_only = import.import_kind == ImportOrExportKind::Type;
        }
    }

    fn visit_import_expression(&mut self, import: &ImportExpression<'a>) {
        let inner = import.source.get_inner_expression();
        let literal = match inner {
            Expression::StringLiteral(lit) => lit.value.as_str(),
            Expression::TemplateLiteral(tpl) if tpl.expressions.is_empty() => tpl
                .quasis
                .first()
                .and_then(|q| q.value.cooked.as_ref()?.as_str()),
            _ => None,
        };
        if let Some(row) = self.record(
            import.span,
            literal,
            inner.span(),
            Form::Dynamic,
            import.phase,
            Options::Dynamic(import.options.as_ref()),
        ) {
            row.source_expression_end = import.source.span().end as usize;
            if let Expression::TemplateLiteral(tpl) = inner
                && !tpl.expressions.is_empty()
            {
                row.template_tail = tpl
                    .quasis
                    .last()
                    .and_then(|q| q.value.cooked.as_ref()?.as_str())
                    .map(str::to_owned);
            }
        }
        walk::walk_import_expression(self, import);
    }

    fn visit_export_from_declaration(&mut self, export: &ExportFromDeclaration<'a>) {
        if self.statement_depth != 1 {
            return;
        }
        let Some(row) = self.record(
            export.span,
            export.source.value.as_str(),
            export.source.span,
            Form::Reexport,
            None,
            Options::Static(export.with_clause.as_deref()),
        ) else {
            return;
        };
        row.type_only = export.export_kind == ImportOrExportKind::Type
            || (!export.specifiers.is_empty()
                && export
                    .specifiers
                    .iter()
                    .all(|s| s.export_kind == ImportOrExportKind::Type));
        if !row.type_only {
            for spec in export
                .specifiers
                .iter()
                .filter(|s| s.export_kind == ImportOrExportKind::Value)
            {
                if let Some(name) = imported_name(&spec.local) {
                    row.named.push(name);
                } else {
                    row.kind = Kind::NonLiteral;
                }
            }
        }
    }

    fn visit_export_all_declaration(&mut self, export: &ExportAllDeclaration<'a>) {
        if self.statement_depth != 1 {
            return;
        }
        if let Some(row) = self.record(
            export.span,
            export.source.value.as_str(),
            export.source.span,
            Form::ReexportAll,
            None,
            Options::Static(export.with_clause.as_deref()),
        ) {
            row.type_only = export.export_kind == ImportOrExportKind::Type;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn observe(input: &str) -> SourceModuleRequestsV0 {
        summarize_omena_bridge_source_module_requests("app.ts", input, None)
    }

    #[test]
    fn same_resource_different_requests_have_one_object_binding() {
        let src = r#"/* 😀 */ import map, { primary as p, type T } from "./app.module.css";
        import sheet from "./app.module.css" with { type: "css" };
        import sourceText from "./app.module.css" with { "type": "text" };
        import bytes from "./app.module.css" with { type: "bytes" };
        import inline from "./app.module.css?inline";
        import raw from "./app.module.css?raw";
        import url from "./app.module.css?url";
        import hash from "./app.module.css#id";
        import "./app.module.css";
        import type A from "./app.module.css";
        export {secondary as link} from "./app.module.css";
        export type * from "./app.module.css";"#;
        let observed = observe(src);
        let rows = observed.occurrences;
        assert!(observed.complete, "{rows:?}");
        assert_eq!(observed.imports.imports.len(), 1);
        assert_eq!(observed.imports.imports[0].binding, "map");
        assert_eq!(
            observed.imports,
            summarize_omena_bridge_source_import_declarations_for_path("app.ts", src)
        );
        assert_eq!(rows[0].named, ["primary"]);
        assert_eq!(rows[1].attributes, [("type".into(), "css".into())]);
        assert_eq!(
            rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
            [
                Kind::Ordinary,
                Kind::Stylesheet,
                Kind::Text,
                Kind::Bytes,
                Kind::Inline,
                Kind::Raw,
                Kind::Url,
                Kind::UnknownQualifier,
                Kind::Ordinary,
                Kind::Ordinary,
                Kind::Ordinary,
                Kind::Ordinary
            ]
        );
        assert_eq!(rows[8].form, Form::SideEffect);
        assert!(rows[9].type_only);
        assert_eq!(rows[10].named, ["secondary"]);
        assert!(rows[11].type_only);
        for row in &rows {
            assert_eq!(row.resource(), Some("./app.module.css"));
            let span = row.specifier_byte_span;
            assert_eq!(row.specifier.as_deref(), Some(&src[span.start..span.end]));
        }
    }

    #[test]
    fn dynamic_literals_keep_full_source_and_option_boundaries() {
        let source = r#"/* 😀 */ import((`./a.module.css` as const), ({with:{type:"css"}} as const));
        import(`./${which}.module.css`,{with:{type:"text"}});
        import(`./${which}.mjs`);
        declare module "third-party" { import styles from "./ambient.module.css";export {default} from "./hidden.module.css"; }
        function load(){ return import("./lazy.module.css", {with: {type: "bytes" as const}}) }"#;
        let rows = observe(source);
        assert!(rows.complete && rows.imports.imports.is_empty());
        assert_eq!(rows.occurrences.len(), 4);
        let row = &rows.occurrences[0];
        assert_eq!(row.kind, Kind::Stylesheet);
        assert_eq!(row.resource(), Some("./a.module.css"));
        assert_eq!(
            &source[row.specifier_byte_span.start..row.specifier_byte_span.end],
            "./a.module.css"
        );
        assert_eq!(
            &source[row.specifier_byte_span.end..row.source_expression_end],
            "` as const)"
        );
        assert_eq!(
            rows.occurrences[1].template_tail.as_deref(),
            Some(".module.css")
        );
        assert!(rows.occurrences[1].resource().is_none());
        assert_eq!(rows.occurrences[2].template_tail.as_deref(), Some(".mjs"));
        assert_eq!(rows.occurrences[3].kind, Kind::Bytes);
    }

    #[test]
    fn dynamic_options_are_not_evaluated_or_erased() {
        let src = r#"async function f(options: any){
            await import("./app.module.css",{"with": {"type":"css"}});
            await import("./app.module.css",{with:{...options}});
            await import("./app.module.css",{with:{["type"]:"css"}});
            await import("./app.module.css",{with:{type:"text",type:"bytes"}});
            await import("./app.module.css",{with:{type:"other"}});
            await import("./app.module.css",options);
            await import("./app.module.css");
            await import((await import("./inner.module.css")).default);
        }"#;
        let observed = observe(src);
        assert!(observed.complete);
        assert!(observed.imports.imports.is_empty());
        let rows = observed.occurrences;
        assert!(rows.iter().all(|r| r.form == Form::Dynamic));
        assert_eq!(
            rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
            [
                Kind::Stylesheet,
                Kind::DynamicOptions,
                Kind::DynamicOptions,
                Kind::UnknownAttributes,
                Kind::UnknownAttributes,
                Kind::DynamicOptions,
                Kind::Ordinary,
                Kind::NonLiteral,
                Kind::Ordinary
            ]
        );
        assert_eq!(rows[3].attributes.len(), 2);
        assert_eq!(rows[8].resource(), Some("./inner.module.css"));
    }

    #[test]
    fn phase_and_unknown_attributes_never_authorize_class_access() {
        let src = r##"import source shader from "./app.module.css";
            import defer * as late from "./app.module.css";
            import unknown from "./app.module.css" with { type: "application/x-test" };
            import styles from "#styles";"##;
        let observed = observe(src);
        let rows = observed.occurrences;
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert_eq!(rows[0].phase.as_deref(), Some("source"));
        assert_eq!(rows[1].phase.as_deref(), Some("defer"));
        assert_eq!(rows[2].kind, Kind::UnknownAttributes);
        assert_eq!(rows[3].resource(), Some("#styles"));
        assert_eq!(observed.imports.import_count, 1);
    }

    #[test]
    fn damaged_editor_buffer_cannot_invent_occurrences() {
        let observed = observe(
            "import first from './first.module.css'; import more from './bad.module.css' with { type: ",
        );
        assert!(!observed.complete);
        assert_eq!(observed.imports.import_count, 1);
        assert_eq!(observed.occurrences.len(), 1);
    }
}

#[cfg(test)]
#[test]
fn one_program_produces_verified_bindings_and_syntax_even_with_forged_resolutions() {
    let src = r#"import styles from "./app.module.css";
        import sheet from "./app.module.css" with { type:"css" };
        import inline from "./app.module.css?inline";
        const ok = styles.a; const wrong = sheet.b; const other = inline.c;
        export async function load(){return import("./more.module.css");}"#;
    PARSE_COUNT.with(|n| n.set(0));
    let analysis =
        crate::analyze_omena_bridge_source_with_resolver("app.ts", src, None, |requests| {
            let mut resolutions =
                vec![requests.imports.imports[0].style_resolution("/app.module.css")];
            for name in ["sheet", "inline"] {
                let Some(start) = src.find(name) else {
                    continue;
                };
                resolutions.push(SourceStyleImportResolutionV0 {
                    declaration_id: source_declaration_id(
                        src,
                        "import",
                        name,
                        start,
                        start + name.len(),
                        if name == "inline" {
                            "./app.module.css?inline"
                        } else {
                            "./app.module.css"
                        },
                    ),
                    style_uri: "/app.module.css".into(),
                });
            }
            resolutions
        });
    assert_eq!(PARSE_COUNT.with(|n| n.get()), 1);
    assert_eq!(
        analysis.module_specifiers,
        [
            "./app.module.css",
            "./app.module.css?inline",
            "./more.module.css"
        ]
    );
    let index = analysis.syntax.source_syntax_index;
    assert_eq!(index.imported_style_bindings.len(), 1);
    assert_eq!(index.selector_references.len(), 1);
    let span = index.selector_references[0].byte_span;
    assert_eq!(&src[span.start..span.end], "a");
    assert_eq!(
        index.selector_references[0].target_style_uri.as_deref(),
        Some("/app.module.css")
    );
    PARSE_COUNT.with(|n| n.set(0));
    let fact = crate::summarize_omena_bridge_source_binding_index_for_source_language(
        "app.ts",
        src,
        None,
        vec![analysis.requests.imports.imports[0].style_resolution("/app.module.css")],
    );
    assert_eq!(PARSE_COUNT.with(|n| n.get()), 1);
    assert_eq!(fact.style_import_bindings.len(), 1);
}
