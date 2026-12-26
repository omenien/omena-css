//! Typed transfers and control edges are the authority. The V0 block stream
//! is a projection after solving, never re-interpreted as source semantics.
use super::*;
use omena_abstract_value::{
    BoundedJoinFixpointNodeV0 as Block, analyze_bounded_join_fixpoint_with_keys,
};
use std::sync::Arc;

#[derive(Clone)]
enum Action<'a> {
    Entry,
    Pass,
    Read(usize, u32),
    Assign(usize, Option<&'a Expression<'a>>),
    Append(usize, u32, &'a Expression<'a>),
    Kill(Option<usize>, &'static str),
    Result(u32, Option<&'a Expression<'a>>),
    Recursive(u32, Cell),
}
type Graph<'a> = Vec<Block<Action<'a>, usize>>;

#[derive(Default)]
struct Exits {
    normal: Vec<usize>,
    jumps: BTreeMap<(usize, bool), Vec<usize>>,
    breaks: Vec<usize>,
    continues: Vec<usize>,
    throws: Vec<usize>,
    returns: Vec<usize>,
}
impl Exits {
    fn merge(&mut self, other: Self) {
        self.normal.extend(other.normal);
        for (target, paths) in other.jumps {
            self.jumps.entry(target).or_default().extend(paths);
        }
        self.breaks.extend(other.breaks);
        self.continues.extend(other.continues);
        self.throws.extend(other.throws);
        self.returns.extend(other.returns);
    }
}

#[derive(Default)]
struct Builder<'a> {
    graph: Graph<'a>,
    labels: Vec<&'static str>,
    bindings: Vec<Option<SourceFlowBindingRefV0>>,
    observed: Vec<usize>,
    return_slot: Option<u32>,
    invalid: bool,
}

const MAX_BLOCKS: usize = 4096;
const MAX_EDGES: usize = 32768;
// Limit retained state, not just node count. A linear chain of declarations
// otherwise keeps a quadratic number of live binding/operand map entries.
const MAX_STATE_CELLS: usize = 512 * 1024;
type Tails = Vec<usize>;

impl<'a> Builder<'a> {
    fn push(&mut self, kind: &'static str, action: Action<'a>, incoming: Tails) -> usize {
        let id = self.graph.len();
        if id >= MAX_BLOCKS {
            self.invalid = true;
            return 0;
        }
        self.graph.push(Block {
            id,
            predecessor_ids: incoming,
            transfer: action,
        });
        self.labels.push(kind);
        self.bindings.push(None);
        id
    }
    fn pass(&mut self, kind: &'static str, incoming: Tails) -> usize {
        self.push(kind, Action::Pass, incoming)
    }
    fn reach(&mut self, id: usize, from: Tails) {
        if self.invalid {
            return;
        }
        self.graph[id].predecessor_ids.extend(from);
    }
    fn region(&mut self, body: &[SourceFlowNode<'a>], incoming: Tails) -> Exits {
        let mut out = Exits {
            normal: incoming,
            ..Exits::default()
        };
        for node in body {
            if out.normal.is_empty() || self.invalid {
                break;
            }
            let current = std::mem::take(&mut out.normal);
            out.merge(self.node(node, current));
        }
        out
    }
    fn node(&mut self, node: &SourceFlowNode<'a>, current: Tails) -> Exits {
        use SourceFlowNode as N;
        let mut out = Exits::default();
        let mut one = |builder: &mut Self, action, kind, binding| {
            let id = builder.push(kind, action, current.clone());
            builder.bindings[id] = binding;
            out.normal.push(id);
        };
        match node {
            N::Observe => {
                self.observed.extend(&current);
                out.normal = current;
            }
            N::Read { binding, span } => one(
                self,
                Action::Read(binding.symbol_ordinal, span.start),
                "read",
                None,
            ),
            N::Assignment {
                binding,
                expression,
            } => {
                let action = binding
                    .as_ref()
                    .map(|b| Action::Assign(b.symbol_ordinal, *expression))
                    .unwrap_or(Action::Pass);
                one(self, action, "assignment", binding.clone());
            }
            N::CompoundAppend {
                binding,
                rhs,
                prior,
            } => {
                let action = binding
                    .as_ref()
                    .map(|b| Action::Append(b.symbol_ordinal, prior.start, rhs))
                    .unwrap_or(Action::Pass);
                one(self, action, "assignment", binding.clone());
            }
            N::OpaqueEffect { binding, reason } => one(
                self,
                Action::Kill(binding.as_ref().map(|b| b.symbol_ordinal), reason),
                "assignment",
                binding.clone(),
            ),
            N::Recursive { slot, facts } => one(
                self,
                Action::Recursive(*slot, Cell::known(facts.clone())),
                "read",
                None,
            ),
            N::Branch {
                then_nodes,
                else_nodes,
            } => {
                let branch = self.pass("branch", current);
                let join = self.pass("join", vec![]);
                out = self.region(then_nodes, vec![branch]);
                out.merge(self.region(else_nodes, vec![branch]));
                if !out.normal.is_empty() {
                    self.reach(join, std::mem::take(&mut out.normal));
                    out.normal.push(join);
                }
            }
            N::CallScope { slot, body } => {
                let previous = self.return_slot.replace(*slot);
                out = self.region(body, current);
                self.return_slot = previous;
                if !out.normal.is_empty() {
                    let implicit = self.push(
                        "read",
                        Action::Result(*slot, None),
                        std::mem::take(&mut out.normal),
                    );
                    out.normal.push(implicit);
                }
                out.normal.append(&mut out.returns);
            }
            N::Switch(arms) => {
                // Test all non-default cases in source order. Default receives
                // only the unmatched path. Matching stops testing, not fall-through.
                let mut remaining = current;
                let mut starts = vec![vec![]; arms.len()];
                let mut default = None;
                for (i, arm) in arms.iter().enumerate() {
                    if let Some(test) = &arm.test {
                        let mut paths = self.region(test, remaining);
                        remaining = std::mem::take(&mut paths.normal);
                        out.merge(paths);
                        if !remaining.is_empty() {
                            let branch = self.pass("branch", remaining);
                            remaining = vec![branch];
                            starts[i].push(branch);
                        }
                    } else {
                        default = Some(i);
                    }
                }
                if let Some(i) = default {
                    starts[i].append(&mut remaining);
                }
                for (arm, mut start) in arms.iter().zip(starts) {
                    start.append(&mut out.normal);
                    if !start.is_empty() {
                        let join = self.pass("join", start);
                        out.merge(self.region(&arm.body, vec![join]));
                    }
                }
                out.normal.append(&mut remaining);
                out.normal.append(&mut out.breaks);
            }
            N::Jump {
                target,
                is_continue,
            } => {
                let kind = if *is_continue { "continue" } else { "break" };
                out.jumps
                    .insert((*target, *is_continue), vec![self.pass(kind, current)]);
            }
            N::Label { target, body } => {
                out = self.region(body, current);
                if let Some(done) = out.jumps.remove(&(*target, false)) {
                    out.normal.extend(done);
                }
            }
            N::Loop {
                labels,
                test,
                body_nodes,
                update,
                post_test,
                close,
            } => {
                let header = self.pass("loopHeader", current);
                let mut enter = vec![header];
                let mut end = vec![];
                if !post_test {
                    let mut tested = self.region(test, enter);
                    enter = std::mem::take(&mut tested.normal);
                    out.merge(tested);
                    end.extend(&enter);
                }
                if !enter.is_empty() {
                    let marker = self.pass("loopBody", enter);
                    let mut body = self.region(body_nodes, vec![marker]);
                    for &label in labels {
                        if let Some(done) = body.jumps.remove(&(label, false)) {
                            body.breaks.extend(done);
                        }
                        if let Some(next) = body.jumps.remove(&(label, true)) {
                            body.continues.extend(next);
                        }
                    }
                    // IteratorClose runs on every premature escape except a
                    // continue targeting this iterator. It may itself throw.
                    if !close.is_empty() {
                        for exits in [&mut body.breaks, &mut body.returns, &mut body.throws]
                            .into_iter()
                            .chain(body.jumps.values_mut())
                        {
                            if !exits.is_empty() {
                                let mut closed = self.region(close, std::mem::take(exits));
                                out.throws.extend(closed.normal.iter().copied());
                                exits.append(&mut closed.normal);
                                out.merge(closed);
                            }
                        }
                    }
                    end.append(&mut body.breaks);
                    body.normal.append(&mut body.continues);
                    let mut next = self.region(update, std::mem::take(&mut body.normal));
                    out.merge(body);
                    if *post_test {
                        let tested = self.region(test, std::mem::take(&mut next.normal));
                        next.merge(tested);
                        end.extend(&next.normal);
                    }
                    self.reach(header, std::mem::take(&mut next.normal));
                    out.merge(next);
                }
                if !end.is_empty() {
                    out.normal.push(self.pass("loopExit", end));
                }
            }
            N::Try {
                try_nodes,
                catch_nodes,
                finally_nodes,
            } => {
                let first = self.graph.len();
                let exceptional = current.clone();
                let mut paths = self.region(try_nodes, current);
                // Implicit throws are possible before/after an effect. Use
                // all reaching intermediate states, never just the final write.
                paths.throws.extend(exceptional);
                paths.throws.extend(first..self.graph.len());
                if let Some(catch) = catch_nodes {
                    let start = self.pass("join", std::mem::take(&mut paths.throws));
                    let first = self.graph.len();
                    paths.merge(self.region(catch, vec![start]));
                    paths.throws.extend(first..self.graph.len());
                }
                if finally_nodes.is_empty() {
                    return paths;
                }
                for (target, incoming) in paths.jumps {
                    if incoming.is_empty() || self.invalid {
                        continue;
                    }
                    let join = self.pass("join", incoming);
                    let mut end = self.region(finally_nodes, vec![join]);
                    out.jumps.entry(target).or_default().append(&mut end.normal);
                    out.merge(end);
                }
                // Normal completion of finally resumes the original completion.
                // Abrupt completion replaces it, even on throw/break/return.
                for (kind, incoming) in [
                    paths.normal,
                    paths.breaks,
                    paths.continues,
                    paths.throws,
                    paths.returns,
                ]
                .into_iter()
                .enumerate()
                {
                    if incoming.is_empty() || self.invalid {
                        continue;
                    }
                    let join = self.pass("join", incoming);
                    let mut end = self.region(finally_nodes, vec![join]);
                    let target = match kind {
                        0 => &mut out.normal,
                        1 => &mut out.breaks,
                        2 => &mut out.continues,
                        3 => &mut out.throws,
                        _ => &mut out.returns,
                    };
                    target.append(&mut end.normal);
                    out.merge(end);
                }
            }
            N::Continue => out.continues.push(self.pass("continue", current)),
            N::Break => out.breaks.push(self.pass("break", current)),
            N::Throw => out.throws.push(self.pass("terminate", current)),
            N::Return(expr) => {
                let action = self
                    .return_slot
                    .map(|slot| Action::Result(slot, *expr))
                    .unwrap_or(Action::Pass);
                out.returns.push(self.push("terminate", action, current));
            }
        }
        out
    }

    // Project away syntax after a read only if it cannot return to the read.
    fn build(mut self, nodes: &[SourceFlowNode<'a>]) -> Option<Self> {
        let entry = self.push("entry", Action::Entry, vec![]);
        self.region(nodes, vec![entry]);
        if self.invalid || self.observed.is_empty() {
            return None;
        }
        let incoming = std::mem::take(&mut self.observed);
        let exit = self.pass("exit", incoming);
        if self.invalid {
            return None;
        }
        let mut keep = vec![false; self.graph.len()];
        let mut work = vec![exit];
        let mut budget = MAX_EDGES;
        while let Some(id) = work.pop() {
            if std::mem::replace(&mut keep[id], true) {
                continue;
            }
            let preds = &mut self.graph[id].predecessor_ids;
            budget = budget.checked_sub(preds.len())?;
            preds.sort_unstable();
            preds.dedup();
            work.extend(preds.iter().copied());
        }
        if !keep[entry] {
            return None;
        }
        let mut map = vec![0; keep.len()];
        let mut next = 0;
        for (i, &live) in keep.iter().enumerate() {
            if live {
                map[i] = next;
                next += 1;
            }
        }
        self.graph.retain(|b| keep[b.id]);
        for node in &mut self.graph {
            let id = map[node.id];
            self.labels[id] = self.labels[node.id];
            self.bindings[id] = self.bindings[node.id].take();
            node.id = id;
            for p in &mut node.predecessor_ids {
                *p = map[*p];
            }
        }
        self.labels.truncate(next);
        self.bindings.truncate(next);
        Some(self)
    }
}

// None at the state level means no execution reached this point. An absent
// binding in a reachable state is unknown, never the identity of a join.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Env {
    bindings: BTreeMap<usize, Cell>,
    // Slots refer to evaluated operands, not mutable lexical bindings. Only
    // executions that evaluated an operand contribute to its saved value.
    reads: BTreeMap<(bool, u32), Cell>,
    invalidated: Option<&'static str>,
}
#[derive(Clone, PartialEq, Eq)]
struct Cell(Result<Arc<StringTypeFactsV2>, &'static str>);

impl Cell {
    fn known(facts: Option<StringTypeFactsV2>) -> Self {
        Self(facts.map(Arc::new).ok_or("missingValueFacts"))
    }
    fn facts(&self) -> Option<&StringTypeFactsV2> {
        self.0.as_deref().ok()
    }
    fn join(&self, other: &Self) -> Self {
        if self == other {
            return self.clone();
        }
        match (&self.0, &other.0) {
            (Err(a), Err(b)) => Self(Err(a.min(b))),
            (Err(_), _) => self.clone(),
            (_, Err(_)) => other.clone(),
            (Ok(a), Ok(b)) => Self(
                merge_type_facts([Some((**a).clone()), Some((**b).clone())])
                    .map(Arc::new)
                    .ok_or("unboundedCompoundConcat"),
            ),
        }
    }
}

type State = Option<Arc<Env>>;
impl Env {
    fn binding(&self, key: usize) -> Cell {
        self.bindings
            .get(&key)
            .cloned()
            .unwrap_or_else(|| Cell(Err(self.invalidated.unwrap_or("unknownBinding"))))
    }
    fn join(left: &State, right: &State) -> State {
        let (Some(a), Some(b)) = (left, right) else {
            return left.clone().or_else(|| right.clone());
        };
        if Arc::ptr_eq(a, b) || a == b {
            return left.clone();
        }
        let mut next = (**a).clone();
        for (id, value) in &mut next.bindings {
            *value = value.join(&b.binding(*id));
        }
        for (id, value) in &b.bindings {
            next.bindings
                .entry(*id)
                .or_insert_with(|| a.binding(*id).join(value));
        }
        for (slot, value) in &b.reads {
            next.reads
                .entry(*slot)
                .and_modify(|old| *old = old.join(value))
                .or_insert_with(|| value.clone());
        }
        next.invalidated = match (a.invalidated, b.invalidated) {
            (Some(x), Some(y)) => Some(x.min(y)),
            (x, y) => x.or(y),
        };
        Some(Arc::new(next))
    }
    fn eval(
        &self,
        expr: &Expression<'_>,
        ctx: &SourceFlowLoweringContext<'_>,
    ) -> Option<StringTypeFactsV2> {
        let context = ExpressionFactContext {
            scoping: ctx.scoping,
            class_helpers: &ctx.class_helpers,
            env: self,
        };
        expression_type_facts_inner(expr, &context, &mut BTreeSet::new(), &mut BTreeSet::new())
    }
    fn apply(input: &State, action: &Action<'_>, ctx: &SourceFlowLoweringContext<'_>) -> State {
        if matches!(action, Action::Entry) {
            return Some(Arc::new(Env::default()));
        }
        if matches!(action, Action::Pass) {
            return input.clone();
        }
        let env = input.as_deref()?;
        let mut next = env.clone();
        let evaluate = |e: &Option<&Expression<'_>>| Cell::known(e.and_then(|e| env.eval(e, ctx)));
        match action {
            Action::Read(id, slot) => {
                next.reads.insert((false, *slot), env.binding(*id));
            }
            Action::Assign(id, expr) => {
                next.bindings.insert(*id, evaluate(expr));
            }
            Action::Append(id, slot, rhs) => {
                let prior = env.reads.get(&(false, *slot)).and_then(Cell::facts);
                let suffix = env.eval(rhs, ctx);
                let result = prior
                    .and_then(finite_values_for_type_facts)
                    .zip(suffix.as_ref().and_then(finite_values_for_type_facts))
                    .and_then(|(a, b)| {
                        finite_type_facts(
                            a.iter()
                                .flat_map(|x| b.iter().map(move |y| format!("{x}{y}"))),
                        )
                    });
                next.bindings.insert(
                    *id,
                    Cell(result.map(Arc::new).ok_or("unboundedCompoundConcat")),
                );
            }
            Action::Kill(Some(id), reason) => {
                next.bindings.insert(*id, Cell(Err(reason)));
            }
            Action::Kill(None, reason) => {
                next.bindings.clear();
                next.invalidated = Some(reason);
            }
            Action::Result(slot, expr) => {
                next.reads.insert((true, *slot), evaluate(expr));
            }
            Action::Recursive(slot, facts) => {
                next.reads.insert((true, *slot), facts.clone());
            }
            Action::Pass | Action::Entry => {}
        }
        Some(Arc::new(next))
    }
}

impl Env {
    pub(super) fn value(&self, binding: usize, slot: Option<u32>) -> Option<StringTypeFactsV2> {
        match slot {
            Some(s) => self.reads.get(&(false, s))?.facts().cloned(),
            None => self.binding(binding).facts().cloned(),
        }
    }
    pub(super) fn call(&self, slot: u32) -> Option<StringTypeFactsV2> {
        self.reads.get(&(true, slot))?.facts().cloned()
    }
}

pub(super) enum Target<'a> {
    Binding(usize),
    Value(usize),
    Usage(usize),
    Expression(&'a Expression<'a>),
}
pub(super) struct Outcome {
    pub(super) snapshot: SourceFlowBlockGraphSnapshotV0,
    pub(super) facts: Option<StringTypeFactsV2>,
    pub(super) cause: Option<&'static str>,
}

impl Builder<'_> {
    fn project(
        &self,
        result: &[omena_abstract_value::BoundedJoinFixpointNodeResultV0<State, usize>],
        ctx: &SourceFlowLoweringContext<'_>,
    ) -> SourceFlowBlockGraphSnapshotV0 {
        let mut blocks = vec![];
        let mut visible = vec![None; self.graph.len()];
        let mut counts = BTreeMap::new();
        for (block, value) in self.graph.iter().zip(result) {
            let kind = self.labels[block.id];
            if kind == "read" {
                continue;
            }
            let binding = self.bindings[block.id].clone();
            let mut transfer_kind = transfer_kind_for_block_kind(kind);
            let mut boundary_effect = ClassBoundaryEffectV0::UnknownBoundary;
            let mut expression_kind = None;
            let mut facts = None;
            match &block.transfer {
                Action::Assign(id, expr) => {
                    if expr.is_some_and(|e| is_concat_expression(e, ctx)) {
                        transfer_kind = "concatFacts";
                    }
                    boundary_effect = expr
                        .map(|expr| class_boundary_effect_for_expression(expr, ctx))
                        .unwrap_or_default();
                    facts = value
                        .output_value
                        .as_ref()
                        .and_then(|env| env.value(*id, None));
                    if let Some(Expression::LogicalExpression(e)) = expr {
                        expression_kind = logical_expression_kind(e);
                    }
                }
                Action::Append(id, prior, rhs) => {
                    if let Some(env) = value.input_value.as_ref() {
                        let before = env.reads.get(&(false, *prior));
                        if before == Some(&env.binding(*id)) {
                            transfer_kind = "compoundAppendFacts";
                            facts = env.eval(rhs, ctx);
                        } else {
                            // V0 has no operand slots. Replaying a compound write
                            // after its RHS changed the binding would be incorrect.
                            transfer_kind = "assignFacts";
                            facts = value
                                .output_value
                                .as_ref()
                                .and_then(|env| env.value(*id, None));
                        }
                    }
                    boundary_effect = match expression_literal_edge(rhs, LiteralEdgeSide::Leading) {
                        LiteralEdgeV0::Whitespace => ClassBoundaryEffectV0::ConcatAtTokenBoundary,
                        LiteralEdgeV0::NonWhitespace => ClassBoundaryEffectV0::ConcatInsideToken,
                        _ => ClassBoundaryEffectV0::UnknownBoundary,
                    };
                }
                Action::Kill(_, reason) => {
                    transfer_kind = "opaqueEffect";
                    expression_kind = Some(*reason);
                }
                _ => {}
            }
            let id = if matches!(kind, "entry" | "exit") {
                kind.to_owned()
            } else {
                let index = counts.entry(kind).or_insert(0usize);
                let label = format!("{kind}:{index}");
                *index += 1;
                label
            };
            visible[block.id] = Some(blocks.len());
            blocks.push(SourceFlowBlockSnapshotV0 {
                id,
                kind,
                transfer_kind,
                successor_block_ids: vec![],
                symbol_ordinal: binding.as_ref().map(|b| b.symbol_ordinal),
                variable_name: binding.as_ref().map(|b| b.name.clone()),
                binding,
                expression_kind,
                boundary_effect,
                ordered_word: facts.as_ref().and_then(ordered_word_for_type_facts),
                facts,
            });
        }
        for block in &self.graph {
            let Some(index) = visible[block.id] else {
                continue;
            };
            let id = blocks[index].id.clone();
            let mut work = block.predecessor_ids.clone();
            let mut seen = BTreeSet::new();
            while let Some(pred) = work.pop() {
                if !seen.insert(pred) {
                    continue;
                }
                if let Some(from) = visible[pred] {
                    blocks[from].successor_block_ids.push(id.clone());
                } else {
                    work.extend(self.graph[pred].predecessor_ids.iter().copied());
                }
            }
        }
        SourceFlowBlockGraphSnapshotV0 {
            entry_block_id: "entry".into(),
            blocks,
        }
    }
}

/// A finite may-set can suppress the open-table fallback for diagnostics
/// only for this closed lexical fragment. Calls, loop-carried values and
/// escaped writes retain their explanatory value but do not prove absence.
fn lexical_usage_fragment(graph: &Graph<'_>) -> bool {
    fn lexical(e: &Expression<'_>) -> bool {
        match transparent_expression(e) {
            Expression::Identifier(_) | Expression::StringLiteral(_) => true,
            Expression::TemplateLiteral(t) => t.expressions.is_empty(),
            Expression::ConditionalExpression(c) => lexical(&c.consequent) && lexical(&c.alternate),
            _ => false,
        }
    }
    graph.iter().all(|block| match &block.transfer {
        Action::Entry | Action::Pass | Action::Read(..) => true,
        Action::Assign(_, e) => e.is_none_or(lexical),
        Action::Kill(..) | Action::Recursive(..) | Action::Result(..) | Action::Append(..) => false,
    })
}

pub(super) fn solve<'a>(
    ctx: &SourceFlowLoweringContext<'a>,
    nodes: &[SourceFlowNode<'a>],
    target: Target<'a>,
    budget: usize,
) -> Outcome {
    let failure = |cause| Outcome {
        facts: None,
        cause: Some(cause),
        snapshot: SourceFlowBlockGraphSnapshotV0 {
            entry_block_id: "entry".into(),
            blocks: vec![],
        },
    };
    let Some(graph) = Builder::default().build(nodes) else {
        return failure("unobservedSourceSite");
    };
    if matches!(target, Target::Usage(_))
        && (graph.labels.contains(&"loopHeader") || !lexical_usage_fragment(&graph.graph))
    {
        return failure("openUsageFragment");
    }
    // Bound even an all-to-all loop. Any path may contain every register,
    // but multiple writes to a symbol count only once.
    let slots = graph
        .graph
        .iter()
        .filter_map(|node| match node.transfer {
            Action::Read(_, slot) => Some((0, slot as usize)),
            Action::Result(slot, _) | Action::Recursive(slot, _) => Some((1, slot as usize)),
            Action::Assign(id, _) | Action::Append(id, ..) | Action::Kill(Some(id), _) => {
                Some((2, id))
            }
            Action::Entry | Action::Pass | Action::Kill(None, _) => None,
        })
        .collect::<BTreeSet<_>>();
    if graph.graph.len().saturating_mul(slots.len()) > MAX_STATE_CELLS {
        return failure("flowStateBudget");
    }
    let run = analyze_bounded_join_fixpoint_with_keys(
        &graph.graph,
        budget,
        None,
        Some(Arc::new(Env::default())),
        Env::join,
        |input, step| Env::apply(input, step, ctx),
    );
    #[cfg(feature = "test-support")]
    if let Some(inspect) = &ctx.inspect {
        inspect.iterations.set(run.iteration_count);
    }
    if !run.converged {
        return failure("flowDidNotConverge");
    }
    let Some(env) = run.nodes.last().and_then(|exit| exit.output_value.as_ref()) else {
        return failure("unobservedSourceSite");
    };
    let cell = match target {
        Target::Binding(id) | Target::Usage(id) | Target::Value(id) => env.binding(id),
        Target::Expression(expr) => Cell::known(env.eval(expr, ctx)),
    };
    Outcome {
        facts: cell.facts().cloned(),
        cause: cell.0.err(),
        snapshot: if matches!(target, Target::Binding(_)) {
            graph.project(&run.nodes, ctx)
        } else {
            SourceFlowBlockGraphSnapshotV0 {
                entry_block_id: "entry".into(),
                blocks: vec![],
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::SourceType;

    #[test]
    fn keyed_schedule_and_missing_effect_controls() -> Result<(), &'static str> {
        for (prefix, want) in [
            ("let k='a'; k+='b';", vec!["ab"]),
            ("let k='a';for(k='b';flag;){break}", vec!["b"]),
            ("let k='a';try{call()}finally{k='b'}", vec!["b"]),
            ("let k='a'; function f(){k='b'} f();", vec!["b"]),
            ("let k='a';while(flag){k='b'}", vec!["a", "b"]),
        ] {
            let source = format!("function view(flag){{{prefix}return k}}");
            let offset = source.rfind('k').ok_or("site")?;
            let allocator = Allocator::default();
            let parsed = Parser::new(&allocator, &source, SourceType::tsx()).parse();
            assert!(parsed.diagnostics.is_empty());
            let semantic = SemanticBuilder::new_compiler()
                .build(&parsed.program)
                .semantic;
            let scoping = semantic.scoping();
            let binding = reference_binding_for_offset(&parsed.program, scoping, "k", offset)
                .ok_or("binding")?
                .symbol_ordinal;
            let (ctx, nodes) =
                lower::lower(&parsed.program, scoping, Observation::Identifier(offset), 8);
            let mut graph = Builder::default().build(&nodes).ok_or("graph")?.graph;
            let exit = graph.last().ok_or("exit")?.id;
            let run = |blocks: &Graph<'_>| {
                let state = analyze_bounded_join_fixpoint_with_keys(
                    blocks,
                    64,
                    None,
                    Some(Arc::new(Env::default())),
                    Env::join,
                    |input, step| Env::apply(input, step, &ctx),
                );
                assert!(state.converged);
                state
                    .nodes
                    .into_iter()
                    .find(|n| n.id == exit)?
                    .output_value?
                    .binding(binding)
                    .facts()
                    .and_then(finite_values_for_type_facts)
            };
            let expected: Vec<String> = want.into_iter().map(String::from).collect();
            assert_eq!(run(&graph).as_ref(), Some(&expected), "{prefix}");
            graph.reverse();
            for node in &mut graph {
                node.predecessor_ids.reverse();
            }
            assert_eq!(run(&graph).as_ref(), Some(&expected), "{prefix}");
            // Keep source and observation unchanged. Drop a real lowering
            // effect, not the fixture text or its expected answer.
            let site=graph.iter_mut().find(|block| matches!(block.transfer,Action::Assign(id,_)|Action::Append(id,..) if id==binding)).ok_or("required transfer")?;
            site.transfer = Action::Pass;
            assert_ne!(
                run(&graph).as_ref(),
                Some(&expected),
                "ineffective mutation {prefix}"
            );
        }
        Ok(())
    }

    #[test]
    fn state_budget_is_local_to_the_demanded_prefix() -> Result<(), &'static str> {
        let many = (0..850)
            .map(|n| format!("let x{n}='y';"))
            .collect::<String>();
        for (pre, post, expected) in [
            ("", many.as_str(), None),
            (many.as_str(), "", Some("flowStateBudget")),
        ] {
            let text = format!("let k='a';{pre}use(k);{post}");
            let site = text.rfind('k').ok_or("site")?;
            let resolution =
                resolve_source_flow_with_budget_v0("test.ts", &text, None, "k", site, 64, 8)
                    .ok_or("resolution")?;
            assert_eq!(resolution.top_cause, expected);
            assert_eq!(resolution.facts.is_some(), expected.is_none());
        }
        Ok(())
    }
}
