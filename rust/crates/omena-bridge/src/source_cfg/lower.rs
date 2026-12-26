//! Syntax is lowered in evaluation order. A read is a point in the graph, not
//! the end of the prefix ending at the statement containing the read.
use super::*;
use oxc_ast::AstKind;
use oxc_ast::ast::{ChainElement, JSXExpression};

#[derive(Clone, Copy)]
pub(super) enum Observation {
    Identifier(usize),
    Expression(Span),
}

impl Observation {
    fn offset(self) -> usize {
        match self {
            Self::Identifier(i) => i,
            Self::Expression(s) => s.start as usize,
        }
    }
    fn matches(self, expr: &Expression<'_>) -> bool {
        match self {
            Self::Identifier(i) => {
                matches!(expr, Expression::Identifier(id) if span_contains(id.span,i))
            }
            Self::Expression(s) => expr.span() == s,
        }
    }
}

pub(super) type CalleeMap<'a> = BTreeMap<usize, (&'a FormalParameters<'a>, LocalCalleeBody<'a>)>;

pub(super) struct SourceFlowLoweringContext<'a> {
    pub(super) scoping: &'a Scoping,
    pub(super) local_callees: CalleeMap<'a>,
    pub(super) closure_mutated_bindings: Vec<SourceFlowBindingRefV0>,
    observation: Observation,
    pub(super) depth_limit: usize,
    pub(super) escaped_eval: bool,
    pub(super) class_helpers: BTreeSet<usize>,
    budget: std::cell::Cell<usize>,
    #[cfg(feature = "test-support")]
    pub(super) inspect: Option<&'a Observer>,
}

enum Container<'a> {
    Statements(&'a [Statement<'a>]),
    Expression(&'a Expression<'a>),
}

struct Inventory<'a> {
    container: Container<'a>,
    functions: Vec<Span>,
    captures: BTreeMap<usize, SourceFlowBindingRefV0>,
    aliases: Vec<(usize, usize)>,
    context: SourceFlowLoweringContext<'a>,
}

impl<'a> Inventory<'a> {
    fn bind(
        &mut self,
        id: &BindingIdentifier<'_>,
        params: &'a FormalParameters<'a>,
        body: LocalCalleeBody<'a>,
    ) {
        if let Some(symbol) = binding_identifier_symbol_id(id)
            && !self.context.scoping.symbol_is_mutated(symbol)
            && params.items.iter().all(|param| {
                binding_pattern_identifier(&param.pattern).is_some() && param.initializer.is_none()
            })
            && params.rest.is_none()
        {
            self.context
                .local_callees
                .insert(symbol.index(), (params, body));
        }
    }
}

impl<'a> Visit<'a> for Inventory<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let at = self.context.observation.offset();
        match kind {
            AstKind::Function(f) => {
                self.functions.push(f.span);
                if let Some(body) = f.body.as_deref() {
                    if span_contains(body.span, at) {
                        self.container = Container::Statements(&body.statements);
                    }
                    if !f.generator
                        && !f.r#async
                        && let Some(id) = &f.id
                    {
                        self.bind(id, &f.params, LocalCalleeBody::Block(body));
                    }
                }
            }
            AstKind::ArrowFunctionExpression(f) => {
                self.functions.push(f.span);
                if span_contains(f.body.span(), at) {
                    if let Some(expr) = f.body.as_expression() {
                        self.container = Container::Expression(expr);
                    } else if let Some(body) = f.body.as_function_body() {
                        self.container = Container::Statements(&body.statements);
                    }
                }
            }
            AstKind::VariableDeclarator(d) => {
                if let (Some(id), Some(init)) = (binding_pattern_identifier(&d.id), d.init.as_ref())
                {
                    match transparent_expression(init) {
                        Expression::Identifier(remote) => {
                            if let Some(symbol) = binding_identifier_symbol_id(id)
                                && self
                                    .context
                                    .scoping
                                    .symbol_flags(symbol)
                                    .is_const_variable()
                                && let Some(parent) =
                                    binding_ref_from_reference(self.context.scoping, remote)
                            {
                                self.aliases.push((symbol.index(), parent.symbol_ordinal));
                            }
                        }
                        Expression::ArrowFunctionExpression(f) if !f.r#async => {
                            self.bind(id, &f.params, LocalCalleeBody::Arrow(f))
                        }
                        Expression::FunctionExpression(f) if !f.generator && !f.r#async => {
                            if let Some(body) = f.body.as_deref() {
                                self.bind(id, &f.params, LocalCalleeBody::Block(body));
                            }
                        }
                        _ => {}
                    }
                }
            }
            AstKind::CallExpression(call)
                if !self.functions.is_empty()
                    && matches!(transparent_expression(&call.callee),Expression::Identifier(i) if i.name.as_str()=="eval") =>
            {
                self.context.escaped_eval = true;
            }
            AstKind::IdentifierReference(id) => {
                if let Some(span) = self.functions.last()
                    && let Some(index) = id.reference_id.get()
                    && let reference = self.context.scoping.get_reference(index)
                    && reference.is_write()
                    && let Some(symbol) = reference.symbol_id()
                    && !span_contains(
                        *span,
                        self.context.scoping.symbol_span(symbol).start as usize,
                    )
                {
                    self.captures.insert(
                        symbol.index(),
                        binding_ref_from_symbol(symbol, id.name.as_str()),
                    );
                }
            }
            _ => {}
        }
    }
    fn leave_node(&mut self, kind: AstKind<'a>) {
        if matches!(
            kind,
            AstKind::Function(_) | AstKind::ArrowFunctionExpression(_)
        ) {
            self.functions.pop();
        }
    }
}

pub(super) fn lower<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    observation: Observation,
    depth_limit: usize,
) -> (SourceFlowLoweringContext<'a>, Vec<SourceFlowNode<'a>>) {
    lower_inner(
        program,
        scoping,
        observation,
        depth_limit,
        #[cfg(feature = "test-support")]
        None,
    )
}

#[cfg(feature = "test-support")]
#[derive(Default, Serialize)]
pub(super) struct Observer {
    events: std::cell::RefCell<Vec<Lowered>>,
    pub(super) iterations: std::cell::Cell<usize>,
}

#[cfg(feature = "test-support")]
#[derive(Serialize)]
struct Lowered {
    start: u32,
    end: u32,
    depth: usize,
    transfers: Vec<&'static str>,
}

#[cfg(feature = "test-support")]
impl SourceFlowLoweringContext<'_> {
    fn trace(&self, span: Span, depth: usize, nodes: &[SourceFlowNode<'_>]) {
        let Some(observer) = &self.inspect else {
            return;
        };
        use SourceFlowNode as N;
        let transfers = nodes
            .iter()
            .map(|n| match n {
                N::Assignment {
                    expression: Some(_),
                    ..
                } => "write",
                N::Assignment { .. } => "unknownWrite",
                N::CompoundAppend { .. } => "readModifyWrite",
                N::OpaqueEffect { reason, .. } => reason,
                N::Branch { .. } => "branch",
                N::Try { .. } => "try",
                N::Loop { .. } => "loop",
                N::Switch(_) => "switch",
                N::CallScope { .. } => "invoke",
                N::Recursive { .. } => "summary",
                N::Label { .. } => "label",
                N::Jump { .. } => "jump",
                N::Continue => "continue",
                N::Break => "break",
                N::Throw => "throw",
                N::Return(_) => "return",
                N::Read { .. } => "read",
                N::Observe => "observe",
            })
            .collect();
        let mut events = observer.events.borrow_mut();
        events.push(Lowered {
            start: span.start,
            end: span.end,
            depth,
            transfers,
        });
    }
}

pub(super) fn lower_inner<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    observation: Observation,
    depth_limit: usize,
    #[cfg(feature = "test-support")] inspect: Option<&'a Observer>,
) -> (SourceFlowLoweringContext<'a>, Vec<SourceFlowNode<'a>>) {
    let mut scan = Inventory {
        container: Container::Statements(&program.body),
        functions: vec![],
        captures: BTreeMap::new(),
        aliases: vec![],
        context: SourceFlowLoweringContext {
            scoping,
            local_callees: BTreeMap::new(),
            closure_mutated_bindings: vec![],
            observation,
            depth_limit,
            escaped_eval: false,
            class_helpers: imported_class_helpers(program),
            budget: std::cell::Cell::new(32768),
            #[cfg(feature = "test-support")]
            inspect,
        },
    };
    scan.visit_program(program);
    let mut ctx = scan.context;
    // Immutable aliases share the declaration, but not argument or return slots.
    for _ in 0..depth_limit {
        let len = ctx.local_callees.len();
        for &(child, parent) in &scan.aliases {
            if let Some(binding) = ctx.local_callees.get(&parent).copied() {
                ctx.local_callees.insert(child, binding);
            }
        }
        if len == ctx.local_callees.len() {
            break;
        }
    }
    ctx.closure_mutated_bindings = scan.captures.into_values().collect();
    let mut nodes = match scan.container {
        Container::Statements(body) => {
            // Only siblings of the outermost statement can be discarded here.
            // A later statement *inside* its loop or finally can feed the next visit.
            let end = body.partition_point(|stmt| span_start(stmt.span()) <= observation.offset());
            build_flow_nodes_inner(&body[..end], &ctx, &BTreeSet::new(), 0)
        }
        Container::Expression(expr) => collect_expression_effects(expr, &ctx, &BTreeSet::new(), 0),
    };
    if ctx.budget.get() == 0 {
        nodes.clear();
    }
    (ctx, nodes)
}

pub(super) fn build_flow_nodes_inner<'a>(
    body: &'a [Statement<'a>],
    ctx: &SourceFlowLoweringContext<'a>,
    active: &BTreeSet<usize>,
    depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut out = Vec::new();
    for stmt in body {
        if ctx.budget.get() == 0 {
            break;
        }
        out.extend(statement(stmt, ctx, active, depth));
    }
    out
}

fn statement<'a>(
    stmt: &'a Statement<'a>,
    ctx: &SourceFlowLoweringContext<'a>,
    active: &BTreeSet<usize>,
    depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    use SourceFlowNode as Node;
    ctx.budget.set(ctx.budget.get().saturating_sub(1));
    if ctx.budget.get() == 0 {
        return vec![];
    }
    let effects = |e| collect_expression_effects(e, ctx, active, depth);
    let statements = |s: &'a [Statement<'a>]| build_flow_nodes_inner(s, ctx, active, depth);
    let sub = |s| statement(s, ctx, active, depth);
    let mut out = Vec::new();
    match stmt {
        Statement::IfStatement(s) => {
            out.extend(effects(&s.test));
            out.push(Node::Branch {
                then_nodes: sub(&s.consequent),
                else_nodes: s.alternate.as_ref().map(sub).unwrap_or_default(),
            });
        }
        Statement::WhileStatement(s) => out.push(Node::Loop {
            labels: vec![],
            test: effects(&s.test),
            body_nodes: sub(&s.body),
            update: vec![],
            post_test: false,
            close: vec![],
        }),
        Statement::DoWhileStatement(s) => out.push(Node::Loop {
            labels: vec![],
            test: effects(&s.test),
            body_nodes: sub(&s.body),
            update: vec![],
            post_test: true,
            close: vec![],
        }),
        Statement::ForStatement(s) => {
            if let Some(init) = &s.init {
                if let ForStatementInit::VariableDeclaration(decl) = init {
                    out.extend(assignment_nodes_for_variable_declaration(
                        decl, ctx, active, depth,
                    ));
                } else if let Some(expr) = init.as_expression() {
                    out.extend(effects(expr));
                }
            }
            out.push(Node::Loop {
                labels: vec![],
                test: s.test.as_ref().map(effects).unwrap_or_default(),
                body_nodes: sub(&s.body),
                update: s.update.as_ref().map(effects).unwrap_or_default(),
                post_test: false,
                close: vec![],
            });
        }
        Statement::ForOfStatement(_) | Statement::ForInStatement(_) => {
            let (left, right, body) = match stmt {
                Statement::ForOfStatement(s) => (&s.left, &s.right, &s.body),
                Statement::ForInStatement(s) => (&s.left, &s.right, &s.body),
                _ => unreachable!(),
            };
            out.extend(effects(right));
            let mut body_nodes = opaque_effects_for_for_left(left, ctx, active, depth);
            body_nodes.extend(sub(body));
            out.push(Node::Loop {
                labels: vec![],
                test: closure_mutated_opaque_effects(ctx, "iterationReentry"),
                body_nodes,
                update: vec![],
                post_test: false,
                close: if matches!(stmt, Statement::ForOfStatement(_)) {
                    closure_mutated_opaque_effects(ctx, "iteratorClose")
                } else {
                    vec![]
                },
            });
        }
        Statement::SwitchStatement(s) => {
            out.extend(effects(&s.discriminant));
            out.push(Node::Switch(
                s.cases
                    .iter()
                    .map(|case| SwitchArm {
                        test: case.test.as_ref().map(effects),
                        body: statements(&case.consequent),
                    })
                    .collect(),
            ));
        }
        Statement::TryStatement(s) => {
            let try_nodes = statements(&s.block.body);
            let catch_nodes = s.handler.as_ref().map(|handler| {
                let mut nodes = handler
                    .param
                    .as_ref()
                    .map(|p| {
                        collect_opaque_binding_pattern_effects(
                            &p.pattern,
                            "catchParameter",
                            ctx,
                            active,
                            depth,
                        )
                    })
                    .unwrap_or_default();
                nodes.extend(statements(&handler.body.body));
                nodes
            });
            let finally_nodes = s
                .finalizer
                .as_ref()
                .map(|block| statements(&block.body))
                .unwrap_or_default();
            out.push(Node::Try {
                try_nodes,
                catch_nodes,
                finally_nodes,
            });
        }
        Statement::ReturnStatement(s) => {
            if let Some(expr) = &s.argument {
                out.extend(effects(expr));
            }
            out.push(Node::Return(s.argument.as_ref()));
        }
        Statement::ThrowStatement(s) => {
            out.extend(effects(&s.argument));
            out.push(Node::Throw);
        }
        Statement::BreakStatement(s) if s.label.is_none() => out.push(Node::Break),
        Statement::ContinueStatement(s) if s.label.is_none() => out.push(Node::Continue),
        Statement::BreakStatement(_) | Statement::ContinueStatement(_) => {
            let label = match stmt {
                Statement::BreakStatement(s) => s.label.as_ref(),
                Statement::ContinueStatement(s) => s.label.as_ref(),
                _ => None,
            };
            if let Some(target) = label.and_then(|s| s.label_id.get()) {
                out.push(Node::Jump {
                    target: target.index(),
                    is_continue: matches!(stmt, Statement::ContinueStatement(_)),
                });
            } else {
                ctx.budget.set(0);
            }
        }
        Statement::LabeledStatement(s) => {
            if let Some(id) = s.label.label_id.get() {
                let target = id.index();
                let mut body = sub(&s.body);
                // Consecutive labels may all denote this iteration. A block
                // ending in a loop, however, is a different break target.
                let mut inner = &s.body;
                while let Statement::LabeledStatement(label) = inner {
                    inner = &label.body;
                }
                if matches!(
                    inner,
                    Statement::WhileStatement(_)
                        | Statement::DoWhileStatement(_)
                        | Statement::ForStatement(_)
                        | Statement::ForOfStatement(_)
                        | Statement::ForInStatement(_)
                ) && let Some(Node::Loop { labels, .. }) = body.last_mut()
                {
                    labels.push(target);
                    out.extend(body);
                } else {
                    out.push(Node::Label { target, body });
                }
            } else {
                ctx.budget.set(0);
            }
        }
        Statement::WithStatement(_) => {
            ctx.budget.set(0);
        }
        Statement::ExportDefaultDeclaration(s) => {
            if matches!(
                s.declaration,
                oxc_ast::ast::ExportDefaultDeclarationKind::ClassDeclaration(_)
            ) {
                out.push(Node::OpaqueEffect {
                    binding: None,
                    reason: "classInitialization",
                });
            }
            if let Some(e) = s.declaration.as_expression() {
                out.extend(effects(e));
            }
        }
        Statement::ExportDeclaration(s)
            if matches!(&s.declaration, Declaration::ClassDeclaration(_)) =>
        {
            out.push(Node::OpaqueEffect {
                binding: None,
                reason: "classInitialization",
            })
        }
        Statement::ClassDeclaration(_) => out.push(Node::OpaqueEffect {
            binding: None,
            reason: "classInitialization",
        }),
        _ => out.extend(assignment_nodes_for_statement(stmt, ctx, active, depth)),
    }
    #[cfg(feature = "test-support")]
    ctx.trace(stmt.span(), depth, &out);
    out
}

struct JsxEffects<'a, 'b> {
    ctx: &'b SourceFlowLoweringContext<'a>,
    active: &'b BTreeSet<usize>,
    depth: usize,
    out: Vec<SourceFlowNode<'a>>,
}
impl<'a> Visit<'a> for JsxEffects<'a, '_> {
    fn visit_jsx_expression(&mut self, expr: &JSXExpression<'a>) {
        if let Some(e) = self.alloc(expr).as_expression() {
            self.out.extend(collect_expression_effects(
                e,
                self.ctx,
                self.active,
                self.depth,
            ));
        }
    }
    fn visit_expression(&mut self, expr: &Expression<'a>) {
        self.out.extend(collect_expression_effects(
            self.alloc(expr),
            self.ctx,
            self.active,
            self.depth,
        ));
    }
}

pub(super) fn collect_expression_effects<'a>(
    expression: &'a Expression<'a>,
    ctx: &SourceFlowLoweringContext<'a>,
    active: &BTreeSet<usize>,
    depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    use SourceFlowNode as Node;
    ctx.budget.set(ctx.budget.get().saturating_sub(1));
    if ctx.budget.get() == 0 {
        return vec![];
    }
    let mut out = Vec::new();
    let observed = depth == 0 && ctx.observation.matches(expression);
    if observed && matches!(ctx.observation, Observation::Identifier(_)) {
        out.push(Node::Observe);
    }
    let effects = |e| collect_expression_effects(e, ctx, active, depth);
    match expression {
        Expression::Identifier(id) => {
            if let Some(binding) = binding_ref_from_reference(ctx.scoping, id) {
                out.push(Node::Read {
                    binding,
                    span: id.span,
                });
            }
        }
        Expression::JSXElement(_) | Expression::JSXFragment(_) => {
            let mut jsx = JsxEffects {
                ctx,
                active,
                depth,
                out,
            };
            oxc_ast_visit::walk::walk_expression(&mut jsx, expression);
            out = jsx.out;
        }
        Expression::ClassExpression(_) => out.push(Node::OpaqueEffect {
            binding: None,
            reason: "classInitialization",
        }),
        Expression::TaggedTemplateExpression(s) => {
            out.extend(effects(&s.tag));
            for e in &s.quasi.expressions {
                out.extend(effects(e));
            }
            out.extend(closure_mutated_opaque_effects(ctx, "taggedTemplateReentry"));
        }
        Expression::PrivateFieldExpression(m) => {
            out.extend(effects(&m.object));
            out.extend(closure_mutated_opaque_effects(ctx, "accessorMutation"));
        }
        Expression::PrivateInExpression(m) => out.extend(effects(&m.right)),
        Expression::UpdateExpression(update)
            if !matches!(
                update.argument,
                SimpleAssignmentTarget::AssignmentTargetIdentifier(_)
            ) =>
        {
            let mut scan = IndirectWrites::new(ctx.scoping);
            scan.visit_simple_assignment_target(&update.argument);
            out.extend(scan.finish(ctx, "indirectUpdate"));
        }
        Expression::ChainExpression(s) => {
            let mut chain = ChainEffects {
                ctx,
                active,
                depth,
                optional: false,
                nodes: vec![],
            };
            match &s.expression {
                ChainElement::CallExpression(call) => chain.invoke(call),
                ChainElement::ComputedMemberExpression(m) => {
                    chain.member(&m.object, Some(&m.expression), m.optional)
                }
                ChainElement::StaticMemberExpression(m) => {
                    chain.member(&m.object, None, m.optional)
                }
                ChainElement::PrivateFieldExpression(m) => {
                    chain.member(&m.object, None, m.optional)
                }
                ChainElement::TSNonNullExpression(e) => chain.receiver(&e.expression),
            }
            out.extend(chain.nodes);
        }
        Expression::AssignmentExpression(s) => {
            let symbol = if let AssignmentTarget::AssignmentTargetIdentifier(id) = &s.left {
                binding_ref_from_reference(ctx.scoping, id)
            } else {
                None
            };
            if let Some(binding) = symbol {
                if s.operator == AssignmentOperator::Addition {
                    out.push(Node::Read {
                        binding: binding.clone(),
                        span: s.left.span(),
                    });
                }
                let mut rhs = effects(&s.right);
                let logical = matches!(
                    s.operator,
                    AssignmentOperator::LogicalOr
                        | AssignmentOperator::LogicalAnd
                        | AssignmentOperator::LogicalNullish
                );
                rhs.push(match s.operator {
                    AssignmentOperator::Assign
                    | AssignmentOperator::LogicalOr
                    | AssignmentOperator::LogicalAnd
                    | AssignmentOperator::LogicalNullish => Node::Assignment {
                        binding: Some(binding),
                        expression: Some(&s.right),
                    },
                    AssignmentOperator::Addition => Node::CompoundAppend {
                        binding: Some(binding),
                        rhs: &s.right,
                        prior: s.left.span(),
                    },
                    _ => Node::OpaqueEffect {
                        binding: Some(binding),
                        reason: "compoundOrUpdateAssignment",
                    },
                });
                if logical {
                    out.push(Node::Branch {
                        then_nodes: rhs,
                        else_nodes: vec![],
                    });
                } else {
                    out.extend(rhs);
                }
            } else {
                match &s.left {
                    AssignmentTarget::ComputedMemberExpression(m) => {
                        out.extend(effects(&m.object));
                        out.extend(effects(&m.expression));
                    }
                    AssignmentTarget::StaticMemberExpression(m) => out.extend(effects(&m.object)),
                    _ => {}
                }
                out.extend(effects(&s.right));
                if matches!(
                    s.left,
                    AssignmentTarget::ArrayAssignmentTarget(_)
                        | AssignmentTarget::ObjectAssignmentTarget(_)
                ) {
                    out.extend(indirect_assignment(&s.left, ctx, "destructuringAssignment"));
                } else if !matches!(s.left, AssignmentTarget::AssignmentTargetIdentifier(_)) {
                    out.extend(indirect_assignment(&s.left, ctx, "accessorMutation"));
                }
            }
        }
        _ => {
            out.extend(expression_children(expression, ctx, active, depth));
            if matches!(
                expression,
                Expression::ComputedMemberExpression(_) | Expression::StaticMemberExpression(_)
            ) {
                out.extend(closure_mutated_opaque_effects(ctx, "accessorMutation"));
            }
        }
    }
    if observed && matches!(ctx.observation, Observation::Expression(_)) {
        out.push(Node::Observe);
    }
    #[cfg(feature = "test-support")]
    ctx.trace(expression.span(), depth, &out);
    out
}

// Every receiver is evaluated before its own null check. A previous
// short circuit may also skip subsequent non-optional segments. Join at
// each segment so no earlier receiver write is lost when a later one skips.
struct ChainEffects<'a, 'b> {
    ctx: &'b SourceFlowLoweringContext<'a>,
    active: &'b BTreeSet<usize>,
    depth: usize,
    optional: bool,
    nodes: Vec<SourceFlowNode<'a>>,
}

impl<'a> ChainEffects<'a, '_> {
    fn receiver(&mut self, e: &'a Expression<'a>) {
        match e {
            Expression::ComputedMemberExpression(m) => {
                self.member(&m.object, Some(&m.expression), m.optional)
            }
            Expression::StaticMemberExpression(m) => self.member(&m.object, None, m.optional),
            Expression::PrivateFieldExpression(m) => self.member(&m.object, None, m.optional),
            Expression::CallExpression(call) => self.invoke(call),
            Expression::TSNonNullExpression(cast) => self.receiver(&cast.expression),
            _ => self.nodes.extend(collect_expression_effects(
                e,
                self.ctx,
                self.active,
                self.depth,
            )),
        }
    }
    fn segment(&mut self, optional: bool, nodes: Vec<SourceFlowNode<'a>>) {
        self.optional |= optional;
        if self.optional && !nodes.is_empty() {
            self.nodes.push(SourceFlowNode::Branch {
                then_nodes: nodes,
                else_nodes: vec![],
            });
        } else {
            self.nodes.extend(nodes);
        }
    }
    fn member(
        &mut self,
        object: &'a Expression<'a>,
        index: Option<&'a Expression<'a>>,
        optional: bool,
    ) {
        self.receiver(object);
        let mut nodes = index
            .map(|e| collect_expression_effects(e, self.ctx, self.active, self.depth))
            .unwrap_or_default();
        nodes.extend(closure_mutated_opaque_effects(self.ctx, "accessorMutation"));
        self.segment(optional, nodes);
    }
    fn invoke(&mut self, call: &'a CallExpression<'a>) {
        self.receiver(&call.callee);
        self.segment(
            call.optional,
            invocation_effects(call, self.ctx, self.active, self.depth),
        );
    }
}

// Assignment patterns may contain computed keys, defaults, nested targets,
// iterators and setters. Until their order can be represented exactly,
// invalidate candidate writes by symbol, including implicit re-entry.
struct IndirectWrites<'s> {
    scoping: &'s Scoping,
    writes: BTreeMap<usize, SourceFlowBindingRefV0>,
    eval: bool,
}
impl<'s> IndirectWrites<'s> {
    fn new(scoping: &'s Scoping) -> Self {
        Self {
            scoping,
            writes: BTreeMap::new(),
            eval: false,
        }
    }
    fn finish<'a>(
        self,
        ctx: &SourceFlowLoweringContext<'a>,
        reason: &'static str,
    ) -> Vec<SourceFlowNode<'a>> {
        if self.eval {
            return vec![SourceFlowNode::OpaqueEffect {
                binding: None,
                reason: "directEval",
            }];
        }
        let mut out = closure_mutated_opaque_effects(ctx, "accessorMutation");
        out.extend(
            self.writes
                .into_values()
                .map(|binding| SourceFlowNode::OpaqueEffect {
                    binding: Some(binding),
                    reason,
                }),
        );
        out
    }
}
impl<'a> Visit<'a> for IndirectWrites<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if let AstKind::IdentifierReference(id) = kind
            && let Some(r) = id.reference_id.get()
        {
            let reference = self.scoping.get_reference(r);
            if reference.is_write()
                && let Some(symbol) = reference.symbol_id()
            {
                self.writes.insert(
                    symbol.index(),
                    binding_ref_from_symbol(symbol, id.name.as_str()),
                );
            }
            if id.name.as_str() == "eval" {
                self.eval = true;
            }
        }
    }
}
pub(super) fn indirect_assignment<'a>(
    target: &AssignmentTarget<'a>,
    ctx: &SourceFlowLoweringContext<'a>,
    reason: &'static str,
) -> Vec<SourceFlowNode<'a>> {
    let mut scan = IndirectWrites::new(ctx.scoping);
    scan.visit_assignment_target(target);
    scan.finish(ctx, reason)
}
