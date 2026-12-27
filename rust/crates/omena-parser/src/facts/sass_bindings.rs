//! Bind Sass reads by declaration occurrence in the source CST. A name alone
//! cannot distinguish two sibling rules or two evaluations of a loop header.
use super::{ParsedSassSymbolFact as Symbol, ParsedSassSymbolFactKind as Kind, StyleFactSink};
use cstree::text::{TextRange, TextSize};
use omena_syntax::SyntaxKind as K;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SassSymbolKeyV0 {
    pub symbol_kind: &'static str,
    pub namespace: Option<String>,
    pub name: String,
}

pub fn fold_sass_symbol_name(name: &str) -> String {
    name.replace('_', "-")
}

pub fn sass_symbol_key(
    symbol_kind: &'static str,
    namespace: Option<String>,
    name: String,
) -> SassSymbolKeyV0 {
    SassSymbolKeyV0 {
        symbol_kind,
        namespace,
        name: fold_sass_symbol_name(&name),
    }
}

#[derive(Debug, Clone, Copy)]
struct Scope {
    parent: Option<usize>,
    range: TextRange,
    deferred: bool,
    flow: bool,
}

#[derive(Debug, Clone, Copy)]
struct Declaration {
    order: usize,
    scope: usize,
    visible_from: TextSize,
    parameter: bool,
}

/// Source orders refer to the same document's `facts().sass_symbols`. Never
/// transfer them between parses. Empty (non-Sass) documents keep no index.
#[derive(Debug, Default)]
pub struct SassLexicalBindingsV0 {
    scopes: Vec<Scope>,
    // @import expands at its lexical insertion site. Keep the CST statement
    // and containing block so comma peers share one visibility interval.
    imports: BTreeMap<TextSize, (TextSize, TextSize)>,
    declarations: Vec<Declaration>,
    targets: Vec<Option<usize>>,
    // Assignments in a flow scope may write a visible outer binding.
    // Keep the first binding occurrence distinct from the latest write.
    origins: BTreeMap<usize, usize>,
    deferred_reads: std::collections::BTreeSet<usize>,
    keyword_labels: std::collections::BTreeSet<String>,
}

impl SassLexicalBindingsV0 {
    pub fn declaration_for_read(&self, order: usize) -> Option<usize> {
        self.targets.get(order).copied().flatten()
    }

    /// Same spelling does not establish declaration-before-read for a closure.
    pub fn possible_capture_for_read(&self, order: usize) -> bool {
        self.deferred_reads.contains(&order)
    }

    pub fn binding_origin(&self, order: usize) -> Option<usize> {
        self.origins.get(&order).copied()
    }

    pub fn is_module_declaration(&self, order: usize) -> bool {
        self.declarations
            .binary_search_by_key(&order, |d| d.order)
            .is_ok_and(|i| self.declarations[i].scope == 0)
    }

    /// Keyword labels are caller-owned, not lexical variable reads.
    pub fn keyword_labels(&self) -> &std::collections::BTreeSet<String> {
        &self.keyword_labels
    }

    pub fn is_parameter(&self, order: usize) -> bool {
        self.declarations
            .binary_search_by_key(&order, |d| d.order)
            .is_ok_and(|i| self.declarations[i].parameter)
    }

    pub fn import_visibility(
        &self,
        edge: &super::ParsedSassModuleEdgeFact,
    ) -> Option<crate::ParserByteSpanV0> {
        if edge.kind != super::ParsedSassModuleEdgeFactKind::Import {
            return None;
        }
        let (_, &(after, limit)) = self.imports.range(..=edge.range.start()).next_back()?;
        (edge.range.end() <= after).then_some(crate::ParserByteSpanV0 {
            start: usize::from(after),
            end: usize::from(limit),
        })
    }

    pub fn visible_declarations(&self, offset: usize) -> impl Iterator<Item = usize> + '_ {
        self.declarations
            .iter()
            .filter(move |d| {
                let scope = self.scopes[d.scope];
                let end = usize::from(scope.range.end());
                (offset <= end || scope.parent.is_none()) && usize::from(d.visible_from) <= offset
            })
            .map(|d| d.order)
    }

    pub(super) fn from_sink(
        sink: &StyleFactSink<'_>,
        symbols: &[Symbol],
        keyword_labels: std::collections::BTreeSet<String>,
    ) -> Self {
        if symbols.is_empty() && !sink.nodes.iter().any(|n| n.kind == K::ImportRule) {
            return Self {
                keyword_labels,
                ..Self::default()
            };
        }
        let nodes = &sink.nodes;
        let mut result = Self {
            targets: vec![None; symbols.len()],
            keyword_labels,
            ..Self::default()
        };
        let mut scope_at = Vec::with_capacity(nodes.len());
        for n in nodes {
            let parent = n.parent.map(|i| scope_at[i]);
            let deferred = matches!(n.kind, K::ScssMixinDeclaration | K::ScssFunctionDeclaration);
            // Callable parameters and its body share a lexical scope. The
            // declaration list is a CST boundary, not a nested block.
            let callable_body = matches!(n.kind, K::RuleList | K::DeclarationList)
                && n.parent.is_some_and(|p| {
                    matches!(
                        nodes[p].kind,
                        K::ScssMixinDeclaration | K::ScssFunctionDeclaration | K::ScssIncludeRule
                    )
                });
            let id = if parent.is_none()
                || deferred
                || (!callable_body
                    && matches!(
                        n.kind,
                        K::DeclarationList | K::RuleList | K::ScssIncludeRule
                    )) {
                let id = result.scopes.len();
                result.scopes.push(Scope {
                    parent,
                    range: n.range,
                    deferred,
                    flow: n.parent.is_some_and(|id| {
                        matches!(
                            nodes[id].kind,
                            K::ScssControlIf
                                | K::ScssControlElse
                                | K::ScssControlEach
                                | K::ScssControlFor
                                | K::ScssControlWhile
                        )
                    }),
                });
                id
            } else {
                parent.unwrap_or(0)
            };
            if n.kind == K::ImportRule {
                result.imports.insert(
                    n.range.start(),
                    (n.range.end(), result.scopes[id].range.end()),
                );
            }
            scope_at.push(id);
        }

        // The event stream is in source order. Associate each occurrence
        // with its innermost real CST node, including interpolated values.
        let mut ancestors = Vec::<usize>::new();
        let mut cursor = 0;
        let mut reads = Vec::new();
        let mut by_scope = BTreeMap::<(usize, SassSymbolKeyV0), Vec<Declaration>>::new();
        for (order, symbol) in symbols.iter().enumerate() {
            let start = symbol.range.start();
            while let Some(n) = nodes.get(cursor).filter(|n| n.range.start() <= start) {
                while ancestors.last().is_some_and(|i| Some(*i) != n.parent) {
                    ancestors.pop();
                }
                ancestors.push(n.index);
                cursor += 1;
            }
            while ancestors
                .last()
                .is_some_and(|i| nodes[*i].range.end() <= start)
            {
                ancestors.pop();
            }
            let Some(&index) = ancestors.last() else {
                continue;
            };
            // Names in show/hide and configuration keys are not local
            // declarations. A config value can still read an outer variable.
            if ancestors
                .iter()
                .any(|i| nodes[*i].kind == K::ScssForwardRule)
                && !ancestors
                    .iter()
                    .any(|i| nodes[*i].kind == K::ScssModuleConfig)
                || symbol.kind == Kind::VariableDeclaration
                    && ancestors.iter().any(|i| {
                        matches!(
                            nodes[*i].kind,
                            K::ScssModuleConfig | K::BogusScssModuleConfig
                        )
                    })
            {
                continue;
            }
            let scope = scope_at[index];
            let key = sass_symbol_key(
                symbol.symbol_kind,
                symbol.namespace.clone(),
                symbol.name.clone(),
            );
            let mut decl = Declaration {
                order,
                scope,
                visible_from: symbol.range.end(),
                parameter: false,
            };
            let mut assignment = false;
            let mut global = false;
            match symbol.kind {
                Kind::VariableReference | Kind::FunctionCall | Kind::MixinInclude => {
                    if symbol.namespace.is_none() {
                        reads.push((order, scope, key, start));
                    }
                    continue;
                }
                Kind::MixinDeclaration | Kind::FunctionDeclaration => {
                    // The callable name belongs to its enclosing block. Its
                    // parameters belong to the callable, never the caller.
                    if result.scopes[scope].deferred {
                        decl.scope = result.scopes[scope].parent.unwrap_or(scope);
                    }
                }
                Kind::VariableDeclaration => {
                    let owner = nodes[index];
                    match owner.kind {
                        K::ScssVariableDeclaration => {
                            decl.visible_from = owner.range.end();
                            // A !global write may reassign a prior binding, but
                            // cannot introduce a new one in current Sass.
                            assignment = true;
                            global = nodes[index + 1..]
                                .iter()
                                .take_while(|n| n.range.start() < owner.range.end())
                                .any(|n| {
                                    n.parent == Some(index)
                                        && n.kind == K::ScssVariableFlag
                                        && sink.node_tokens(n).iter().any(|t| t.text == "global")
                                });
                        }
                        K::ScssControlEach | K::ScssControlFor => {
                            // Iterable and bounds are evaluated in the outer scope.
                            let Some(body) = nodes[index + 1..]
                                .iter()
                                .take_while(|n| n.range.start() < owner.range.end())
                                .find(|n| matches!(n.kind, K::DeclarationList | K::RuleList))
                            else {
                                continue;
                            };
                            decl.scope = scope_at[body.index];
                            decl.visible_from = body.range.start();
                        }
                        K::ScssMixinDeclaration
                        | K::ScssFunctionDeclaration
                        | K::ScssIncludeRule => {
                            decl.parameter = true;
                            let mut depth = 0usize;
                            decl.visible_from = sink
                                .node_tokens(&owner)
                                .iter()
                                .skip_while(|t| t.range.start() < symbol.range.end())
                                .find_map(|t| match t.kind {
                                    K::LeftParen | K::LeftBracket => {
                                        depth += 1;
                                        None
                                    }
                                    K::RightParen | K::Comma if depth == 0 => Some(t.range.end()),
                                    K::RightParen | K::RightBracket => {
                                        depth = depth.saturating_sub(1);
                                        None
                                    }
                                    _ => None,
                                })
                                .unwrap_or(owner.range.end());
                        }
                        _ => {}
                    }
                }
            }
            let mut origin = order;
            if assignment {
                let mut lookup = (if global { 0 } else { decl.scope }, key.clone());
                loop {
                    if let Some(d) = by_scope.get(&lookup).and_then(|g| g.last())
                        && d.visible_from <= start
                    {
                        origin = result.origins[&d.order];
                        break;
                    }
                    // A flow assignment can find its first enclosing non-flow
                    // block's own variable but cannot cross that lexical boundary.
                    if !result.scopes[lookup.0].flow || global {
                        break;
                    }
                    let Some(parent) = result.scopes[lookup.0].parent else {
                        break;
                    };
                    lookup.0 = parent;
                }
                if global {
                    // The write is not a lexical declaration in this block.
                    if origin != order {
                        result.origins.insert(order, origin);
                    }
                    continue;
                }
            }
            result.origins.insert(order, origin);
            result.declarations.push(decl);
            by_scope.entry((decl.scope, key)).or_default().push(decl);
        }
        for (order, id, key, start) in reads {
            let mut scope = Some(id);
            let mut captured = false;
            let mut lookup = (id, key);
            while let Some(i) = scope {
                let current = result.scopes[i];
                lookup.0 = i;
                if let Some(group) = by_scope.get(&lookup) {
                    let prior = group.partition_point(|d| d.visible_from <= start);
                    // Evaluation of a callable body can happen after its
                    // definition. A later enclosing binding is a possible
                    // capture, never permission to evaluate an initializer.
                    if prior == 0 && captured {
                        result.deferred_reads.insert(order);
                        break;
                    }
                    let decl = prior.checked_sub(1).and_then(|j| group.get(j));
                    if let Some(d) = decl {
                        result.targets[order] = Some(d.order);
                        break;
                    }
                }
                captured |= current.deferred;
                scope = current.parent;
            }
        }
        result
    }
}
