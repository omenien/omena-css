//! Compare the product query, a replay of its projected graph, and a separate
//! OXC block adapter on the same independent source offsets. No product writes.
use omena_abstract_value::{
    AbstractClassValueV0 as Value, BoundedJoinFixpointNodeV0 as Node,
    analyze_bounded_join_fixpoint_with_keys, bottom_class_value, concatenate_abstract_class_values,
    exact_class_value, join_abstract_class_values, top_class_value,
};
use omena_query::{
    OmenaQuerySourceControlFlowGraphCaptureV0, resolve_omena_query_source_precision_for_source,
    summarize_omena_query_source_control_flow_graph_for_source_language,
};
use oxc_allocator::Allocator;
use oxc_ast::{
    AstKind,
    ast::{AssignmentOperator, AssignmentTarget, Expression},
};
use oxc_cfg::{EdgeType, graph::visit::EdgeRef};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, SourceType};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    time::Instant,
};

#[derive(Deserialize)]
struct Site {
    id: String,
    source: String,
    variable: String,
    offset: usize,
    #[serde(default)]
    path: String,
    #[serde(default)]
    provider: Vec<String>,
}

#[derive(Clone)]
enum Step {
    Start,
    Write(Value),
    Append(Value),
    Read,
    Pass,
}

fn solve(layers: Vec<Node<Vec<Step>, usize>>, observe: usize) -> serde_json::Value {
    let solve = analyze_bounded_join_fixpoint_with_keys(
        &layers,
        64,
        bottom_class_value(),
        top_class_value(),
        join_abstract_class_values,
        |input, steps| {
            steps.iter().fold(input.clone(), |state, step| match step {
                Step::Start => top_class_value(),
                _ if state == Value::Bottom => state,
                Step::Write(v) => v.clone(),
                Step::Append(rhs) => match (&state, rhs) {
                    (
                        Value::Exact { .. } | Value::FiniteSet { .. },
                        Value::Exact { .. } | Value::FiniteSet { .. },
                    ) => concatenate_abstract_class_values(&state, rhs),
                    _ => top_class_value(),
                },
                _ => state,
            })
        },
    );
    let result = solve.nodes.iter().find(|n| n.id == observe);
    let value = if solve.converged {
        result
            .map(|n| n.output_value.clone())
            .unwrap_or_else(top_class_value)
    } else {
        top_class_value()
    };
    json!({"value":value,"iterations":solve.iteration_count,"converged":solve.converged,"blocks":layers.len()})
}

fn replay(c: &OmenaQuerySourceControlFlowGraphCaptureV0) -> Option<serde_json::Value> {
    let g = &c.snapshot;
    let ids = g
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect::<BTreeMap<_, _>>();
    let mut nodes = Vec::with_capacity(g.blocks.len());
    for (i, b) in g.blocks.iter().enumerate() {
        let val = || {
            b.facts
                .as_ref()
                .and_then(|f| f.values.as_ref())
                .and_then(|vs| {
                    vs.iter()
                        .map(exact_class_value)
                        .reduce(|a, b| join_abstract_class_values(&a, &b))
                })
                .unwrap_or_else(top_class_value)
        };
        let step = if b.id == g.entry_block_id {
            Step::Start
        } else if b
            .symbol_ordinal
            .is_some_and(|o| o != c.binding.symbol_ordinal)
        {
            Step::Pass
        } else {
            match b.transfer_kind {
                "assignFacts" | "concatFacts" => Step::Write(val()),
                "compoundAppendFacts" => Step::Append(val()),
                "opaqueEffect" => Step::Write(top_class_value()),
                _ => Step::Pass,
            }
        };
        nodes.push(Node {
            id: i,
            predecessor_ids: vec![],
            transfer: vec![step],
        });
    }
    for (from, b) in g.blocks.iter().enumerate() {
        for to in &b.successor_block_ids {
            nodes
                .get_mut(*ids.get(to.as_str())?)?
                .predecessor_ids
                .push(from);
        }
    }
    Some(solve(nodes, *ids.get("exit")?))
}

fn expression(e: &Expression<'_>) -> Value {
    match e.get_inner_expression() {
        Expression::StringLiteral(l) => l
            .value
            .as_str()
            .map(exact_class_value)
            .unwrap_or_else(top_class_value),
        Expression::ConditionalExpression(c) => {
            join_abstract_class_values(&expression(&c.consequent), &expression(&c.alternate))
        }
        _ => top_class_value(),
    }
}

// Standalone prototype. Split a block at the exact read so a later write
// feeds back on the next iteration but cannot satisfy the current read.
fn oxc(site: &Site) -> Option<serde_json::Value> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, &site.source, SourceType::tsx()).parse();
    if parsed.fatal_error || !parsed.diagnostics.is_empty() {
        return None;
    }
    let semantic = SemanticBuilder::new_compiler()
        .with_build_nodes(true)
        .with_cfg(true)
        .build(&parsed.program)
        .semantic;
    let cfg = semantic.cfg()?;
    let nodes = semantic.nodes();
    let scoping = semantic.scoping();
    let target = nodes.iter().find_map(|n| match n.kind() {
        AstKind::IdentifierReference(i)
            if i.name.as_str() == site.variable && i.span.start as usize == site.offset =>
        {
            scoping.get_reference(i.reference_id.get()?).symbol_id()
        }
        _ => None,
    })?;
    let mut events = BTreeMap::<usize, Vec<(u32, Step)>>::new();
    let mut inventory = Vec::new();
    let mut unsupported = 0usize;
    for n in nodes {
        let block = nodes.cfg_id(n.id()).index();
        let span = n.kind().span();
        let step = match n.kind() {
            AstKind::VariableDeclarator(decl)
                if decl
                    .id
                    .get_binding_identifier()
                    .and_then(|id| id.symbol_id.get())
                    == Some(target) =>
            {
                Step::Write(
                    decl.init
                        .as_ref()
                        .map(expression)
                        .unwrap_or_else(top_class_value),
                )
            }
            AstKind::AssignmentExpression(a)
                if matches!(&a.left,AssignmentTarget::AssignmentTargetIdentifier(i)
                if i.reference_id.get().and_then(|r|scoping.get_reference(r).symbol_id())==Some(target)) =>
            {
                match a.operator {
                    AssignmentOperator::Assign => Step::Write(expression(&a.right)),
                    AssignmentOperator::Addition => Step::Append(expression(&a.right)),
                    _ => Step::Write(top_class_value()),
                }
            }
            AstKind::IdentifierReference(i) if i.span.start as usize == site.offset => Step::Read,
            AstKind::CallExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::NewExpression(_) => {
                unsupported += 1;
                Step::Write(top_class_value())
            }
            _ => continue,
        };
        inventory.push((block, span.start, span.end));
        events.entry(block).or_default().push((span.end, step));
    }
    let mut layers = Vec::<Node<Vec<Step>, usize>>::new();
    let mut terminal = BTreeMap::new();
    let mut initial = BTreeMap::new();
    let mut observed = None;
    for id in cfg.graph().node_indices() {
        let mut block = events.remove(&id.index()).unwrap_or_default();
        block.sort_by_key(|(end, _)| *end);
        let mut pred = Vec::new();
        let mut steps = Vec::new();
        initial.insert(id.index(), layers.len());
        for (_, step) in block {
            if matches!(step, Step::Read) {
                let index = layers.len();
                observed = Some(index);
                layers.push(Node {
                    id: index,
                    predecessor_ids: pred,
                    transfer: steps,
                });
                steps = vec![];
                pred = vec![index];
            } else {
                steps.push(step)
            }
        }
        terminal.insert(id.index(), layers.len());
        layers.push(Node {
            id: layers.len(),
            predecessor_ids: pred,
            transfer: steps,
        });
    }
    let mut edges = BTreeMap::<String, usize>::new();
    for edge in cfg.graph().edge_references() {
        *edges.entry(format!("{:?}", edge.weight())).or_default() += 1;
        if matches!(edge.weight(), EdgeType::Unreachable | EdgeType::NewFunction) {
            continue;
        }
        let source = *terminal.get(&edge.source().index())?;
        layers
            .get_mut(*initial.get(&edge.target().index())?)?
            .predecessor_ids
            .push(source);
    }
    for layer in &mut layers {
        if layer.predecessor_ids.is_empty() {
            layer.transfer.insert(0, Step::Start);
        }
    }
    let mut answer = solve(layers, observed?);
    answer["edges"] = json!(edges);
    answer["symbol"] = json!(target.index());
    answer["events"] = json!(inventory);
    answer["unsupported"] = json!(unsupported);
    Some(answer)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut writer = io::BufWriter::new(io::stdout().lock());
    let arm = std::env::args().nth(1);
    for line in io::stdin().lock().lines() {
        let site: Site = serde_json::from_str(&line?)?;
        let path = if site.path.is_empty() {
            "/workspace/Card.tsx"
        } else {
            site.path.as_str()
        };
        let input = site.source.as_str();
        if arm.as_deref() == Some("--effects") {
            let observation = omena_query::source_flow_experiment::inspect_source_lowering_v0(
                input,
                &site.variable,
                site.offset,
                8,
            );
            writeln!(
                writer,
                "{}",
                json!({"id":site.id,"observation":observation})
            )?;
            continue;
        }
        if arm.as_deref() == Some("--contexts") {
            let mut rows = vec![];
            for depth in [1, 2, 4, 8] {
                let started = Instant::now();
                let observation =
                    omena_query::source_flow_experiment::resolve_source_flow_with_budget_v0(
                        path,
                        input,
                        None,
                        &site.variable,
                        site.offset,
                        64,
                        depth,
                    );
                let elapsed = started.elapsed().as_nanos();
                let value = observation.as_ref().and_then(|r| r.facts.as_ref());
                let blocks = observation
                    .as_ref()
                    .map(|r| r.capture.snapshot.blocks.len());
                rows.push(json!({"depth":depth,"ns":elapsed,"blocks":blocks,"facts":value,"cause":observation.and_then(|r|r.top_cause)}));
            }
            writeln!(writer, "{}", json!({"id":site.id,"rows":rows}))?;
            continue;
        }
        if arm.as_deref() == Some("--index") {
            use omena_query::{
                summarize_omena_query_source_import_declarations_for_source_language,
                summarize_omena_query_source_syntax_index_for_source_language,
            };
            let imports = summarize_omena_query_source_import_declarations_for_source_language(
                path, input, None,
            );
            let resolved = imports
                .imports
                .iter()
                .filter(|r| r.specifier.contains(".module."))
                .map(|r| r.style_resolution(&r.specifier))
                .collect();
            let index = summarize_omena_query_source_syntax_index_for_source_language(
                path, input, None, resolved,
            );
            writeln!(
                writer,
                "{}",
                json!({"id":site.id,"accesses":index.module_accesses})
            )?;
            continue;
        }
        if arm.as_deref() == Some("--provider") {
            use omena_query::source_flow_experiment::{
                OmenaQueryClassSiteTypeFactInputV0 as Evidence,
                resolve_omena_query_class_site_values_for_source_with_type_facts as sites,
            };
            let off = sites(path, input, None, &[]);
            let mut rows = vec![];
            for status in ["on", "off", "stale", "failed"] {
                let observations = off
                    .iter()
                    .map(|s| Evidence {
                        site_byte_span: s.site_byte_span,
                        facts: (!matches!(status, "failed")).then(|| {
                            omena_query::StringTypeFactsV2 {
                                kind: if site.provider.len() == 1 {
                                    "exact"
                                } else {
                                    "finiteSet"
                                }
                                .to_owned(),
                                constraint_kind: None,
                                values: Some(site.provider.clone()),
                                prefix: None,
                                suffix: None,
                                min_len: None,
                                max_len: None,
                                char_must: None,
                                char_may: None,
                                may_include_other_chars: None,
                                provenance: Some("pairedFixture".to_owned()),
                            }
                        }),
                        refusal_cause: matches!(status, "failed" | "stale")
                            .then(|| status.to_owned()),
                    })
                    .collect::<Vec<_>>();
                let start = Instant::now();
                let result = sites(
                    path,
                    input,
                    None,
                    if status == "off" { &[] } else { &observations },
                );
                let elapsed = start.elapsed().as_nanos();
                rows.push(json!({"status":status,"sites":result,"ns":elapsed}));
            }
            writeln!(writer, "{}", json!({"id":site.id,"rows":rows}))?;
            continue;
        }
        let begin = Instant::now();
        let prod = resolve_omena_query_source_precision_for_source(
            path,
            input,
            None,
            &site.variable,
            site.offset,
        );
        let product_time = begin.elapsed().as_nanos();
        let begin = Instant::now();
        let g = summarize_omena_query_source_control_flow_graph_for_source_language(
            path,
            input,
            None,
            &site.variable,
            site.offset,
        );
        let shared = g.as_ref().and_then(replay);
        let replay_time = begin.elapsed().as_nanos();
        let begin = Instant::now();
        let oxc_answer = oxc(&site);
        let oxc_time = begin.elapsed().as_nanos();
        writeln!(
            writer,
            "{}",
            json!({"id":site.id,"offset":site.offset,"product":prod,"replay":shared,"oxc":oxc_answer,"ns":[product_time,replay_time,oxc_time],"graph":g})
        )?;
    }
    Ok(())
}
