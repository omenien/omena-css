//! Parser facts for selector definitions and references.
//!
//! Selector facts expose the local class, id, and custom property names
//! required by diagnostics, rename, references, and transform reachability.

use cstree::text::TextRange;
use omena_syntax::SyntaxKind;
use std::collections::BTreeSet;

use crate::{
    Token, find_selector_block_after_header, is_selector_combinator_kind,
    matching_right_paren_from_range, next_non_trivia_token_after_range,
    next_non_trivia_token_until, previous_non_trivia_token, selector_component_can_end,
    selector_component_can_start, skip_statement_or_unmatched_boundary, skip_trivia_tokens,
    style_wrapper_at_rule, token_index_by_range,
};

use super::StyleFactSink;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSelectorFact {
    pub kind: ParsedSelectorFactKind,
    pub name: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParsedSelectorFactKind {
    Class,
    Id,
    Placeholder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectorBranch {
    pub(crate) name: String,
    pub(crate) range: TextRange,
    // Sass appends to the final simple selector. The resulting class
    // may still be structurally unsafe for an independent BEM rewrite.
    suffix_target: bool,
    bem_base: bool,
    suffixed: bool,
    pub(crate) nested_safety: &'static str,
}

/// Sass @at-root can drop implicit nesting without changing what
/// an explicit & refers to. Each selector-list branch decides separately.
#[derive(Clone, Copy, Default)]
pub(crate) struct SelectorParents<'a> {
    pub(crate) lexical: &'a [SelectorBranch],
    reset: bool,
}

impl<'a> SelectorParents<'a> {
    pub(crate) fn new(branches: &'a [SelectorBranch]) -> Self {
        Self {
            lexical: branches,
            reset: false,
        }
    }
    pub(crate) fn with_reset(self, reset: bool) -> Self {
        Self { reset, ..self }
    }
    pub(crate) fn escape(self, directive: Option<&crate::SassAtRootV0>) -> Self {
        Self {
            reset: self.reset || directive.is_some_and(|d| !d.retains("rule")),
            ..self
        }
    }
    fn for_group(self, tokens: &[Token<'_>]) -> &'a [SelectorBranch] {
        if self.reset && !tokens.iter().any(|t| t.kind == SyntaxKind::Ampersand) {
            &[]
        } else {
            self.lexical
        }
    }
}

/// A class occurrence, excluding the dot. Repeated occurrences and escaped
/// spellings are intentionally preserved. The range belongs to this document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CssClassSiteV0 {
    pub range: TextRange,
    pub global: bool,
    /// False for references in @scope and @supports selector() preludes.
    pub definition: bool,
}

#[derive(Default)]
struct SelectorOutput<'a> {
    sass: bool,
    module: bool,
    selectors: Vec<ParsedSelectorFact>,
    seen: BTreeSet<(ParsedSelectorFactKind, String, u32, u32)>,
    sites: Option<&'a mut Vec<CssClassSiteV0>>,
}

impl SelectorOutput<'_> {
    fn header(
        &mut self,
        tokens: &[Token<'_>],
        start: usize,
        end: usize,
        in_global: bool,
        definition: bool,
    ) {
        // Only module facts include references nested in selector functions.
        // For a plain sheet all sites are global, including those references.
        visit_module_selector(
            tokens,
            start,
            end,
            self.module || self.sites.is_some(),
            |site| {
                let (i, local, nested) = match site {
                    ModuleSelectorSite::Class(i, nested) => (i, !in_global, nested),
                    ModuleSelectorSite::GlobalClass(i) => (i, false, false),
                    _ => return,
                };
                let range = tokens[i].range;
                if let Some(sites) = self.sites.as_mut() {
                    sites.push(CssClassSiteV0 {
                        range,
                        global: !self.module || !local,
                        definition,
                    });
                }
                if definition && local && (self.module || !nested) {
                    push_selector_fact(
                        &mut self.selectors,
                        &mut self.seen,
                        ParsedSelectorFactKind::Class,
                        tokens[i].text.to_owned(),
                        range,
                    );
                }
            },
        );
    }
    fn prelude(&mut self, tokens: &[Token<'_>], start: usize, end: usize, in_global: bool) {
        if crate::matches_ignore_ascii_case(tokens[start].text, &["@scope"]) {
            self.header(tokens, start + 1, end, in_global, false);
        } else if crate::matches_ignore_ascii_case(tokens[start].text, &["@supports"]) {
            let mut index = start + 1;
            while index + 1 < end {
                let open = index + 1;
                if tokens[index].kind == SyntaxKind::Ident
                    && crate::matches_ignore_ascii_case(tokens[index].text, &["selector"])
                    && tokens[open].kind == SyntaxKind::LeftParen
                    && let Some(close) =
                        matching_right_paren_from_range(tokens, tokens[open].range, end)
                {
                    self.header(tokens, open + 1, close, in_global, false);
                    index = close;
                }
                index += 1;
            }
        }
    }
}

pub(crate) fn collect_selector_facts_from_sink(
    sink: &StyleFactSink<'_>,
    module: bool,
    sites: Option<&mut Vec<CssClassSiteV0>>,
) -> Vec<ParsedSelectorFact> {
    let mut out = SelectorOutput {
        sass: matches!(
            sink.dialect(),
            omena_syntax::StyleDialect::Sass | omena_syntax::StyleDialect::Scss
        ),
        module,
        sites,
        ..Default::default()
    };
    let tokens = sink.tokens();
    collect_selector_facts_in_range(
        tokens,
        0..tokens.len(),
        SelectorParents::default(),
        None,
        &mut out,
    );
    out.selectors
}

fn collect_selector_facts_in_range(
    tokens: &[Token<'_>],
    range: std::ops::Range<usize>,
    parent_branches: SelectorParents<'_>,
    css_module_scope: Option<&'static str>,
    out: &mut SelectorOutput<'_>,
) {
    let mut index = range.start;
    let end = range.end;
    while index < end {
        index = skip_trivia_tokens(tokens, index, end);
        if index >= end {
            break;
        }

        if tokens[index].kind == SyntaxKind::AtKeyword {
            let block = find_selector_block_after_header(tokens, index, end);
            if let Some((open, close)) = block {
                let escape = out
                    .sass
                    .then(|| crate::SassAtRootV0::from_tokens(&tokens[index..open]))
                    .flatten();
                let has_selector = escape
                    .as_ref()
                    .is_some_and(|d| !d.unresolved && !d.selector_members.is_empty());
                if has_selector || crate::matches_ignore_ascii_case(tokens[index].text, &["@nest"])
                {
                    let css_module_scope = css_module_scope.or_else(|| {
                        css_module_block_scope_marker_in_header(tokens, index + 1, open)
                    });
                    out.header(
                        tokens,
                        index + 1,
                        open,
                        css_module_scope == Some("global"),
                        true,
                    );
                    if css_module_scope == Some("global") {
                        collect_selector_facts_in_range(
                            tokens,
                            open + 1..close,
                            SelectorParents::default(),
                            css_module_scope,
                            out,
                        );
                    } else {
                        let branches = resolve_selector_header(
                            tokens,
                            index + 1,
                            open,
                            parent_branches.escape(escape.as_ref()),
                        );
                        for branch in &branches {
                            push_selector_fact(
                                &mut out.selectors,
                                &mut out.seen,
                                ParsedSelectorFactKind::Class,
                                branch.name.clone(),
                                branch.range,
                            );
                        }
                        collect_selector_facts_in_range(
                            tokens,
                            open + 1..close,
                            SelectorParents::new(&branches),
                            css_module_scope,
                            out,
                        );
                    }
                } else if style_wrapper_at_rule(tokens[index].text) {
                    if out.sites.is_some() {
                        out.prelude(tokens, index, open, css_module_scope == Some("global"));
                    }
                    collect_selector_facts_in_range(
                        tokens,
                        open + 1..close,
                        parent_branches.escape(escape.as_ref()),
                        css_module_scope,
                        out,
                    );
                }
                index = close + 1;
            } else {
                index = skip_statement_or_unmatched_boundary(tokens, index, end);
            }
            continue;
        }

        let Some((open, close)) = find_selector_block_after_header(tokens, index, end) else {
            index = skip_statement_or_unmatched_boundary(tokens, index, end);
            continue;
        };

        let effective_scope = css_module_scope
            .or_else(|| css_module_block_scope_marker_in_header(tokens, index, open));
        out.header(tokens, index, open, effective_scope == Some("global"), true);
        if effective_scope == Some("global") {
            collect_selector_facts_in_range(
                tokens,
                open + 1..close,
                SelectorParents::default(),
                effective_scope,
                out,
            );
        } else {
            let branches = resolve_selector_header(tokens, index, open, parent_branches);
            for branch in &branches {
                push_selector_fact(
                    &mut out.selectors,
                    &mut out.seen,
                    ParsedSelectorFactKind::Class,
                    branch.name.clone(),
                    branch.range,
                );
            }
            for id in collect_id_selector_facts_from_header(tokens, index, open)
                .into_iter()
                .chain(collect_local_function_id_selector_facts_from_header(
                    tokens, index, open,
                ))
            {
                push_selector_fact(
                    &mut out.selectors,
                    &mut out.seen,
                    ParsedSelectorFactKind::Id,
                    id.0,
                    id.1,
                );
            }
            for placeholder in collect_placeholder_selector_facts_from_header(tokens, index, open) {
                push_selector_fact(
                    &mut out.selectors,
                    &mut out.seen,
                    ParsedSelectorFactKind::Placeholder,
                    placeholder.0,
                    placeholder.1,
                );
            }

            collect_selector_facts_in_range(
                tokens,
                open + 1..close,
                SelectorParents::new(&branches),
                effective_scope,
                out,
            );
        }
        index = close + 1;
    }
}

fn push_selector_fact(
    selectors: &mut Vec<ParsedSelectorFact>,
    seen: &mut BTreeSet<(ParsedSelectorFactKind, String, u32, u32)>,
    kind: ParsedSelectorFactKind,
    name: String,
    range: TextRange,
) {
    if seen.insert((
        kind,
        name.clone(),
        u32::from(range.start()),
        u32::from(range.end()),
    )) {
        selectors.push(ParsedSelectorFact { kind, name, range });
    }
}

pub(crate) fn resolve_selector_header(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    parent_branches: SelectorParents<'_>,
) -> Vec<SelectorBranch> {
    split_selector_groups(tokens, start, end)
        .into_iter()
        .flat_map(|(group_start, group_end)| {
            resolve_selector_group(
                tokens,
                group_start,
                group_end,
                parent_branches.for_group(&tokens[group_start..group_end]),
            )
        })
        .collect()
}

fn resolve_selector_group(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    parent_branches: &[SelectorBranch],
) -> Vec<SelectorBranch> {
    let (tail_start, tail_end) = selector_group_tail_range(tokens, start, end);
    let (lo, hi) = if css_module_header_contains_scope(tokens, start, end, "local")
        || css_module_header_contains_scope(tokens, start, end, "global")
    {
        (start, end)
    } else {
        (tail_start, tail_end)
    };
    let nested = !parent_branches.is_empty()
        || tokens[start..end]
            .iter()
            .any(|t| t.kind == SyntaxKind::Ampersand);
    let tail = tokens[tail_start..tail_end]
        .iter()
        .rev()
        .find(|t| !t.kind.is_trivia())
        .map(|t| t.range);
    let mut branches = Vec::new();
    if let Some((suffix, range)) = ampersand_suffix_selector(tokens, tail_start, tail_end) {
        let simple =
            tail == Some(range) && tokens[start..tail_start].iter().all(|t| t.kind.is_trivia());
        let single_bem = parent_branches.len() == 1
            && parent_branches[0].bem_base
            && (suffix.starts_with("__") || suffix.starts_with("--"));
        let modifier =
            suffix.starts_with("--") && parent_branches.iter().all(|p| p.suffixed && p.bem_base);
        for parent in parent_branches.iter().filter(|parent| parent.suffix_target) {
            branches.push(SelectorBranch {
                name: format!("{}{}", parent.name, suffix),
                range,
                suffix_target: tail == Some(range),
                bem_base: simple && parent.bem_base,
                suffixed: true,
                nested_safety: if simple && (single_bem || modifier) {
                    "bemSuffixSafe"
                } else {
                    "nestedUnsafe"
                },
            });
        }
    }
    let names = collect_class_selector_names_from_header(tokens, lo, hi);
    let bem_base = !nested && names.len() == 1 && is_bare_class_selector_group(tokens, start, end);
    branches.extend(names.into_iter().map(|(name, range)| SelectorBranch {
        name,
        range,
        suffix_target: tail == Some(range),
        bem_base,
        suffixed: false,
        nested_safety: if nested { "nestedUnsafe" } else { "flat" },
    }));
    branches
}

fn is_bare_class_selector_group(tokens: &[Token<'_>], start: usize, end: usize) -> bool {
    let dot_index = skip_trivia_tokens(tokens, start, end);
    if tokens.get(dot_index).map(|token| token.kind) != Some(SyntaxKind::Dot) {
        return false;
    }
    let name_index = skip_trivia_tokens(tokens, dot_index + 1, end);
    if !tokens.get(name_index).is_some_and(|token| {
        matches!(
            token.kind,
            SyntaxKind::Ident | SyntaxKind::CustomPropertyName
        )
    }) {
        return false;
    }
    skip_trivia_tokens(tokens, name_index + 1, end) >= end
}

pub(crate) fn split_selector_groups(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let mut group_start = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut index = start;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            SyntaxKind::Comma if paren_depth == 0 && bracket_depth == 0 => {
                groups.push((group_start, index));
                group_start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    groups.push((group_start, end));
    groups
}

pub(crate) fn selector_group_tail_range(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> (usize, usize) {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut tail_start = start;
    let mut index = start;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            kind if paren_depth == 0 && bracket_depth == 0 && is_selector_combinator_kind(kind) => {
                tail_start = index + 1;
            }
            SyntaxKind::Whitespace if paren_depth == 0 && bracket_depth == 0 => {
                let previous = previous_non_trivia_token(tokens, start, index);
                let next = next_non_trivia_token_until(tokens, index + 1, end);
                if previous.is_some_and(|token| selector_component_can_end(token.kind))
                    && next.is_some_and(|token| selector_component_can_start(token.kind))
                {
                    tail_start = index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    (tail_start, end)
}

pub(crate) fn ampersand_suffix_selector(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Option<(String, TextRange)> {
    let ampersand_index = skip_trivia_tokens(tokens, start, end);
    if tokens.get(ampersand_index)?.kind != SyntaxKind::Ampersand {
        return None;
    }
    let suffix = tokens
        .get(ampersand_index + 1)
        .filter(|_| ampersand_index + 1 < end)?;
    if tokens[ampersand_index].range.end() != suffix.range.start() {
        return None;
    }
    if matches!(
        suffix.kind,
        SyntaxKind::Ident | SyntaxKind::CustomPropertyName
    ) {
        return Some((suffix.text.to_string(), suffix.range));
    }
    None
}

pub(crate) fn collect_class_selector_names_from_header(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Vec<(String, TextRange)> {
    selector_names(tokens, start, end, false)
}

fn selector_names(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    module: bool,
) -> Vec<(String, TextRange)> {
    let mut names = Vec::new();
    visit_module_selector(tokens, start, end, module, |site| {
        if let ModuleSelectorSite::Class(i, _) = site {
            names.push((tokens[i].text.to_owned(), tokens[i].range));
        }
    });
    names
}

/// A top-level selector branch. A nonempty owner set proves that matching
/// this branch requires at least one of these local class occurrences.
/// Absence of such a proof never authorizes deleting the branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssSelectorBranchV0 {
    pub range: std::ops::Range<usize>,
    pub owners: Vec<CssClassSiteV0>,
    /// All local occurrences that would disappear with this branch. Includes
    /// secondary compound/descendant selectors and conditional references.
    /// Only owners can establish that the branch cannot match.
    pub local_sites: Vec<CssClassSiteV0>,
}

#[derive(Default)]
struct Alternatives {
    positive: bool,
    required: Vec<CssClassSiteV0>,
    alternatives: Vec<CssClassSiteV0>,
    unbounded: bool,
}

impl Alternatives {
    fn finish_branch(&mut self) {
        self.unbounded |= self.required.is_empty();
        self.alternatives.append(&mut self.required);
    }
    fn finish(mut self) -> Vec<CssClassSiteV0> {
        self.finish_branch();
        if !self.positive || self.unbounded {
            Vec::new()
        } else {
            self.alternatives
        }
    }
}

/// Use the very same scope/list events as name collection and rewriting.
/// No class inside negation, a relative condition, an attribute or an
/// opaque function proves that a local class is required. For :is/:where
/// and scoped lists every alternative must have a positive witness.
pub fn css_selector_branches(
    selector: &str,
    dialect: crate::StyleDialect,
) -> Option<Vec<CssSelectorBranchV0>> {
    let (tokens, errors) = crate::tokenize(selector, &crate::BuiltinDialectExtension::new(dialect));
    if !errors.is_empty() || tokens.is_empty() {
        return None;
    }
    let mut branches = Vec::new();
    for (start, end) in split_selector_groups(&tokens, 0, tokens.len()) {
        if skip_trivia_tokens(&tokens, start, end) == end {
            return None;
        }
        let range =
            usize::from(tokens[start].range.start())..usize::from(tokens[end - 1].range.end());
        branches.push(selector_branch(&tokens, start, end, range)?);
    }
    Some(branches)
}

fn selector_branch(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    range: std::ops::Range<usize>,
) -> Option<CssSelectorBranchV0> {
    let mut local_sites = Vec::new();
    let mut active = Alternatives {
        positive: true,
        ..Default::default()
    };
    let mut parents = Vec::new();
    let mut supported = true;
    let balanced = visit_module_selector(tokens, start, end, true, |event| match event {
        ModuleSelectorSite::Enter { open, scope } => {
            let positive = scope
                || (open >= start + 2
                    && tokens[open - 2].kind == SyntaxKind::Colon
                    && tokens[open - 1].kind == SyntaxKind::Ident
                    && (crate::matches_ignore_ascii_case(tokens[open - 1].text, &["is"])
                        || crate::matches_ignore_ascii_case(tokens[open - 1].text, &["where"])));
            parents.push(std::mem::replace(
                &mut active,
                Alternatives {
                    positive,
                    ..Default::default()
                },
            ));
        }
        ModuleSelectorSite::Leave => {
            if let Some(parent) = parents.pop() {
                let child = std::mem::replace(&mut active, parent);
                if active.required.is_empty() {
                    active.required = child.finish();
                }
            } else {
                supported = false
            }
        }
        ModuleSelectorSite::Separator => active.finish_branch(),
        ModuleSelectorSite::Class(i, _) => {
            let site = CssClassSiteV0 {
                range: tokens[i].range,
                global: false,
                definition: true,
            };
            local_sites.push(site);
            if active.required.is_empty() {
                active.required.push(site)
            }
        }
        ModuleSelectorSite::Opaque => supported = false,
        _ => (),
    });
    if !balanced || !parents.is_empty() {
        return None;
    }
    let owners = if supported { active.finish() } else { vec![] };
    Some(CssSelectorBranchV0 {
        range,
        owners,
        local_sites,
    })
}

/// Every selector in a comma list needs a binding. Keep established
/// descendant/suffix ownership, falling back to positive alternatives for
/// functional selectors. A partial list must not become a complete edge.
pub(super) fn composition_owners(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    parents: &[SelectorBranch],
) -> Vec<SelectorBranch> {
    let mut branches = Vec::new();
    for (first, last) in split_selector_groups(tokens, start, end) {
        let direct = resolve_selector_group(tokens, first, last, parents);
        if !direct.is_empty() {
            branches.extend(direct);
            continue;
        }
        if first == last {
            return vec![];
        }
        let range =
            usize::from(tokens[first].range.start())..usize::from(tokens[last - 1].range.end());
        let Some(owners) = selector_branch(tokens, first, last, range)
            .map(|branch| branch.owners)
            .filter(|o| !o.is_empty())
        else {
            return vec![];
        };
        for site in owners {
            let Ok(i) =
                tokens[first..last].binary_search_by_key(&site.range.start(), |t| t.range.start())
            else {
                return vec![];
            };
            branches.push(SelectorBranch {
                name: tokens[first + i].text.to_string(),
                range: site.range,
                suffix_target: false,
                bem_base: false,
                suffixed: false,
                nested_safety: "flat",
            });
        }
    }
    branches
}

enum ModuleSelectorSite {
    Enter { open: usize, scope: bool },
    Leave,
    Separator,
    BranchEnd { local: bool },
    Opaque,
    Class(usize, bool),
    GlobalClass(usize),
    Marker(TextRange),
}

/// Each comma starts in its enclosing list's initial mode. In particular
/// a bare :global is local to the branch, not the remainder of the rule.
/// Keep the same token walk for the exported names and emitted selectors.
fn visit_module_selector(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    module: bool,
    mut emit: impl FnMut(ModuleSelectorSite),
) -> bool {
    let mut balanced = true;
    let mut local = true;
    let mut initial = true;
    let mut nested = 0usize;
    let mut parents = Vec::new();
    let mut brackets = 0usize;
    let mut index = start;
    while index < end {
        let token = &tokens[index];
        match token.kind {
            SyntaxKind::LeftBracket => brackets += 1,
            SyntaxKind::RightBracket => {
                balanced &= brackets > 0;
                brackets = brackets.saturating_sub(1);
            }
            _ if brackets > 0 => {}
            SyntaxKind::LeftParen => {
                emit(ModuleSelectorSite::Enter {
                    open: index,
                    scope: false,
                });
                parents.push((local, initial, false));
                nested += 1;
                initial = local;
            }
            SyntaxKind::RightParen => {
                if let Some((outside, base, marker)) = parents.pop() {
                    if marker {
                        emit(ModuleSelectorSite::Marker(token.range));
                    } else {
                        nested -= 1;
                    }
                    emit(ModuleSelectorSite::Leave);
                    local = outside;
                    initial = base;
                } else {
                    balanced = false;
                }
            }
            SyntaxKind::Comma => {
                if parents.is_empty() {
                    emit(ModuleSelectorSite::BranchEnd { local });
                }
                emit(ModuleSelectorSite::Separator);
                local = initial;
            }
            SyntaxKind::Ampersand
            | SyntaxKind::DoubleAmpersand
            | SyntaxKind::ScssInterpolationStart
            | SyntaxKind::LessInterpolationStart
            | SyntaxKind::TemplateInterpolationStart
            | SyntaxKind::LeftBrace
            | SyntaxKind::RightBrace
            | SyntaxKind::Semicolon
            | SyntaxKind::BadString
            | SyntaxKind::BadUrl => emit(ModuleSelectorSite::Opaque),
            SyntaxKind::Colon => {
                if let Some(mode) = css_module_scope_marker_after_colon(tokens, index, end) {
                    let name = skip_trivia_tokens(tokens, index + 1, end);
                    let open = name + 1;
                    let function = open < end && tokens[open].kind == SyntaxKind::LeftParen;
                    if function {
                        emit(ModuleSelectorSite::Enter { open, scope: true });
                        parents.push((local, initial, true));
                        initial = mode == "local";
                    }
                    local = mode == "local";
                    index = if function { open } else { name };
                    emit(ModuleSelectorSite::Marker(TextRange::new(
                        token.range.start(),
                        tokens[index].range.end(),
                    )));
                }
            }
            SyntaxKind::Dot if module || (local && nested == 0) => {
                let name = skip_trivia_tokens(tokens, index + 1, end);
                if name < end
                    && matches!(
                        tokens[name].kind,
                        SyntaxKind::Ident | SyntaxKind::CustomPropertyName
                    )
                {
                    emit(if local {
                        ModuleSelectorSite::Class(name, nested > 0)
                    } else {
                        ModuleSelectorSite::GlobalClass(name)
                    });
                } else {
                    emit(ModuleSelectorSite::Opaque);
                }
            }
            _ => {}
        }
        index += 1;
    }
    emit(ModuleSelectorSite::BranchEnd { local });
    balanced && brackets == 0 && parents.is_empty()
}

/// Non-overlapping sites in a selector or @scope prelude, in source order.
/// A class range excludes the dot. Scope markers include only the delimiters
/// and mode names, never their inner selectors or adjacent combinators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CssModuleSelectorSiteV0 {
    LocalClass(std::ops::Range<usize>),
    ScopeMarker(std::ops::Range<usize>),
}
pub fn css_module_selector_sites(
    selector: &str,
    dialect: crate::StyleDialect,
) -> Vec<CssModuleSelectorSiteV0> {
    let (tokens, _) = crate::tokenize(selector, &crate::BuiltinDialectExtension::new(dialect));
    let mut result = Vec::new();
    let offsets = |range: TextRange| usize::from(range.start())..usize::from(range.end());
    visit_module_selector(&tokens, 0, tokens.len(), true, |site| {
        result.push(match site {
            ModuleSelectorSite::Class(i, _) => {
                CssModuleSelectorSiteV0::LocalClass(offsets(tokens[i].range))
            }
            ModuleSelectorSite::Marker(range) => {
                CssModuleSelectorSiteV0::ScopeMarker(offsets(range))
            }
            _ => return,
        })
    });
    result
}

fn collect_local_function_id_selector_facts_from_header(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Vec<(String, TextRange)> {
    let mut ids = Vec::new();
    let mut index = start;
    while index < end {
        if tokens[index].kind == SyntaxKind::Colon
            && let Some(scope) = next_non_trivia_token_until(tokens, index + 1, end)
            && scope.kind == SyntaxKind::Ident
            && scope.text == "local"
            && let Some(open) = next_non_trivia_token_after_range(tokens, scope.range, end)
            && open.kind == SyntaxKind::LeftParen
            && let Some(close) = matching_right_paren_from_range(tokens, open.range, end)
        {
            ids.extend(collect_id_selector_facts_from_header(
                tokens,
                token_index_by_range(tokens, open.range).map_or(index + 1, |value| value + 1),
                close,
            ));
            index = close.saturating_add(1);
            continue;
        }
        index += 1;
    }
    ids
}

/// Resolve the owner set for a selector in isolation. Nested suffixes
/// requiring parent context deliberately do not create a binding here.
pub fn css_module_composition_owners(
    selector: &str,
    dialect: crate::StyleDialect,
) -> Option<Vec<String>> {
    let (tokens, errors) = crate::tokenize(selector, &crate::BuiltinDialectExtension::new(dialect));
    if !errors.is_empty() || tokens.is_empty() {
        return None;
    }
    let owners = composition_owners(&tokens, 0, tokens.len(), &[]);
    (!owners.is_empty()).then(|| owners.into_iter().map(|o| o.name).collect())
}

/// Scope inherited by children of a rule. A possible global branch
/// prevents deletion. Only a bare wrapper can itself be erased. An
/// at-rule with a selector retains the at-rule even for a bare marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CssModuleNestedScopeV0 {
    LocalWrapper,
    GlobalWrapper,
    LocalAtRule,
    GlobalAtRule,
    MayBeGlobal,
}

impl CssModuleNestedScopeV0 {
    pub fn from_prelude(selector: &str, dialect: crate::StyleDialect) -> Option<Self> {
        if !selector.contains(':') {
            return None;
        }
        let (tokens, errors) =
            crate::tokenize(selector, &crate::BuiltinDialectExtension::new(dialect));
        let mut start = skip_trivia_tokens(&tokens, 0, tokens.len());
        let at_rule = tokens
            .get(start)
            .is_some_and(|t| t.kind == SyntaxKind::AtKeyword);
        if at_rule {
            let nest = crate::matches_ignore_ascii_case(tokens[start].text, &["@nest"]);
            let escape = if matches!(
                dialect,
                crate::StyleDialect::Scss | crate::StyleDialect::Sass
            ) && let Some(directive) =
                crate::SassAtRootV0::from_tokens(&tokens[start..])
            {
                // An unresolved escape can introduce a global branch even
                // when its enclosing class is dead. It cannot prove local
                // ownership for any descendant.
                if directive.unresolved {
                    return Some(Self::MayBeGlobal);
                }
                !directive.selector_members.is_empty()
            } else {
                false
            };
            if !nest && !escape {
                return None;
            }
            start += 1;
        }
        if !errors.is_empty() {
            return Some(Self::MayBeGlobal);
        }
        if let Some(marker) = css_module_block_scope_marker_in_header(&tokens, start, tokens.len())
        {
            return Some(match (marker == "global", at_rule) {
                (true, false) => Self::GlobalWrapper,
                (false, false) => Self::LocalWrapper,
                (true, true) => Self::GlobalAtRule,
                (false, true) => Self::LocalAtRule,
            });
        }
        let mut global = false;
        let balanced = visit_module_selector(&tokens, start, tokens.len(), true, |event| {
            if let ModuleSelectorSite::BranchEnd { local: false } = event {
                global = true;
            }
        });
        (!balanced || global).then_some(Self::MayBeGlobal)
    }
}

/// A bare scope block marker, allowing CSS trivia around the tokens.
pub fn css_module_scope_header(
    selector: &str,
    dialect: crate::StyleDialect,
) -> Option<&'static str> {
    match CssModuleNestedScopeV0::from_prelude(selector, dialect)? {
        CssModuleNestedScopeV0::LocalWrapper => Some("local"),
        CssModuleNestedScopeV0::GlobalWrapper => Some("global"),
        _ => None,
    }
}

pub(crate) fn css_module_block_scope_marker_in_header(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Option<&'static str> {
    if next_non_trivia_token_until(tokens, start, end)
        .is_some_and(|token| token.kind == SyntaxKind::AtKeyword)
    {
        return None;
    }

    let scope = css_module_scope_marker_after_colon(tokens, start, end)?;
    let colon = skip_trivia_tokens(tokens, start, end);
    let ident = skip_trivia_tokens(tokens, colon + 1, end);
    (skip_trivia_tokens(tokens, ident + 1, end) == end).then_some(scope)
}

pub(crate) fn css_module_header_is_global_only(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> bool {
    if next_non_trivia_token_until(tokens, start, end)
        .is_some_and(|token| token.kind == SyntaxKind::AtKeyword)
    {
        return false;
    }
    css_module_header_contains_scope(tokens, start, end, "global")
        && collect_class_selector_names_from_header(tokens, start, end).is_empty()
}

fn css_module_header_contains_scope(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    expected_scope: &str,
) -> bool {
    let mut index = start;
    while index < end {
        if tokens[index].kind == SyntaxKind::Colon
            && let Some(scope) = next_non_trivia_token_until(tokens, index + 1, end)
            && scope.kind == SyntaxKind::Ident
            && scope.text == expected_scope
        {
            return true;
        }
        index += 1;
    }
    false
}

fn css_module_scope_marker_after_colon(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Option<&'static str> {
    let colon = skip_trivia_tokens(tokens, start, end);
    if tokens.get(colon)?.kind != SyntaxKind::Colon {
        return None;
    }
    let scope = next_non_trivia_token_until(tokens, colon + 1, end)?;
    if scope.kind != SyntaxKind::Ident {
        return None;
    }
    match scope.text {
        "global" => Some("global"),
        "local" => Some("local"),
        _ => None,
    }
}

fn collect_id_selector_facts_from_header(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Vec<(String, TextRange)> {
    let mut names = Vec::new();
    let mut index = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        let token = tokens[index];
        if paren_depth == 0 && bracket_depth == 0 && token.kind == SyntaxKind::Hash {
            names.push((token.text.trim_start_matches('#').to_string(), token.range));
        }
        index += 1;
    }
    names
}

fn collect_placeholder_selector_facts_from_header(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Vec<(String, TextRange)> {
    let mut names = Vec::new();
    let mut index = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        let token = tokens[index];
        if paren_depth == 0 && bracket_depth == 0 && token.kind == SyntaxKind::ScssPlaceholder {
            names.push((token.text.trim_start_matches('%').to_string(), token.range));
        }
        index += 1;
    }
    names
}
