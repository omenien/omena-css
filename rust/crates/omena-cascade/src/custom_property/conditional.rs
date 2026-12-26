//!
//! One concrete element, after conditional cascade selection. This is a
//! separate question from which declarations win. Inherited inputs must
//! already be computed on the parent, so a child cannot rebind their reads.
//! Published Variables 1 walks every fallback edge. The substitution-context
//! draft follows value reads. Keep both, including their disagreement.
use super::*;
use CanonicalCustomPropertyNameV0 as Key;
use CascadeValue as V;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomRegistrationV0 {
    pub syntax: String,
    pub inherits: bool,
    pub initial: V,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CustomBindingReasonV0 {
    Unsupported,
    Conditional,
    IncompleteCascade,
    AmbiguousCycle,
    ExpansionLimit,
    MissingReference,
    InvalidDependency,
    Cycle,
    Initial,
    InvalidSyntax,
    Registration,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomBindingEvidenceV0 {
    /// Structural edges include unused fallback variables. A missing target
    /// is a read too, since adding it can change the result.
    pub references: BTreeSet<Key>,
    pub reads: BTreeSet<Key>,
    pub reasons: BTreeSet<CustomBindingReasonV0>,
    pub inherited: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputedCustomBindingsV0 {
    pub values: CustomPropertyEnv,
    pub evidence: BTreeMap<Key, CustomBindingEvidenceV0>,
    pub cycles: BTreeSet<Key>,
    /// Components on the longest dependency schedule evaluated in an arm.
    pub component_count: usize,
}

impl ComputedCustomBindingsV0 {
    /// Pointwise least upper bound in the flat value domain, with union
    /// of all read evidence. The caller represents an infeasible arm by
    /// absence of this object. A missing binding behaves as guaranteed invalid.
    pub fn join(&mut self, other: &Self) {
        use CustomBindingReasonV0 as R;
        let names = self
            .values
            .keys()
            .chain(other.values.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        for key in names {
            let e = self.evidence.entry(key.clone()).or_default();
            if let Some(r) = other.evidence.get(&key) {
                e.references.extend(r.references.iter().cloned());
                e.reads.extend(r.reads.iter().cloned());
                e.reasons.extend(r.reasons.iter().copied());
                e.inherited |= r.inherited;
            }
            let a = self
                .values
                .entry(key.clone())
                .or_insert(V::GuaranteedInvalid);
            if a != other.values.get(&key).unwrap_or(&V::GuaranteedInvalid) {
                *a = V::Indeterminate;
                e.reasons.insert(R::Conditional);
            }
        }
        self.component_count = self.component_count.max(other.component_count);
        self.cycles.retain(|key| other.cycles.contains(key));
    }
}

struct State<'a, F> {
    graph: &'a CustomPropertyDependencyGraph<'a>,
    parent: &'a CustomPropertyEnv,
    registrations: &'a BTreeMap<Key, CustomRegistrationV0>,
    compute: &'a F,
    evidence: Vec<CustomBindingEvidenceV0>,
    visiting: Vec<usize>,
    cyclic: Vec<bool>,
    result: Vec<Option<V>>,
    steps: Vec<usize>,
}

use CustomBindingReasonV0 as Reason;
const MAX_VALUE_DEPTH: usize = 64;
const MAX_VALUE_NODES: usize = 4096;
const MAX_VALUE_BYTES: usize = 65536;

fn references(value: &V, set: &mut BTreeSet<Key>) {
    let mut stack = vec![value];
    while let Some(v) = stack.pop() {
        match v {
            V::Var { name, fallback } => {
                set.insert(name.clone());
                if let Some(f) = fallback.as_deref() {
                    stack.push(f);
                }
            }
            V::Composite(parts) => stack.extend(parts),
            _ => {}
        }
    }
}

/// Adjoining tokens may fuse when written as plain CSS. Only serialize
/// joins separated by an existing delimiter, never invent a dimension.
pub fn custom_property_boundary_is_safe_v0(left: &str, right: &str) -> bool {
    let (Some(l), Some(r)) = (left.chars().next_back(), right.chars().next()) else {
        return true;
    };
    let delimiter = |ch: char| {
        ch.is_ascii_whitespace() || matches!(ch, ',' | ')' | '[' | ']' | ':' | ';' | '{' | '}')
    };
    delimiter(l) || delimiter(r) || l == '('
}

/// Does a typed value depend on inputs outside this declaration graph?
/// No font, container, zoom or viewport reads are supplied by this API.
/// A <length> depending on font-size may itself be read by font-size.
pub fn registration_needs_element_context_v0(syntax: &str, text: &str) -> bool {
    if syntax == "*" {
        return false;
    }
    let value = text.trim().to_ascii_lowercase();
    if value.contains("currentcolor") || value.contains('\\') {
        return true;
    }
    if !syntax.contains("<length") && !syntax.contains("<transform") && !syntax.contains("<image") {
        return false;
    }
    if value.contains('(') {
        return true;
    }
    value
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .any(|word| {
            let suffix = word.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
            !matches!(suffix, "" | "px" | "in" | "cm" | "mm" | "q" | "pc" | "pt")
        })
}

impl<F: Fn(&str, &str) -> RegisteredComputationV0> State<'_, F> {
    fn unknown(&mut self, i: usize, reason: Reason) -> V {
        self.evidence[i].reasons.insert(reason);
        V::Indeterminate
    }

    fn initial(&self, i: usize) -> V {
        self.registrations
            .get(self.graph.names[i])
            .map_or(V::GuaranteedInvalid, |r| r.initial.clone())
    }

    fn inherit(&mut self, i: usize) -> V {
        self.evidence[i].inherited = true;
        self.parent
            .get(self.graph.names[i])
            .cloned()
            .unwrap_or_else(|| self.initial(i))
    }

    fn unset(&mut self, i: usize) -> V {
        if self
            .registrations
            .get(self.graph.names[i])
            .is_some_and(|r| !r.inherits)
        {
            self.initial(i)
        } else {
            self.inherit(i)
        }
    }

    // A cyclic or missing var() has the guaranteed-invalid value. Only
    // a typed registration whose grammar excludes that value applies
    // the invalid-at-computed-value-time unset behavior.
    fn invalid_at_computed(&self, i: usize) -> (V, bool) {
        let name = self.graph.names[i];
        match self.registrations.get(name) {
            Some(r) if r.syntax != "*" && r.inherits => (
                self.parent
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| self.initial(i)),
                true,
            ),
            Some(r) if r.syntax != "*" => (self.initial(i), false),
            _ => (V::GuaranteedInvalid, false),
        }
    }

    fn substituted(&mut self, i: usize, value: V) -> V {
        // A CSS-wide keyword supplied by a fallback is resolved at its
        // final destination, after the entire token stream is substituted.
        match &value {
            V::Initial => self.initial(i),
            V::Inherit => self.inherit(i),
            V::Unset => self.unset(i),
            V::Literal(text) => match text.trim().to_ascii_lowercase().as_str() {
                "initial" => self.initial(i),
                "inherit" => self.inherit(i),
                "unset" => self.unset(i),
                "revert" | "revert-layer" => self.unknown(i, Reason::IncompleteCascade),
                _ => value,
            },
            _ => value,
        }
    }

    fn lookup(&mut self, i: usize) -> V {
        if let Some(v) = &self.result[i] {
            return v.clone();
        }
        if let Some(from) = self.visiting.iter().position(|p| *p == i) {
            for &at in &self.visiting[from..] {
                self.cyclic[at] = true;
            }
            return V::GuaranteedInvalid;
        }
        if self.visiting.len() >= MAX_VALUE_DEPTH {
            return self.unknown(i, Reason::ExpansionLimit);
        }
        self.visiting.push(i);
        let value = self.graph.values[i];
        let mut result = match value {
            V::Initial => {
                self.evidence[i].reasons.insert(Reason::Initial);
                self.initial(i)
            }
            V::Inherit => self.inherit(i),
            V::Unset => self.unset(i),
            V::Indeterminate => self.unknown(i, Reason::Unsupported),
            _ if self.cyclic[i] => V::GuaranteedInvalid,
            _ => self.evaluate(i, value, 0),
        };
        self.visiting.pop();
        if self.cyclic[i] {
            self.evidence[i].reasons.insert(Reason::Cycle);
        }
        if self
            .registrations
            .get(self.graph.names[i])
            .is_some_and(|r| r.initial == V::Indeterminate)
        {
            result = self.unknown(i, Reason::Registration);
        } else if self.cyclic[i]
            || (matches!(result, V::GuaranteedInvalid)
                && !matches!(value, V::Initial | V::Inherit | V::Unset))
        {
            let (invalid, inherited) = self.invalid_at_computed(i);
            self.evidence[i].inherited |= inherited;
            result = invalid;
        } else if !matches!(value, V::Initial | V::Inherit | V::Unset) {
            result = self.substituted(i, result);
            if let Some(reg) = self.registrations.get(self.graph.names[i])
                && reg.syntax != "*"
                && let V::Literal(text) = &result
            {
                match (self.compute)(&reg.syntax, text) {
                    RegisteredComputationV0::Computed(value) => result = V::Literal(value),
                    RegisteredComputationV0::Invalid => {
                        self.evidence[i].reasons.insert(Reason::InvalidSyntax);
                        result = self.unset(i);
                    }
                    RegisteredComputationV0::Unknown => {
                        result = self.unknown(i, Reason::Registration)
                    }
                }
            }
        }
        self.result[i] = Some(result.clone());
        result
    }

    fn evaluate(&mut self, i: usize, value: &V, depth: usize) -> V {
        self.steps[i] += 1;
        if depth > MAX_VALUE_DEPTH || self.steps[i] > MAX_VALUE_NODES {
            return self.unknown(i, Reason::ExpansionLimit);
        }
        match value {
            V::Literal(s) if s.len() > MAX_VALUE_BYTES => self.unknown(i, Reason::ExpansionLimit),
            V::Var { name, fallback } => {
                self.evidence[i].reads.insert(name.clone());
                let val = if let Some(&dep) = self.graph.index_by_name.get(name.as_str()) {
                    self.lookup(dep)
                } else {
                    self.evidence[i].reasons.insert(Reason::MissingReference);
                    V::GuaranteedInvalid
                };
                match val {
                    V::GuaranteedInvalid => {
                        if let Some(f) = fallback.as_deref() {
                            self.evaluate(i, f, depth + 1)
                        } else {
                            self.evidence[i].reasons.insert(Reason::InvalidDependency);
                            V::GuaranteedInvalid
                        }
                    }
                    V::Indeterminate => self.unknown(i, Reason::InvalidDependency),
                    _ => val,
                }
            }
            V::Composite(parts) => {
                let mut result = String::new();
                for part in parts {
                    match self.evaluate(i, part, depth + 1) {
                        V::Literal(s) if result.len() + s.len() <= MAX_VALUE_BYTES => {
                            if !custom_property_boundary_is_safe_v0(&result, &s) {
                                return self.unknown(i, Reason::Unsupported);
                            }
                            result.push_str(&s)
                        }
                        V::Literal(_) => return self.unknown(i, Reason::ExpansionLimit),
                        V::GuaranteedInvalid => return V::GuaranteedInvalid,
                        _ => return self.unknown(i, Reason::Unsupported),
                    }
                }
                V::Literal(result)
            }
            _ => value.clone(),
        }
    }
}

/// Apply registrations and inheritance in the dependency order of the
/// selected declarations. No declaration may depend on a descendant.
/// The independent traversal inside a structural SCC handles on-demand
/// fallback substitution without pretending both spec versions agree.
pub fn compute_custom_bindings_v0(
    local: &CustomPropertyEnv,
    parent: &CustomPropertyEnv,
    registrations: &BTreeMap<Key, CustomRegistrationV0>,
    validate: impl Fn(&str, &str) -> Option<bool>,
) -> ComputedCustomBindingsV0 {
    compute_custom_bindings_with_computation_v0(local, parent, registrations, |syntax, text| {
        match validate(syntax, text) {
            Some(true) if syntax.contains("<integer>") && text.contains('(') => {
                RegisteredComputationV0::Unknown
            }
            Some(true) => RegisteredComputationV0::Computed(text.to_owned()),
            Some(false) => RegisteredComputationV0::Invalid,
            None => RegisteredComputationV0::Unknown,
        }
    })
}

/// A consumer of a registered custom property receives its computed tokens.
/// Separating invalid from unknown is essential to the unset/fallback decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisteredComputationV0 {
    Computed(String),
    Invalid,
    Unknown,
}

pub fn compute_custom_bindings_with_computation_v0(
    local: &CustomPropertyEnv,
    parent: &CustomPropertyEnv,
    registrations: &BTreeMap<Key, CustomRegistrationV0>,
    compute: impl Fn(&str, &str) -> RegisteredComputationV0,
) -> ComputedCustomBindingsV0 {
    let mut env = local.clone();
    for key in parent.keys().chain(registrations.keys()) {
        env.entry(key.clone()).or_insert(V::Unset);
    }
    let graph = custom_property_dependency_graph(&env);
    let components = strongly_connected_components(&graph);
    let order = dependency_ordered_components(&graph, &components);
    let n = env.len();
    let mut state = State {
        graph: &graph,
        parent,
        registrations,
        compute: &compute,
        evidence: vec![CustomBindingEvidenceV0::default(); n],
        visiting: vec![],
        cyclic: vec![false; n],
        result: vec![None; n],
        steps: vec![0; n],
    };
    for (i, v) in graph.values.iter().enumerate() {
        references(v, &mut state.evidence[i].references)
    }
    let mut cycles = BTreeSet::new();
    for component in order {
        let group = &components[component];
        let structural = component_is_cyclic(group, &graph);
        // Within a structural SCC, do not let a differing fallback policy
        // leak an exact value to consumers outside the SCC.
        if group.len() > MAX_VALUE_DEPTH {
            for &i in group {
                state.result[i] = Some(state.unknown(i, Reason::ExpansionLimit));
            }
            continue;
        }
        for &i in group {
            state.lookup(i);
        }
        if structural {
            for &i in group {
                if state.cyclic[i] {
                    cycles.insert(graph.names[i].clone());
                } else if state.result[i].as_ref() != Some(&state.invalid_at_computed(i).0) {
                    state.result[i] = Some(state.unknown(i, Reason::AmbiguousCycle));
                } else {
                    state.evidence[i].reasons.insert(Reason::AmbiguousCycle);
                }
            }
        }
    }
    let values = graph
        .names
        .iter()
        .zip(state.result)
        .map(|(k, v)| ((*k).clone(), v.unwrap_or(V::Indeterminate)))
        .collect();
    let evidence = graph
        .names
        .iter()
        .zip(state.evidence)
        .map(|(k, e)| ((*k).clone(), e))
        .collect();
    ComputedCustomBindingsV0 {
        values,
        component_count: components.len(),
        evidence,
        cycles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(s: &str) -> Key {
        crate::PropertyNameV0::canonical_custom_key(s)
    }
    fn var(s: &str, fallback: Option<V>) -> V {
        V::Var {
            name: key(s),
            fallback: fallback.map(Box::new),
        }
    }
    fn read(env: &CustomPropertyEnv) -> ComputedCustomBindingsV0 {
        compute_custom_bindings_v0(env, &Default::default(), &Default::default(), |_, _| None)
    }

    #[test]
    fn read_and_reference_differ_only_under_guarded_substitution() {
        let e = read(&BTreeMap::from([
            (key("--x"), var("--src", Some(var("--x", None)))),
            (key("--src"), V::Literal("ok".into())),
            (
                key("--actual"),
                var("--actual", Some(V::Literal("ok".into()))),
            ),
            (
                key("--after"),
                var("--actual", Some(V::Literal(String::new()))),
            ),
        ]));
        assert_eq!(e.cycles, BTreeSet::from([key("--actual")]));
        assert_eq!(e.values[&key("--after")], V::Literal(String::new()));
        assert_eq!(e.values[&key("--x")], V::Indeterminate);
        let trace = &e.evidence[&key("--x")];
        assert!(trace.reasons.contains(&Reason::AmbiguousCycle));
        assert_eq!(trace.reads, BTreeSet::from([key("--src")]));
        assert_eq!(trace.references, BTreeSet::from([key("--x"), key("--src")]));
    }

    #[test]
    fn merging_guard_partitions_is_a_semilattice_with_absence_distinct_from_top() {
        let mut arms = vec![read(&Default::default())];
        arms.extend(
            [
                V::Literal("red".into()),
                V::Literal("blue".into()),
                V::Literal("".into()),
                V::Initial,
                V::Indeterminate,
                V::Inherit,
                var("--x", None),
                var("--absent", None),
                var("--absent", Some(V::Literal("red".into()))),
            ]
            .into_iter()
            .map(|v| read(&BTreeMap::from([(key("--x"), v)]))),
        );
        let join = |a: &ComputedCustomBindingsV0, b: &ComputedCustomBindingsV0| {
            let mut r = a.clone();
            r.join(b);
            r
        };
        for a in &arms {
            assert_eq!(&join(a, a), a);
            for b in &arms {
                let ab = join(a, b);
                assert_eq!(ab, join(b, a));
                assert_eq!(join(&ab, a), ab);
                for c in &arms {
                    assert_eq!(join(&ab, c), join(a, &join(b, c)));
                }
            }
        }
    }

    #[test]
    fn exhausted_expansions_are_local_unknown_not_invalid_or_fallback() {
        let mut env = BTreeMap::from([
            (key("--safe"), V::Literal("red".into())),
            (key("--x0"), V::Literal("a ".into())),
        ]);
        for i in 1..35 {
            let r = var(&format!("--x{}", i - 1), None);
            env.insert(key(&format!("--x{i}")), V::Composite(vec![r.clone(), r]));
        }
        env.insert(key("--y"), var("--x34", Some(V::Literal("wrong".into()))));
        let compact = read(&env);
        assert_eq!(compact.values[&key("--y")], V::Indeterminate);
        assert_eq!(compact.values[&key("--safe")], V::Literal("red".into()));
        let legacy = resolve_custom_property_env_least_fixed_point(&env);
        assert_eq!(legacy[&key("--y")], V::Indeterminate);
        assert_eq!(legacy[&key("--safe")], V::Literal("red".into()));
    }
}
