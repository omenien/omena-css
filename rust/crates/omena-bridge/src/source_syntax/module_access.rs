//! Only the symbol that introduced a binding owns its reads. These facts
//! describe JS syntax. The CSS interface decides whether a named export is a
//! class, an ICSS value, missing or ambiguous.
use super::*;
use crate::source_imports::{SourceModuleBindingV0, SourceModuleRequestKindV0};
use oxc_ast::AstKind;
use oxc_semantic::Semantic;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceModuleNamespaceV0 {
    Named,
    Class,
    Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceModuleAccessV0 {
    pub declaration_id: String,
    pub target_style_uri: String,
    pub binding: String,
    pub local_span: ParserByteSpanV0,
    pub namespace: SourceModuleNamespaceV0,
    pub name: Option<String>,
    pub key_span: ParserByteSpanV0,
    #[serde(default, skip_serializing_if = "SourceKeySyntaxV0::direct")]
    pub syntax: SourceKeySyntaxV0,
    /// A named import is a reference even if it has no runtime reads.
    pub reads: Vec<ParserByteSpanV0>,
}

pub(super) fn resolved_bindings<'a>(
    requests: &'a SourceModuleRequestsV0,
    resolutions: &'a [SourceStyleImportResolutionV0],
) -> Vec<(&'a SourceModuleBindingV0, &'a str)> {
    if resolutions.is_empty() {
        return vec![];
    }
    let mut paths = BTreeMap::<&str, BTreeSet<&str>>::new();
    for r in resolutions {
        paths
            .entry(&r.declaration_id)
            .or_default()
            .insert(&r.style_uri);
    }
    requests
        .occurrences
        .iter()
        .filter(|r| r.kind == SourceModuleRequestKindV0::Ordinary && !r.type_only)
        .flat_map(|r| &r.bindings)
        .filter_map(|b| {
            let uris = paths.get(b.local.declaration_id.as_str())?;
            (uris.len() == 1).then_some((b, *uris.first()?))
        })
        .collect()
}

use SourceModuleNamespaceV0 as Namespace;
fn namespace(key: &str) -> Option<Namespace> {
    match key {
        "default" | "classExports" => Some(Namespace::Class),
        "valueExports" => Some(Namespace::Value),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKeySyntaxV0 {
    #[default]
    Direct,
    Shorthand,
    ImportShorthand,
    Computed,
    /// Only the token bytes inside a string, template, or attribute.
    StringContent,
    /// Inferred value at an expression, without an editable key at its range.
    Observed,
    /// A finite observation constrains usage. Replacing the expression
    /// would also change its other possible values or evaluation effects.
    FlowKey,
    /// The target must remain a named ESM export after a rename.
    NamedComputed,
}

impl SourceKeySyntaxV0 {
    pub fn direct(&self) -> bool {
        *self == Self::Direct
    }
    pub fn candidate_kind(self) -> &'static str {
        match self {
            Self::Direct => "sourceSelectorReference",
            Self::ImportShorthand => "sourceModuleImportShorthand",
            Self::Shorthand => "sourceModuleShorthand",
            Self::Computed => "sourceModuleComputedKey",
            Self::StringContent => "sourceSelectorStringContent",
            Self::Observed => "sourceSelectorObservation",
            Self::FlowKey => "sourceModuleFlowKey",
            Self::NamedComputed => "sourceModuleNamedComputedKey",
        }
    }
}

impl SourceSyntaxIndexV0 {
    /// Direct property facts are retained for V0 syntax-only readers. Their
    /// semantic owner is the module binding when that projection is present.
    pub fn module_key(
        &self,
        span: ParserByteSpanV0,
        uri: Option<&str>,
    ) -> Option<&SourceModuleAccessV0> {
        self.module_accesses
            .iter()
            .find(|a| a.key_span == span && Some(a.target_style_uri.as_str()) == uri)
    }

    /// Retain the binding's syntax for declarations and local aliases.
    /// Other sites carry their own lexical evidence from the syntax producer.
    pub fn reference_kind(&self, reference: &SourceSelectorReferenceFactV0) -> &'static str {
        if reference.match_kind == SourceSelectorReferenceMatchKindV0::Prefix {
            return "sourceSelectorPrefixReference";
        }
        if reference.surface == SourceSelectorReferenceSurfaceV0::OmenaTsgoTypeFactProjection {
            return SourceKeySyntaxV0::Observed.candidate_kind();
        }
        let projected =
            self.module_reference_kind(reference.byte_span, reference.target_style_uri.as_deref());
        if projected == SourceKeySyntaxV0::Direct.candidate_kind() {
            reference.syntax.candidate_kind()
        } else {
            projected
        }
    }

    pub fn module_reference_kind(&self, span: ParserByteSpanV0, uri: Option<&str>) -> &'static str {
        if let Some(access) = self.module_key(span, uri) {
            return access.syntax.candidate_kind();
        }
        if self.module_accesses.iter().any(|a| {
            Some(a.target_style_uri.as_str()) == uri
                && a.reads.contains(&span)
                && (a.key_span != a.local_span || a.syntax == SourceKeySyntaxV0::ImportShorthand)
        }) {
            return "sourceModuleAliasReference";
        }
        "sourceSelectorReference"
    }
}

struct Key {
    name: Option<String>,
    span: ParserByteSpanV0,
    syntax: SourceKeySyntaxV0,
}

fn direct(name: Option<String>, span: Span) -> Key {
    Key {
        name,
        span: parser_byte_span(span),
        syntax: SourceKeySyntaxV0::Direct,
    }
}

fn literal_key(value: Option<&str>, span: Span) -> Key {
    let mut key = direct(value.map(str::to_owned), span);
    if key.span.end >= key.span.start + 2 {
        key.syntax = SourceKeySyntaxV0::StringContent;
        key.span.start += 1;
        key.span.end -= 1;
    }
    key
}

// Follow immutable lexical bindings only. A reference in a shadowing scope
// has its own SymbolId. A cycle, mutation or a non-literal remains dynamic.
fn computed_key<'a>(semantic: &Semantic<'a>, expression: &Expression<'a>) -> Key {
    let mut value = expression.get_inner_expression();
    let mut seen = BTreeSet::new();
    let mut key = loop {
        match value {
            Expression::StringLiteral(s) => break literal_key(s.value.as_str(), s.span),
            Expression::TemplateLiteral(t) if t.expressions.is_empty() => {
                break literal_key(
                    t.quasis.first().and_then(|q| q.value.cooked?.as_str()),
                    t.span,
                );
            }
            Expression::Identifier(id) => {
                let Some(symbol) = reference_symbol_id(semantic.scoping(), id) else {
                    break direct(None, id.span);
                };
                if !seen.insert(symbol)
                    || !semantic.scoping().symbol_flags(symbol).is_const_variable()
                    || semantic.scoping().symbol_is_mutated(symbol)
                {
                    break direct(None, id.span);
                }
                let AstKind::VariableDeclarator(decl) = semantic.symbol_declaration(symbol).kind()
                else {
                    break direct(None, id.span);
                };
                if !matches!(decl.id, BindingPattern::BindingIdentifier(_))
                    || decl.span.end > id.span.start
                {
                    break direct(None, id.span);
                }
                let Some(init) = decl.init.as_ref() else {
                    break direct(None, id.span);
                };
                value = init.get_inner_expression();
            }
            _ => break direct(None, value.span()),
        }
    };
    // The use owns this index. A constant may also be used elsewhere.
    if !seen.is_empty() {
        key.span = parser_byte_span(expression.get_inner_expression().span());
        key.syntax = SourceKeySyntaxV0::Computed;
    }
    key
}

fn pattern_key<'a>(semantic: &Semantic<'a>, prop: &oxc_ast::ast::BindingProperty<'a>) -> Key {
    use oxc_ast::ast::PropertyKey;
    let mut key = match &prop.key {
        PropertyKey::StaticIdentifier(id) => direct(Some(id.name.to_string()), id.span),
        PropertyKey::StaticStringLiteral(s) => literal_key(s.value.as_str(), s.span),
        key => key
            .as_expression()
            .map_or_else(|| direct(None, key.span()), |v| computed_key(semantic, v)),
    };
    if prop.shorthand {
        key.syntax = SourceKeySyntaxV0::Shorthand
    }
    key
}

struct Projection<'s, 'a, 'b> {
    semantic: &'s Semantic<'a>,
    program: &'s Program<'a>,
    remaining_queries: &'s mut usize,
    binding: &'b SourceModuleBindingV0,
    uri: &'b str,
    end: usize,
    work: Vec<(SymbolId, Option<Namespace>)>,
    out: &'s mut Vec<SourceModuleAccessV0>,
    bound_utilities: &'s BTreeSet<SymbolId>,
}

impl<'a> Projection<'_, 'a, '_> {
    fn record(&mut self, namespace: Namespace, key: Key, reads: Vec<ParserByteSpanV0>) {
        if key.span.end > self.end {
            return;
        }
        self.out.push(SourceModuleAccessV0 {
            declaration_id: self.binding.local.declaration_id.clone(),
            target_style_uri: self.uri.into(),
            binding: self.binding.local.binding.clone(),
            local_span: self.binding.local_span,
            namespace,
            name: key.name,
            key_span: key.span,
            // Quoting a namespace access cannot make a missing named
            // export available. The binding policy still requires a JS name.
            syntax: match (namespace, key.syntax) {
                (Namespace::Named, SourceKeySyntaxV0::StringContent) => SourceKeySyntaxV0::Direct,
                (Namespace::Named, SourceKeySyntaxV0::Computed) => SourceKeySyntaxV0::NamedComputed,
                (_, syntax) => syntax,
            },
            reads,
        })
    }

    fn unknown(&mut self, table: Option<Namespace>, span: Span) {
        self.record(
            table.unwrap_or(Namespace::Named),
            direct(None, span),
            vec![parser_byte_span(span)],
        )
    }

    fn destructure(
        &mut self,
        table: Option<Namespace>,
        pattern: &BindingPattern<'a>,
        exported: bool,
    ) {
        match pattern {
            BindingPattern::BindingIdentifier(id) => {
                // This symbol carries a table out of the document. A leaf
                // property destructured from it is only one key, not a table.
                if exported {
                    self.unknown(table, id.span)
                }
                if let Some(symbol) = binding_identifier_symbol_id(id)
                    && self
                        .semantic
                        .scoping()
                        .symbol_flags(symbol)
                        .is_const_variable()
                    && !self.semantic.scoping().symbol_is_mutated(symbol)
                {
                    self.work.push((symbol, table));
                } else {
                    self.unknown(table, id.span)
                }
            }
            BindingPattern::ObjectPattern(obj) => {
                for prop in &obj.properties {
                    let key = pattern_key(self.semantic, prop);
                    if table.is_none()
                        && let Some(space) = key.name.as_deref().and_then(namespace)
                    {
                        self.destructure(Some(space), &prop.value, exported);
                        continue;
                    }
                    // Destructuring itself reads the property. Local names
                    // remain navigable without becoming CSS rename targets.
                    let mut reads = vec![key.span];
                    if let BindingPattern::BindingIdentifier(id) = &prop.value
                        && let Some(symbol) = binding_identifier_symbol_id(id)
                    {
                        reads.extend(symbol_reads(self.semantic, symbol, self.end));
                    }
                    self.record(table.unwrap_or(Namespace::Named), key, reads);
                }
                if let Some(rest) = &obj.rest {
                    self.unknown(table, rest.span)
                }
            }
            _ => self.unknown(table, pattern.span()),
        }
    }

    fn follow(&mut self, mut table: Option<Namespace>, r: &oxc_semantic::Reference) {
        let semantic = self.semantic;
        let mut receiver = semantic.reference_span(r);
        for parent in semantic.nodes().ancestor_kinds(r.node_id()) {
            let field=match parent{
                AstKind::ParenthesizedExpression(_) | AstKind::TSAsExpression(_)
                | AstKind::TSTypeAssertion(_) | AstKind::TSNonNullExpression(_)
                | AstKind::TSSatisfiesExpression(_) | AstKind::TSInstantiationExpression(_)
                | AstKind::ChainExpression(_)=>None,
                AstKind::StaticMemberExpression(m) if m.object.span()==receiver=>
                    Some(direct(Some(m.property.name.to_string()),m.property.span)),
                AstKind::ComputedMemberExpression(m) if m.object.span()==receiver=>{
                    let key=computed_key(semantic,&m.expression);
                    // Resolve only an already selected class table. On a
                    // namespace, the key could itself be a table selector.
                    if key.name.is_none() && table==Some(Namespace::Class)
                        && let Expression::Identifier(id)=m.expression.get_inner_expression()
                        && *self.remaining_queries>0
                    {
                        *self.remaining_queries-=1;
                        if let Some(values)=crate::source_cfg::read_class_keys(self.program,semantic.scoping(),id) {
                            for name in values {
                                let span=parser_byte_span(id.span);
                                self.record(Namespace::Class,Key{name:Some(name),span,syntax:SourceKeySyntaxV0::FlowKey},vec![span]);
                            }
                            return;
                        }
                    }
                    Some(key)
                },
                AstKind::VariableDeclarator(d) if d.init.as_ref().is_some_and(|v|v.span()==receiver)=>{
                    // A re-export exposes the table to readers outside this
                    // document, even when there are also local reads.
                    let exported=semantic.nodes().ancestor_kinds(d.node_id.get()).take(2).any(|p|matches!(p,AstKind::ExportDeclaration(_)));
                    self.destructure(table,&d.id,exported);
                    return
                }
                AstKind::CallExpression(call) if semantic.nodes().ancestor_kinds(call.node_id.get()).next().is_some_and(|p|
                    matches!(p,AstKind::VariableDeclarator(d) if binding_pattern_identifier(&d.id)
                        .and_then(binding_identifier_symbol_id).is_some_and(|id|self.bound_utilities.contains(&id))))=>{
                    // The classnames/bind collector owns the argument list.
                    return
                }
                _=>break,
            };
            if let Some(key) = field {
                if table.is_none()
                    && let Some(space) = key.name.as_deref().and_then(namespace)
                {
                    table = Some(space)
                } else {
                    let span = key.span;
                    self.record(table.unwrap_or(Namespace::Named), key, vec![span]);
                    return;
                }
            }
            receiver = parent.span();
        }
        self.unknown(table, receiver)
    }

    fn walk(&mut self) {
        let mut visited = BTreeSet::new();
        while let Some((symbol, table)) = self.work.pop() {
            if !visited.insert(symbol) {
                continue;
            }
            let semantic = self.semantic;
            for r in semantic.symbol_references(symbol) {
                if r.is_value()
                    && r.is_read()
                    && semantic.reference_span(r).end as usize <= self.end
                {
                    self.follow(table, r)
                }
            }
        }
    }
}

fn symbol_reads(
    semantic: &Semantic<'_>,
    id: SymbolId,
    end: usize,
) -> impl Iterator<Item = ParserByteSpanV0> {
    semantic.symbol_references(id).filter_map(move |r| {
        let span = semantic.reference_span(r);
        (r.is_value() && r.is_read() && span.end as usize <= end).then(|| parser_byte_span(span))
    })
}

pub(super) fn collect<'a>(
    semantic: &Semantic<'a>,
    program: &Program<'a>,
    bindings: Vec<(&SourceModuleBindingV0, &str)>,
    end: usize,
    bound_utilities: &BTreeSet<SymbolId>,
) -> Vec<SourceModuleAccessV0> {
    if bindings.is_empty() {
        return vec![];
    }
    let symbols = import_local_symbol_ids_by_name(program);
    let mut accesses = Vec::new();
    let mut remaining_queries = 32;
    for (binding, uri) in bindings {
        let Some(&id) = symbols.get(&binding.local.binding) else {
            continue;
        };
        if parser_byte_span(semantic.scoping().symbol_span(id)) != binding.local_span {
            continue;
        }
        let imported = match binding.remote.as_deref() {
            Some(name) => namespace(name),
            None if !binding.namespace => Some(Namespace::Class),
            None => None,
        };
        let mut projection = Projection {
            semantic,
            program,
            remaining_queries: &mut remaining_queries,
            binding,
            uri,
            end,
            work: vec![],
            out: &mut accesses,
            bound_utilities,
        };
        if !binding.namespace && imported.is_none() {
            projection.record(
                Namespace::Named,
                Key {
                    name: binding.remote.clone(),
                    span: binding.remote_span,
                    syntax: if binding.remote_span == binding.local_span {
                        SourceKeySyntaxV0::ImportShorthand
                    } else {
                        SourceKeySyntaxV0::Direct
                    },
                },
                symbol_reads(semantic, id, end).collect(),
            )
        } else {
            projection.work.push((id, imported));
            projection.walk()
        }
    }
    accesses.sort_by_key(|a| a.key_span);
    accesses
}

/// Read-only, non-escaping ESM expressions for which every imported symbol
/// can be checked against the actual public binding. No calls, dynamic keys,
/// assignments to imports, module forwarding or hidden execution scopes.
fn isolated_reader(program: &Program<'_>) -> bool {
    use oxc_ast::ast::{
        AssignmentOperator, AssignmentTarget, VariableDeclaration, VariableDeclarationKind,
    };
    fn read(expression: &Expression<'_>) -> bool {
        let mut current = expression;
        for _ in 0..=2 {
            current = match current {
                Expression::Identifier(_) => return true,
                Expression::StaticMemberExpression(m) => &m.object,
                Expression::ComputedMemberExpression(m)
                    if matches!(m.expression, Expression::StringLiteral(_)) =>
                {
                    &m.object
                }
                _ => return false,
            };
        }
        false
    }
    fn constants(decl: &VariableDeclaration<'_>) -> bool {
        decl.kind == VariableDeclarationKind::Const
            && !decl.declare
            && decl.declarations.iter().all(|decl| {
                matches!(decl.id, BindingPattern::BindingIdentifier(_))
                    && decl.init.as_ref().is_some_and(read)
            })
    }
    program.body.iter().all(|statement| match statement {
        Statement::ImportDeclaration(_) | Statement::EmptyStatement(_) => true,
        Statement::ExpressionStatement(s)=>match &s.expression {
            Expression::AssignmentExpression(a) if a.operator==AssignmentOperator::Assign=>{
                matches!(&a.left,AssignmentTarget::StaticMemberExpression(left)
                    if left.property.name=="className" && matches!(left.object,Expression::Identifier(_))) && read(&a.right)
            }
            expr=>read(expr),
        },
        Statement::VariableDeclaration(decl)=>constants(decl),
        Statement::ExportDeclaration(export)=>matches!(&export.declaration,
            Declaration::VariableDeclaration(decl) if constants(decl)),
        _=>false,
    })
}

/// A destructive consumer may only derive coverage from owner-supplied bytes.
/// It still has to prove the resolution and the closed corpus independently.
/// This deliberately reuses the semantic symbol and member-path collector
/// without giving a serialized syntax index any proof authority.
pub fn observe_isolated_module_reads(
    source_path: &str,
    text: &str,
    specifier: &str,
    module: &str,
) -> Result<Vec<SourceModuleAccessV0>, &'static str> {
    use crate::source_imports::SourceModuleRequestFormV0 as Form;
    with_source_program(
        text,
        source_type_for_language(source_path, None),
        |program, end, complete| {
            let Some(program) =
                program.filter(|program| complete && end == text.len() && isolated_reader(program))
            else {
                return Err("unverifiedConsumer");
            };
            let requests = requests_from_program(text, Some(program), end, complete, true);
            if requests.occurrences.is_empty() {
                return Err("unverifiedConsumer");
            }
            let mut bindings = Vec::new();
            for request in &requests.occurrences {
                if request.kind != SourceModuleRequestKindV0::Ordinary
                    || request.form != Form::Static
                    || request.type_only
                    || request.phase.is_some()
                    || request.attributes_byte_span.is_some()
                    || request.specifier.as_deref() != Some(specifier)
                    || request.bindings.is_empty()
                {
                    return Err("unverifiedRequest");
                }
                bindings.extend(request.bindings.iter().map(|b| (b, module)));
            }
            let checked = SemanticBuilder::new()
                .with_build_nodes(true)
                .with_check_syntax_error(true)
                .build(program);
            if !checked.diagnostics.is_empty() {
                return Err("unverifiedConsumer");
            }
            let semantic = checked.semantic;
            // A host may substitute a free value after the source was read.
            // Only an unbound receiver of a direct .className write is a sink.
            let scoping = semantic.scoping();
            for id in scoping.root_unresolved_references_ids().flatten() {
                let reference = scoping.get_reference(id);
                let mut parents = semantic.nodes().ancestor_kinds(reference.node_id());
                let Some(AstKind::StaticMemberExpression(member)) = parents.next() else {
                    return Err("unverifiedConsumer");
                };
                if member.property.name != "className"
                    || !matches!(parents.next(), Some(AstKind::AssignmentExpression(a)) if a.left.span()==member.span)
                {
                    return Err("unverifiedConsumer");
                }
            }
            let symbols = import_local_symbol_ids_by_name(program);
            let mut expected = 0usize;
            for (b, _) in &bindings {
                let id = *symbols.get(&b.local.binding).ok_or("incompleteBindings")?;
                if parser_byte_span(semantic.scoping().symbol_span(id)) != b.local_span {
                    return Err("unverifiedBinding");
                }
                for reference in semantic.symbol_references(id) {
                    if !reference.is_value()
                        || !reference.is_read()
                        || reference.is_write()
                        || semantic.reference_span(reference).end as usize > end
                    {
                        return Err("unverifiedBinding");
                    }
                    expected += 1;
                }
            }
            let accesses = collect(&semantic, program, bindings, end, &BTreeSet::new());
            if accesses.iter().map(|a| a.reads.len()).sum::<usize>() != expected {
                return Err("incompleteBindings");
            }
            Ok(accesses)
        },
    )
}
