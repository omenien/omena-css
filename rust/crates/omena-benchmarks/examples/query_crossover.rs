//! Sample independent observations, one JSON record per comparison. No route
//! selection depends on the measurements. Run with `graph [manifest]` (one
//! stylesheet path per line) or `transform` (pairs of path, source on stdin).
use omena_abstract_value::{exact_class_value, top_class_value};
use omena_cascade::*;
use omena_cross_file_summary::{UnifiedHypergraphEdgeKindV0, UnifiedHypergraphHyperedgeV0};
use omena_streaming_ifds::*;
use omena_syntax::ident::AuthoredPropertyTextV0;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    hint::black_box,
    io::{self, Read},
    path::Path,
    time::Instant,
};

type ResultOf<T> = Result<T, Box<dyn std::error::Error>>;
type Links = BTreeSet<(usize, usize)>;
type EdgeEvent = DemandSlicedMonotoneFactPropagationEventKindV0;

fn main() -> ResultOf<()> {
    match std::env::args().nth(1).as_deref() {
        Some("transform") => return transform(),
        Some("graph") => {}
        _ => return Err("expected graph [stylesheet manifest] or transform".into()),
    }
    for n in [8, 32, 128, 512] {
        for shape in ["fanout", "chain", "diamond", "scc"] {
            let links = match shape {
                "fanout" => (1..n).map(|i| (0, i)).collect(),
                "diamond" => (1..n - 1).flat_map(|i| [(0, i), (i, n - 1)]).collect(),
                "scc" => (1..n).map(|i| (i - 1, i)).chain([(n - 1, 1)]).collect(),
                _ => (1..n).map(|i| (i - 1, i)).collect(),
            };
            graph(n, shape, &links, 0)?;
        }
        cascade(n)?;
    }
    if let Some(manifest) = std::env::args().nth(2) {
        let text = std::fs::read_to_string(manifest)?;
        let paths = text
            .lines()
            .filter(|s| !s.is_empty())
            .map(|p| Path::new(p).canonicalize())
            .collect::<Result<Vec<_>, _>>()?;
        for n in [16, 48, 96, paths.len()] {
            if let Some(files) = paths.get(..n) {
                let mut links = Links::new();
                let mut omitted = 0;
                for (i, file) in files.iter().enumerate() {
                    let css = std::fs::read_to_string(file)?;
                    let dialect = if file.extension().is_some_and(|e| e == "scss") {
                        omena_parser::StyleDialect::Scss
                    } else {
                        omena_parser::StyleDialect::Css
                    };
                    let parsed = omena_parser::collect_style_facts(&css, dialect);
                    for spec in parsed
                        .sass_module_edges
                        .into_iter()
                        .map(|e| e.source)
                        .chain(
                            parsed
                                .css_module_composes_edges
                                .into_iter()
                                .filter_map(|e| e.import_source),
                        )
                        .chain(
                            parsed
                                .css_module_value_import_edges
                                .into_iter()
                                .map(|e| e.import_source),
                        )
                        .chain(
                            parsed
                                .icss_import_edges
                                .into_iter()
                                .map(|e| e.import_source),
                        )
                    {
                        let Some(base) = file.parent() else {
                            return Err("missing parent".into());
                        };
                        let target = base.join(&spec);
                        let mut candidates = vec![target.clone()];
                        if let Some(name) = target.file_name().and_then(|p| p.to_str()) {
                            for suffix in ["", ".scss", ".css"] {
                                candidates.extend([
                                    target.with_file_name(format!("{name}{suffix}")),
                                    target.with_file_name(format!("_{name}{suffix}")),
                                ]);
                            }
                        }
                        let selected = candidates
                            .into_iter()
                            .filter_map(|p| p.canonicalize().ok())
                            .filter_map(|p| files.iter().position(|q| *q == p))
                            .collect::<BTreeSet<_>>();
                        if let [j] = selected.into_iter().collect::<Vec<_>>().as_slice() {
                            links.insert((i, *j));
                        } else {
                            omitted += 1;
                        }
                    }
                }
                let root = (0..n)
                    .max_by_key(|r| walk(&links, [*r], false).len())
                    .ok_or("empty graph")?;
                println!(
                    "{}",
                    json!({"kind":"corpus","n":n,"root":root,"edges":links,"omitted":omitted})
                );
                graph(n, "parsed", &links, root)?;
            }
        }
    }
    Ok(())
}

fn transform() -> ResultOf<()> {
    let mut raw = String::new();
    io::stdin().read_to_string(&mut raw)?;
    let input: Vec<(String, String, Vec<String>)> = serde_json::from_str(&raw)?;
    let started = Instant::now();
    let results = input
        .iter()
        .map(|(path, source, passes)| {
            omena_query::execute_omena_query_consumer_build_style_source(path, source, passes)
        })
        .collect::<Vec<_>>();
    let exec = started.elapsed().as_nanos();
    let print = Instant::now();
    let payload = results
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<Vec<_>, _>>()?;
    let encoded = print.elapsed().as_nanos();
    println!(
        "{}",
        json!({"execNs":exec,"serializeNs":encoded,"payload":payload})
    );
    Ok(())
}

// Independent adjacency-free closure. A root occurs in the result iff reached
// by a nonempty path, as in the public delta contract.
fn walk(links: &Links, starts: impl IntoIterator<Item = usize>, reverse: bool) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut stack = starts.into_iter().collect::<Vec<_>>();
    while let Some(v) = stack.pop() {
        for &(a, b) in links {
            let (s, d) = if reverse { (b, a) } else { (a, b) };
            if s == v && seen.insert(d) {
                stack.push(d);
            }
        }
    }
    seen
}
fn name(i: usize) -> String {
    format!("n{i}")
}
fn edges(links: &Links) -> Vec<UnifiedHypergraphHyperedgeV0> {
    links
        .iter()
        .map(|&(a, b)| hyperedge(&format!("e{a}-{b}"), &name(a), &name(b)))
        .collect()
}
fn sorted(ids: impl IntoIterator<Item = String>) -> Vec<String> {
    ids.into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn graph(n: usize, shape: &str, base: &Links, root: usize) -> ResultOf<()> {
    let original = edges(base);
    let seed = |revision, value: &str| {
        demand_sliced_monotone_fact_propagation_event_input_v0(
            "read",
            revision,
            name(root),
            exact_class_value(value),
            None,
        )
    };
    let oracle = DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default();
    let prev = run_demand_sliced_monotone_fact_propagation_exact_v0(
        "prev",
        name(root),
        &original,
        &[seed(1, "button")],
        &oracle,
        None,
    );
    let prior = sorted(walk(base, [root], false).into_iter().map(name));
    for edit in [
        "steady",
        "value",
        "entry-cut",
        "delete",
        "add",
        "replace",
        "mixed",
    ] {
        let mut links = base.clone();
        let incoming = links
            .iter()
            .filter(|(from, _)| *from == root)
            .copied()
            .collect::<Vec<_>>();
        let middle = links.iter().nth(links.len() / 2).copied();
        match edit {
            "entry-cut" => {
                for e in incoming {
                    links.remove(&e);
                }
            }
            "delete" => {
                if let Some(e) = middle {
                    links.remove(&e);
                }
            }
            "add" => {
                links.insert((root, n));
            }
            "replace" => {
                if let Some((a, b)) = middle {
                    links.remove(&(a, b));
                    links.insert((a, n));
                    links.insert((n, b));
                }
            }
            "mixed" => {
                for e in incoming {
                    links.remove(&e);
                }
                links.extend([(root, n), (n, n - 1), (n - 1, n)]);
            }
            _ => {}
        }
        let graph = edges(&links);
        let value = if edit == "value" { "action" } else { "button" };
        let seeds = [seed(2, value)];
        let mut events = seeds.to_vec();
        for (i, &(a, b)) in base.symmetric_difference(&links).enumerate() {
            let mut evt = edge_delete_event(&format!("change{i}"), 2, &name(a), &name(b));
            if links.contains(&(a, b)) {
                evt.event_kind = EdgeEvent::EdgeInsert {
                    from: name(a),
                    to: name(b),
                    edge_kind: "sassForward",
                };
            }
            events.push(evt);
        }
        let begin = Instant::now();
        let delta = demand_sliced_monotone_fact_propagation_reachability_delta_v0(
            name(root),
            &graph,
            &events,
            prior.iter().cloned(),
        );
        let delta_ns = begin.elapsed().as_nanos();
        let mut forward = walk(&links, [root], false);
        assert_eq!(
            delta.reachable_node_ids,
            sorted(forward.iter().copied().map(name)),
            "{shape} {edit} {n}"
        );
        let begin = Instant::now();
        let warm = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "test",
            name(root),
            &graph,
            &events,
            &oracle,
            Some(&prev.summary_cache),
        );
        let warm_ns = begin.elapsed().as_nanos();
        let begin = Instant::now();
        let cold = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "test",
            name(root),
            &graph,
            &events,
            &oracle,
            None,
        );
        let cold_ns = begin.elapsed().as_nanos();
        let parity = warm.output_facts == cold.output_facts;
        assert!(
            parity && warm.reachability_parity_with_batch,
            "observable mismatch {shape} {n} {edit}"
        );
        assert_eq!(
            warm.reused_fact_count + warm.dirty_fact_count,
            warm.output_fact_count
        );
        forward.insert(root);
        let expected = |ids: &BTreeSet<usize>| {
            sorted(ids.iter().map(|i| format!("{}|exact:{value}", name(*i))))
        };
        let start = Instant::now();
        let keys = demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(&graph, &seeds);
        let batch_ns = start.elapsed().as_nanos();
        assert_eq!(keys, expected(&forward));
        let start = Instant::now();
        let idx = demand_sliced_monotone_fact_propagation_demand_index_v0(&graph);
        let index_ns = start.elapsed().as_nanos();
        println!(
            "{}",
            json!({"kind":"delta","n":n,"shape":shape,"edit":edit,"edges":links.len(),"reachable":forward.len(),"events":events.len(),"warmNs":warm_ns,"coldNs":cold_ns,"deltaNs":delta_ns,"coldVisits":warm.batch_reachability_work_node_visits,"visits":delta.node_visit_count,"dirtyNodes":delta.dirty_node_ids.len(),"reused":warm.reused_fact_count,"dirty":warm.dirty_fact_count,"causes":warm.fallback_causes,"rawParity":warm.incremental_precision_parity_with_batch,"reachParity":warm.reachability_parity_with_batch,"finalParity":parity,"indexNs":index_ns,"batchNs":batch_ns})
        );
        for width in [1, n / 4, n] {
            let target = (n - width..n).collect::<Vec<_>>();
            let target_names = target.iter().copied().map(name).collect::<Vec<_>>();
            let mut back = walk(&links, target.clone(), true);
            back.extend(target);
            let projection = forward
                .intersection(&back)
                .copied()
                .collect::<BTreeSet<_>>();
            let start = Instant::now();
            let demand = run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
                &[name(root)],
                &target_names,
                &idx,
                black_box(&seeds),
            );
            let demand_ns = start.elapsed().as_nanos();
            let projected = sorted(projection.iter().copied().map(name));
            let facts = expected(&projection);
            let shape_ok = sorted(demand.projection_node_ids) == projected;
            let fact_ok = demand.fact_keys == facts;
            assert!(
                shape_ok && fact_ok,
                "incorrect projection {shape} {n} {edit} {width}"
            );
            println!(
                "{}",
                json!({"kind":"demand","n":n,"width":width,"shape":shape,"edit":edit,"demandNs":demand_ns,"indexNs":index_ns,"batchNs":batch_ns,"visits":demand.transfer_visit_count,"projected":projection.len(),"shapeOk":shape_ok,"factOk":fact_ok})
            );
        }
    }
    Ok(())
}
fn hyperedge(id: &str, from: &str, to: &str) -> UnifiedHypergraphHyperedgeV0 {
    UnifiedHypergraphHyperedgeV0 {
        schema_version: "0",
        product: "test.hyperedge",
        layer_marker: "hypergraph-monotone-fact-propagation",
        feature_gate: "hypergraph-monotone-fact-propagation",
        hyperedge_id: id.to_string(),
        edge_kind: UnifiedHypergraphEdgeKindV0::SassForward,
        source_summary_edge_id: id.to_string(),
        source_edge_kind: "sassForward",
        source_status: "known",
        tail_node_ids: vec![from.to_string()],
        head_node_id: to.to_string(),
        order_significant_tail: false,
    }
}

fn edge_delete_event(
    id: &str,
    revision: u64,
    from: &str,
    to: &str,
) -> DemandSlicedMonotoneFactPropagationEventInputV0 {
    DemandSlicedMonotoneFactPropagationEventInputV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "test.event-input",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        event_id: id.to_string(),
        revision,
        event_kind: DemandSlicedMonotoneFactPropagationEventKindV0::EdgeDelete {
            from: from.to_string(),
            to: to.to_string(),
            edge_kind: "sassForward",
        },
        node_id: from.to_string(),
        value: top_class_value(),
        refinement_context_digest: None,
    }
}

fn streaming_winner_manager(
    variable_count: usize,
    declaration_count: usize,
    apply_cache_capacity: usize,
    rebuild_interval_operations: u64,
) -> Result<FirstWitnessManagerV0, FirstWitnessErrorV0> {
    let atoms = (0..variable_count)
        .map(|index| format!("guard-{index}"))
        .collect::<Vec<_>>();
    let mut manager = FirstWitnessManagerV0::new(
        VariableOrderRegistrationV0::site_first_appearance(atoms)?,
        FirstWitnessManagerConfigV0 {
            shortcuts: false,
            apply_cache_capacity,
            rebuild_interval_operations,
        },
    );
    manager.register_declaration_terminals(
        (0..declaration_count).filter_map(|id| u32::try_from(id).ok()),
    )?;
    Ok(manager)
}
fn guarded_root_from_typed_fragment_mask(
    manager: &mut FirstWitnessManagerV0,
    declaration_id: u32,
    mask: u64,
    variable_count: usize,
) -> Result<GuardedCascadeWinnerRootV0, Box<dyn std::error::Error>> {
    let conditions = (0..variable_count)
        .filter(|variable| mask & (1 << variable) != 0)
        .map(|variable| {
            Ok(GuardedCascadeConditionAtomV0::media(
                format!("guard-{variable}"),
                [u32::try_from(variable)?],
                false,
            ))
        })
        .collect::<Result<Vec<_>, std::num::TryFromIntError>>()?;
    let alphabet = conditions
        .iter()
        .map(|condition| condition.atom().to_string())
        .collect::<Vec<_>>();
    let fragment = GuardedCascadeFragmentV0::admit(
        alphabet,
        [GuardedCascadeCandidateV0::new(
            declaration_id,
            ".typed-fragment",
            AuthoredPropertyTextV0::new("color"),
            declaration_id,
            GuardedCascadeSpecificityExactnessV0::Exact,
            0,
            conditions,
        )],
    )?;
    Ok(build_guarded_cascade_winner_v0(manager, &fragment)?)
}

// The checker builds the whole sorted fragment in a new manager. It shares
// neither terminals nor tree nodes with the incremental candidate. A third
// check enumerates every guard assignment using ordinary integer priorities.
fn cascade(n: usize) -> ResultOf<()> {
    let mut mgr = streaming_winner_manager(4, n + 4, 16384, u64::MAX)?;
    let mut tree = IncrementalGuardedCascadeWinnerV0::<u64>::new();
    let mut entries = BTreeMap::new();
    for i in 0..n {
        let key = u64::try_from(i)? + 1;
        let mask = key.wrapping_mul(13).wrapping_add(160) % 16;
        let id = u32::try_from(i)?;
        entries.insert(key, (id, mask));
        let root = guarded_root_from_typed_fragment_mask(&mut mgr, id, mask, 4)?;
        tree.insert(&mut mgr, key, root)?;
    }
    let last = u64::try_from(n)?;
    let next = u32::try_from(n)?;
    for (edit, key, update) in [
        ("append", last + 1, Some((next, 5))),
        ("prepend", 0, Some((next + 1, 1))),
        ("replace", last, Some((next + 2, 2))),
        ("remove-inner", last / 2, None),
        ("remove-max", last + 1, None),
        ("remove-min", 0, None),
    ] {
        let before = tree.aggregate_updates();
        let start = Instant::now();
        if let Some((id, mask)) = update {
            let root = guarded_root_from_typed_fragment_mask(&mut mgr, id, mask, 4)?;
            tree.insert(&mut mgr, key, root)?;
            entries.insert(key, (id, mask));
        } else {
            tree.remove(&mut mgr, &key)?;
            entries.remove(&key);
        }
        let delta_ns = start.elapsed().as_nanos();
        let start = Instant::now();
        let mut reference = streaming_winner_manager(4, n + 4, 16384, u64::MAX)?;
        let mut candidates = Vec::new();
        for (&order, &(id, mask)) in &entries {
            let conditions = (0u32..4)
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| GuardedCascadeConditionAtomV0::media(format!("guard-{i}"), [i], false))
                .collect::<Vec<_>>();
            candidates.push(GuardedCascadeCandidateV0::new(
                id,
                ".typed-fragment",
                AuthoredPropertyTextV0::new("color"),
                order,
                GuardedCascadeSpecificityExactnessV0::Exact,
                0,
                conditions,
            ));
        }
        let alphabet = (0..4).map(|i| format!("guard-{i}")).collect::<Vec<_>>();
        let fragment = GuardedCascadeFragmentV0::admit(alphabet, candidates)?;
        let root = build_guarded_cascade_winner_v0(&mut reference, &fragment)?;
        let fresh_ns = start.elapsed().as_nanos();
        for bits in 0..16u64 {
            let assignment = (0..4).map(|i| bits & (1 << i) != 0).collect::<Vec<_>>();
            let expected = entries
                .values()
                .rev()
                .find(|(_, mask)| bits & mask == *mask)
                .map(|(id, _)| *id);
            assert_eq!(
                evaluate_guarded_cascade_winner_v0(&mgr, tree.root(), &assignment)?,
                expected
            );
            assert_eq!(
                evaluate_guarded_cascade_winner_v0(&reference, root, &assignment)?,
                expected
            );
        }
        println!(
            "{}",
            json!({"kind":"cascade","n":n,"edit":edit,"updates":tree.aggregate_updates()-before,"length":entries.len(),"deltaNs":delta_ns,"freshNs":fresh_ns,"assignments":16})
        );
    }
    Ok(())
}
