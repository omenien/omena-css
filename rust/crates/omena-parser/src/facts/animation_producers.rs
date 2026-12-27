//! File-local @keyframes producers. Use lexical occurrences to instantiate
//! reachable mixin bodies. This is intentionally a bounded proof of presence,
//! not a Sass evaluator. Unresolved values retain the known name fragments.
use super::{
    ParsedAnimationFactKind as Animation, ParsedSassSymbolFactKind as Symbol, ParsedStyleFacts,
    SassLexicalBindingsV0, StyleFactNodeEvent as Node, StyleFactSink,
};
use super::{
    fold_sass_symbol_name,
    sass::{matching_right_paren_index, split_sass_parameter_ranges},
};
use crate::Token;
use cstree::text::{TextRange, TextSize};
use omena_syntax::{StyleDialect, SyntaxKind as K, ident::decode_css_identifier_escapes};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyframeDefinitionV0 {
    Defined(TextRange),
    Possible {
        range: TextRange,
        reason: &'static str,
    },
    Absent,
}

#[derive(Default, Debug)]
pub(crate) struct Producers {
    exact: BTreeMap<String, TextRange>,
    partial: Vec<Partial>,
}
#[derive(Debug)]
struct Partial {
    prefix: String,
    suffix: String,
    complete_name: bool,
    range: TextRange,
    reason: &'static str,
}

impl Producers {
    pub(crate) fn lookup(&self, name: &str) -> KeyframeDefinitionV0 {
        if let Some(range) = self.exact.get(name) {
            return KeyframeDefinitionV0::Defined(*range);
        }
        for p in &self.partial {
            let matches = if p.complete_name {
                name == p.prefix
            } else {
                name.strip_prefix(&p.prefix)
                    .is_some_and(|tail| tail.ends_with(&p.suffix))
            };
            if matches {
                return KeyframeDefinitionV0::Possible {
                    range: p.range,
                    reason: p.reason,
                };
            }
        }
        KeyframeDefinitionV0::Absent
    }

    fn unknown(&mut self, range: TextRange, reason: &'static str) {
        self.partial.push(Partial {
            prefix: String::new(),
            suffix: String::new(),
            complete_name: false,
            range,
            reason,
        });
    }

    pub(super) fn from_sink(
        sink: &StyleFactSink<'_>,
        facts: &ParsedStyleFacts,
        bindings: &SassLexicalBindingsV0,
    ) -> Self {
        let mut result = Self::default();
        if !matches!(sink.dialect(), StyleDialect::Scss | StyleDialect::Sass) {
            for f in &facts.animations {
                if f.kind == Animation::KeyframesDeclaration {
                    result.exact.insert(f.name.clone(), f.range);
                }
            }
            return result;
        }
        if !sink
            .nodes()
            .any(|n| matches!(n.kind, K::KeyframesRule | K::ScssIncludeRule))
        {
            return result;
        }
        let graph = Graph::new(sink, facts, bindings);
        let mut work = vec![Frame::default()];
        // The budget bounds fanout, including recursion and repeated calls.
        let mut remaining = 4096;
        while let Some(frame) = work.pop() {
            let Some(events) = graph.bodies.get(&frame.owner) else {
                continue;
            };
            for event in events {
                let node = &sink.nodes[event.index];
                if remaining == 0 {
                    result.unknown(node.range, "mixin expansion limit");
                    return result;
                }
                remaining -= 1;
                let guarded = event.guarded || frame.guarded;
                if node.kind == K::KeyframesRule {
                    graph.definition(node, &frame, guarded, &mut result);
                } else if let Some(called) = graph.call(node, &frame, guarded) {
                    work.push(called);
                } else {
                    result.unknown(node.range, "unresolved mixin call");
                }
            }
        }
        result
    }
}

#[derive(Default)]
struct Frame {
    owner: Option<usize>,
    invocation: Option<TextSize>,
    arguments: BTreeMap<usize, String>,
    guarded: bool,
}
struct Event {
    index: usize,
    guarded: bool,
}
struct Graph<'a, 't> {
    sink: &'a StyleFactSink<'t>,
    facts: &'a ParsedStyleFacts,
    bindings: &'a SassLexicalBindingsV0,
    bodies: BTreeMap<Option<usize>, Vec<Event>>,
    parameters: BTreeMap<usize, Vec<usize>>,
    module_mixins: BTreeMap<String, Vec<usize>>,
    defaults: BTreeMap<usize, String>,
    literals: BTreeMap<usize, String>,
    by_offset: BTreeMap<TextSize, usize>,
}

impl<'a, 't> Graph<'a, 't> {
    fn new(
        sink: &'a StyleFactSink<'t>,
        facts: &'a ParsedStyleFacts,
        bindings: &'a SassLexicalBindingsV0,
    ) -> Self {
        let mut g = Self {
            sink,
            facts,
            bindings,
            bodies: BTreeMap::new(),
            parameters: BTreeMap::new(),
            module_mixins: BTreeMap::new(),
            defaults: BTreeMap::new(),
            literals: BTreeMap::new(),
            by_offset: BTreeMap::new(),
        };
        let mut writes = BTreeSet::new();
        for (i, symbol) in facts.sass_symbols.iter().enumerate() {
            g.by_offset.insert(symbol.range.start(), i);
            if let Some(origin) = bindings.binding_origin(i)
                && origin != i
            {
                writes.insert(origin);
            }
        }
        let mut owners = BTreeMap::new();
        for n in sink.nodes() {
            match n.kind {
                K::ScssMixinDeclaration => {
                    if let Some(owner) = g.symbol(n, Symbol::MixinDeclaration) {
                        owners.insert(n.index, owner);
                        let mixin = &facts.sass_symbols[owner];
                        if bindings.is_module_declaration(owner) {
                            g.module_mixins
                                .entry(fold_sass_symbol_name(&mixin.name))
                                .or_default()
                                .push(owner);
                        }
                        let mut parameters = Vec::new();
                        let tokens = sink.node_tokens(n);
                        if let Some(open) = tokens.iter().position(|t| {
                            matches!(t.kind, K::LeftParen | K::LeftBrace | K::SassIndent)
                        }) && tokens[open].kind == K::LeftParen
                            && let Some(close) = matching_right_paren_index(tokens, open)
                        {
                            for (start, end) in split_sass_parameter_ranges(tokens, open + 1, close)
                            {
                                let Some(variable) = tokens[start..end]
                                    .iter()
                                    .find(|t| t.kind == K::ScssVariable)
                                else {
                                    continue;
                                };
                                let Some(&order) = g
                                    .by_offset
                                    .get(&(variable.range.start() + TextSize::from(1)))
                                else {
                                    break;
                                };
                                if !bindings.is_parameter(order) {
                                    break;
                                }
                                parameters.push(order);
                                if let Some(colon) =
                                    tokens[start..end].iter().position(|t| t.kind == K::Colon)
                                    && let Some(value) =
                                        single(&tokens[start + colon + 1..end]).and_then(literal)
                                {
                                    g.defaults.insert(order, value);
                                }
                            }
                        }
                        g.parameters.insert(owner, parameters);
                    }
                }
                K::ScssVariableDeclaration => {
                    if let Some(i) = g.symbol(n, Symbol::VariableDeclaration)
                        && !writes.contains(&i)
                        && bindings.binding_origin(i) == Some(i)
                        && let Some(value) = g.initializer(n)
                    {
                        g.literals.insert(i, value);
                    }
                }
                K::KeyframesRule | K::ScssIncludeRule => {
                    let mut owner = None;
                    let mut guarded = false;
                    let mut live = true;
                    for parent in sink.ancestors_inclusive(n).into_iter().skip(1) {
                        match parent.kind {
                            K::ScssMixinDeclaration => {
                                owner = owners.get(&parent.index).copied();
                                guarded |= owner.is_none();
                                break;
                            }
                            K::ScssControlIf => match g.condition(parent) {
                                Some(false) => {
                                    live = false;
                                    break;
                                }
                                None => guarded = true,
                                Some(true) => {}
                            },
                            K::ScssControlElse
                            | K::ScssControlEach
                            | K::ScssControlWhile
                            | K::ScssControlFor
                            | K::ScssIncludeRule => guarded = true,
                            _ => {}
                        }
                    }
                    if live {
                        g.bodies.entry(owner).or_default().push(Event {
                            index: n.index,
                            guarded,
                        });
                    }
                }
                _ => {}
            }
        }
        g
    }

    fn symbol(&self, n: &Node, kind: Symbol) -> Option<usize> {
        self.by_offset
            .range(n.range.start()..n.range.end())
            .find_map(|(_, i)| (self.facts.sass_symbols[*i].kind == kind).then_some(*i))
    }

    fn condition(&self, n: &Node) -> Option<bool> {
        let mut header = self
            .sink
            .node_tokens(n)
            .iter()
            .filter(|t| !t.kind.is_trivia())
            .skip(1);
        let test = header.next()?;
        if test.kind != K::Ident || header.next()?.kind != K::LeftBrace {
            return None;
        }
        match test.text {
            "true" => Some(true),
            "false" | "null" => Some(false),
            _ => None,
        }
    }

    fn initializer(&self, n: &Node) -> Option<String> {
        let tokens = self.sink.node_tokens(n);
        let colon = tokens.iter().position(|t| t.kind == K::Colon)?;
        literal(single(&tokens[colon + 1..])?)
    }

    fn value(&self, tokens: &[Token<'_>], frame: &Frame) -> Option<String> {
        let t = single(tokens)?;
        if t.kind != K::ScssVariable {
            return literal(t);
        }
        let read = self.by_offset.get(&t.range.start())?;
        let target = self.bindings.declaration_for_read(*read)?;
        frame
            .arguments
            .get(&target)
            .or_else(|| self.literals.get(&target))
            .cloned()
    }

    fn call(&self, n: &Node, frame: &Frame, guarded: bool) -> Option<Frame> {
        let read = self.symbol(n, Symbol::MixinInclude)?;
        let symbol = &self.facts.sass_symbols[read];
        if symbol.namespace.is_some() {
            return None;
        }
        let mut target = self.bindings.declaration_for_read(read);
        let invocation = frame.invocation.unwrap_or(symbol.range.start());
        // A module binding may be replaced between closure creation and invocation.
        if frame.invocation.is_some()
            && target.is_none_or(|i| self.bindings.is_module_declaration(i))
            && let Some(group) = self.module_mixins.get(&fold_sass_symbol_name(&symbol.name))
        {
            let end =
                group.partition_point(|i| self.facts.sass_symbols[*i].range.end() <= invocation);
            target = end.checked_sub(1).map(|i| group[i]);
        }
        let target = target?;
        let params = self.parameters.get(&target)?;
        let mut next = Frame {
            owner: Some(target),
            invocation: Some(invocation),
            guarded,
            ..Frame::default()
        };
        for &i in params {
            if let Some(value) = self.defaults.get(&i) {
                next.arguments.insert(i, value.clone());
            }
        }
        let tokens = self.sink.node_tokens(n);
        let Some(open) = tokens
            .iter()
            .position(|t| !t.kind.is_trivia() && t.range.start() >= symbol.range.end())
        else {
            return Some(next);
        };
        if tokens[open].kind != K::LeftParen {
            return Some(next);
        }
        let close = matching_right_paren_index(tokens, open)?;
        for (pos, (start, end)) in split_sass_parameter_ranges(tokens, open + 1, close)
            .into_iter()
            .enumerate()
        {
            let arg = &tokens[start..end];
            let mut fields = arg.iter().enumerate().filter(|(_, t)| !t.kind.is_trivia());
            let Some((_, first)) = fields.next() else {
                continue;
            };
            if arg.windows(3).any(|w| w.iter().all(|t| t.kind == K::Dot)) {
                next.arguments.clear();
                break;
            }
            let (target, value) = if first.kind == K::ScssVariable
                && let Some((colon, t)) = fields.next()
                && t.kind == K::Colon
            {
                let label = fold_sass_symbol_name(first.text.strip_prefix('$')?);
                (
                    params.iter().find(|i| {
                        fold_sass_symbol_name(&self.facts.sass_symbols[**i].name) == label
                    }),
                    &arg[colon + 1..],
                )
            } else {
                (params.get(pos), arg)
            };
            let Some(&i) = target else {
                continue;
            };
            next.arguments.remove(&i);
            if let Some(value) = self.value(value, frame) {
                next.arguments.insert(i, value);
            }
        }
        Some(next)
    }

    fn definition(&self, n: &Node, frame: &Frame, guarded: bool, result: &mut Producers) {
        let tokens = self.sink.node_tokens(n);
        let Some(header) = tokens.iter().position(|t| t.kind == K::AtKeyword) else {
            return;
        };
        let value = &tokens[header + 1..];
        let end = value
            .iter()
            .position(|t| {
                matches!(
                    t.kind,
                    K::LeftBrace | K::SassIndent | K::SassIndentedNewline
                )
            })
            .unwrap_or(value.len());
        let value = &value[..end];
        let Some(first) = value.iter().find(|t| !t.kind.is_trivia()) else {
            return;
        };
        let last = value.iter().rfind(|t| !t.kind.is_trivia()).unwrap_or(first);
        let range = TextRange::new(first.range.start(), last.range.end());
        if !value.iter().any(|t| t.kind == K::ScssInterpolationStart) {
            if let Some(fact) = super::animations::keyframes_definition(value, self.sink.dialect())
            {
                if guarded {
                    result.partial.push(Partial {
                        prefix: fact.name,
                        suffix: String::new(),
                        complete_name: true,
                        range,
                        reason: "conditional Sass output",
                    });
                } else {
                    result.exact.insert(fact.name, range);
                }
            } else if first.kind == K::String
                && let Some(inner) = first.text.get(1..first.text.len().saturating_sub(1))
                && let Some(marker) =
                    super::animations::interpolation_offset(inner, self.sink.dialect())
            {
                let prefix = &inner[..marker];
                let suffix =
                    super::animations::interpolation_suffix(inner, marker, self.sink.dialect());
                result.partial.push(Partial {
                    prefix: decode_css_identifier_escapes(prefix).into_owned(),
                    suffix: decode_css_identifier_escapes(suffix).into_owned(),
                    complete_name: false,
                    range,
                    reason: "quoted interpolation",
                });
            }
            return;
        }
        let mut prefix = None;
        let mut part = String::new();
        let mut i = 0;
        while let Some(&token) = value.get(i) {
            i += 1;
            if token.kind.is_trivia() {
                continue;
            }
            if token.kind == K::ScssInterpolationStart {
                let Some(next) = super::animations::component_end(value, i - 1) else {
                    result.unknown(range, "incomplete interpolation");
                    return;
                };
                if let Some(v) = self.value(&value[i..next - 1], frame) {
                    part.push_str(&v);
                } else {
                    prefix.get_or_insert_with(|| std::mem::take(&mut part));
                    part.clear();
                }
                i = next;
            } else if token.kind == K::Minus {
                part.push('-');
            } else if let Some(v) = literal(token) {
                part.push_str(&v);
            } else {
                result.unknown(range, "non-literal keyframes prelude");
                return;
            }
        }
        if let Some(prefix) = prefix {
            result.partial.push(Partial {
                prefix,
                suffix: part,
                complete_name: false,
                range,
                reason: "unresolved interpolation",
            });
        } else if guarded {
            result.partial.push(Partial {
                prefix: part,
                suffix: String::new(),
                complete_name: true,
                range,
                reason: "conditional Sass output",
            });
        } else if !part.is_empty() {
            result.exact.insert(part, range);
        }
    }
}

fn single<'a>(tokens: &[Token<'a>]) -> Option<Token<'a>> {
    let mut values = tokens
        .iter()
        .filter(|t| !t.kind.is_trivia() && t.kind != K::Semicolon);
    let t = values.next()?;
    values.next().is_none().then_some(*t)
}

fn literal(t: Token<'_>) -> Option<String> {
    let raw = match t.kind {
        K::Ident | K::CustomPropertyName if t.text != "null" => t.text,
        K::Number
            if t.text.bytes().all(|c| c.is_ascii_digit())
                && (!t.text.starts_with('0') || t.text == "0") =>
        {
            t.text
        }
        K::String
            if super::animations::interpolation_offset(t.text, StyleDialect::Scss).is_none() =>
        {
            let q = t.text.chars().next()?;
            t.text.strip_prefix(q)?.strip_suffix(q)?
        }
        _ => return None,
    };
    Some(decode_css_identifier_escapes(raw).into_owned())
}
