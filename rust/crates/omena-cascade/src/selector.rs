//! Selector-context witnesses for cascade-aware diagnostics and transforms.
//!
//! This module exposes conservative selector matching over explicit element
//! signatures. Unsupported selector branches become witness data instead of
//! silent acceptance so proof consumers can block unsafe rewrites.

use std::collections::BTreeSet;

use omena_parser::{LexedToken, StyleDialect, lex};
use omena_syntax::{
    SyntaxKind as K,
    ident::{
        CanonicalIdKeyV0, CanonicalTypeSelectorKeyV0, ClassNameV0, decode_css_identifier_escapes,
    },
};

use crate::{
    ElementIdentityV0, ElementSignature, ScopeProximityStatusV0, ScopeProximityV0,
    SelectorContextMatchKind, SelectorContextWitness, SelectorFunctionalPseudoConstraintV0,
    SelectorMatchReason, SelectorMatchVerdict, SelectorMatchWitness, SelectorSignature,
    Specificity, SpecificityExactnessV0,
};

pub fn scope_proximity_from_ancestor_signatures(
    scope_root_selector: &str,
    elements: &[(ElementIdentityV0, ElementSignature)],
    parent_chain_complete: bool,
) -> ScopeProximityV0 {
    let mut saw_unsupported = false;
    for (distance, (identity, signature)) in elements.iter().enumerate() {
        let witness = selector_match_witness(scope_root_selector, signature);
        match witness.verdict {
            SelectorMatchVerdict::Yes => {
                return ScopeProximityV0 {
                    status: ScopeProximityStatusV0::Known,
                    distance: Some(distance.min(u32::MAX as usize) as u32),
                    matched_root: Some(identity.clone()),
                    examined_element_count: distance.saturating_add(1),
                };
            }
            SelectorMatchVerdict::Maybe => saw_unsupported = true,
            SelectorMatchVerdict::No => {}
        }
    }

    let status = if !parent_chain_complete {
        ScopeProximityStatusV0::IncompleteParentChain
    } else if saw_unsupported {
        ScopeProximityStatusV0::UnsupportedRootSelector
    } else {
        ScopeProximityStatusV0::NoMatchingRoot
    };
    ScopeProximityV0 {
        status,
        distance: None,
        matched_root: None,
        examined_element_count: elements.len(),
    }
}

pub fn selector_context_witness(
    declaration_selectors: &[String],
    reference_selectors: &[String],
) -> SelectorContextWitness {
    if declaration_selectors.is_empty() {
        return SelectorContextWitness {
            kind: SelectorContextMatchKind::Global,
            verdict: SelectorMatchVerdict::Yes,
            matched: true,
            rank: 1,
            declaration_selector: None,
            reference_selector: None,
        };
    }

    let mut best = SelectorContextWitness::no_match();
    for declaration_selector in declaration_selectors {
        let candidate = selector_context_witness_for_declaration(
            declaration_selector.as_str(),
            reference_selectors,
        );
        if candidate.rank > best.rank {
            best = candidate;
        }
    }
    best
}

pub fn selector_context_witness_for_declaration(
    declaration_selector: &str,
    reference_selectors: &[String],
) -> SelectorContextWitness {
    if declaration_selector == ":root" {
        return SelectorContextWitness {
            kind: SelectorContextMatchKind::Root,
            verdict: SelectorMatchVerdict::Yes,
            matched: true,
            rank: 1,
            declaration_selector: Some(declaration_selector.to_string()),
            reference_selector: None,
        };
    }

    for reference_selector in reference_selectors {
        if reference_selector == declaration_selector {
            return SelectorContextWitness {
                kind: SelectorContextMatchKind::Exact,
                verdict: SelectorMatchVerdict::Yes,
                matched: true,
                rank: 3,
                declaration_selector: Some(declaration_selector.to_string()),
                reference_selector: Some(reference_selector.clone()),
            };
        }
    }

    let mut approximate_reference_selector = None;
    for reference_selector in reference_selectors {
        match selector_context_component_verdict(reference_selector, declaration_selector) {
            SelectorMatchVerdict::Yes => {
                return SelectorContextWitness {
                    kind: SelectorContextMatchKind::ContainsSelector,
                    verdict: SelectorMatchVerdict::Yes,
                    matched: true,
                    rank: 2,
                    declaration_selector: Some(declaration_selector.to_string()),
                    reference_selector: Some(reference_selector.clone()),
                };
            }
            SelectorMatchVerdict::Maybe => {
                approximate_reference_selector.get_or_insert_with(|| reference_selector.clone());
            }
            SelectorMatchVerdict::No => {}
        }
    }

    if let Some(reference_selector) = approximate_reference_selector {
        return SelectorContextWitness {
            kind: SelectorContextMatchKind::ApproximateSelector,
            verdict: SelectorMatchVerdict::Maybe,
            matched: true,
            rank: 1,
            declaration_selector: Some(declaration_selector.to_string()),
            reference_selector: Some(reference_selector),
        };
    }

    SelectorContextWitness {
        kind: SelectorContextMatchKind::NoMatch,
        verdict: SelectorMatchVerdict::No,
        matched: false,
        rank: 0,
        declaration_selector: Some(declaration_selector.to_string()),
        reference_selector: None,
    }
}

fn selector_context_component_verdict(
    reference_selector: &str,
    declaration_selector: &str,
) -> SelectorMatchVerdict {
    if parse_simple_selector_signature(declaration_selector).is_none() {
        return SelectorMatchVerdict::Maybe;
    }

    let branches = split_selector_list(reference_selector);
    if branches.is_empty() {
        return SelectorMatchVerdict::Maybe;
    }

    let mut saw_unmodeled_component = false;
    for branch in branches {
        let components = split_complex_selector_components(&branch);
        if components.is_empty() {
            saw_unmodeled_component = true;
            continue;
        }
        for component in components {
            if component == declaration_selector {
                return SelectorMatchVerdict::Yes;
            }
            if parse_simple_selector_signature(&component).is_none() {
                saw_unmodeled_component = true;
            }
        }
    }

    if saw_unmodeled_component {
        SelectorMatchVerdict::Maybe
    } else {
        SelectorMatchVerdict::No
    }
}

// Delimiters in strings, comments and escapes never become selector syntax.
// The same boundary determines list members, combinators and pseudo arguments.
fn split_selector_parts(selector: &str, list: bool) -> Vec<String> {
    let lexed = lex(selector, StyleDialect::Css);
    if !lexed.errors().is_empty() {
        return Vec::new();
    }
    let tokens = lexed.tokens();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        if matches!(token.kind, K::LeftParen | K::LeftBracket) {
            let Some(close) = matching_close(tokens, i) else {
                return Vec::new();
            };
            i = close + 1;
            continue;
        }
        if matches!(token.kind, K::RightParen | K::RightBracket) {
            return Vec::new();
        }
        let separator = if list {
            token.kind == K::Comma
        } else {
            matches!(
                token.kind,
                K::Whitespace | K::GreaterThan | K::Plus | K::Tilde
            )
        };
        if separator {
            if list
                && selector[start..usize::from(token.range.start())]
                    .trim_ascii()
                    .is_empty()
            {
                return Vec::new();
            }
            push_selector_component(
                selector,
                start,
                usize::from(token.range.start()),
                &mut parts,
            );
            start = usize::from(token.range.end());
        }
        i += 1;
    }
    if list && selector[start..].trim_ascii().is_empty() {
        return Vec::new();
    }
    push_selector_component(selector, start, selector.len(), &mut parts);
    parts
}

fn matching_close(tokens: &[LexedToken], index: usize) -> Option<usize> {
    let mut stack = Vec::new();
    for (i, token) in tokens.iter().enumerate().skip(index) {
        match token.kind {
            K::LeftBracket => stack.push(K::RightBracket),
            K::LeftParen => stack.push(K::RightParen),
            K::RightBracket | K::RightParen => {
                if stack.pop()? != token.kind {
                    return None;
                }
                if stack.is_empty() {
                    return Some(i);
                }
            }
            _ => (),
        }
    }
    None
}

fn split_complex_selector_components(selector: &str) -> Vec<String> {
    split_selector_parts(selector, false)
}

fn split_selector_list(selector: &str) -> Vec<String> {
    split_selector_parts(selector, true)
}

fn push_selector_component(selector: &str, start: usize, end: usize, components: &mut Vec<String>) {
    let component = selector[start..end].trim_ascii();
    if !component.is_empty() {
        components.push(component.to_string());
    }
}

pub fn selector_match_witness(selector: &str, element: &ElementSignature) -> SelectorMatchWitness {
    PreparedSelectorV0::new(selector).match_witness(element)
}

/// Parsed selector evidence reusable across elements in a single cascade comparison.
/// A selector list is not a single compound, even when one branch is unsupported.
#[derive(Debug)]
pub struct PreparedSelectorV0 {
    source: String,
    branches: Vec<PreparedBranch>,
    simple: bool,
}

#[derive(Debug)]
struct PreparedBranch {
    source: String,
    signature: Option<SelectorSignature>,
    lossy: bool,
}

impl PreparedBranch {
    fn new(source: String, signature: Option<SelectorSignature>) -> Self {
        let lossy = signature
            .as_ref()
            .is_some_and(selector_signature_has_lossy_co_match_constraints);
        Self {
            source,
            signature,
            lossy,
        }
    }
}

impl PreparedSelectorV0 {
    pub fn new(selector: &str) -> Self {
        // A single unescaped class is already a complete identifier. Escapes,
        // comments, punctuation and all other compounds stay with the CSS lexer.
        let source = selector.trim_ascii();
        let simple = if let Some(class) = source
            .strip_prefix('.')
            .filter(|name| omena_syntax::ident::is_safe_css_identifier(name))
        {
            Some(SelectorSignature {
                selector: source.to_owned(),
                required_tag: None,
                required_id: None,
                required_classes: BTreeSet::from([ClassNameV0::new(class).canonical_key()]),
                required_attributes: BTreeSet::new(),
                required_pseudo_states: BTreeSet::new(),
                functional_pseudo_constraints: Vec::new(),
                specificity: Specificity {
                    classes: 1,
                    ..Specificity::ZERO
                },
                specificity_exactness: SpecificityExactnessV0::Exact,
            })
        } else {
            parse_simple_selector_signature(source)
        };
        let is_simple = simple.is_some();
        let branches = if is_simple {
            vec![PreparedBranch::new(
                selector.trim_ascii().to_owned(),
                simple,
            )]
        } else {
            split_selector_list(selector)
                .into_iter()
                .map(|branch| {
                    let signature = parse_simple_selector_signature(&branch);
                    PreparedBranch::new(branch, signature)
                })
                .collect()
        };
        Self {
            source: selector.to_owned(),
            branches,
            simple: is_simple,
        }
    }

    pub fn simple_signature(&self) -> Option<&SelectorSignature> {
        if self.simple {
            self.branches[0].signature.as_ref()
        } else {
            None
        }
    }

    /// Only an exact element lacking this class can be excluded before matching.
    /// Lossy selectors may still contribute a Maybe even if a class is absent.
    pub fn required_class_for_exact_match(
        &self,
    ) -> Option<&omena_syntax::ident::CanonicalClassKeyV0> {
        let signature = self.simple_signature()?;
        if self.branches[0].lossy {
            return None;
        }
        signature.required_classes.first()
    }

    pub fn match_witness(&self, element: &ElementSignature) -> SelectorMatchWitness {
        let selector = self.source.as_str();
        let branches = &self.branches;
        if let [branch] = branches.as_slice() {
            let mut witness = selector_match_branch_witness(branch, element);
            witness.selector.clone_from(&self.source);
            return witness;
        }
        let witnesses = branches
            .iter()
            .map(|branch| selector_match_branch_witness(branch, element))
            .collect::<Vec<_>>();
        select_branch_witness(selector, witnesses)
    }
}

fn select_branch_witness(
    selector: &str,
    mut witnesses: Vec<SelectorMatchWitness>,
) -> SelectorMatchWitness {
    let branch_count = witnesses.len();
    let yes = strongest_by_verdict(&witnesses, SelectorMatchVerdict::Yes);
    if let Some(index) = yes {
        let mut witness = witnesses.remove(index);
        witness.selector = selector.to_string();
        if branch_count > 1 {
            witness.reason = SelectorMatchReason::SelectorList;
            witness.unsupported_branches = witnesses
                .into_iter()
                .flat_map(|witness| witness.unsupported_branches)
                .collect();
        }
        return witness;
    }

    let maybe = strongest_by_verdict(&witnesses, SelectorMatchVerdict::Maybe);
    if let Some(index) = maybe {
        let mut witness = witnesses.remove(index);
        witness.selector = selector.to_string();
        if branch_count > 1 {
            witness.reason = SelectorMatchReason::SelectorList;
            witness.unsupported_branches = witnesses
                .into_iter()
                .flat_map(|witness| witness.unsupported_branches)
                .collect();
        }
        return witness;
    }

    let mut witness = witnesses
        .into_iter()
        .max_by(|left, right| left.specificity.cmp(&right.specificity))
        .unwrap_or_else(|| SelectorMatchWitness::unsupported(selector));
    witness.selector = selector.to_string();
    if branch_count > 1 {
        witness.reason = SelectorMatchReason::SelectorList;
    }
    witness
}

pub fn parse_simple_selector_signature(selector: &str) -> Option<SelectorSignature> {
    parse_simple_selector_signature_inner(selector.trim_ascii(), 0, false)
}

pub fn selector_co_match_verdict(
    left_selector: &str,
    right_selector: &str,
) -> SelectorMatchVerdict {
    match (
        parse_simple_selector_signature(left_selector),
        parse_simple_selector_signature(right_selector),
    ) {
        (Some(left), Some(right)) => selector_signature_co_match_verdict(&left, &right),
        _ => SelectorMatchVerdict::Maybe,
    }
}

pub fn selector_signature_co_match_verdict(
    left: &SelectorSignature,
    right: &SelectorSignature,
) -> SelectorMatchVerdict {
    if left
        .required_tag
        .as_ref()
        .zip(right.required_tag.as_ref())
        .is_some_and(|(left, right)| !left.as_str().eq_ignore_ascii_case(right.as_str()))
    {
        return SelectorMatchVerdict::No;
    }
    if left
        .required_id
        .as_ref()
        .zip(right.required_id.as_ref())
        .is_some_and(|(left, right)| left != right)
    {
        return SelectorMatchVerdict::No;
    }
    if left
        .required_tag
        .as_ref()
        .zip(right.required_tag.as_ref())
        .is_some_and(|(l, r)| l != r)
        || selector_signature_has_lossy_co_match_constraints(left)
        || selector_signature_has_lossy_co_match_constraints(right)
    {
        return SelectorMatchVerdict::Maybe;
    }

    SelectorMatchVerdict::Yes
}

fn selector_signature_has_lossy_co_match_constraints(signature: &SelectorSignature) -> bool {
    (signature.selector.contains('[')
        && selector_has_attribute_value_or_modifier(signature.selector.as_str()))
        || !signature.functional_pseudo_constraints.is_empty()
        || signature.selector.contains("::")
        || signature.specificity_exactness == SpecificityExactnessV0::Inexact
}

fn selector_match_branch_witness(
    branch: &PreparedBranch,
    element: &ElementSignature,
) -> SelectorMatchWitness {
    let selector = branch.source.as_str();
    let Some(signature) = &branch.signature else {
        return SelectorMatchWitness::unsupported(selector);
    };

    let mut witness = SelectorMatchWitness {
        selector: selector.to_string(),
        matched_branch: Some(selector.to_string()),
        verdict: SelectorMatchVerdict::Yes,
        reason: if signature.required_tag.is_none()
            && signature.required_id.is_none()
            && signature.required_classes.is_empty()
            && signature.required_attributes.is_empty()
            && signature.required_pseudo_states.is_empty()
            && signature.functional_pseudo_constraints.is_empty()
        {
            SelectorMatchReason::Universal
        } else {
            SelectorMatchReason::SimpleCompound
        },
        specificity: signature.specificity,
        specificity_exactness: signature.specificity_exactness,
        missing_tag: None,
        missing_id: None,
        missing_classes: BTreeSet::new(),
        missing_attributes: BTreeSet::new(),
        missing_pseudo_states: BTreeSet::new(),
        unsupported_branches: Vec::new(),
    };

    if let Some(required_tag) = &signature.required_tag {
        match element.tag.as_ref() {
            Some(tag) if tag == required_tag => {}
            Some(tag) if tag.as_str().eq_ignore_ascii_case(required_tag.as_str()) => {
                witness.verdict = SelectorMatchVerdict::Maybe;
                witness.reason = SelectorMatchReason::UnsupportedSelector;
            }
            _ if !element.tag_is_exact => {
                witness.verdict = SelectorMatchVerdict::Maybe;
                witness.reason = SelectorMatchReason::MissingTag;
                witness.missing_tag = Some(required_tag.as_str().to_string());
            }
            _ => {
                witness.verdict = SelectorMatchVerdict::No;
                witness.reason = SelectorMatchReason::MissingTag;
                witness.missing_tag = Some(required_tag.as_str().to_string());
            }
        }
    }

    if let Some(required_id) = &signature.required_id {
        match element.id.as_ref() {
            Some(id) if id == required_id => {}
            _ if !element.id_is_exact && witness.verdict != SelectorMatchVerdict::No => {
                witness.verdict = SelectorMatchVerdict::Maybe;
                witness.reason = SelectorMatchReason::MissingId;
                witness.missing_id = Some(required_id.as_str().to_string());
            }
            _ => {
                witness.verdict = SelectorMatchVerdict::No;
                witness.reason = SelectorMatchReason::MissingId;
                witness.missing_id = Some(required_id.as_str().to_string());
            }
        }
    }

    for required_class in &signature.required_classes {
        if element.classes.contains(required_class) {
            continue;
        }
        if !element.classes_are_exact && witness.verdict != SelectorMatchVerdict::No {
            witness.verdict = SelectorMatchVerdict::Maybe;
        } else {
            witness.verdict = SelectorMatchVerdict::No;
        }
        witness.reason = SelectorMatchReason::MissingClass;
        witness
            .missing_classes
            .insert(required_class.as_str().to_string());
    }

    for required_attribute in &signature.required_attributes {
        if element.attributes.contains(required_attribute) {
            continue;
        }
        if !element.attributes_are_exact && witness.verdict != SelectorMatchVerdict::No {
            witness.verdict = SelectorMatchVerdict::Maybe;
        } else {
            witness.verdict = SelectorMatchVerdict::No;
        }
        witness.reason = SelectorMatchReason::MissingAttribute;
        witness
            .missing_attributes
            .insert(required_attribute.clone());
    }

    for required_pseudo_state in &signature.required_pseudo_states {
        if element.pseudo_states.contains(required_pseudo_state) {
            continue;
        }
        if !element.pseudo_states_are_exact && witness.verdict != SelectorMatchVerdict::No {
            witness.verdict = SelectorMatchVerdict::Maybe;
        } else {
            witness.verdict = SelectorMatchVerdict::No;
        }
        witness.reason = SelectorMatchReason::MissingPseudoState;
        witness
            .missing_pseudo_states
            .insert(required_pseudo_state.clone());
    }

    if branch.lossy {
        witness.verdict = SelectorMatchVerdict::Maybe;
        witness.reason = SelectorMatchReason::UnsupportedSelector;
        witness.unsupported_branches.push(selector.to_string());
    }

    witness
}

fn strongest_by_verdict(
    witnesses: &[SelectorMatchWitness],
    verdict: SelectorMatchVerdict,
) -> Option<usize> {
    witnesses
        .iter()
        .enumerate()
        .filter(|(_, witness)| witness.verdict == verdict)
        .max_by(|(_, left), (_, right)| left.specificity.cmp(&right.specificity))
        .map(|(index, _)| index)
}

fn parse_simple_selector_signature_inner(
    selector: &str,
    depth: usize,
    in_has: bool,
) -> Option<SelectorSignature> {
    if selector.is_empty() || depth > 48 {
        return None;
    }
    let lexed = lex(selector, StyleDialect::Css);
    if !lexed.errors().is_empty() {
        return None;
    }
    let tokens = lexed.tokens();
    if tokens.is_empty() {
        return None;
    }
    let mut required_tag = None;
    let mut required_id = None;
    let mut required_classes = BTreeSet::new();
    let mut required_attributes = BTreeSet::new();
    let mut required_pseudo_states = BTreeSet::new();
    let mut functional_pseudo_constraints = Vec::new();
    let mut specificity = Specificity::ZERO;
    let mut specificity_exactness = SpecificityExactnessV0::Exact;
    let mut index = 0;
    let mut saw_subject = false;
    while let Some(token) = tokens.get(index) {
        match token.kind {
            K::BlockComment => {
                index += 1;
                continue;
            }
            K::Star if !saw_subject => {}
            K::Dot => {
                index += 1;
                let name = identifier(tokens.get(index)?)?;
                specificity.classes += 1;
                required_classes.insert(ClassNameV0::new(name).canonical_key());
            }
            K::Hash => {
                let name = token.text.strip_prefix('#')?;
                let key = CanonicalIdKeyV0::from_authored(name);
                if required_id.as_ref().is_some_and(|id| id != &key) {
                    return None;
                }
                required_id = Some(key);
                specificity.ids += 1;
            }
            K::LeftBracket => {
                let close = matching_close(tokens, index)?;
                let mut parts = tokens[index + 1..close]
                    .iter()
                    .filter(|t| !t.kind.is_trivia());
                let name = identifier(parts.next()?)?;
                if parts.next().is_some_and(|t| t.kind == K::Pipe) {
                    return None;
                }
                required_attributes.insert(decode_css_identifier_escapes(name).into_owned());
                specificity.classes += 1;
                index = close;
            }
            K::Colon | K::DoubleColon => {
                index += 1;
                let name =
                    decode_css_identifier_escapes(identifier(tokens.get(index)?)?).into_owned();
                if token.kind == K::DoubleColon {
                    // A forgiving list can discard this argument while
                    // retaining the rest. Its maximum is then target-dependent.
                    if depth > 0 {
                        specificity_exactness = SpecificityExactnessV0::Inexact;
                    }
                    specificity.elements += 1;
                } else if tokens
                    .get(index + 1)
                    .is_some_and(|t| t.kind == K::LeftParen)
                {
                    let open = index + 1;
                    let close = matching_close(tokens, open)?;
                    let arguments = selector[usize::from(tokens[open].range.end())
                        ..usize::from(tokens[close].range.start())]
                        .to_string();
                    let (arg, exactness) =
                        functional_pseudo_specificity(&name, &arguments, depth + 1, in_has)?;
                    specificity.ids += arg.ids;
                    specificity.classes += arg.classes;
                    specificity.elements += arg.elements;
                    if exactness == SpecificityExactnessV0::Inexact {
                        specificity_exactness = exactness;
                    }
                    functional_pseudo_constraints
                        .push(SelectorFunctionalPseudoConstraintV0 { name, arguments });
                    index = close;
                } else if matches!(
                    name.to_ascii_lowercase().as_str(),
                    "before" | "after" | "first-line" | "first-letter"
                ) {
                    if depth > 0 {
                        specificity_exactness = SpecificityExactnessV0::Inexact;
                    }
                    specificity.elements += 1;
                    functional_pseudo_constraints.push(SelectorFunctionalPseudoConstraintV0 {
                        name,
                        arguments: String::new(),
                    });
                } else {
                    if depth > 0
                        && !matches!(
                            name.to_ascii_lowercase().as_str(),
                            "root"
                                | "scope"
                                | "first-child"
                                | "last-child"
                                | "only-child"
                                | "first-of-type"
                                | "last-of-type"
                                | "only-of-type"
                                | "empty"
                                | "checked"
                                | "active"
                                | "hover"
                                | "focus"
                                | "enabled"
                                | "disabled"
                                | "target"
                                | "link"
                                | "visited"
                        )
                    {
                        specificity_exactness = SpecificityExactnessV0::Inexact;
                    }
                    specificity.classes += 1;
                    required_pseudo_states.insert(name);
                }
            }
            K::Ident | K::CustomPropertyName if !saw_subject => {
                specificity.elements += 1;
                required_tag = Some(CanonicalTypeSelectorKeyV0::from_authored(&token.text));
            }
            _ => return None,
        }
        saw_subject = true;
        index += 1;
    }
    if !saw_subject {
        return None;
    }

    Some(SelectorSignature {
        selector: selector.to_string(),
        required_tag,
        required_id,
        required_classes,
        required_attributes,
        required_pseudo_states,
        functional_pseudo_constraints,
        specificity,
        specificity_exactness,
    })
}

fn identifier(token: &LexedToken) -> Option<&str> {
    matches!(token.kind, K::Ident | K::CustomPropertyName).then_some(token.text.as_str())
}

/// Specificity contribution of a functional pseudo-class per Selectors L4.
///
/// `:is()`/`:not()`/`:has()` contribute the specificity of their most specific
/// argument; `:where()` always contributes zero. Unknown functional
/// pseudo-classes return `None` so the caller keeps treating them as unsupported
/// rather than guessing.
//
// NOTE: recognizing `:has` here also lets the whole signature parse (the rule is
// no longer dropped), which sharpens the co-match verdict for a tag-mismatched
// `:has` pair (e.g. `a:has(.x)` vs `b:has(.x)`) from `Maybe` to `No`. That is an
// intentional precision gain: it only drops a spurious proof-obligation candidate,
// never turns an unsafe pair into a safe one.
fn functional_pseudo_specificity(
    name: &str,
    arguments: &str,
    depth: usize,
    in_has: bool,
) -> Option<(Specificity, SpecificityExactnessV0)> {
    match name.to_ascii_lowercase().as_str() {
        "where" => Some((Specificity::ZERO, SpecificityExactnessV0::Exact)),
        // A relational selector cannot contain another :has(), even
        // through :not() or an intermediate complex selector. In a forgiving
        // list a discarded branch must not contribute its numeric weight.
        "has" if in_has => Some((Specificity::ZERO, SpecificityExactnessV0::Inexact)),
        "has" => Some(most_specific_argument_specificity(
            arguments, depth, true, true,
        )),
        "is" | "not" | "matches" => Some(most_specific_argument_specificity(
            arguments, depth, in_has, false,
        )),
        _ => None,
    }
}

/// Highest specificity among a comma-separated complex-selector argument list.
/// The numeric estimate remains a useful lower bound for conservative filtering,
/// while exact ordering must also inspect the returned exactness marker.
fn most_specific_argument_specificity(
    arguments: &str,
    depth: usize,
    in_has: bool,
    relative: bool,
) -> (Specificity, SpecificityExactnessV0) {
    let branches = split_selector_list(arguments);
    if branches.is_empty() {
        return (Specificity::ZERO, SpecificityExactnessV0::Inexact);
    }

    let mut highest = Specificity::ZERO;
    let mut exactness = SpecificityExactnessV0::Exact;
    for branch in branches {
        // Component splitting discards empty and trailing combinators. Check
        // the complete branch before using a maximum for admission.
        // A leading combinator is legal only for a direct relative
        // selector of :has(). Nested :is() inherits the ban on :has(),
        // but does not inherit the relative grammar.
        let text = branch.trim_ascii();
        let subject = if relative {
            text.strip_prefix(['>', '+', '~'])
                .unwrap_or(text)
                .trim_ascii_start()
        } else {
            text
        };
        if !omena_parser::is_expanded_selector_branch(subject) {
            exactness = SpecificityExactnessV0::Inexact;
        }
        let (specificity, branch_exactness) =
            complex_selector_specificity(branch.as_str(), depth, in_has);
        highest = highest.max(specificity);
        if branch_exactness == SpecificityExactnessV0::Inexact {
            exactness = SpecificityExactnessV0::Inexact;
        }
    }
    (highest, exactness)
}

/// Exact author specificity for one expanded selector branch. A list
/// needs a matching branch before it has one rank for a particular subject.
pub fn exact_branch_specificity(selector: &str) -> Option<Specificity> {
    if split_selector_list(selector).len() != 1
        || !omena_parser::is_expanded_selector_branch(selector.trim_ascii())
    {
        return None;
    }
    let (specificity, exactness) = complex_selector_specificity(selector, 0, false);
    (exactness == SpecificityExactnessV0::Exact).then_some(specificity)
}

/// Compare expanded branches after removing one layer axis. Only valid
/// within one origin, importance, encapsulation and scoping context. Identical
/// branches share their specificity, even when its absolute value is unknown.
pub fn compare_unlayered_branches(
    left: &str,
    left_order: usize,
    right: &str,
    right_order: usize,
) -> Option<std::cmp::Ordering> {
    if left == right {
        return Some(left_order.cmp(&right_order));
    }
    let a = exact_branch_specificity(left)?;
    let b = exact_branch_specificity(right)?;
    Some((a, left_order).cmp(&(b, right_order)))
}

fn complex_selector_specificity(
    selector: &str,
    depth: usize,
    in_has: bool,
) -> (Specificity, SpecificityExactnessV0) {
    let components = split_complex_selector_components(selector);
    if components.is_empty() {
        return (Specificity::ZERO, SpecificityExactnessV0::Inexact);
    }

    let mut total = Specificity::ZERO;
    let mut exactness = SpecificityExactnessV0::Exact;
    for component in components {
        let Some(signature) =
            parse_simple_selector_signature_inner(component.as_str(), depth, in_has)
        else {
            exactness = SpecificityExactnessV0::Inexact;
            continue;
        };
        total.ids = total.ids.saturating_add(signature.specificity.ids);
        total.classes = total.classes.saturating_add(signature.specificity.classes);
        total.elements = total
            .elements
            .saturating_add(signature.specificity.elements);
        if signature.specificity_exactness == SpecificityExactnessV0::Inexact {
            exactness = SpecificityExactnessV0::Inexact;
        }
    }
    (total, exactness)
}

fn selector_has_attribute_value_or_modifier(selector: &str) -> bool {
    let lexed = lex(selector, StyleDialect::Css);
    let mut tokens = lexed.tokens().iter().filter(|t| !t.kind.is_trivia());
    while let Some(t) = tokens.next() {
        if t.kind == K::LeftBracket
            && (tokens.next().and_then(identifier).is_none()
                || tokens
                    .next()
                    .is_none_or(|part| part.kind != K::RightBracket))
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_matching_agrees_with_the_lexed_branches() {
        let mut open = ElementSignature::concrete(None::<String>, None::<String>, ["a"]);
        let closed = open.clone();
        open.classes_are_exact = false;
        for selector in [
            ".a",
            ".a.a",
            ".a.b",
            " .-a1 ",
            ".--",
            "._",
            ".-9",
            ".--x",
            ".9x",
            ".한글",
            ".\u{a0}x",
            ".\u{2003}x",
            ".x\u{85}",
            ".\u{3000}x",
            ".\u{202f}x",
            ".\u{205f}x",
            ".\u{2028}x",
            ".\u{200b}x",
            ".\u{feff}x",
            ".🚀",
            ".a/*x*/",
            ".b:hover",
            r".\61 ",
            r".a\,b",
            ".b:has(.a)",
            ".b::before",
            ".b:where(.a)",
            ".b[attr=v]",
            ".b,.a",
            ".a,.a:hover",
            ".b,",
            ".a)",
            "[",
            "",
            "*",
        ] {
            let plan = PreparedSelectorV0::new(selector);
            assert_eq!(
                plan.simple_signature(),
                parse_simple_selector_signature(selector).as_ref(),
                "{selector}"
            );
            for element in [&open, &closed] {
                let witnesses = split_selector_list(selector)
                    .into_iter()
                    .map(|source| {
                        let signature = parse_simple_selector_signature(&source);
                        selector_match_branch_witness(
                            &PreparedBranch::new(source, signature),
                            element,
                        )
                    })
                    .collect();
                let expected = select_branch_witness(selector, witnesses);
                assert_eq!(plan.match_witness(element), expected, "{selector}");
                if element.classes_are_exact
                    && plan
                        .required_class_for_exact_match()
                        .is_some_and(|key| !element.classes.contains(key))
                {
                    assert_eq!(expected.verdict, SelectorMatchVerdict::No, "{selector}");
                }
            }
        }
    }

    #[test]
    fn forgiving_list_arguments_need_complete_specificity() {
        for invalid in [
            "#hero:has(:has(.a))",
            "#hero:not(:has(:has(.a)))",
            "#hero:has(:not(:has(.a)))",
            "#hero:has(:is(> .x,.btn))",
            "#hero:has(> > .x)",
            "#hero::before",
            "#hero:before",
            "#hero:unknown",
            "#hero >",
            "#hero[data-x=]",
        ] {
            assert_eq!(
                exact_branch_specificity(&format!(":is({invalid},.btn)")),
                None,
                "{invalid}"
            );
        }
        assert_eq!(
            exact_branch_specificity(":is(#hero,.btn)"),
            Some(Specificity::new(1, 0, 0))
        );
    }
    #[test]
    fn delimiters_in_values_never_supply_subject_identity() {
        for (left, right) in [
            (r#"[data-x="]div[y"].btn"#, "span.btn"),
            (r##"#real[data-x="]#fake[y"]"##, "#real"),
            (r#":is([x=")div("])"#, "span"),
            (r#"[x=\]div\[]#id"#, "span#id"),
            ("DIV.btn", "div.btn"),
        ] {
            for (a, b) in [(left, right), (right, left)] {
                assert_eq!(
                    selector_co_match_verdict(a, b),
                    SelectorMatchVerdict::Maybe,
                    "{a} {b}"
                );
            }
        }
        let parsed = parse_simple_selector_signature(r##":is([x=", #fake > .y"], .a)"##);
        assert_eq!(
            parsed.map(|s| s.specificity),
            Some(Specificity::new(0, 1, 0))
        );
        assert_eq!(
            selector_co_match_verdict(r#"div[x="]span[y"]"#, "span"),
            SelectorMatchVerdict::No
        );
        let nested = format!("{}.a{}", ":is(".repeat(160), ")".repeat(160));
        assert!(
            parse_simple_selector_signature(&nested)
                .is_none_or(|s| s.specificity_exactness == SpecificityExactnessV0::Inexact)
        );
    }
}
