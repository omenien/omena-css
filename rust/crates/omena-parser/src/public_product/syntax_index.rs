use cstree::syntax::SyntaxNode;
use omena_syntax::SyntaxKind;
use omena_syntax::ident::{
    AuthoredPropertyTextV0, CanonicalPropertyKeyV0, PropertyNameKindV0, PropertyNameV0,
};

use crate::{
    ParseResult, ParserByteSpanV0, SassAtRootV0, StyleDialect, is_at_rule_node_kind, parse,
};

/// One selector-bearing CST ancestor of a declaration.
///
/// `reset_to_root` suppresses implicit nesting, leaving explicit `&` in scope.
/// The selector members come from CST-owned rule boundaries rather than a
/// declaration-string scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParserDeclarationSelectorContextV0 {
    pub reset_to_root: bool,
    pub selector_members: Vec<String>,
}

/// CST-owned syntax projection for one declaration.
#[derive(Debug, Clone)]
pub struct ParserDeclarationSyntaxFactV0 {
    pub byte_span: ParserByteSpanV0,
    /// Authored spelling without surrounding declaration trivia.
    pub property_name: AuthoredPropertyTextV0,
    /// The sole identity carrier used by downstream declaration consumers.
    pub property_key: CanonicalPropertyKeyV0,
    pub value_span: ParserByteSpanV0,
    pub value_text: String,
    pub important: bool,
    pub selector_contexts: Vec<ParserDeclarationSelectorContextV0>,
    pub condition_contexts: Vec<String>,
    /// Start of each surviving enclosing context in this source, outermost first.
    pub context_starts: Vec<usize>,
    /// Stable output bucket. A declaration in an existing style rule can
    /// be emitted before an earlier escape that created a sibling wrapper.
    pub emission_anchor: usize,
    /// An unresolvable filter, selector or missing style parent.
    pub unresolved_at_root: Option<ParserByteSpanV0>,
    /// Lexical order, unaffected by Sass output order.
    pub source_order: usize,
}

impl PartialEq for ParserDeclarationSyntaxFactV0 {
    fn eq(&self, other: &Self) -> bool {
        self.byte_span == other.byte_span
            && self.property_key == other.property_key
            && self.value_span == other.value_span
            && self.value_text == other.value_text
            && self.important == other.important
            && self.selector_contexts == other.selector_contexts
            && self.condition_contexts == other.condition_contexts
            && self.context_starts == other.context_starts
            && self.emission_anchor == other.emission_anchor
            && self.unresolved_at_root == other.unresolved_at_root
            && self.source_order == other.source_order
    }
}

impl Eq for ParserDeclarationSyntaxFactV0 {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CssModuleValueSyntaxV0 {
    span: ParserByteSpanV0,
    value_span: Option<ParserByteSpanV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProductSyntaxIndexV0 {
    css_module_values: Vec<CssModuleValueSyntaxV0>,
    scss_forward_rules: Vec<ParserByteSpanV0>,
    keyframes_rules: Vec<ParserByteSpanV0>,
    declarations: Vec<ParserDeclarationSyntaxFactV0>,
}

impl ProductSyntaxIndexV0 {
    pub fn new(source: &str, parsed: &ParseResult) -> Self {
        let mut index = Self::default();
        index.collect(
            source,
            parsed.dialect(),
            &parsed.syntax(),
            &mut DeclarationContext::default(),
            true,
        );
        index
    }

    pub fn declarations(&self) -> &[ParserDeclarationSyntaxFactV0] {
        self.declarations.as_slice()
    }

    /// Project declarations from an existing parse without building the
    /// unrelated product-index families.
    pub fn declarations_from_parse(
        source: &str,
        parsed: &ParseResult,
    ) -> Vec<ParserDeclarationSyntaxFactV0> {
        let mut index = Self::default();
        index.collect(
            source,
            parsed.dialect(),
            &parsed.syntax(),
            &mut DeclarationContext::default(),
            false,
        );
        index.declarations
    }

    /// Consume the index and return its declaration projection without
    /// cloning declaration strings.
    pub fn into_declarations(self) -> Vec<ParserDeclarationSyntaxFactV0> {
        self.declarations
    }

    pub(super) fn css_module_value_span_for_offset(
        &self,
        offset: usize,
    ) -> Option<ParserByteSpanV0> {
        containing_span(
            self.css_module_values
                .iter()
                .map(|definition| definition.span),
            offset,
        )
    }

    pub(super) fn css_module_value_text(&self, source: &str, offset: usize) -> Option<String> {
        self.css_module_values
            .iter()
            .filter(|definition| span_contains_offset(definition.span, offset))
            .min_by_key(|definition| span_len(definition.span))
            .and_then(|definition| definition.value_span)
            .and_then(|span| source.get(span.start..span.end))
            .map(str::trim)
            .map(ToString::to_string)
    }

    pub(super) fn scss_forward_span_for_offset(&self, offset: usize) -> Option<ParserByteSpanV0> {
        containing_span(self.scss_forward_rules.iter().copied(), offset)
    }

    pub(super) fn keyframes_span_for_offset(&self, offset: usize) -> Option<ParserByteSpanV0> {
        containing_span(self.keyframes_rules.iter().copied(), offset)
    }

    pub(super) fn declaration_span_for_offset(&self, offset: usize) -> Option<ParserByteSpanV0> {
        containing_span(
            self.declarations
                .iter()
                .map(|declaration| declaration.byte_span),
            offset,
        )
    }

    pub(super) fn declaration_property_key_for_offset(
        &self,
        offset: usize,
    ) -> Option<CanonicalPropertyKeyV0> {
        self.declaration_for_offset(offset)
            .map(|declaration| declaration.property_key.clone())
    }

    pub(super) fn declaration_value_text(&self, source: &str, offset: usize) -> Option<String> {
        let declaration = self.declaration_for_offset(offset)?;
        source
            .get(declaration.value_span.start..declaration.value_span.end)
            .map(str::trim)
            .map(ToString::to_string)
    }

    fn declaration_for_offset(&self, offset: usize) -> Option<&ParserDeclarationSyntaxFactV0> {
        self.declarations
            .iter()
            .filter(|declaration| span_contains_offset(declaration.byte_span, offset))
            .min_by_key(|declaration| span_len(declaration.byte_span))
    }
}

/// Parse a stylesheet and project its declarations through the product syntax
/// index. This is the additive consumer boundary for declaration-oriented
/// products; callers do not need to reconstruct declaration boundaries.
pub fn collect_parser_declaration_syntax_facts(
    source: &str,
    dialect: StyleDialect,
) -> Vec<ParserDeclarationSyntaxFactV0> {
    let parsed = parse(source, dialect);
    ProductSyntaxIndexV0::declarations_from_parse(source, &parsed)
}

fn declaration_syntax_with_context(
    source: &str,
    dialect: StyleDialect,
    node: &SyntaxNode<SyntaxKind>,
    source_order: usize,
    context: &DeclarationContext,
) -> Option<ParserDeclarationSyntaxFactV0> {
    let mut declaration_span = node_span(node);
    let declaration_end = declaration_span.end;
    let mut colon = None;
    let mut value_end = None;
    let mut important_start = None;
    let mut waiting_for_important = false;
    let mut property_name = String::new();
    let mut property_is_custom = node.kind() == SyntaxKind::CustomPropertyDeclaration;
    let mut depth = 0usize;
    let mut value_text = String::new();
    for token in node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
    {
        let token_span = byte_span(token.text_range());
        // CSS declaration-value excludes a top-level bang. Only the
        // terminal !important priority (possibly split by comments) is
        // removed. An invalid declaration must not shadow an earlier one.
        let css_custom = dialect == StyleDialect::Css && property_is_custom;
        if css_custom
            && depth == 0
            && colon.is_some()
            && !token.kind().is_trivia()
            && !matches!(token.kind(), SyntaxKind::Semicolon | SyntaxKind::Eof)
        {
            let raw = source.get(token_span.start..token_span.end)?;
            if waiting_for_important {
                if !crate::matches_ignore_ascii_case(
                    &omena_syntax::ident::decode_css_identifier_escapes(raw),
                    &["important"],
                ) {
                    return None;
                }
                waiting_for_important = false;
            } else if important_start.is_some() {
                return None;
            } else if token.kind() == SyntaxKind::Important
                || (token.kind() == SyntaxKind::Delim && raw == "!")
            {
                important_start = Some(token_span.start);
                waiting_for_important = raw == "!";
            }
        }
        match token.kind() {
            SyntaxKind::LeftParen | SyntaxKind::LeftBracket | SyntaxKind::LeftBrace => depth += 1,
            SyntaxKind::RightParen | SyntaxKind::RightBracket | SyntaxKind::RightBrace => {
                depth = depth.saturating_sub(1)
            }
            _ => {}
        }
        if !css_custom && depth == 0 && token.parent().kind() == SyntaxKind::ImportantAnnotation {
            important_start.get_or_insert(token_span.start);
        }
        if colon.is_none() && token.kind() == SyntaxKind::Colon {
            colon = Some(token_span);
            continue;
        }
        if depth == 0
            && colon.is_some()
            && value_end.is_none()
            && matches!(
                token.kind(),
                SyntaxKind::Semicolon | SyntaxKind::SassOptionalSemicolon
            )
        {
            value_end = Some(token_span.start);
        }
        if depth == 0 && token.kind() == SyntaxKind::Semicolon {
            declaration_span.end = declaration_span.end.min(token_span.start);
        }

        let target = if colon.is_none() {
            property_is_custom |= token.kind() == SyntaxKind::CustomPropertyName;
            Some(&mut property_name)
        } else if value_end.is_none() && important_start.is_none() {
            Some(&mut value_text)
        } else {
            None
        };
        if let Some(target) = target {
            append_normalized_declaration_token(source, token.kind(), token_span, target);
        }
    }
    if waiting_for_important {
        return None;
    }
    let colon = colon?;
    let value_span = ParserByteSpanV0 {
        start: colon.end,
        end: value_end
            .unwrap_or(declaration_end)
            .min(important_start.unwrap_or(usize::MAX)),
    };
    let property = PropertyNameV0::new(
        property_name,
        if property_is_custom {
            PropertyNameKindV0::Custom
        } else {
            PropertyNameKindV0::Standard
        },
    );
    let property_name = property.authored_text();
    let property_key = property.canonical_key();
    let value_text = value_text.trim().to_string();
    (!property_name.is_empty()).then_some(ParserDeclarationSyntaxFactV0 {
        byte_span: declaration_span,
        property_name,
        property_key,
        value_span,
        value_text,
        important: important_start.is_some(),
        selector_contexts: context.selectors.clone(),
        condition_contexts: context
            .wrappers
            .iter()
            .filter_map(|w| w.condition.clone())
            .collect(),
        context_starts: context
            .wrappers
            .iter()
            .filter(|w| w.indexed)
            .map(|w| w.span.start)
            .collect(),
        emission_anchor: context.emission_anchor.unwrap_or(declaration_span.start),
        unresolved_at_root: context.unresolved.or(context.reset),
        source_order,
    })
}

#[derive(Clone)]
struct Wrapper {
    name: String,
    span: ParserByteSpanV0,
    condition: Option<String>,
    indexed: bool,
}

impl Wrapper {
    fn from_node(source: &str, node: &SyntaxNode<SyntaxKind>) -> Option<Self> {
        let kind = node.kind();
        if !is_at_rule_node_kind(kind)
            || matches!(kind, SyntaxKind::ScssAtRootRule | SyntaxKind::NestRule)
            || (kind == SyntaxKind::AtRule
                && node
                    .children()
                    .any(|child| is_at_rule_node_kind(child.kind())))
        {
            return None;
        }
        let header = block_header_text(source, node)?;
        let keyword = node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| !t.kind().is_trivia())?;
        let span = byte_span(keyword.text_range());
        let name = source
            .get(span.start..span.end)?
            .strip_prefix('@')?
            .to_owned();
        Some(Self {
            name,
            span: node_span(node),
            condition: (kind != SyntaxKind::LayerRule)
                .then(|| header.split_whitespace().collect::<Vec<_>>().join(" ")),
            indexed: matches!(
                kind,
                SyntaxKind::LayerRule | SyntaxKind::ContainerRule | SyntaxKind::ScopeRule
            ),
        })
    }
}

#[derive(Clone, Default)]
struct DeclarationContext {
    selectors: Vec<ParserDeclarationSelectorContextV0>,
    wrappers: Vec<Wrapper>,
    reset: Option<ParserByteSpanV0>,
    unresolved: Option<ParserByteSpanV0>,
    emission_anchor: Option<usize>,
}

impl DeclarationContext {
    fn push_selector(&mut self, members: Vec<String>) {
        self.selectors.push(ParserDeclarationSelectorContextV0 {
            reset_to_root: self.reset.take().is_some(),
            selector_members: members,
        });
    }

    fn escape(&mut self, directive: SassAtRootV0) -> Self {
        let mut next = self.clone();
        if directive.unresolved {
            next.unresolved.get_or_insert(directive.header);
            return next;
        }
        if !directive.retains("rule") || next.selectors.is_empty() {
            next.reset = Some(directive.header);
        }
        if let Some(first) = self
            .wrappers
            .iter()
            .position(|w| !directive.retains(&w.name))
        {
            // Dart Sass adds the escape as a sibling of the outermost
            // removed wrapper. Its existing child stays in place. A new
            // nested rule after the escape starts a fresh wrapper instead.
            if let Some(child) = self.wrappers.get(first + 1) {
                next.emission_anchor = Some(child.span.end);
            } else {
                self.emission_anchor.get_or_insert(directive.header.start);
                next.emission_anchor = None;
            }
            next.wrappers.retain(|w| directive.retains(&w.name));
        }
        if !directive.selector_members.is_empty() {
            next.push_selector(directive.selector_members);
        }
        next
    }
}

impl ProductSyntaxIndexV0 {
    // Both product projections use this walk. Only a Sass escape needs a
    // private copy of the stacks, so ordinary sibling rules share all state.
    fn collect(
        &mut self,
        source: &str,
        dialect: StyleDialect,
        node: &SyntaxNode<SyntaxKind>,
        context: &mut DeclarationContext,
        full: bool,
    ) {
        match node.kind() {
            SyntaxKind::CssModuleExportBlock | SyntaxKind::CssModuleImportBlock if full => {
                self.css_module_values.push(CssModuleValueSyntaxV0 {
                    span: node_span(node),
                    value_span: value_span_after_colon(node),
                })
            }
            SyntaxKind::ScssForwardRule if full => self.scss_forward_rules.push(node_span(node)),
            SyntaxKind::KeyframesRule if full => self.keyframes_rules.push(node_span(node)),
            SyntaxKind::Declaration | SyntaxKind::CustomPropertyDeclaration => {
                if let Some(fact) = declaration_syntax_with_context(
                    source,
                    dialect,
                    node,
                    self.declarations.len(),
                    context,
                ) {
                    self.declarations.push(fact);
                }
                return;
            }
            _ => {}
        }
        if let Some(directive) = SassAtRootV0::from_node(source, node) {
            let mut next = context.escape(directive);
            for child in node.children() {
                self.collect(source, dialect, child, &mut next, full);
            }
            return;
        }
        let reset = context.reset;
        let anchor = context.emission_anchor;
        let selectors = context.selectors.len();
        let wrappers = context.wrappers.len();
        let outer_selectors = super::style_blocks::owns_declarations(node.kind()).then(|| {
            // A static escape has found its target. A dynamic filter is
            // independent evidence and must remain unresolved.
            context.reset = None;
            std::mem::take(&mut context.selectors)
        });
        if matches!(
            node.kind(),
            SyntaxKind::Rule | SyntaxKind::NestRule | SyntaxKind::SassIndentedRule
        ) {
            let members = selector_members_for_rule(source, node);
            if !members.is_empty() {
                context.push_selector(members);
            }
        } else if let Some(wrapper) = Wrapper::from_node(source, node) {
            context.wrappers.push(wrapper);
        }
        if selectors != context.selectors.len() || wrappers != context.wrappers.len() {
            // New output children don't join a previous style rule.
            // Keep the enclosing deferred anchor if it lies beyond this block.
            if anchor.is_some_and(|a| a <= node_span(node).start) {
                context.emission_anchor = None;
            }
        }
        for child in node.children() {
            self.collect(source, dialect, child, context, full);
        }
        context.emission_anchor = anchor;
        if let Some(outer) = outer_selectors {
            context.selectors = outer;
        } else {
            context.selectors.truncate(selectors);
        }
        context.wrappers.truncate(wrappers);
        context.reset = reset;
    }
}

fn selector_members_for_rule(source: &str, node: &SyntaxNode<SyntaxKind>) -> Vec<String> {
    let Some(selector_list) = node.children().find(|child| {
        matches!(
            child.kind(),
            SyntaxKind::SelectorList
                | SyntaxKind::RelativeSelectorList
                | SyntaxKind::BogusSelectorList
        )
    }) else {
        return Vec::new();
    };
    selector_list
        .children()
        .filter(|child| {
            matches!(
                child.kind(),
                SyntaxKind::Selector | SyntaxKind::RelativeSelector | SyntaxKind::BogusSelector
            )
        })
        .filter_map(|selector| source_text_for_node(source, selector))
        .map(|selector| selector.trim().to_string())
        .filter(|selector| !selector.is_empty())
        .collect()
}

fn append_normalized_declaration_token(
    source: &str,
    kind: SyntaxKind,
    span: ParserByteSpanV0,
    target: &mut String,
) {
    if matches!(
        kind,
        SyntaxKind::BlockComment | SyntaxKind::LineComment | SyntaxKind::ScssSilentComment
    ) {
        if !target.ends_with(char::is_whitespace) {
            target.push(' ');
        }
    } else if let Some(token_text) = source.get(span.start..span.end) {
        target.push_str(token_text);
    }
}

fn block_header_text<'a>(source: &'a str, node: &SyntaxNode<SyntaxKind>) -> Option<&'a str> {
    let open = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .find(|token| {
            matches!(
                token.kind(),
                SyntaxKind::LeftBrace | SyntaxKind::SassIndent | SyntaxKind::SassIndentedNewline
            )
        })
        .map(|token| byte_span(token.text_range()))?;
    source.get(node_span(node).start..open.start)
}

fn source_text_for_node<'a>(source: &'a str, node: &SyntaxNode<SyntaxKind>) -> Option<&'a str> {
    let span = node_span(node);
    source.get(span.start..span.end)
}

fn value_span_after_colon(node: &SyntaxNode<SyntaxKind>) -> Option<ParserByteSpanV0> {
    let mut colon_end = None;
    let mut value_end = None;
    for token in node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
    {
        let span = byte_span(token.text_range());
        if colon_end.is_none() && token.kind() == SyntaxKind::Colon {
            colon_end = Some(span.end);
            continue;
        }
        if colon_end.is_some()
            && matches!(
                token.kind(),
                SyntaxKind::Semicolon | SyntaxKind::SassOptionalSemicolon
            )
        {
            value_end = Some(span.start);
            break;
        }
    }
    let start = colon_end?;
    let end = value_end.unwrap_or_else(|| node_span(node).end);
    (start <= end).then_some(ParserByteSpanV0 { start, end })
}

fn containing_span(
    spans: impl Iterator<Item = ParserByteSpanV0>,
    offset: usize,
) -> Option<ParserByteSpanV0> {
    spans
        .filter(|span| span_contains_offset(*span, offset))
        .min_by_key(|span| span_len(*span))
}

fn span_contains_offset(span: ParserByteSpanV0, offset: usize) -> bool {
    span.start <= offset && offset < span.end
}

fn span_len(span: ParserByteSpanV0) -> usize {
    span.end.saturating_sub(span.start)
}

fn node_span(node: &SyntaxNode<SyntaxKind>) -> ParserByteSpanV0 {
    byte_span(node.text_range())
}

fn byte_span(range: cstree::text::TextRange) -> ParserByteSpanV0 {
    ParserByteSpanV0 {
        start: u32::from(range.start()) as usize,
        end: u32::from(range.end()) as usize,
    }
}

#[cfg(test)]
#[test]
fn conditional_value_separator_belongs_to_the_function() {
    let source = ":root {--a: if(style(--x: yes):red;else:green); --b:var(--a)}";
    let parsed = crate::parse_only(source, StyleDialect::Css);
    let sites = ProductSyntaxIndexV0::declarations_from_parse(source, &parsed);
    assert_eq!(sites.len(), 2);
    assert_eq!(sites[0].value_text, "if(style(--x: yes):red;else:green)");
    assert_eq!(
        source[sites[0].value_span.start..sites[0].value_span.end].trim(),
        sites[0].value_text
    );
    assert_eq!(sites[1].value_text, "var(--a)");
    assert!(
        !parsed
            .syntax()
            .descendants()
            .any(|n| n.kind() == SyntaxKind::BogusFunctionCall)
    );
}

#[test]
fn an_independent_owner_consumes_a_pending_escape_only_inside_it() -> Result<(), &'static str> {
    for body in [
        "@keyframes spin{to{opacity:1}}",
        "@font-face{font-family:demo;src:url(a.woff2)}",
        "@position-try --tip{top:0}",
        "@property --size{syntax:'*';inherits:false;initial-value:0}",
    ] {
        let css = format!(".card{{@at-root{{{body}}}color:red}}");
        let facts = collect_parser_declaration_syntax_facts(&css, StyleDialect::Scss);
        assert!(facts.len() >= 2, "{css}: {facts:?}");
        let (sibling, inner) = facts.split_last().ok_or("missing sibling")?;
        assert!(
            inner
                .iter()
                .all(|d| d.selector_contexts.is_empty() && d.unresolved_at_root.is_none()),
            "{css}: {inner:?}"
        );
        assert_eq!(sibling.selector_contexts[0].selector_members, [".card"]);
    }
    let unresolved = collect_parser_declaration_syntax_facts(
        ".card{@at-root (without: #{$kind}){@font-face{src:url(a.woff2)}}}",
        StyleDialect::Scss,
    );
    assert!(unresolved.iter().any(|d| d.unresolved_at_root.is_some()));
    Ok(())
}
