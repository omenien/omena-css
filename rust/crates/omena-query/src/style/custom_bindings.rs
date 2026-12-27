//! Select the complete local dependency cone under one guard assignment.
//! Never compute a var() against a union of different possible cascades.
use std::collections::{BTreeMap, BTreeSet};

use omena_cascade::{
    CascadeKey, CascadeValue as V, ComputedCustomBindingsV0, CustomBindingReasonV0 as Reason,
    CustomPropertyEnv as Env, CustomRegistrationV0, SelectorMatchVerdict,
    compute_custom_bindings_with_computation_v0, selector_co_match_verdict,
};
use omena_parser::ParserByteSpanV0;
use omena_query_checker_orchestrator::active_omena_checker_custom_property_registrations_v0;
use omena_query_core::compute_registered_tokens_v0;
use omena_query_transform_runner::parse_static_css_cascade_value;
use omena_syntax::ident::CanonicalCustomPropertyNameV0 as Key;

use super::cascade_checker::{
    QueryCheckerCascadeDeclaration as Decl, query_runtime_cascade_declaration_from_input,
    registration_inventory,
};

const MAX_GUARDS: usize = 8;
const MAX_BINDINGS: usize = 256;
// Distinct from the per-value expansion cap. A chain with 8 guards
// has 17-19 candidates and 256 arms. Keep the compact case under budget.
const MAX_WINNER_CHECKS: usize = 8192;

pub(super) fn validate(syntax: &str, text: &str) -> Option<bool> {
    use omena_cascade::RegisteredComputationV0 as C;
    match compute_registered_tokens_v0(syntax, text) {
        C::Computed(_) => Some(true),
        C::Invalid => Some(false),
        C::Unknown => None,
    }
}

pub(super) fn registrations(path: &str, source: &str) -> BTreeMap<Key, CustomRegistrationV0> {
    let (inputs, nested) = registration_inventory(path, source);
    registrations_from_inventory(&inputs, nested)
}

pub(super) fn registrations_from_inventory(
    inputs: &[omena_query_checker_orchestrator::OmenaCheckerCustomPropertyRegistrationInputV0],
    nested: BTreeSet<Key>,
) -> BTreeMap<Key, CustomRegistrationV0> {
    active_omena_checker_custom_property_registrations_v0(inputs)
        .into_iter()
        .map(|(key, r)| {
            let syntax = r.syntax.trim().trim_matches(['\'', '"']).to_owned();
            let initial = r
                .initial_value
                .as_deref()
                .map_or(
                    V::GuaranteedInvalid,
                    |text| match parse_static_css_cascade_value(text) {
                        Some(V::Literal(s)) => match compute_registered_tokens_v0(&syntax, &s) {
                            omena_cascade::RegisteredComputationV0::Computed(value) => {
                                V::Literal(value)
                            }
                            _ => V::Indeterminate,
                        },
                        _ => V::Indeterminate,
                    },
                );
            (
                key,
                CustomRegistrationV0 {
                    syntax,
                    inherits: r.inherits,
                    initial,
                },
            )
        })
        .chain(nested.into_iter().map(|key| {
            (
                key,
                CustomRegistrationV0 {
                    syntax: String::new(),
                    inherits: false,
                    initial: V::Indeterminate,
                },
            )
        }))
        .collect()
}

#[derive(Default)]
pub(super) struct Selected {
    pub result: ComputedCustomBindingsV0,
    pub winners: BTreeMap<Key, Option<ParserByteSpanV0>>,
    pub raw: Env,
    pub observed_cycles: BTreeSet<Key>,
    pub partitions: usize,
}

impl Selected {
    pub(super) fn merge(&mut self, other: Self) {
        if self.partitions == 0 {
            *self = other;
            return;
        }
        self.result.join(&other.result);
        self.observed_cycles.extend(other.observed_cycles);
        self.partitions += other.partitions;
        for (k, v) in &mut self.winners {
            if other.winners.get(k) != Some(v) {
                *v = None;
            }
        }
        self.raw.retain(|key, v| other.raw.get(key) == Some(v));
    }
}

fn is_root(selector: &str) -> bool {
    selector.eq_ignore_ascii_case(":root") || selector.eq_ignore_ascii_case("html")
}

// Syntactic entailment for simple, positive compound requirements. Sharing
// one class is not enough to establish that the other selector always matches.
fn implies(anchor: &omena_cascade::SelectorSignature, selector: &str) -> bool {
    let Some(d) = omena_cascade::parse_simple_selector_signature(selector) else {
        return false;
    };
    d.required_attributes.is_empty()
        && d.required_pseudo_states.is_empty()
        && d.functional_pseudo_constraints.is_empty()
        && d.specificity_exactness == omena_cascade::SpecificityExactnessV0::Exact
        && !selector.contains(':')
        && d.required_tag
            .as_ref()
            .is_none_or(|t| Some(t) == anchor.required_tag.as_ref())
        && d.required_id
            .as_ref()
            .is_none_or(|id| Some(id) == anchor.required_id.as_ref())
        && d.required_classes.is_subset(&anchor.required_classes)
}

fn value_of(decl: &Decl) -> V {
    if decl.unresolved_value {
        return V::Indeterminate;
    }
    let text = decl.input.value.trim();
    if text.eq_ignore_ascii_case("revert") || text.eq_ignore_ascii_case("revert-layer") {
        return V::Indeterminate;
    }
    if text.eq_ignore_ascii_case("unset") {
        return V::Unset;
    }
    parse_static_css_cascade_value(text).unwrap_or(V::Indeterminate)
}

struct Candidate<'a> {
    declaration: &'a Decl,
    name: &'a Key,
    key: CascadeKey,
    value: V,
    root: bool,
    child: bool,
}

#[derive(Default, Clone, Copy)]
struct Context<'a> {
    // Registered-value API takes a specific selector and an optional
    // externally computed parent. Hover has only the current stylesheet.
    selector_projection: bool,
    parent: Option<(&'a Key, &'a V)>,
    subject: Option<&'a omena_cascade::ElementSignature>,
}

struct Selection<'a> {
    parent: Option<(&'a Key, &'a V)>,
    candidates: Vec<Candidate<'a>>,
    registrations: BTreeMap<Key, CustomRegistrationV0>,
    root_only: bool,
    unknown: BTreeSet<Key>,
    incomplete: BTreeSet<Key>,
}

impl Selection<'_> {
    fn arm(&self, active: &BTreeSet<&str>, overflow: bool, forced: &[String]) -> Selected {
        let mut selected = Selected {
            partitions: 1,
            ..Default::default()
        };
        let mut root = Env::new();
        let mut child = Env::new();
        let mut root_keys = BTreeMap::new();
        let mut child_keys = BTreeMap::new();
        let mut uncertain = self.incomplete.clone();
        for d in &self.candidates {
            let guards = &d.declaration.input.condition_context;
            if overflow && guards.iter().any(|g| !forced.contains(g)) {
                uncertain.insert(d.name.clone());
                continue;
            }
            if !guards.iter().all(|g| active.contains(g.as_str())) {
                continue;
            }
            for (applies, keys, values) in [
                (d.root, &mut root_keys, &mut root),
                (d.child, &mut child_keys, &mut child),
            ] {
                if applies && keys.get(d.name).is_none_or(|(k, _)| d.key > *k) {
                    keys.insert(d.name.clone(), (d.key, d.declaration.byte_span));
                    values.insert(d.name.clone(), d.value.clone());
                }
            }
        }
        for key in uncertain.iter().chain(&self.unknown) {
            root.insert(key.clone(), V::Indeterminate);
            child.insert(key.clone(), V::Indeterminate);
        }
        let mut parent = compute_custom_bindings_with_computation_v0(
            &root,
            &Env::new(),
            &self.registrations,
            compute_registered_tokens_v0,
        );
        if !self.root_only
            && let Some((name, value)) = self.parent
        {
            parent.values.insert(name.clone(), value.clone());
            parent.evidence.remove(name);
            parent.cycles.remove(name);
            root.remove(name);
            root_keys.remove(name);
        }
        selected
            .observed_cycles
            .extend(parent.cycles.iter().cloned());
        selected.raw = root;
        selected.winners = root_keys
            .into_iter()
            .map(|(key, (_, span))| (key, Some(span)))
            .collect();
        if self.root_only || (child.is_empty() && self.registrations.is_empty()) {
            selected.result = parent;
            if !self.root_only {
                for evidence in selected.result.evidence.values_mut() {
                    evidence.inherited = true;
                }
            }
        } else {
            let mut computed = compute_custom_bindings_with_computation_v0(
                &child,
                &parent.values,
                &self.registrations,
                compute_registered_tokens_v0,
            );
            if child.is_empty() {
                computed.component_count = parent.component_count;
            }
            for (name, evidence) in &mut computed.evidence {
                if evidence.inherited {
                    if let Some(from) = parent.evidence.get(name) {
                        evidence.reasons.extend(&from.reasons);
                        evidence.references.extend(from.references.iter().cloned());
                        evidence.reads.extend(from.reads.iter().cloned());
                    }
                    if parent.cycles.contains(name) {
                        computed.cycles.insert(name.clone());
                    }
                } else if !child.contains_key(name) {
                    // A non-inheriting registration does not select the root declaration.
                    selected.raw.remove(name);
                    selected.winners.remove(name);
                }
            }
            selected
                .observed_cycles
                .extend(computed.cycles.iter().cloned());
            selected.result = computed;
            selected.raw.extend(child);
            selected.winners.extend(
                child_keys
                    .into_iter()
                    .map(|(key, (_, span))| (key, Some(span))),
            );
        }
        for key in uncertain.iter().chain(&self.unknown) {
            selected.winners.remove(key);
            selected
                .result
                .evidence
                .entry(key.clone())
                .or_default()
                .reasons
                .insert(if overflow || self.unknown.contains(key) {
                    Reason::ExpansionLimit
                } else {
                    Reason::IncompleteCascade
                });
        }
        selected
    }
}

// Refute only simple mutually exclusive guards. Other strings stay independent,
// never treating an unmodelled expression as a tautology.
fn feasible(active: &BTreeSet<&str>) -> bool {
    let mut widths = BTreeMap::<String, (f64, f64)>::new();
    let mut scheme = None;
    for g in active {
        let normalized = g.trim().to_ascii_lowercase();
        let Some(test) = normalized
            .strip_prefix("@media")
            .map(str::trim)
            .and_then(|s| s.strip_prefix('('))
            .and_then(|s| s.strip_suffix(')'))
        else {
            continue;
        };
        let Some((op, arg)) = test.split_once(':') else {
            continue;
        };
        let arg = arg.trim();
        if op.trim() == "prefers-color-scheme" && matches!(arg, "dark" | "light") {
            if scheme.is_some_and(|s| s != (arg == "dark")) {
                return false;
            }
            scheme = Some(arg == "dark");
        }
        let Some(i) = arg.find(|c: char| c.is_ascii_alphabetic()) else {
            continue;
        };
        let (num, unit) = arg.split_at(i);
        if !matches!(unit, "px" | "rem" | "em") {
            continue;
        }
        let Ok(v) = num.parse::<f64>() else { continue };
        if !v.is_finite() {
            continue;
        }
        let (min, max) = widths.entry(unit.to_owned()).or_insert((0., f64::INFINITY));
        match op.trim() {
            "min-width" => *min = min.max(v),
            "max-width" => *max = max.min(v),
            _ => continue,
        }
        if min > max {
            return false;
        }
    }
    true
}

pub(super) fn select(
    declarations: &[Decl],
    registrations: &BTreeMap<Key, CustomRegistrationV0>,
    anchor: &str,
    forced: &[String],
    roots: &BTreeSet<Key>,
) -> Selected {
    select_in(
        declarations,
        registrations,
        anchor,
        forced,
        roots,
        Context::default(),
        None,
    )
}

pub(super) fn select_observed(
    declarations: &[Decl],
    registrations: &BTreeMap<Key, CustomRegistrationV0>,
    anchor: &str,
    forced: &[String],
    roots: &BTreeSet<Key>,
    observer: &mut BindingObserver<'_>,
) -> Selected {
    select_in(
        declarations,
        registrations,
        anchor,
        forced,
        roots,
        Context::default(),
        Some(observer),
    )
}
type BindingObserver<'a> = dyn FnMut(&BTreeSet<&str>, &BTreeSet<&str>, &Env, bool) + 'a;

pub(super) fn select_registered(
    declarations: &[Decl],
    registrations: &BTreeMap<Key, CustomRegistrationV0>,
    anchor: &str,
    property: &Key,
    parent: Option<&V>,
) -> Selected {
    select_in(
        declarations,
        registrations,
        anchor,
        &[],
        &BTreeSet::from([property.clone()]),
        Context {
            selector_projection: true,
            parent: parent.map(|v| (property, v)),
            subject: None,
        },
        None,
    )
}

fn select_in(
    declarations: &[Decl],
    registrations: &BTreeMap<Key, CustomRegistrationV0>,
    anchor: &str,
    forced: &[String],
    roots: &BTreeSet<Key>,
    context: Context<'_>,
    mut observer: Option<&mut BindingObserver<'_>>,
) -> Selected {
    let mut grouped = BTreeMap::<&Key, Vec<&Decl>>::new();
    for decl in declarations {
        if let Some(k) = decl.property_key.as_custom() {
            grouped.entry(k).or_default().push(decl);
        }
    }
    let mut seen = BTreeSet::new();
    let mut unknown = BTreeSet::new();
    let mut incomplete = BTreeSet::new();
    let mut pending = roots.iter().cloned().collect::<Vec<_>>();
    while let Some(k) = pending.pop() {
        if seen.contains(&k) {
            continue;
        }
        if seen.len() >= MAX_BINDINGS {
            unknown.insert(k);
            continue;
        }
        if let Some(defs) = grouped.get(&k) {
            for d in defs {
                pending.extend(d.input.var_references.iter().map(|r| r.to_custom_key()));
            }
        }
        seen.insert(k);
    }
    // A repeated binding expression is also constant when all its
    // dependencies are unconditional constants in this same environment.
    grouped.retain(|k, _| seen.contains(*k));
    let mut stable = BTreeSet::new();
    loop {
        let before = stable.len();
        for (name, defs) in &grouped {
            if seen.contains(*name)
                && !stable.contains(*name)
                && !registrations.contains_key(*name)
                && defs.first().is_some_and(|first| {
                    defs.iter().any(|d| {
                        d.input.selector.as_str().eq_ignore_ascii_case(":root")
                            && d.input.condition_context.is_empty()
                    }) && defs.iter().all(|d| d.input.value == first.input.value)
                        && (matches!(
                            value_of(first),
                            V::Literal(_) | V::Unset | V::Inherit | V::Initial
                        ) || (!first.input.var_references.is_empty()
                            && first
                                .input
                                .var_references
                                .iter()
                                .all(|r| stable.contains(&r.to_custom_key()))))
                })
            {
                stable.insert((*name).clone());
            }
        }
        if before == stable.len() {
            break;
        }
    }
    let root_only = is_root(anchor);
    let signature = omena_cascade::parse_simple_selector_signature(anchor);
    let mut candidates = Vec::new();
    let mut guards = BTreeSet::new();
    for (name, defs) in grouped {
        if !seen.contains(name) {
            continue;
        }
        // A matching :root and its aliases in a selector list share
        // one declaration. A second match can only change the result
        // when a competing value, registration or inherited read exists.
        let constant = stable.contains(name);
        for decl in defs {
            let selector = decl.input.selector.as_str();
            let root = is_root(selector) || selector == "*";
            let applies = selector == anchor
                || selector == "*"
                || context.subject.is_some_and(|el| {
                    omena_cascade::selector_match_witness(selector, el).verdict
                        == SelectorMatchVerdict::Yes
                })
                || signature.as_ref().is_some_and(|a| implies(a, selector));
            let child = !root_only && applies;
            if !root && !child && (context.selector_projection || context.subject.is_some()) {
                continue;
            }
            if !root
                && !child
                && (constant
                    || (root_only
                        && selector_co_match_verdict(anchor, selector) == SelectorMatchVerdict::No))
            {
                continue;
            }
            let key = query_runtime_cascade_declaration_from_input(&decl.input).key;
            let mut uncertain = !root && !child;
            for guard in &decl.input.condition_context {
                let s = guard.as_str();
                if !(s.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("@media"))
                    || s.get(..9)
                        .is_some_and(|p| p.eq_ignore_ascii_case("@supports")))
                {
                    uncertain = true;
                }
            }
            if uncertain {
                // Never enumerate a Boolean dimension that cannot change
                // this candidate's value or prove its applicability.
                incomplete.insert(name.clone());
                continue;
            }
            for guard in &decl.input.condition_context {
                if !forced.contains(guard) {
                    guards.insert(guard.as_str());
                }
            }
            candidates.push(Candidate {
                declaration: decl,
                name,
                key,
                value: value_of(decl),
                root,
                child,
            });
        }
    }
    let selection = Selection {
        parent: context.parent,
        candidates,
        root_only,
        unknown,
        incomplete,
        registrations: registrations
            .iter()
            .filter(|(k, _)| seen.contains(*k))
            .map(|(k, r)| (k.clone(), r.clone()))
            .collect(),
    };
    let mut active = forced.iter().map(String::as_str).collect::<BTreeSet<_>>();
    if guards.len() > MAX_GUARDS
        || (1usize << guards.len()) * selection.candidates.len() > MAX_WINNER_CHECKS
    {
        let arm = selection.arm(&active, true, forced);
        if let Some(observe) = observer {
            observe(&active, &guards, &arm.result.values, true);
        }
        return arm;
    }
    let mut result = Selected::default();
    for mask in 0..(1usize << guards.len()) {
        for (n, g) in guards.iter().enumerate() {
            if mask & (1 << n) != 0 {
                active.insert(*g);
            } else {
                active.remove(g);
            }
        }
        if feasible(&active) {
            let arm = selection.arm(&active, false, forced);
            if let Some(observe) = observer.as_mut() {
                observe(&active, &guards, &arm.result.values, false);
            }
            result.merge(arm);
        }
    }
    if result.partitions == 0 {
        for key in roots {
            result.result.values.insert(key.clone(), V::Indeterminate);
            result
                .result
                .evidence
                .entry(key.clone())
                .or_default()
                .reasons
                .insert(Reason::IncompleteCascade);
        }
    }
    result
}

pub(super) struct DiagnosticBindings {
    pub cycles: BTreeSet<Key>,
    pub invalid: BTreeMap<
        Key,
        (
            ParserByteSpanV0,
            omena_cascade::CustomPropertyGuaranteedInvalidReasonV0,
        ),
    >,
}

// Group only co-selected reads from an actually cyclic component. Supplying
// the union of declaration edges to the legacy checker can produce cycles
// whose edges never coexist, even with all CSS variables defined.
pub(super) fn diagnostic_bindings(
    regs: &BTreeMap<Key, CustomRegistrationV0>,
    decls: &[Decl],
    components: &BTreeMap<Key, usize>,
) -> DiagnosticBindings {
    let mut anchors = BTreeMap::<&str, BTreeSet<Key>>::new();
    for d in decls {
        if let Some(k) = d.property_key.as_custom()
            && !d.input.var_references.is_empty()
        {
            anchors
                .entry(d.input.selector.as_str())
                .or_default()
                .insert(k.clone());
        }
    }
    let mut invalid = BTreeMap::new();
    let mut ambiguous = BTreeSet::new();
    let mut first = BTreeMap::new();
    for d in decls {
        if let Some(name) = d.property_key.as_custom()
            && first
                .insert(name, d.input.selector.as_str())
                .is_some_and(|prev| prev != d.input.selector.as_str())
        {
            ambiguous.insert(name);
        }
    }
    let mut members = BTreeSet::new();
    // A cycle is a possible diagnostic, not authority to replace a value.
    // Construct real subjects in the supported compound fragment and
    // re-run the cascade with *all* their matching declarations. Pairwise
    // overlap alone would miss a stronger .a.b that breaks the cycle.
    let mut by_component = BTreeMap::<usize, Vec<&str>>::new();
    // An invalid value must have the same selected declaration and
    // fail in every feasible arm. A possible cycle is a weaker fact.
    // Limit whole-document work when there are many selector domains.
    let limit = (131072 / decls.len().max(1)).clamp(1, 128);
    for (&anchor, roots) in anchors.iter().take(limit) {
        let selected = select(decls, regs, anchor, &[], roots);
        for k in roots {
            use omena_cascade::CustomPropertyGuaranteedInvalidReasonV0 as Cause;
            if ambiguous.contains(k) || selected.result.values.get(k) != Some(&V::GuaranteedInvalid)
            {
                continue;
            }
            let Some(Some(span)) = selected.winners.get(k) else {
                continue;
            };
            let Some(e) = selected.result.evidence.get(k) else {
                continue;
            };
            let cause = if selected.result.cycles.contains(k) {
                Cause::CycleMember
            } else if e.reasons.contains(&Reason::InvalidDependency) {
                if e.reasons.contains(&Reason::MissingReference) {
                    Cause::MissingReference
                } else {
                    Cause::InvalidDependencyWithoutFallback
                }
            } else {
                continue;
            };
            invalid.insert(k.clone(), (*span, cause));
        }
        members.extend(selected.observed_cycles);
        for label in roots
            .iter()
            .filter_map(|k| components.get(k))
            .collect::<BTreeSet<_>>()
        {
            by_component.entry(*label).or_default().push(anchor);
        }
    }
    let mut remaining = 64usize;
    for (component, selectors) in by_component {
        if remaining == 0 || selectors.len() < 2 {
            continue;
        }
        let roots = components
            .iter()
            .filter(|(_, id)| **id == component)
            .map(|(k, _)| k.clone())
            .collect::<BTreeSet<_>>();
        if roots.is_subset(&members) {
            continue;
        }
        let signatures = selectors
            .into_iter()
            .filter(|s| !is_root(s))
            .filter_map(omena_cascade::parse_simple_selector_signature)
            .filter(|s| {
                s.required_attributes.is_empty()
                    && s.required_pseudo_states.is_empty()
                    && s.functional_pseudo_constraints.is_empty()
                    && !s.selector.contains(':')
                    && s.specificity_exactness == omena_cascade::SpecificityExactnessV0::Exact
            })
            .take(8)
            .collect::<Vec<_>>();
        for mask in 1usize..(1usize << signatures.len()) {
            if roots.is_subset(&members) || remaining == 0 {
                break;
            }
            if mask.count_ones() < 2 {
                continue;
            }
            let mut el = omena_cascade::ElementSignature::concrete(
                None::<String>,
                None::<String>,
                std::iter::empty::<String>(),
            );
            let mut compatible = true;
            for (i, d) in signatures.iter().enumerate() {
                if mask & (1 << i) == 0 {
                    continue;
                }
                if el
                    .tag
                    .as_ref()
                    .zip(d.required_tag.as_ref())
                    .is_some_and(|(a, b)| a != b)
                    || el
                        .id
                        .as_ref()
                        .zip(d.required_id.as_ref())
                        .is_some_and(|(a, b)| a != b)
                {
                    compatible = false;
                    break;
                }
                el.tag = el.tag.or_else(|| d.required_tag.clone());
                el.id = el.id.or_else(|| d.required_id.clone());
                el.classes.extend(d.required_classes.iter().cloned());
            }
            if !compatible {
                continue;
            }
            remaining -= 1;
            let hit = select_in(
                decls,
                regs,
                "",
                &[],
                &roots,
                Context {
                    subject: Some(&el),
                    ..Default::default()
                },
                None,
            );
            members.extend(hit.observed_cycles);
        }
    }
    DiagnosticBindings {
        cycles: members,
        invalid,
    }
}

/// Inspect the production selector from the independent differential runner.
#[cfg(feature = "test-support")]
pub fn inspect_custom_bindings_v0(
    source: &str,
    selector: &str,
    name: &str,
) -> (ComputedCustomBindingsV0, usize) {
    let decls = super::cascade_checker::collect_query_checker_cascade_declarations(source);
    let selected = select(
        &decls,
        &registrations("probe.css", source),
        selector,
        &[],
        &BTreeSet::from([omena_syntax::ident::PropertyNameV0::canonical_custom_key(
            name,
        )]),
    );
    (selected.result, selected.partitions)
}
