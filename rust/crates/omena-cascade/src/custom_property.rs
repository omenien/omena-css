//! Custom-property substitution and dependency-graph computation summaries.
//!
//! Resolution decomposes the canonical custom-property dependency graph into
//! strongly connected components, invalidates every cyclic member, and then
//! evaluates the acyclic remainder in dependency order. Historical
//! proof-oriented API names remain as compatibility aliases.

use omena_syntax::ident::CanonicalCustomPropertyNameV0;
#[cfg(test)]
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::{
    CascadeValue, CustomPropertyBoundedFixedPointComputationWitnessV0, CustomPropertyEnv,
    CustomPropertyGuaranteedInvalidReasonV0, CustomPropertyLeastFixedPointEntryV0,
    CustomPropertyLeastFixedPointIterationV0, CustomPropertyLeastFixedPointProofV0,
    CustomPropertyLeastFixedPointSummaryV0,
};

pub fn substitute_custom_properties(value: &CascadeValue, env: &CustomPropertyEnv) -> CascadeValue {
    let resolved_env = resolve_custom_property_env_least_fixed_point(env);
    substitute_custom_properties_against_resolved_env(value, &resolved_env)
}

pub fn resolve_custom_property_env_least_fixed_point(env: &CustomPropertyEnv) -> CustomPropertyEnv {
    compute_custom_property_env_least_fixed_point(env, TraceMode::Omit).resolved_env
}

pub fn summarize_custom_property_least_fixed_point(
    env: &CustomPropertyEnv,
) -> CustomPropertyLeastFixedPointSummaryV0 {
    let computation = compute_custom_property_env_least_fixed_point(env, TraceMode::Record);
    let entries = env
        .iter()
        .zip(computation.resolved_env.iter())
        .map(|((name, input), (resolved_name, resolved))| {
            assert_eq!(
                name, resolved_name,
                "the resolved environment must preserve the canonical input key set"
            );
            CustomPropertyLeastFixedPointEntryV0 {
                name: name.clone(),
                input: input.clone(),
                changed: resolved != input,
                guaranteed_invalid: *resolved == CascadeValue::GuaranteedInvalid,
                guaranteed_invalid_reason: computation.invalid_reasons.get(name).copied(),
                resolved: resolved.clone(),
            }
        })
        .collect::<Vec<_>>();
    let resolved_count = entries
        .iter()
        .filter(|entry| cascade_value_is_resolved(&entry.resolved))
        .count();
    let guaranteed_invalid_count = entries
        .iter()
        .filter(|entry| entry.guaranteed_invalid)
        .count();

    CustomPropertyLeastFixedPointSummaryV0 {
        schema_version: "0",
        product: "omena-cascade.custom-property-least-fixed-point",
        input_count: env.len(),
        resolved_count,
        guaranteed_invalid_count,
        iteration_count: computation.iteration_count,
        iteration_bound: computation.iteration_bound,
        reached_fixed_point: computation.reached_fixed_point,
        monotone_witness_valid: custom_property_iteration_trace_is_monotone(
            &computation.iteration_trace,
        ),
        proof: custom_property_least_fixed_point_proof(),
        iteration_trace: computation.iteration_trace,
        entries,
        ready_surfaces: vec![
            "customPropertySubstitution",
            "customPropertyLeastFixedPoint",
            "customPropertyLeastFixedPointProof",
            "customPropertyLeastFixedPointTrace",
            "cycleToGuaranteedInvalid",
        ],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CustomPropertyLeastFixedPointComputation {
    resolved_env: CustomPropertyEnv,
    invalid_reasons:
        BTreeMap<CanonicalCustomPropertyNameV0, CustomPropertyGuaranteedInvalidReasonV0>,
    iteration_count: usize,
    iteration_bound: usize,
    reached_fixed_point: bool,
    iteration_trace: Vec<CustomPropertyLeastFixedPointIterationV0>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TraceMode {
    Omit,
    Record,
}

fn compute_custom_property_env_least_fixed_point(
    env: &CustomPropertyEnv,
    trace_mode: TraceMode,
) -> CustomPropertyLeastFixedPointComputation {
    if env
        .values()
        .all(|value| !cascade_value_contains_var_reference(value))
    {
        let iteration_bound = env.len().max(1);
        let iteration_trace = match trace_mode {
            TraceMode::Omit => Vec::new(),
            TraceMode::Record if env.is_empty() => vec![CustomPropertyLeastFixedPointIterationV0 {
                iteration: 1,
                changed_count: 0,
                settled_count: 0,
                guaranteed_invalid_count: 0,
            }],
            TraceMode::Record => {
                let mut guaranteed_invalid_count = 0;
                env.iter()
                    .enumerate()
                    .map(|(index, (_, value))| {
                        guaranteed_invalid_count +=
                            usize::from(*value == CascadeValue::GuaranteedInvalid);
                        CustomPropertyLeastFixedPointIterationV0 {
                            iteration: index + 1,
                            changed_count: 0,
                            settled_count: index + 1,
                            guaranteed_invalid_count,
                        }
                    })
                    .collect()
            }
        };
        let invalid_reasons = env
            .iter()
            .filter(|(_, value)| **value == CascadeValue::GuaranteedInvalid)
            .map(|(name, _)| {
                (
                    name.clone(),
                    CustomPropertyGuaranteedInvalidReasonV0::InvalidDependencyWithoutFallback,
                )
            })
            .collect();
        return CustomPropertyLeastFixedPointComputation {
            resolved_env: env.clone(),
            invalid_reasons,
            iteration_count: iteration_bound,
            iteration_bound,
            reached_fixed_point: true,
            iteration_trace,
        };
    }
    let dependency_graph = custom_property_dependency_graph(env);
    let components = strongly_connected_components(&dependency_graph);
    let component_schedule = dependency_ordered_components(&dependency_graph, &components);
    let mut resolved_values = vec![None; dependency_graph.names.len()];
    let mut invalid_reasons_by_node = vec![None; dependency_graph.names.len()];
    let mut iteration_trace = match trace_mode {
        TraceMode::Omit => Vec::new(),
        TraceMode::Record => Vec::with_capacity(components.len().max(1)),
    };
    let mut changed_count = 0;
    let mut settled_count = 0;
    let mut guaranteed_invalid_count = 0;

    for component_index in component_schedule {
        let component = &components[component_index];
        if component_is_cyclic(component, &dependency_graph) {
            for node in component {
                let input = dependency_graph.values[*node];
                let resolved = CascadeValue::GuaranteedInvalid;
                record_custom_property_settlement(
                    trace_mode,
                    input,
                    &resolved,
                    &mut changed_count,
                    &mut settled_count,
                    &mut guaranteed_invalid_count,
                );
                resolved_values[*node] = Some(resolved);
                invalid_reasons_by_node[*node] =
                    Some(CustomPropertyGuaranteedInvalidReasonV0::CycleMember);
            }
        } else {
            for node in component {
                let value = dependency_graph.values[*node];
                let outcome = substitute_custom_properties_with_reason(
                    value,
                    &dependency_graph,
                    &resolved_values,
                    &invalid_reasons_by_node,
                );
                if let Some(reason) = outcome.invalid_reason {
                    invalid_reasons_by_node[*node] = Some(reason);
                }
                record_custom_property_settlement(
                    trace_mode,
                    value,
                    &outcome.value,
                    &mut changed_count,
                    &mut settled_count,
                    &mut guaranteed_invalid_count,
                );
                resolved_values[*node] = Some(outcome.value);
            }
        }

        if trace_mode == TraceMode::Record {
            iteration_trace.push(CustomPropertyLeastFixedPointIterationV0 {
                iteration: iteration_trace.len() + 1,
                changed_count,
                settled_count,
                guaranteed_invalid_count,
            });
        }
    }

    if trace_mode == TraceMode::Record && iteration_trace.is_empty() {
        iteration_trace.push(CustomPropertyLeastFixedPointIterationV0 {
            iteration: 1,
            changed_count: 0,
            settled_count: 0,
            guaranteed_invalid_count: 0,
        });
    }

    assert!(
        resolved_values.iter().all(Option::is_some),
        "the SCC schedule must evaluate every custom-property binding exactly once"
    );
    let mut resolved_env = env.clone();
    for (index, ((name, resolved), scheduled)) in
        resolved_env.iter_mut().zip(resolved_values).enumerate()
    {
        assert_eq!(
            name, dependency_graph.names[index],
            "the indexed result must preserve canonical input-key order"
        );
        if let Some(scheduled) = scheduled {
            *resolved = scheduled;
        }
    }
    let invalid_reasons = dependency_graph
        .names
        .iter()
        .zip(invalid_reasons_by_node)
        .filter_map(|(name, reason)| reason.map(|reason| ((*name).clone(), reason)))
        .collect::<BTreeMap<_, _>>();

    assert_eq!(
        resolved_env.len(),
        env.len(),
        "the SCC schedule must evaluate every custom-property binding exactly once"
    );
    assert!(
        resolved_env
            .values()
            .all(|value| !cascade_value_contains_var_reference(value)),
        "the acyclic component schedule must eliminate every var() reference"
    );

    CustomPropertyLeastFixedPointComputation {
        resolved_env,
        invalid_reasons,
        iteration_count: components.len().max(1),
        iteration_bound: components.len().max(1),
        reached_fixed_point: true,
        iteration_trace,
    }
}

struct CustomPropertyDependencyGraph<'a> {
    names: Vec<&'a CanonicalCustomPropertyNameV0>,
    values: Vec<&'a CascadeValue>,
    index_by_name: HashMap<&'a str, usize>,
    edges: Vec<Vec<usize>>,
}

#[cfg(test)]
thread_local! {
    static DEPENDENCY_GRAPH_BUILD_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_custom_property_dependency_graph_build_count() {
    DEPENDENCY_GRAPH_BUILD_COUNT.set(0);
}

#[cfg(test)]
pub(crate) fn custom_property_dependency_graph_build_count() -> usize {
    DEPENDENCY_GRAPH_BUILD_COUNT.get()
}

fn custom_property_dependency_graph(env: &CustomPropertyEnv) -> CustomPropertyDependencyGraph<'_> {
    #[cfg(test)]
    DEPENDENCY_GRAPH_BUILD_COUNT.set(DEPENDENCY_GRAPH_BUILD_COUNT.get() + 1);
    let entries = env.iter().collect::<Vec<_>>();
    let names = entries.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    let values = entries.iter().map(|(_, value)| *value).collect::<Vec<_>>();
    let index_by_name = names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index))
        .collect::<HashMap<_, _>>();
    let edges = values
        .iter()
        .map(|value| {
            let mut references = Vec::new();
            collect_custom_property_reference_indices(value, &index_by_name, &mut references);
            references.sort_unstable();
            references.dedup();
            references
        })
        .collect();
    CustomPropertyDependencyGraph {
        names,
        values,
        index_by_name,
        edges,
    }
}

#[inline]
fn record_custom_property_settlement(
    trace_mode: TraceMode,
    input: &CascadeValue,
    resolved: &CascadeValue,
    changed_count: &mut usize,
    settled_count: &mut usize,
    guaranteed_invalid_count: &mut usize,
) {
    if trace_mode == TraceMode::Omit {
        return;
    }
    *changed_count += usize::from(input != resolved);
    *settled_count += usize::from(!cascade_value_contains_var_reference(resolved));
    *guaranteed_invalid_count += usize::from(*resolved == CascadeValue::GuaranteedInvalid);
}

fn collect_custom_property_reference_indices(
    value: &CascadeValue,
    index_by_name: &HashMap<&str, usize>,
    references: &mut Vec<usize>,
) {
    match value {
        CascadeValue::Var { name, fallback } => {
            if let Some(index) = index_by_name.get(name.as_str()) {
                references.push(*index);
            }
            if let Some(fallback) = fallback {
                collect_custom_property_reference_indices(fallback, index_by_name, references);
            }
        }
        CascadeValue::Composite(parts) => {
            for part in parts {
                collect_custom_property_reference_indices(part, index_by_name, references);
            }
        }
        CascadeValue::Literal(_)
        | CascadeValue::Initial
        | CascadeValue::Inherit
        | CascadeValue::Indeterminate
        | CascadeValue::GuaranteedInvalid
        | CascadeValue::Unset => {}
    }
}

/// Return component labels only for nodes participating in a cycle.
/// A label is local to this call. Unresolved references do not create nodes.
pub fn custom_property_cyclic_components_v0(
    edges: &BTreeMap<CanonicalCustomPropertyNameV0, Vec<CanonicalCustomPropertyNameV0>>,
) -> BTreeMap<CanonicalCustomPropertyNameV0, usize> {
    let names = edges.keys().collect::<Vec<_>>();
    let index = names
        .iter()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect::<HashMap<_, _>>();
    let graph = CustomPropertyDependencyGraph {
        edges: edges
            .values()
            .map(|deps| {
                deps.iter()
                    .filter_map(|k| index.get(k.as_str()).copied())
                    .collect()
            })
            .collect(),
        names,
        index_by_name: index,
        values: vec![&CascadeValue::Indeterminate; edges.len()],
    };
    let mut result = BTreeMap::new();
    for (label, group) in strongly_connected_components(&graph)
        .into_iter()
        .enumerate()
    {
        if component_is_cyclic(&group, &graph) {
            for i in group {
                result.insert(graph.names[i].clone(), label);
            }
        }
    }
    result
}

fn strongly_connected_components(graph: &CustomPropertyDependencyGraph<'_>) -> Vec<Vec<usize>> {
    let mut finish_order = Vec::with_capacity(graph.names.len());
    let mut visited = vec![false; graph.names.len()];
    for start in 0..graph.names.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![(start, 0usize)];
        while let Some((node, neighbor_index)) = stack.last_mut() {
            if let Some(neighbor) = graph.edges[*node].get(*neighbor_index).copied() {
                *neighbor_index += 1;
                if !visited[neighbor] {
                    visited[neighbor] = true;
                    stack.push((neighbor, 0));
                }
            } else {
                let node = *node;
                stack.pop();
                finish_order.push(node);
            }
        }
    }

    let mut reverse_graph = vec![Vec::new(); graph.names.len()];
    for (source, targets) in graph.edges.iter().enumerate() {
        for target in targets {
            reverse_graph[*target].push(source);
        }
    }
    for neighbors in &mut reverse_graph {
        neighbors.sort_unstable();
    }

    let mut components = Vec::new();
    visited.fill(false);
    while let Some(node) = finish_order.pop() {
        if visited[node] {
            continue;
        }
        let mut component = Vec::new();
        visited[node] = true;
        let mut stack = vec![node];
        while let Some(current) = stack.pop() {
            component.push(current);
            for neighbor in reverse_graph[current].iter().rev() {
                if !visited[*neighbor] {
                    visited[*neighbor] = true;
                    stack.push(*neighbor);
                }
            }
        }
        component.sort_unstable_by_key(|index| graph.names[*index].as_str());
        components.push(component);
    }
    components
}

fn dependency_ordered_components(
    graph: &CustomPropertyDependencyGraph<'_>,
    components: &[Vec<usize>],
) -> Vec<usize> {
    let mut component_by_node = vec![0; graph.names.len()];
    for (component_index, component) in components.iter().enumerate() {
        for node in component {
            component_by_node[*node] = component_index;
        }
    }
    let mut component_dependencies = vec![Vec::new(); components.len()];
    for (source, targets) in graph.edges.iter().enumerate() {
        let source_component = component_by_node[source];
        for target in targets {
            let target_component = component_by_node[*target];
            if source_component != target_component {
                component_dependencies[source_component].push(target_component);
            }
        }
    }
    for dependencies in &mut component_dependencies {
        dependencies.sort_unstable();
        dependencies.dedup();
    }
    let mut dependents = vec![Vec::new(); components.len()];
    for (component, dependencies) in component_dependencies.iter().enumerate() {
        for dependency in dependencies {
            dependents[*dependency].push(component);
        }
    }
    for entries in &mut dependents {
        entries.sort_unstable();
    }
    let mut remaining_dependencies = component_dependencies
        .iter()
        .map(Vec::len)
        .collect::<Vec<_>>();
    let mut ready = (0..components.len())
        .filter(|index| remaining_dependencies[*index] == 0)
        .collect::<VecDeque<_>>();
    let mut schedule = Vec::with_capacity(components.len());
    while let Some(component) = ready.pop_front() {
        schedule.push(component);
        for dependent in &dependents[component] {
            remaining_dependencies[*dependent] -= 1;
            if remaining_dependencies[*dependent] == 0 {
                ready.push_back(*dependent);
            }
        }
    }
    assert_eq!(
        schedule.len(),
        components.len(),
        "the SCC condensation graph is acyclic"
    );
    schedule
}

fn component_is_cyclic(component: &[usize], graph: &CustomPropertyDependencyGraph<'_>) -> bool {
    component.len() > 1
        || component
            .first()
            .is_some_and(|node| graph.edges[*node].contains(node))
}

fn custom_property_iteration_trace_is_monotone(
    trace: &[CustomPropertyLeastFixedPointIterationV0],
) -> bool {
    trace
        .windows(2)
        .all(|pair| pair[0].settled_count <= pair[1].settled_count)
}

fn cascade_value_contains_var_reference(value: &CascadeValue) -> bool {
    match value {
        CascadeValue::Var { .. } => true,
        CascadeValue::Composite(values) => values.iter().any(cascade_value_contains_var_reference),
        CascadeValue::Literal(_)
        | CascadeValue::Initial
        | CascadeValue::Inherit
        | CascadeValue::Indeterminate
        | CascadeValue::GuaranteedInvalid
        | CascadeValue::Unset => false,
    }
}

/// Describes the finite graph computation used by custom-property substitution.
pub fn custom_property_bounded_fixed_point_computation_witness()
-> CustomPropertyBoundedFixedPointComputationWitnessV0 {
    CustomPropertyLeastFixedPointProofV0 {
        finite_domain: "canonical custom-property environment keys form a fixed finite dependency graph",
        transfer_function: "strongly connected components are scheduled dependency-first; cyclic components become guaranteed-invalid and acyclic components substitute against memoized dependencies",
        bounded_fixed_point_computation_witness: "every strongly connected component is processed exactly once; no non-converged approximation is returned",
        monotone_witness: "the compatibility trace records a nondecreasing count of bindings settled by the component schedule",
        monotonic_progress_witness: "each scheduled component only adds finalized bindings to the resolved environment",
        iteration_bound_formula: "max(1, strongly_connected_component_count)",
        cycle_policy: "fallback references are dependency edges and every member of a cyclic strongly connected component becomes guaranteed-invalid before outer fallbacks are evaluated",
        proof_obligations: vec![
            "canonical-key dependency graph",
            "fallback-inclusive dependency edges",
            "complete strongly connected component partition",
            "whole-cycle guaranteed-invalid assignment",
            "dependency-ordered acyclic substitution",
            "no non-converged approximation return",
        ],
    }
}

/// Compatibility wrapper for the earlier proof-oriented name.
fn custom_property_least_fixed_point_proof() -> CustomPropertyLeastFixedPointProofV0 {
    custom_property_bounded_fixed_point_computation_witness()
}

/// Substitute into an environment already computed for this element.
pub fn substitute_custom_properties_against_resolved_env(
    value: &CascadeValue,
    resolved_env: &CustomPropertyEnv,
) -> CascadeValue {
    match value {
        CascadeValue::Literal(_)
        | CascadeValue::Initial
        | CascadeValue::Inherit
        | CascadeValue::Indeterminate
        | CascadeValue::GuaranteedInvalid
        | CascadeValue::Unset => value.clone(),
        CascadeValue::Composite(parts) => {
            let resolved_parts = parts
                .iter()
                .map(|part| substitute_custom_properties_against_resolved_env(part, resolved_env))
                .collect::<Vec<_>>();
            // A required substitution that can never succeed invalidates the
            // whole sequence, even when a sibling binding is unknown.
            if resolved_parts.contains(&CascadeValue::GuaranteedInvalid) {
                return CascadeValue::GuaranteedInvalid;
            }
            // A selected but unknown binding remains unknown at every nesting
            // level. It is distinct from a token join rejected by serialization.
            if resolved_parts.contains(&CascadeValue::Indeterminate) {
                return CascadeValue::Indeterminate;
            }
            CascadeValue::Composite(resolved_parts)
        }
        CascadeValue::Var { name, fallback } => match resolved_env.get(name) {
            Some(CascadeValue::Unset | CascadeValue::GuaranteedInvalid) | None => fallback
                .as_deref()
                .map(|fallback| {
                    substitute_custom_properties_against_resolved_env(fallback, resolved_env)
                })
                .unwrap_or(CascadeValue::GuaranteedInvalid),
            Some(value) => value.clone(),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CustomPropertySubstitutionOutcome {
    value: CascadeValue,
    invalid_reason: Option<CustomPropertyGuaranteedInvalidReasonV0>,
}

fn substitute_custom_properties_with_reason(
    value: &CascadeValue,
    graph: &CustomPropertyDependencyGraph<'_>,
    resolved_values: &[Option<CascadeValue>],
    invalid_reasons: &[Option<CustomPropertyGuaranteedInvalidReasonV0>],
) -> CustomPropertySubstitutionOutcome {
    match value {
        CascadeValue::Literal(_)
        | CascadeValue::Initial
        | CascadeValue::Inherit
        | CascadeValue::Indeterminate
        | CascadeValue::Unset => CustomPropertySubstitutionOutcome {
            value: value.clone(),
            invalid_reason: None,
        },
        CascadeValue::GuaranteedInvalid => CustomPropertySubstitutionOutcome {
            value: CascadeValue::GuaranteedInvalid,
            invalid_reason: Some(
                CustomPropertyGuaranteedInvalidReasonV0::InvalidDependencyWithoutFallback,
            ),
        },
        CascadeValue::Composite(parts) => {
            // Bound the compatibility tree as well as the compact value
            // projection. In particular, repeated empty substitutions may
            // exhaust the node budget without contributing any bytes.
            let mut nodes = 0usize;
            let mut bytes = 0usize;
            let mut resolved_parts = Vec::with_capacity(parts.len().min(4096));
            let mut invalid_reason = None;
            for part in parts {
                let outcome = substitute_custom_properties_with_reason(
                    part,
                    graph,
                    resolved_values,
                    invalid_reasons,
                );
                let mut stack = vec![(&outcome.value, 1usize)];
                while let Some((part, depth)) = stack.pop() {
                    nodes += 1;
                    match part {
                        CascadeValue::Literal(text) => bytes += text.len(),
                        CascadeValue::Composite(parts)
                            if depth < 64 && parts.len() + stack.len() <= 4096 =>
                        {
                            stack.extend(parts.iter().map(|p| (p, depth + 1)))
                        }
                        CascadeValue::Composite(_) | CascadeValue::Indeterminate => nodes = 4097,
                        _ => {}
                    }
                    if nodes > 4096 || bytes > 65536 {
                        return CustomPropertySubstitutionOutcome {
                            value: CascadeValue::Indeterminate,
                            invalid_reason: None,
                        };
                    }
                }
                invalid_reason = invalid_reason.or(outcome.invalid_reason);
                resolved_parts.push(outcome.value);
            }
            if let Some(invalid_reason) = invalid_reason {
                CustomPropertySubstitutionOutcome {
                    value: CascadeValue::GuaranteedInvalid,
                    invalid_reason: Some(invalid_reason),
                }
            } else {
                CustomPropertySubstitutionOutcome {
                    value: CascadeValue::Composite(resolved_parts),
                    invalid_reason: None,
                }
            }
        }
        CascadeValue::Var { name, fallback } => {
            let Some(index) = graph.index_by_name.get(name.as_str()).copied() else {
                return fallback
                    .as_deref()
                    .map(|fallback| {
                        substitute_custom_properties_with_reason(
                            fallback,
                            graph,
                            resolved_values,
                            invalid_reasons,
                        )
                    })
                    .unwrap_or(CustomPropertySubstitutionOutcome {
                        value: CascadeValue::GuaranteedInvalid,
                        invalid_reason: Some(
                            CustomPropertyGuaranteedInvalidReasonV0::MissingReference,
                        ),
                    });
            };
            assert!(
                resolved_values[index].is_some(),
                "the component schedule must settle dependencies before their consumers"
            );
            let Some(resolved) = resolved_values[index].as_ref() else {
                return CustomPropertySubstitutionOutcome {
                    value: CascadeValue::Indeterminate,
                    invalid_reason: None,
                };
            };
            match resolved {
                CascadeValue::Unset | CascadeValue::GuaranteedInvalid => fallback
                    .as_deref()
                    .map(|fallback| {
                        substitute_custom_properties_with_reason(
                            fallback,
                            graph,
                            resolved_values,
                            invalid_reasons,
                        )
                    })
                    .unwrap_or(CustomPropertySubstitutionOutcome {
                        value: CascadeValue::GuaranteedInvalid,
                        invalid_reason: Some(
                            CustomPropertyGuaranteedInvalidReasonV0::InvalidDependencyWithoutFallback,
                        ),
                    }),
                resolved => CustomPropertySubstitutionOutcome {
                    value: resolved.clone(),
                    invalid_reason: invalid_reasons[index],
                },
            }
        }
    }
}

fn cascade_value_is_resolved(value: &CascadeValue) -> bool {
    match value {
        CascadeValue::Literal(_) => true,
        CascadeValue::Composite(parts) => parts.iter().all(cascade_value_is_resolved),
        CascadeValue::Var { .. }
        | CascadeValue::Initial
        | CascadeValue::Inherit
        | CascadeValue::Indeterminate
        | CascadeValue::GuaranteedInvalid
        | CascadeValue::Unset => false,
    }
}

mod conditional;
pub use conditional::*;
